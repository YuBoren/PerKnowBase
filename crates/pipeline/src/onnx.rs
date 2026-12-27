//! ONNX 嵌入（`ort`）：
//!
//! - **W3 语义模型（默认生产装配）**：`distiluse-base-multilingual-cased-v2` 的 int8 量化 ONNX
//!   （见 `OnnxEmbedder::semantic_model`，DEC-20261219-48）。输入 `input_ids`/`attention_mask`
//!   （int64 `[batch, seq]`，BERT WordPiece，max 512），输出 `last_hidden_state`
//!   `[batch, seq, 768]` → attention-mask 加权 mean pooling → L2 归一化。
//!   模型文件放在仓库外（`PKE_EMBED_MODEL_DIR` 或 `<app_data>/models/<name>/`），不入库。
//! - **W1 占位模型（仅测试/兼容保留）**：`text-projection-64-768.onnx`，输入 `features`
//!   `[batch, 64]`，输出 `[batch, 768]`；不是语义模型，生产装配不再使用。
//!
//! ONNX Runtime 加载（`load-dynamic`）：
//!
//! - 优先 `PERKNOW_ORT_DYLIB` / `ORT_DYLIB_PATH` 指向的 `onnxruntime.dll|so|dylib`；
//! - 否则按 可执行文件目录 → 当前目录 → `PATH` 搜索；仍找不到 → `MODEL_NOT_READY`（先探测再调 ort，不 panic）。
//!
//! 线程模型：`Session::run` 需要 `&mut Session`，内部用 `Mutex` 串行；推理在
//! `spawn_blocking` 里执行，不阻塞 async 运行时。`Session` 本身是 `Send + Sync`（ort 保证）。

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use perknow_contracts::{
    AppError, AppResult, DocumentChunk, EmbeddingRecord, ErrorCode, ImageRef, VectorRef,
};
use perknow_core::{internal_error, now_rfc3339_ms};

use crate::embedding::{embedding_record, l2_normalize, lexical_features, EmbeddedChunk};
use crate::ports::Embedder;
use crate::wordpiece::BertWordPiece;

/// 占位模型标识（仅 W1 ONNX 通路/兼容测试用）。
pub const ONNX_INTERIM_MODEL_ID: &str = "hash-project-64-768-v1";

/// 占位模型输出维度。
pub const ONNX_INTERIM_DIM: u32 = 768;

/// 占位模型的输入特征维度（必须与 `generate_text_projection.py` 一致）。
pub const ONNX_FEATURE_DIM: usize = 64;

/// 占位模型相对 `crates/pipeline` 的路径。
pub const ONNX_INTERIM_MODEL_FILE: &str = "models/text-projection-64-768.onnx";

/// W3 语义模型 id（写入 `EmbeddingRecord.model_id` / `kb_meta.vector_model`）。
pub const SEMANTIC_MODEL_ID: &str = "distiluse-base-multilingual-cased-v2-int8";

/// W3 语义模型输出维度（DistilUSE v2 hidden dim）。
pub const SEMANTIC_MODEL_DIM: u32 = 768;

/// 语义模型目录内的 ONNX 文件名（HF 量化导出）。
pub const SEMANTIC_MODEL_FILE: &str = "model_quantized.onnx";

/// 语义模型目录内的 WordPiece 词表文件名。
pub const SEMANTIC_VOCAB_FILE: &str = "vocab.txt";

/// 语义模型目录名（`<app_data>/models/<this>` 的默认布局）。
pub const SEMANTIC_MODEL_DIR_NAME: &str = "distiluse-base-multilingual-cased-v2";

/// W4 图片/跨语种检索模型 id（多语种 CLIP 文本塔 + CLIP ViT-B/32 视觉塔，512 维共享空间）。
pub const IMAGE_MODEL_ID: &str = "multilingual-clip-vit-b32-int8";

/// 图片向量维度（CLIP ViT-B/32 输出）。
pub const IMAGE_MODEL_DIM: u32 = 512;

/// 图片模型目录名（`<app_data>/models/<this>` 的默认布局）。
pub const IMAGE_MODEL_DIR_NAME: &str = "multilingual-clip-vit-b32";

/// 图片模型目录内的视觉塔文件。
pub const IMAGE_VISION_MODEL_FILE: &str = "vision_model_quantized.onnx";
/// 图片模型目录内的多语种文本塔文件（与视觉塔同一 512 维空间）。
pub const IMAGE_TEXT_MODEL_FILE: &str = "text_model.onnx";
/// 图片模型目录内的 WordPiece 词表（distilbert-base-multilingual-cased）。
pub const IMAGE_VOCAB_FILE: &str = "vocab.txt";

/// CLIP 视觉输入边长（`224x224`）。
const IMAGE_SIDE: u32 = 224;
/// 图片查询文本最大 token 数（M-CLIP distilbert 塔）。
const IMAGE_TEXT_LIMIT: usize = 128;
/// 图片推理批大小。
const IMAGE_BATCH_SIZE: usize = 8;
/// CLIP 归一化参数。
const CLIP_MEAN: [f32; 3] = [0.481_454_7, 0.457_827_5, 0.408_210_7];
const CLIP_STD: [f32; 3] = [0.268_629_5, 0.261_302_6, 0.275_777_1];

