//! ONNX 嵌入（`ort`）：W1 用“小模型”跑通真实推理通路，W2 换语义模型。
//!
//! 模型接口（`crates/pipeline/models/text-projection-64-768.onnx`）：
//!
//! - 输入 `features`：`[batch, 64]` float32 —— Rust 侧 `lexical_features`（特征哈希 + L2 归一化）；
//! - 输出 `embedding`：`[batch, 768]` float32 —— Rust 侧再 L2 归一化后交给索引。
//!
//! 这是**占位小模型**（固定种子的线性投影，不是语义模型）；`model_id` 会写进
//! `EmbeddingRecord.model_id`，W2 换成 embeddinggemma-2-768 时只改模型文件与 `model_id`。
//!
//! ONNX Runtime 加载（`load-dynamic`）：
//!
//! - 优先 `PERKNOW_ORT_DYLIB` / `ORT_DYLIB_PATH` 指向的 `onnxruntime.dll|so|dylib`；
//! - 否则按 可执行文件目录 → 当前目录 → `PATH` 搜索；仍找不到 → `MODEL_NOT_READY`（先探测再调 ort，不 panic）。
//!
//! 线程模型：`Session::run` 需要 `&mut Session`，内部用 `Mutex` 串行；推理在
//! `spawn_blocking` 里执行，不阻塞 async 运行时。`Session` 本身是 `Send + Sync`（ort 保证）。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use async_trait::async_trait;
use perknow_contracts::{AppError, AppResult, DocumentChunk, ErrorCode, ImageRef};
use perknow_core::internal_error;

use crate::embedding::{embedding_record, l2_normalize, lexical_features, EmbeddedChunk};
use crate::ports::Embedder;

/// 占位模型标识（写入 `EmbeddingRecord.model_id`；W2 换真模型时改这里与模型文件）。
pub const ONNX_INTERIM_MODEL_ID: &str = "hash-project-64-768-v1";

/// 占位模型输出维度。
pub const ONNX_INTERIM_DIM: u32 = 768;

/// 占位模型的输入特征维度（必须与 `generate_text_projection.py` 一致）。
pub const ONNX_FEATURE_DIM: usize = 64;

/// 占位模型相对 `crates/pipeline` 的路径。
pub const ONNX_INTERIM_MODEL_FILE: &str = "models/text-projection-64-768.onnx";

/// ONNX 嵌入器（实现 `Embedder`）。
pub struct OnnxEmbedder {
    inner: Arc<OnnxInner>,
}

struct OnnxInner {
    /// 保持环境存活（`Session` 内部也持有一份，这里显式保存便于诊断与后续多 session 复用）。
    _environment: ort::environment::Environment,
    session: Mutex<ort::session::Session>,
    model_id: String,
    dim: u32,
}

impl OnnxEmbedder {
    /// 从模型文件加载；文件缺失/运行时不可用/模型损坏 → `MODEL_NOT_READY`。
    pub fn from_model_path(
        path: impl AsRef<Path>,
        model_id: impl Into<String>,
        dim: u32,
    ) -> AppResult<Self> {
        let path = path.as_ref();
        if !path.is_file() {
            return Err(AppError::new(
                ErrorCode::ModelNotReady,
                "embedding model file is missing",
            ));
        }
        let environment = environment()?;
        let mut builder = ort::session::Session::builder(&environment).map_err(|_| {
            AppError::new(
                ErrorCode::ModelNotReady,
                "cannot create the ONNX Runtime session builder",
            )
        })?;
        let session = builder.commit_from_file(path).map_err(|_| {
            AppError::new(
                ErrorCode::ModelNotReady,
                "cannot load the ONNX embedding model",
            )
        })?;
        Ok(Self {
            inner: Arc::new(OnnxInner {
                _environment: environment,
                session: Mutex::new(session),
                model_id: model_id.into(),
                dim,
            }),
        })
    }

    /// W1 占位模型（`crates/pipeline/models/...`）；仅供开发/测试与“先跑通 ONNX 通路”。
    pub fn interim() -> AppResult<Self> {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(ONNX_INTERIM_MODEL_FILE);
        Self::from_model_path(path, ONNX_INTERIM_MODEL_ID, ONNX_INTERIM_DIM)
    }