/// 多语种 CLIP 塔：视觉塔（图片）+ 文本塔（图片检索查询），输出同一 512 维空间。
struct ImageTower {
    vision: Mutex<ort::session::Session>,
    text: Mutex<ort::session::Session>,
    tokenizer: Arc<BertWordPiece>,
    dim: u32,
}

/// W6：**延迟加载**的图片塔（P-05/P-06）。构造时只校验模型文件存在/词表可读（保持“缺模型即启动失败”
/// 的语义），两个 ONNX 会话（视觉 89MB + CLIP 文本塔 540MB）在首次图片向量化/以文搜图时才加载。
/// 纯文本检索/建库不触碰它，空闲内存与启动时间因此显著下降；首次图片操作承担一次加载成本。
struct LazyImageTower {
    dir: PathBuf,
    tower: Mutex<Option<Arc<ImageTower>>>,
}

impl LazyImageTower {
    fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
            tower: Mutex::new(None),
        }
    }

    /// 返回已加载的图片塔；未加载时在互斥锁内加载一次（并发首次调用串行等待，只加载一份）。
    fn get(&self) -> AppResult<Arc<ImageTower>> {
        let mut guard = self
            .tower
            .lock()
            .map_err(|_| internal_error("ONNX image tower holder poisoned"))?;
        if let Some(tower) = guard.as_ref() {
            return Ok(Arc::clone(tower));
        }
        let tower = Arc::new(load_image_tower(&self.dir)?);
        *guard = Some(Arc::clone(&tower));
        Ok(tower)
    }
}

/// 单次推理的最大 token 数（含 `[CLS]`/`[SEP]`，与 `max_position_embeddings` 一致）。
const SEMANTIC_MAX_TOKENS: usize = crate::wordpiece::MAX_POSITION_EMBEDDINGS;

/// 语义模型单批文本条数（控制张量内存与延迟；也避免 padding 到超长序列浪费算力）。
const SEMANTIC_BATCH_SIZE: usize = 8;

/// 模型输入形态：W1 占位词法特征 vs W3 BERT WordPiece。
enum InputKind {
    /// W1 占位：`features: [batch, 64]`。
    LexicalFeatures,
    /// W3 语义：`input_ids/attention_mask: [batch, seq]` + WordPiece 分词器。
    WordPiece(Arc<BertWordPiece>),
}

/// ONNX 嵌入器（实现 `Embedder`）。
pub struct OnnxEmbedder {
    inner: Arc<OnnxInner>,
}

/// 查询向量 LRU 缓存（W5-B1）：重复查询（多标签同查/历史重放）不再重复推理。
struct QueryCache {
    text: Mutex<VecDeque<(String, Vec<f32>)>>,
    image: Mutex<VecDeque<(String, Vec<f32>)>>,
}

/// 每个缓存槽位上限（64 × 768 × 4B ≈ 200KB，内存可忽略）。
const QUERY_CACHE_CAP: usize = 64;

impl QueryCache {
    fn new() -> Self {
        Self {
            text: Mutex::new(VecDeque::new()),
            image: Mutex::new(VecDeque::new()),
        }
    }

    fn lookup(cache: &Mutex<VecDeque<(String, Vec<f32>)>>, key: &str) -> Option<Vec<f32>> {
        let guard = cache.lock().ok()?;
        guard
            .iter()
            .find(|(text, _)| text == key)
            .map(|(_, vector)| vector.clone())
    }

    fn insert(cache: &Mutex<VecDeque<(String, Vec<f32>)>>, key: &str, vector: &[f32]) {
        let Ok(mut guard) = cache.lock() else {
            return;
        };
        if let Some(position) = guard.iter().position(|(text, _)| text == key) {
            guard.remove(position);
        }
        guard.push_front((key.to_owned(), vector.to_vec()));
        while guard.len() > QUERY_CACHE_CAP {
            guard.pop_back();
        }
    }
}

/// 动态合批：并发到达的查询在 1ms 窗口内合并成一次 ONNX 推理（W5-B1 / P-04）。
///
/// 解决同进程内 `Session` 需 `&mut` 串行推理导致 5 标签并发延迟线性叠加的问题；
/// 顺序查询只多 ~1ms 合并窗口，重复查询先走 `QueryCache` 不进入队列。
struct PendingQuery {
    text: String,
    reply: tokio::sync::oneshot::Sender<AppResult<Vec<f32>>>,
}

#[derive(Default)]
struct BatcherState {
    pending: Mutex<Vec<PendingQuery>>,
    ready: Condvar,
}

impl BatcherState {
    fn enqueue(&self, text: String) -> tokio::sync::oneshot::Receiver<AppResult<Vec<f32>>> {
        let (sender, receiver) = tokio::sync::oneshot::channel();
        if let Ok(mut pending) = self.pending.lock() {
            pending.push(PendingQuery {
                text,
                reply: sender,
            });
            self.ready.notify_one();
        }
        receiver
    }
}

#[derive(Clone, Copy)]
enum BatchKind {
    Text,
    Image,
}

struct QueryBatcher {
    state: Arc<BatcherState>,
}

/// 合批等待窗口：并发查询通常在同一毫秒内到达；顺序查询只增加这么久延迟。
///
/// W5-B 调优：窗口从 1ms 放宽到 8ms，并在凑齐 [`QUERY_BATCH_TARGET`]（最多 5 个标签页并发）
/// 时立即发车；这样 5 并发稳定落入同一批（消除窗口边缘分裂导致的尾延迟），而单条查询
/// 只多等 7ms（P-01 预算 500ms 下可忽略；实测混合检索约 17–19ms）。
const QUERY_COALESCE_WINDOW: Duration = Duration::from_millis(8);
/// 目标批大小（FR-12 最多 5 个标签页并发）：队列达到该数量立即触发推理，不等满窗口。
const QUERY_BATCH_TARGET: usize = 5;
/// 合批窗口内的轮询步长：Windows 上 `Condvar::wait_timeout` 受系统时钟粒度（约 15.6ms）影响，
/// 不能用它做毫秒级合批定时；`std::thread::sleep` 走高精度定时器，0.25ms 粒度足够。
const QUERY_COALESCE_POLL: Duration = Duration::from_micros(250);

impl QueryBatcher {
    /// 启动后台合批线程；线程创建失败返回 `None`（调用方退回直接推理）。
    fn try_new(inner: &Arc<OnnxInner>, kind: BatchKind) -> Option<Self> {
        let state = Arc::new(BatcherState::default());
        let worker_state = Arc::clone(&state);
        let weak = Arc::downgrade(inner);
        let name = match kind {
            BatchKind::Text => "pke-query-batch-text",
            BatchKind::Image => "pke-query-batch-image",
        };
        std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || batch_worker(weak, worker_state, kind))
            .ok()?;
        Some(Self { state })
    }

    fn enqueue(&self, text: String) -> tokio::sync::oneshot::Receiver<AppResult<Vec<f32>>> {
        self.state.enqueue(text)
    }
}

fn batch_worker(weak: Weak<OnnxInner>, state: Arc<BatcherState>, kind: BatchKind) {
    loop {
        let mut pending = match state.pending.lock() {
            Ok(guard) => guard,
            Err(_) => return,
        };
        while pending.is_empty() {
            if weak.upgrade().is_none() {
                return;
            }
            match state
                .ready
                .wait_timeout(pending, Duration::from_millis(100))
            {
                Ok((guard, _)) => pending = guard,
                Err(_) => return,
            }
        }
        drop(pending);
        // 给同时到达的并发查询一个合批窗口：凑齐目标批大小立即发车，否则最多等满窗口。
        // 这里用短睡轮询而不是 `Condvar::wait_timeout`：后者在 Windows 上按系统时钟粒度
        // （约 15.6ms）取整，会把毫秒级窗口放大成 15ms，直接拖慢单条查询。
        let deadline = Instant::now() + QUERY_COALESCE_WINDOW;
        loop {
            if weak.upgrade().is_none() {
                return;
            }
            let count = match state.pending.lock() {
                Ok(guard) => guard.len(),
                Err(_) => return,
            };
            if count >= QUERY_BATCH_TARGET {
                break;
            }
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            std::thread::sleep(QUERY_COALESCE_POLL.min(deadline - now));
        }
        let Some(inner) = weak.upgrade() else {
            return;
        };
        let requests: Vec<PendingQuery> = {
            let Ok(mut pending) = state.pending.lock() else {
                return;
            };
            std::mem::take(&mut *pending)
        };
        if requests.is_empty() {
            continue;
        }
        // 同批内相同查询去重（同查多标签同时冷启动时只推理一次，其余复用向量）。
        let mut unique_texts: Vec<String> = Vec::with_capacity(requests.len());
        let mut slots: Vec<usize> = Vec::with_capacity(requests.len());
        for request in &requests {
            let slot = match unique_texts.iter().position(|text| text == &request.text) {
                Some(position) => position,
                None => {
                    unique_texts.push(request.text.clone());
                    unique_texts.len() - 1
                }
            };
            slots.push(slot);
        }
        let result: AppResult<Vec<Vec<f32>>> = match kind {
            BatchKind::Text => OnnxEmbedder {
                inner: Arc::clone(&inner),
            }
            .embed_batch(&unique_texts),
            BatchKind::Image => embed_image_texts(&inner, &unique_texts),
        };
        match result {
            Ok(vectors) if vectors.len() == unique_texts.len() => {
                let cache = match kind {
                    BatchKind::Text => &inner.cache.text,
                    BatchKind::Image => &inner.cache.image,
                };
                for (request, slot) in requests.into_iter().zip(slots) {
                    let vector = vectors[slot].clone();
                    QueryCache::insert(cache, &request.text, &vector);
                    let _ = request.reply.send(Ok(vector));
                }
            }
            Ok(_) => {
                let error = embed_failed("ONNX returned a different number of query embeddings");
                for request in requests {
                    let _ = request.reply.send(Err(error.clone()));
                }
            }
            Err(error) => {
                for request in requests {
                    let _ = request.reply.send(Err(error.clone()));
                }
            }
        }
    }
}