    /// 同步批量推理（测试/服务内部用）；生产走 trait 的 async 方法（内部 `spawn_blocking`）。
    pub fn embed_vectors(&self, texts: &[String]) -> AppResult<Vec<Vec<f32>>> {
        self.embed_batch(texts)
    }

    fn embed_batch(&self, texts: &[String]) -> AppResult<Vec<Vec<f32>>> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let batch = texts.len();
        let mut features = Vec::with_capacity(batch * ONNX_FEATURE_DIM);
        for text in texts {
            features.extend(lexical_features(text, ONNX_FEATURE_DIM));
        }
        let tensor = ort::value::Tensor::<f32>::from_array((
            vec![batch as i64, ONNX_FEATURE_DIM as i64],
            features,
        ))
        .map_err(|_| embed_failed("cannot create the ONNX input tensor"))?;

        let mut session = self
            .inner
            .session
            .lock()
            .map_err(|_| internal_error("ONNX session poisoned"))?;
        let outputs = session
            .run(ort::inputs![tensor])
            .map_err(|_| embed_failed("ONNX inference failed"))?;
        let (_shape, data) = outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|_| embed_failed("cannot read the ONNX output tensor"))?;
        let dim = self.inner.dim as usize;
        if data.len() != batch * dim {
            return Err(embed_failed(
                "ONNX model returned an unexpected embedding shape",
            ));
        }
        Ok(data.chunks_exact(dim).map(l2_normalize).collect())
    }

    async fn vectors_for(&self, texts: Vec<String>) -> AppResult<Vec<Vec<f32>>> {
        let inner = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let embedder = OnnxEmbedder { inner };
            embedder.embed_batch(&texts)
        })
        .await
        .map_err(|_| internal_error("ONNX embedding task join failed"))?
    }
}

#[async_trait]
impl Embedder for OnnxEmbedder {
    async fn embed_chunks(&self, chunks: &[DocumentChunk]) -> AppResult<Vec<EmbeddedChunk>> {
        let texts: Vec<String> = chunks.iter().map(|chunk| chunk.content.clone()).collect();
        let vectors = self.vectors_for(texts).await?;
        if vectors.len() != chunks.len() {
            return Err(embed_failed(
                "ONNX returned a different number of embeddings",
            ));
        }
        Ok(chunks
            .iter()
            .zip(vectors)
            .map(|(chunk, vector)| EmbeddedChunk {
                record: embedding_record(chunk, &self.inner.model_id, self.inner.dim),
                vector,
            })
            .collect())
    }

    async fn embed_image_chunks(&self, _images: &[ImageRef]) -> AppResult<Vec<EmbeddedChunk>> {
        Err(AppError::new(
            ErrorCode::ModelNotReady,
            "image embedding needs the ONNX vision model (W4)",
        ))
    }

    async fn embed_query(&self, text: &str) -> AppResult<Vec<f32>> {
        let mut vectors = self.vectors_for(vec![text.to_owned()]).await?;
        vectors
            .pop()
            .ok_or_else(|| embed_failed("ONNX returned no embedding"))
    }

    fn dim(&self) -> u32 {
        self.inner.dim
    }

    fn model_id(&self) -> &str {
        &self.inner.model_id
    }
}

/// 进程内唯一的 ONNX Runtime 环境（`ort::init` 只能安全初始化一次）。
fn environment() -> AppResult<ort::environment::Environment> {
    static ENVIRONMENT: OnceLock<ort::environment::Environment> = OnceLock::new();
    if let Some(environment) = ENVIRONMENT.get() {
        return Ok(environment.clone());
    }
    // 必须先确认运行库存在再碰 ort：`load-dynamic` 下缺库会 panic（ort 的 setup_api 用 panic 兜底）。
    let Some(library) = runtime_dylib() else {
        return Err(AppError::new(
            ErrorCode::ModelNotReady,
            "ONNX Runtime library is not available (set ORT_DYLIB_PATH)",
        ));
    };
    let builder = ort::init_from(library).map_err(|_| {
        AppError::new(
            ErrorCode::ModelNotReady,
            "cannot load the ONNX Runtime library",
        )
    })?;
    let environment = builder.with_name("perknow-pipeline").build().map_err(|_| {
        AppError::new(
            ErrorCode::ModelNotReady,
            "cannot create the ONNX Runtime environment",
        )
    })?;
    Ok(ENVIRONMENT.get_or_init(|| environment).clone())
}