struct OnnxInner {
    /// 保持环境存活（`Session` 内部也持有一份，这里显式保存便于诊断与后续多 session 复用）。
    _environment: ort::environment::Environment,
    session: Mutex<ort::session::Session>,
    model_id: String,
    dim: u32,
    input: InputKind,
    /// W4-B2：多语种 CLIP 图片塔（仅 `semantic_model_with_vision` 装配；W6 起首次使用时才加载会话）。
    image: Option<LazyImageTower>,
    /// W5-B1：查询向量缓存（文本 / 图片查询文本）。
    cache: QueryCache,
    /// W5-B1：并发查询动态合批器（首次查询时惰性启动后台线程）。
    text_batcher: OnceLock<Option<QueryBatcher>>,
    image_batcher: OnceLock<Option<QueryBatcher>>,
}

impl OnnxEmbedder {
    /// 从模型文件加载（W1 占位词法特征输入）；文件缺失/运行时不可用/模型损坏 → `MODEL_NOT_READY`。
    pub fn from_model_path(
        path: impl AsRef<Path>,
        model_id: impl Into<String>,
        dim: u32,
    ) -> AppResult<Self> {
        let session = open_session(path.as_ref())?;
        let environment = environment()?;
        Ok(Self {
            inner: Arc::new(OnnxInner {
                _environment: environment,
                session: Mutex::new(session),
                model_id: model_id.into(),
                dim,
                input: InputKind::LexicalFeatures,
                image: None,
                cache: QueryCache::new(),
                text_batcher: OnceLock::new(),
                image_batcher: OnceLock::new(),
            }),
        })
    }

    /// 加载 W3 多语种文本语义嵌入模型（`distiluse-base-multilingual-cased-v2` int8 量化）。
    ///
    /// 目录约定（见 `scripts/fetch-embedding-model.ps1`）：`model_quantized.onnx` + `vocab.txt`。
    /// 缺失/损坏 → `MODEL_NOT_READY`，由装配层直接报错（不再退回 Hashing 占位）。
    pub fn semantic_model(model_dir: impl AsRef<Path>) -> AppResult<Self> {
        Self::semantic_model_inner(model_dir.as_ref(), None)
    }

    /// 加载文本语义模型 + 多语种 CLIP 图片塔（W4-B2 生产装配）。
    ///
    /// `text_dir` 同 [`Self::semantic_model`]；`image_dir` 需要 `vision_model_quantized.onnx`、
    /// `text_model.onnx`、`vocab.txt`（见 `scripts/fetch-embedding-model.ps1`）。
    /// 任一文件缺失 → `MODEL_NOT_READY`（不静默降级为纯文本）。
    pub fn semantic_model_with_vision(
        text_dir: impl AsRef<Path>,
        image_dir: impl AsRef<Path>,
    ) -> AppResult<Self> {
        Self::semantic_model_inner(text_dir.as_ref(), Some(image_dir.as_ref()))
    }

    fn semantic_model_inner(dir: &Path, image_dir: Option<&Path>) -> AppResult<Self> {
        let model_path = dir.join(SEMANTIC_MODEL_FILE);
        let vocab_path = dir.join(SEMANTIC_VOCAB_FILE);
        if !model_path.is_file() || !vocab_path.is_file() {
            return Err(AppError::new(
                ErrorCode::ModelNotReady,
                "semantic embedding model files are missing (model_quantized.onnx / vocab.txt)",
            ));
        }
        let tokenizer = BertWordPiece::from_vocab_file(&vocab_path)?;
        let session = open_query_session(&model_path)?;
        let names: Vec<&str> = session.inputs().iter().map(|input| input.name()).collect();
        if !names.contains(&"input_ids") || !names.contains(&"attention_mask") {
            return Err(AppError::new(
                ErrorCode::ModelNotReady,
                "semantic embedding model must accept input_ids and attention_mask",
            ));
        }
        let image = match image_dir {
            Some(image_dir) => {
                validate_image_tower_files(image_dir)?;
                Some(LazyImageTower::new(image_dir))
            }
            None => None,
        };
        let environment = environment()?;
        Ok(Self {
            inner: Arc::new(OnnxInner {
                _environment: environment,
                session: Mutex::new(session),
                model_id: SEMANTIC_MODEL_ID.to_owned(),
                dim: SEMANTIC_MODEL_DIM,
                input: InputKind::WordPiece(Arc::new(tokenizer)),
                image,
                cache: QueryCache::new(),
                text_batcher: OnceLock::new(),
                image_batcher: OnceLock::new(),
            }),
        })
    }

    /// W1 占位模型（`crates/pipeline/models/...`）；仅供开发/测试与“先跑通 ONNX 通路”，
    /// 生产装配用 [`Self::semantic_model`]。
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
        match &self.inner.input {
            InputKind::LexicalFeatures => self.embed_lexical(texts),
            InputKind::WordPiece(tokenizer) => self.embed_wordpiece(tokenizer, texts),
        }
    }

    fn embed_lexical(&self, texts: &[String]) -> AppResult<Vec<Vec<f32>>> {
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

    fn embed_wordpiece(
        &self,
        tokenizer: &BertWordPiece,
        texts: &[String],
    ) -> AppResult<Vec<Vec<f32>>> {
        let dim = self.inner.dim as usize;
        let mut results = Vec::with_capacity(texts.len());
        for batch in texts.chunks(SEMANTIC_BATCH_SIZE) {
            let encoded = tokenizer.encode_batch(batch, SEMANTIC_MAX_TOKENS);
            let batch_len = encoded.len();
            let seq_len = encoded.first().map(|seq| seq.ids.len()).unwrap_or(0);
            if batch_len == 0 || seq_len == 0 {
                continue;
            }
            let mut ids = Vec::with_capacity(batch_len * seq_len);
            let mut mask = Vec::with_capacity(batch_len * seq_len);
            for seq in &encoded {
                ids.extend_from_slice(&seq.ids);
                mask.extend_from_slice(&seq.attention_mask);
            }
            let shape = vec![batch_len as i64, seq_len as i64];
            let ids_tensor = ort::value::Tensor::<i64>::from_array((shape.clone(), ids))
                .map_err(|_| embed_failed("cannot create input_ids tensor"))?;
            let mask_tensor = ort::value::Tensor::<i64>::from_array((shape, mask))
                .map_err(|_| embed_failed("cannot create attention_mask tensor"))?;
            let mut session = self
                .inner
                .session
                .lock()
                .map_err(|_| internal_error("ONNX session poisoned"))?;
            let outputs = session
                .run(ort::inputs![
                    "input_ids" => ids_tensor,
                    "attention_mask" => mask_tensor
                ])
                .map_err(|_| embed_failed("ONNX inference failed"))?;
            let (_shape, data) = outputs[0]
                .try_extract_tensor::<f32>()
                .map_err(|_| embed_failed("cannot read the ONNX output tensor"))?;
            if data.len() != batch_len * seq_len * dim {
                return Err(embed_failed(
                    "ONNX model returned an unexpected embedding shape",
                ));
            }
            for (row, seq) in encoded.iter().enumerate() {
                let mut pooled = vec![0f32; dim];
                let mut count = 0f32;
                for (token, keep) in seq.attention_mask.iter().enumerate() {
                    if *keep == 0 {
                        continue;
                    }
                    let offset = (row * seq_len + token) * dim;
                    for (slot, value) in pooled.iter_mut().zip(&data[offset..offset + dim]) {
                        *slot += *value;
                    }
                    count += 1.0;
                }
                if count > 0.0 {
                    for value in &mut pooled {
                        *value /= count;
                    }
                }
                results.push(l2_normalize(&pooled));
            }
        }
        Ok(results)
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

    async fn embed_image_chunks(&self, images: &[ImageRef]) -> AppResult<Vec<EmbeddedChunk>> {
        if self.inner.image.is_none() {
            return Err(AppError::new(
                ErrorCode::ModelNotReady,
                "image embedding model is not loaded",
            ));
        }
        if images.is_empty() {
            return Ok(Vec::new());
        }
        let paths: Vec<PathBuf> = images
            .iter()
            .map(|image| PathBuf::from(&image.abs_path))
            .collect();
        let inner = Arc::clone(&self.inner);
        let vectors = tokio::task::spawn_blocking(move || embed_image_paths(&inner, &paths))
            .await
            .map_err(|_| internal_error("ONNX image embedding task join failed"))??;
        if vectors.len() != images.len() {
            return Err(embed_failed(
                "ONNX vision model returned a different number of embeddings",
            ));
        }
        Ok(images
            .iter()
            .zip(vectors)
            .map(|(image, vector)| EmbeddedChunk {
                record: EmbeddingRecord {
                    chunk_id: image.chunk_id.clone(),
                    model_id: IMAGE_MODEL_ID.to_owned(),
                    dim: IMAGE_MODEL_DIM,
                    vector_ref: VectorRef {
                        store: "qdrant".to_owned(),
                        collection: format!("kb_{}", image.kb_id.replace('-', "")),
                        point_id: image.chunk_id.clone(),
                    },
                    content_hash: image.content_hash.clone(),
                    created_at: now_rfc3339_ms(),
                },
                vector,
            })
            .collect())
    }

    async fn embed_query(&self, text: &str) -> AppResult<Vec<f32>> {
        if let Some(cached) = QueryCache::lookup(&self.inner.cache.text, text) {
            return Ok(cached);
        }
        let inner = Arc::clone(&self.inner);
        let batcher = inner
            .text_batcher
            .get_or_init(|| QueryBatcher::try_new(&inner, BatchKind::Text));
        if let Some(batcher) = batcher.as_ref() {
            if let Ok(result) = batcher.enqueue(text.to_owned()).await {
                return result;
            }
        }
        let mut vectors = self.vectors_for(vec![text.to_owned()]).await?;
        let vector = vectors
            .pop()
            .ok_or_else(|| embed_failed("ONNX returned no embedding"))?;
        QueryCache::insert(&self.inner.cache.text, text, &vector);
        Ok(vector)
    }

    async fn embed_image_query(&self, text: &str) -> AppResult<Vec<f32>> {
        if self.inner.image.is_none() {
            return Err(AppError::new(
                ErrorCode::ModelNotReady,
                "image embedding model is not loaded",
            ));
        }
        if let Some(cached) = QueryCache::lookup(&self.inner.cache.image, text) {
            return Ok(cached);
        }
        let inner = Arc::clone(&self.inner);
        let batcher = inner
            .image_batcher
            .get_or_init(|| QueryBatcher::try_new(&inner, BatchKind::Image));
        if let Some(batcher) = batcher.as_ref() {
            if let Ok(result) = batcher.enqueue(text.to_owned()).await {
                return result;
            }
        }
        let text_owned = text.to_owned();
        let vectors = tokio::task::spawn_blocking(move || embed_image_texts(&inner, &[text_owned]))
            .await
            .map_err(|_| internal_error("ONNX image query embedding task join failed"))??;
        let vector = vectors
            .into_iter()
            .next()
            .ok_or_else(|| embed_failed("ONNX returned no image query embedding"))?;
        QueryCache::insert(&self.inner.cache.image, text, &vector);
        Ok(vector)
    }

    fn dim(&self) -> u32 {
        self.inner.dim
    }

    fn model_id(&self) -> &str {
        &self.inner.model_id
    }

    fn supports_images(&self) -> bool {
        self.inner.image.is_some()
    }

    fn image_model_id(&self) -> &str {
        if self.inner.image.is_some() {
            IMAGE_MODEL_ID
        } else {
            &self.inner.model_id
        }
    }
}

/// 图片塔文件预检（W6 延迟加载：启动时只做这一步，不建 ONNX 会话）。
fn validate_image_tower_files(dir: &Path) -> AppResult<()> {
    let vision_path = dir.join(IMAGE_VISION_MODEL_FILE);
    let text_path = dir.join(IMAGE_TEXT_MODEL_FILE);
    let vocab_path = dir.join(IMAGE_VOCAB_FILE);
    if !vision_path.is_file() || !text_path.is_file() || !vocab_path.is_file() {
        return Err(AppError::new(
            ErrorCode::ModelNotReady,
            "image embedding model files are missing (vision_model_quantized.onnx / text_model.onnx / vocab.txt)",
        ));
    }
    Ok(())
}

/// 加载多语种 CLIP 图片塔（视觉塔 + 文本塔），任一文件缺失/形状不符 → `MODEL_NOT_READY`。
/// W6：由 `LazyImageTower::get` 在首次图片操作时调用（不在启动路径上）。
fn load_image_tower(dir: &Path) -> AppResult<ImageTower> {
    validate_image_tower_files(dir)?;
    let vision_path = dir.join(IMAGE_VISION_MODEL_FILE);
    let text_path = dir.join(IMAGE_TEXT_MODEL_FILE);
    let vocab_path = dir.join(IMAGE_VOCAB_FILE);
    let tokenizer = Arc::new(BertWordPiece::from_vocab_file(&vocab_path)?);
    let vision = open_session(&vision_path)?;
    let text = open_query_session(&text_path)?;
    let vision_inputs: Vec<&str> = vision.inputs().iter().map(|input| input.name()).collect();
    if !vision_inputs.contains(&"pixel_values") {
        return Err(AppError::new(
            ErrorCode::ModelNotReady,
            "image vision model must accept pixel_values",
        ));
    }
    let text_inputs: Vec<&str> = text.inputs().iter().map(|input| input.name()).collect();
    if !text_inputs.contains(&"input_ids") || !text_inputs.contains(&"attention_mask") {
        return Err(AppError::new(
            ErrorCode::ModelNotReady,
            "image text model must accept input_ids and attention_mask",
        ));
    }
    if text.outputs().len() < 2 {
        return Err(AppError::new(
            ErrorCode::ModelNotReady,
            "image text model must expose sentence_embedding output",
        ));
    }
    Ok(ImageTower {
        vision: Mutex::new(vision),
        text: Mutex::new(text),
        tokenizer,
        dim: IMAGE_MODEL_DIM,
    })
}

/// 批量图片向量（CLIP 视觉塔）；在 `spawn_blocking` 内同步执行。
fn embed_image_paths(inner: &OnnxInner, paths: &[PathBuf]) -> AppResult<Vec<Vec<f32>>> {
    let Some(lazy) = inner.image.as_ref() else {
        return Err(AppError::new(
            ErrorCode::ModelNotReady,
            "image embedding model is not loaded",
        ));
    };
    let tower = lazy.get()?;
    let dim = tower.dim as usize;
    let mut results = Vec::with_capacity(paths.len());
    for batch in paths.chunks(IMAGE_BATCH_SIZE) {
        let mut pixels = Vec::with_capacity(batch.len() * 3 * (IMAGE_SIDE * IMAGE_SIDE) as usize);
        for path in batch {
            pixels.extend(preprocess_image(path)?);
        }
        let batch_len = batch.len();
        let tensor = ort::value::Tensor::<f32>::from_array((
            vec![
                batch_len as i64,
                3,
                i64::from(IMAGE_SIDE),
                i64::from(IMAGE_SIDE),
            ],
            pixels,
        ))
        .map_err(|_| embed_failed("cannot create CLIP pixel_values tensor"))?;
        let mut session = tower
            .vision
            .lock()
            .map_err(|_| internal_error("ONNX vision session poisoned"))?;
        let outputs = session
            .run(ort::inputs!["pixel_values" => tensor])
            .map_err(|_| embed_failed("ONNX vision inference failed"))?;
        let (_shape, data) = outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|_| embed_failed("cannot read CLIP image embedding output"))?;
        if data.len() != batch_len * dim {
            return Err(embed_failed(
                "CLIP vision model returned an unexpected embedding shape",
            ));
        }
        results.extend(data.chunks_exact(dim).map(l2_normalize));
    }
    Ok(results)
}