/// 运行期 ONNX Runtime 动态库的定位（找不到返回 `None`，调用方据此回 `MODEL_NOT_READY`，不 panic）。
///
/// 顺序：`PERKNOW_ORT_DYLIB` → `ORT_DYLIB_PATH`（ort 生态惯例）→ 可执行文件目录 →
/// 当前目录 → `PATH` 各目录；文件名按平台取 `onnxruntime.dll` / `libonnxruntime.so` /
/// `libonnxruntime.dylib`。
fn runtime_dylib() -> Option<PathBuf> {
    for key in ["PERKNOW_ORT_DYLIB", "ORT_DYLIB_PATH"] {
        if let Some(value) = std::env::var_os(key) {
            let path = PathBuf::from(value);
            if path.is_file() {
                return Some(path);
            }
        }
    }
    let file_name = if cfg!(windows) {
        "onnxruntime.dll"
    } else if cfg!(target_os = "macos") {
        "libonnxruntime.dylib"
    } else {
        "libonnxruntime.so"
    };
    let mut directories: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            directories.push(parent.to_path_buf());
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        directories.push(cwd);
    }
    if let Some(paths) = std::env::var_os("PATH") {
        directories.extend(std::env::split_paths(&paths));
    }
    directories
        .into_iter()
        .map(|directory| directory.join(file_name))
        .find(|candidate| candidate.is_file())
}

fn embed_failed(message: &str) -> AppError {
    AppError::new(ErrorCode::EmbedFailed, message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use perknow_contracts::{ChunkType, DocumentChunk, SourceLocation};
    use perknow_core::sha256_hex;

    fn chunk(content: &str) -> DocumentChunk {
        DocumentChunk {
            chunk_id: "c1".to_owned(),
            kb_id: "kb-1".to_owned(),
            file_id: "f1".to_owned(),
            seq: 0,
            content: content.to_owned(),
            content_hash: sha256_hex(content.as_bytes()),
            source_location: SourceLocation::Text {
                line_start: 1,
                line_end: 1,
                col_start: 0,
                col_end: 0,
            },
            chunk_type: ChunkType::Text,
            parent_id: None,
            token_count: None,
            metadata: None,
        }
    }

    #[test]
    fn missing_model_is_model_not_ready() {
        match OnnxEmbedder::from_model_path("does-not-exist.onnx", "x", 768) {
            Ok(_) => panic!("a missing model file must not load"),
            Err(error) => assert_eq!(error.code, ErrorCode::ModelNotReady),
        }
    }

    #[tokio::test]
    async fn interim_model_embeds_or_skips() {
        let embedder = match OnnxEmbedder::interim() {
            Ok(embedder) => embedder,
            Err(error) => {
                eprintln!(
                    "skip ONNX interim model test: {} ({})",
                    error.code.as_str(),
                    error.message
                );
                return;
            }
        };
        let chunks = vec![chunk("硅的折射率约为 3.5"), chunk("hello world")];
        let first = embedder.embed_chunks(&chunks).await.expect("embed");
        assert_eq!(first.len(), 2);
        assert_eq!(first[0].vector.len(), ONNX_INTERIM_DIM as usize);
        assert_eq!(first[0].record.model_id, ONNX_INTERIM_MODEL_ID);
        assert_eq!(first[0].record.dim, ONNX_INTERIM_DIM);
        let second = embedder.embed_chunks(&chunks).await.expect("embed again");
        assert_eq!(first[0].vector, second[0].vector);

        let query = embedder.embed_query("硅的折射率").await.expect("query");
        assert_eq!(query.len(), ONNX_INTERIM_DIM as usize);
        let norm = query.iter().map(|value| value * value).sum::<f32>().sqrt();
        assert!((norm - 1.0).abs() < 1e-3 || norm < 1e-6);
    }
}