/// 批量图片查询文本向量（多语种 CLIP 文本塔，与图片向量同一 512 维空间）。
fn embed_image_texts(inner: &OnnxInner, texts: &[String]) -> AppResult<Vec<Vec<f32>>> {
    let Some(lazy) = inner.image.as_ref() else {
        return Err(AppError::new(
            ErrorCode::ModelNotReady,
            "image embedding model is not loaded",
        ));
    };
    let tower = lazy.get()?;
    let dim = tower.dim as usize;
    let mut results = Vec::with_capacity(texts.len());
    for batch in texts.chunks(IMAGE_BATCH_SIZE) {
        let encoded = tower.tokenizer.encode_batch(batch, IMAGE_TEXT_LIMIT);
        let batch_len = encoded.len();
        let seq_len = encoded.first().map(|seq| seq.ids.len()).unwrap_or(0);
        if batch_len == 0 || seq_len == 0 {
            continue;
        }
        let mut ids = Vec::with_capacity(batch_len * seq_len);
        let mut mask = Vec::with_capacity(batch_len * seq_len);
        for seq in &encoded {
            ids.extend_from_slice(&seq.ids);
            mask.extend_from_slice(&seq.attention_mask);
        }
        let shape = vec![batch_len as i64, seq_len as i64];
        let ids_tensor = ort::value::Tensor::<i64>::from_array((shape.clone(), ids))
            .map_err(|_| embed_failed("cannot create CLIP input_ids tensor"))?;
        let mask_tensor = ort::value::Tensor::<i64>::from_array((shape, mask))
            .map_err(|_| embed_failed("cannot create CLIP attention_mask tensor"))?;
        let mut session = tower
            .text
            .lock()
            .map_err(|_| internal_error("ONNX image text session poisoned"))?;
        let outputs = session
            .run(ort::inputs![
                "input_ids" => ids_tensor,
                "attention_mask" => mask_tensor
            ])
            .map_err(|_| embed_failed("ONNX CLIP text inference failed"))?;
        // 输出 [token_embeddings, sentence_embedding]：CLIP 投影后的句子向量在索引 1。
        let (_shape, data) = outputs[1]
            .try_extract_tensor::<f32>()
            .map_err(|_| embed_failed("cannot read CLIP text embedding output"))?;
        if data.len() != batch_len * dim {
            return Err(embed_failed(
                "CLIP text model returned an unexpected embedding shape",
            ));
        }
        results.extend(data.chunks_exact(dim).map(l2_normalize));
    }
    Ok(results)
}

/// 图片预处理：解码 → 转 RGB → 短边缩放到 224（保持比例）→ 中心裁剪 224×224 → CLIP 归一化 → CHW。
fn preprocess_image(path: &Path) -> AppResult<Vec<f32>> {
    let bytes = std::fs::read(path).map_err(|_| embed_failed("cannot read image file"))?;
    let image =
        image::load_from_memory(&bytes).map_err(|_| embed_failed("cannot decode image file"))?;
    let rgb = image.to_rgb8();
    let (width, height) = rgb.dimensions();
    if width == 0 || height == 0 {
        return Err(embed_failed("image has zero width or height"));
    }
    let shortest = width.min(height) as f32;
    let scale = f32::from(IMAGE_SIDE as u16) / shortest;
    let new_width = ((width as f32) * scale)
        .round()
        .max(f32::from(IMAGE_SIDE as u16)) as u32;
    let new_height = ((height as f32) * scale)
        .round()
        .max(f32::from(IMAGE_SIDE as u16)) as u32;
    let resized = image::imageops::resize(
        &rgb,
        new_width,
        new_height,
        image::imageops::FilterType::CatmullRom,
    );
    let left = (new_width - IMAGE_SIDE) / 2;
    let top = (new_height - IMAGE_SIDE) / 2;
    let mut out = Vec::with_capacity(3 * (IMAGE_SIDE * IMAGE_SIDE) as usize);
    for channel in 0..3 {
        for y in 0..IMAGE_SIDE {
            for x in 0..IMAGE_SIDE {
                let pixel = resized.get_pixel(left + x, top + y);
                let value = f32::from(pixel[channel]) / 255.0;
                out.push((value - CLIP_MEAN[channel]) / CLIP_STD[channel]);
            }
        }
    }
    Ok(out)
}

/// 查询塔的 intra-op 线程数（W5-B 实测：20 逻辑核机器上 8 线程对单条与 5 并发合批都最优；
/// 默认按物理核/自动选线程会在合批时过度同步，单条 4.5ms / 5 批 14ms → 8 线程 3.8ms / 9.9ms）。
fn query_intra_threads() -> usize {
    let logical = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    (logical / 2).clamp(2, 8)
}

/// 打开查询塔会话：固定 intra-op 线程并关闭 memory pattern（输入 batch/seq 动态变化）。
fn open_query_session(path: &Path) -> AppResult<ort::session::Session> {
    if !path.is_file() {
        return Err(AppError::new(
            ErrorCode::ModelNotReady,
            "embedding model file is missing",
        ));
    }
    let environment = environment()?;
    let builder = ort::session::Session::builder(&environment).map_err(|_| {
        AppError::new(
            ErrorCode::ModelNotReady,
            "cannot create the ONNX Runtime session builder",
        )
    })?;
    let mut builder = builder
        .with_intra_threads(query_intra_threads())
        .map_err(|_| {
            AppError::new(
                ErrorCode::ModelNotReady,
                "cannot configure ONNX Runtime query threads",
            )
        })?
        // W6（P-05）：关闭 CPU memory arena，避免空闲时保留大块推理缓冲区；仅 CPU EP。
        .with_execution_providers([ort::ep::CPU::default().with_arena_allocator(false).build()])
        .map_err(|_| {
            AppError::new(
                ErrorCode::ModelNotReady,
                "cannot configure ONNX Runtime CPU execution provider",
            )
        })?
        .with_config_entry("session.intra_op.allow_spinning", "0")
        .map_err(|_| {
            AppError::new(
                ErrorCode::ModelNotReady,
                "cannot configure ONNX Runtime thread spinning",
            )
        })?
        .with_config_entry("session.inter_op.allow_spinning", "0")
        .map_err(|_| {
            AppError::new(
                ErrorCode::ModelNotReady,
                "cannot configure ONNX Runtime thread spinning",
            )
        })?
        .with_memory_pattern(false)
        .map_err(|_| {
            AppError::new(
                ErrorCode::ModelNotReady,
                "cannot configure ONNX Runtime memory pattern",
            )
        })?;
    builder.commit_from_file(path).map_err(|_| {
        AppError::new(
            ErrorCode::ModelNotReady,
            "cannot load the ONNX embedding model",
        )
    })
}

/// 打开 ONNX 会话（模型文件缺失/损坏/运行时不可用 → `MODEL_NOT_READY`）。
fn open_session(path: &Path) -> AppResult<ort::session::Session> {
    if !path.is_file() {
        return Err(AppError::new(
            ErrorCode::ModelNotReady,
            "embedding model file is missing",
        ));
    }
    let environment = environment()?;
    let builder = ort::session::Session::builder(&environment).map_err(|_| {
        AppError::new(
            ErrorCode::ModelNotReady,
            "cannot create the ONNX Runtime session builder",
        )
    })?;
    // 多会话桌面进程（文本塔 + CLIP 文本塔 + 视觉塔）里空闲会话的线程池默认会自旋，
    // 与正在推理的会话争抢 CPU；按 ORT 线程指南关闭自旋，避免空闲塔持续占用算力。
    let builder = builder
        // W6（P-05）：关闭 CPU memory arena（图片塔会话同样）；仅 CPU EP。
        .with_execution_providers([ort::ep::CPU::default().with_arena_allocator(false).build()])
        .map_err(|_| {
            AppError::new(
                ErrorCode::ModelNotReady,
                "cannot configure ONNX Runtime CPU execution provider",
            )
        })?
        .with_config_entry("session.intra_op.allow_spinning", "0")
        .map_err(|_| {
            AppError::new(
                ErrorCode::ModelNotReady,
                "cannot configure ONNX Runtime thread spinning",
            )
        })?
        .with_config_entry("session.inter_op.allow_spinning", "0")
        .map_err(|_| {
            AppError::new(
                ErrorCode::ModelNotReady,
                "cannot configure ONNX Runtime thread spinning",
            )
        })?;
    let mut builder = builder;
    builder.commit_from_file(path).map_err(|_| {
        AppError::new(
            ErrorCode::ModelNotReady,
            "cannot load the ONNX embedding model",
        )
    })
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
