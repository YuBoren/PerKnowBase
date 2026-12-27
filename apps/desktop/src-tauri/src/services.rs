//! 应用服务装配：路径、应用库、设置服务、知识库服务。
//!
//! 只有外壳做“组装”（L4 的职责）；每个服务自己的依赖由构造参数注入，便于测试时替换。
//! 事件出口由 `events::TauriEventSink` 提供，全仓唯一 emit 点（BAN-05）。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use perknow_contracts::{
    AppError, AppResult, Distance, DocumentChunk, ErrorCode, HistoryLimit, HistoryRecord, ImageRef,
    LlmCfg, LlmProvider, SyncScope, SyncTask, VectorCfg,
};
use perknow_core::EventSink;
use perknow_fs::{FsServiceImpl, KbHandle, KbLocator, RefreshScheduler};
use perknow_history::{HistoryService, HistoryServiceImpl};
use perknow_index::{IndexService, IndexStore};
use perknow_kb::KbServiceImpl;
use perknow_llm::{provider_slug, LlmGateway, OpenAiCompatGateway};
use perknow_pipeline::{
    Chunker, DocumentParser, EmbeddedChunk, Embedder, OnnxEmbedder, ParserConfig, RecursiveChunker,
    SidecarConfig, SidecarParser, IMAGE_MODEL_DIR_NAME, SEMANTIC_MODEL_DIR_NAME,
    SEMANTIC_MODEL_FILE,
};
use perknow_search::{rebuild_vectors, HistoryRecorder, SearchCancels, SearchServiceImpl};
use perknow_settings::{SettingsService, SettingsServiceImpl};
use perknow_storage::{AppRepo, MetadataRepo, SqliteAppRepo, SqliteKbRepo};
use perknow_sync::{SyncService, SyncServiceImpl};

/// 应用数据目录下的标准位置（`contracts/data-model.md` §1.1）。
pub struct AppPaths {
    /// `<app_data>`。
    pub app_data: PathBuf,
    /// `<app_data>/kbs`（`AppSettings.storage.storage_root` 的默认值）。
    pub storage_root: PathBuf,
}

impl AppPaths {
    /// 由 `<app_data>` 推导其余路径。
    pub fn resolve(app_data: PathBuf) -> Self {
        let storage_root = app_data.join("kbs");
        Self {
            app_data,
            storage_root,
        }
    }

    /// 创建启动期需要的目录（幂等）。
    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        let dirs = [
            self.app_data.clone(),
            self.storage_root.clone(),
            self.app_data.join("logs"),
            self.app_data.join("tmp"),
        ];
        for dir in dirs {
            std::fs::create_dir_all(&dir).map_err(|error| {
                std::io::Error::new(
                    error.kind(),
                    format!("create directory {}: {error}", dir.display()),
                )
            })?;
        }
        Ok(())
    }

    /// `<app_data>/app.sqlite3`。
    pub fn app_database(&self) -> PathBuf {
        self.app_data.join("app.sqlite3")
    }
}

/// W6：随包 Python 位于解压目录（可能带 Low Mandatory Level）。带低完整性标签的 `python.exe`
/// 启动后进程也是低完整性 → 无法在普通完整性的 `<app_data>` 里创建解析缓存目录
/// （PermissionError → parse_file 返回 “sidecar 内部异常” → 全部文件 failed、0 块 0 向量）。
/// 因此由本进程（普通完整性）把随包 runtime 复制到 `<app_data>/python-runtime`（副本继承普通
/// 完整性）后再启动；源更新（exe/解析包 mtime 变化）时重新复制。复制失败则退回源路径。
fn bundled_python_exe(paths: &AppPaths) -> Option<PathBuf> {
    let resources = bundled_resources_dir()?;
    let src = resources.join("python");
    let name = if cfg!(windows) {
        "python.exe"
    } else {
        "python3"
    };
    let src_exe = src.join(name);
    if !src_exe.is_file() {
        return None;
    }
    let dest = paths.app_data.join("python-runtime");
    let dest_exe = dest.join(name);
    let modified_ms = |path: &std::path::Path| -> u128 {
        std::fs::metadata(path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis())
            .unwrap_or(0)
    };
    let parser_init = src
        .join("Lib")
        .join("site-packages")
        .join("perknow_parsers")
        .join("__init__.py");
    let source_stamp = format!(
        "{}-{}-{}",
        std::fs::metadata(&src_exe).map(|m| m.len()).unwrap_or(0),
        modified_ms(&src_exe),
        modified_ms(&parser_init)
    );
    let stamp_path = dest.join(".source-stamp");
    let current_stamp = std::fs::read_to_string(&stamp_path).unwrap_or_default();
    if dest_exe.is_file() && current_stamp == source_stamp {
        return Some(dest_exe);
    }
    let _ = std::fs::remove_dir_all(&dest);
    match copy_dir_recursive(&src, &dest) {
        Ok(()) if dest_exe.is_file() => {
            let _ = std::fs::write(&stamp_path, &source_stamp);
            Some(dest_exe)
        }
        _ => Some(src_exe),
    }
}

/// 递归复制目录（随包 Python runtime 约 38MB / 960 个文件；仅首次启动或源更新时执行）。
fn copy_dir_recursive(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let to = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &to)?;
        } else if ty.is_file() {
            std::fs::copy(entry.path(), &to)?;
        }
    }
    Ok(())
}

/// sidecar 配置：
/// 1) `PERKNOW_PARSERS_PYTHONPATH`（开发/高级覆盖）→ `python -m perknow_parsers`；
/// 2) 便携包随包 Python 运行时（先复制到 `<app_data>/python-runtime` 以普通完整性启动，见上）；
/// 3) 开发态回退仓库内 `python/parsers/src`。
fn sidecar_config(paths: &AppPaths) -> SidecarConfig {
    let mut config = if let Some(python_path) =
        std::env::var_os("PERKNOW_PARSERS_PYTHONPATH").map(PathBuf::from)
    {
        SidecarConfig::development(Some(python_path))
    } else if let Some(python) = bundled_python_exe(paths) {
        let mut config = SidecarConfig::development(None);
        config.program = python.to_string_lossy().to_string();
        config
    } else {
        let repo_path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../python/parsers/src");
        SidecarConfig::development(repo_path.is_dir().then_some(repo_path))
    };
    config.cache_root = Some(paths.app_data.join("tmp"));
    config
}

/// 图片视觉塔的 ONNX 文件名（与 `scripts/fetch-embedding-model.ps1` / pipeline 约定一致）。
const IMAGE_VISION_FILE: &str = "vision_model_quantized.onnx";

/// 随包分发的资源根目录（W5-A1）：`PERKNOW_RESOURCES_DIR` → `<exe 同目录>/resources`。
///
/// 便携包布局：`PerKnowBase.exe` 旁放 `onnxruntime.dll`；`resources/qdrant/bin/qdrant.exe`；
/// `resources/models/{distiluse-base-multilingual-cased-v2,multilingual-clip-vit-b32}/`。
pub fn bundled_resources_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("PERKNOW_RESOURCES_DIR") {
        if !dir.is_empty() {
            let dir = PathBuf::from(dir);
            if dir.is_dir() {
                return Some(dir);
            }
        }
    }
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?.join("resources");
    dir.is_dir().then_some(dir)
}

/// 语义嵌入模型目录：`PKE_EMBED_MODEL_DIR` 优先；否则 `<app_data>/models/<name>`，
/// 用户数据目录里没有时回退到随包 `resources/models/<name>`（W5-A1；只读使用，不复制）。
fn embedding_model_dir(paths: &AppPaths) -> PathBuf {
    if let Some(dir) = std::env::var_os("PKE_EMBED_MODEL_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    let in_app = paths.app_data.join("models").join(SEMANTIC_MODEL_DIR_NAME);
    if in_app.join(SEMANTIC_MODEL_FILE).is_file() {
        return in_app;
    }
    if let Some(resources) = bundled_resources_dir() {
        let bundled = resources.join("models").join(SEMANTIC_MODEL_DIR_NAME);
        if bundled.join(SEMANTIC_MODEL_FILE).is_file() {
            return bundled;
        }
    }
    in_app
}

/// 图片/跨语种检索模型目录：`PKE_IMAGE_MODEL_DIR` 优先；否则 `<app_data>/models/<name>`，
/// 回退到随包 `resources/models/<name>`（W5-A1）。
fn image_model_dir(paths: &AppPaths) -> PathBuf {
    if let Some(dir) = std::env::var_os("PKE_IMAGE_MODEL_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    let in_app = paths.app_data.join("models").join(IMAGE_MODEL_DIR_NAME);
    if in_app.join(IMAGE_VISION_FILE).is_file() {
        return in_app;
    }
    if let Some(resources) = bundled_resources_dir() {
        let bundled = resources.join("models").join(IMAGE_MODEL_DIR_NAME);
        if bundled.join(IMAGE_VISION_FILE).is_file() {
            return bundled;
        }
    }
    in_app
}

/// 若用户没有显式设置 ORT 环境变量：把随包的 `onnxruntime.dll`（exe 同目录或 `resources/`）
/// 写成 `ORT_DYLIB_PATH`（W5-A1）。运行时库路径仍可由用户环境覆盖。
fn ensure_bundled_ort() {
    if std::env::var_os("PERKNOW_ORT_DYLIB").is_some()
        || std::env::var_os("ORT_DYLIB_PATH").is_some()
    {
        return;
    }
    let name = if cfg!(windows) {
        "onnxruntime.dll"
    } else if cfg!(target_os = "macos") {
        "libonnxruntime.dylib"
    } else {
        "libonnxruntime.so"
    };
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidates.push(parent.join(name));
            candidates.push(parent.join("resources").join(name));
        }
    }
    if let Some(resources) = bundled_resources_dir() {
        candidates.push(resources.join(name));
    }
    if let Some(path) = candidates.into_iter().find(|candidate| candidate.is_file()) {
        std::env::set_var("ORT_DYLIB_PATH", path);
    }
}

/// 把随包的 Qdrant 二进制复制到 `<app_data>/qdrant/bin/`（首次启动一次，约 90MB）。
///
/// `IndexStore::with_qdrant_if_installed` 的探测位置固定为 `<app_data>/qdrant/bin/qdrant(.exe)`；
/// 复制失败不致命（该库会按 BM25-only 降级）。
fn seed_qdrant(paths: &AppPaths) {
    let name = if cfg!(windows) {
        "qdrant.exe"
    } else {
        "qdrant"
    };
    let target = paths.app_data.join("qdrant").join("bin").join(name);
    if target.is_file() {
        return;
    }
    let Some(resources) = bundled_resources_dir() else {
        return;
    };
    let source = resources.join("qdrant").join("bin").join(name);
    if !source.is_file() {
        return;
    }
    if let Some(parent) = target.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::copy(&source, &target);
}

/// 打包产物自检（`PerKnowBase.exe --self-check`，不启动 Tauri 窗口、不读写用户知识库）。
///
/// 返回 `(是否通过, 报告 JSON)`：检查随包资源是否可发现、ORT 动态库、文本/图片模型可加载
/// （会真正构建嵌入器）、Qdrant 二进制是否已就位。
pub fn self_check(app_data: PathBuf) -> (bool, serde_json::Value) {
    let mut errors: Vec<String> = Vec::new();
    let paths = AppPaths::resolve(app_data);
    if let Err(error) = paths.ensure_dirs() {
        errors.push(format!("app_data is not writable: {error}"));
    }
    ensure_bundled_ort();
    seed_qdrant(&paths);
    let resources = bundled_resources_dir();
    let text_dir = embedding_model_dir(&paths);
    let image_dir = image_model_dir(&paths);
    let qdrant_name = if cfg!(windows) {
        "qdrant.exe"
    } else {
        "qdrant"
    };
    let qdrant = paths.app_data.join("qdrant").join("bin").join(qdrant_name);
    let mut embedder_report = serde_json::Value::Null;
    match build_embedder(&paths) {
        Ok(embedder) => {
            let mut probe_dim: Option<usize> = None;
            match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => match runtime.block_on(embedder.embed_query("perknow self-check")) {
                    Ok(vector) => {
                        probe_dim = Some(vector.len());
                        if vector.len() as u32 != embedder.dim() {
                            errors.push(format!(
                                "embedding dimension mismatch: configured {} but model produced {}",
                                embedder.dim(),
                                vector.len()
                            ));
                        }
                    }
                    Err(error) => errors.push(format!("embedding probe failed: {}", error.message)),
                },
                Err(error) => errors.push(format!("cannot start embedding probe runtime: {error}")),
            }
            embedder_report = serde_json::json!({
                "model_id": embedder.model_id(),
                "dim": embedder.dim(),
                "supports_images": embedder.supports_images(),
                "image_model_id": embedder.image_model_id(),
                "probe_dim": probe_dim,
            });
        }
        Err(error) => errors.push(error),
    }
    let ok = errors.is_empty() && resources.is_some() && qdrant.is_file();
    let report = serde_json::json!({
        "ok": ok,
        "app_data": paths.app_data.to_string_lossy(),
        "resources_dir": resources.as_ref().map(|p| p.to_string_lossy().to_string()),
        "ort_dylib_env": std::env::var("ORT_DYLIB_PATH").ok(),
        "text_model_dir": text_dir.to_string_lossy(),
        "text_model_present": text_dir.join(SEMANTIC_MODEL_FILE).is_file(),
        "image_model_dir": image_dir.to_string_lossy(),
        "image_model_present": image_dir.join(IMAGE_VISION_FILE).is_file(),
        "qdrant_binary": qdrant.to_string_lossy(),
        "qdrant_present": qdrant.is_file(),
        "embedder": embedder_report,
        "errors": errors,
    });
    (ok, report)
}

/// 构建嵌入器（W3-B5 + W4-B2）：文本语义模型（distiluse 768）+ 多语种 CLIP 图片塔（512）。
/// 任一模型目录/ORT 运行库缺失或损坏 → 启动失败并明确报错，**不退回占位/纯文本降级**
/// （`no fallback`；DEC-20261219-48 / DEC-20261221-53）。
fn build_embedder(paths: &AppPaths) -> Result<Arc<dyn Embedder>, String> {
    let text_dir = embedding_model_dir(paths);
    let image_dir = image_model_dir(paths);
    match OnnxEmbedder::semantic_model_with_vision(&text_dir, &image_dir) {
        Ok(embedder) => Ok(Arc::new(ConfiguredEmbedder::from_env(Arc::new(embedder)))),
        Err(error) => Err(format!(
            "embedding model is unavailable: {} (run scripts/fetch-embedding-model.ps1 or set PKE_EMBED_MODEL_DIR / PKE_IMAGE_MODEL_DIR)",
            error.message
        )),
    }
}

/// 索引层 `image` 命名向量的固定维度（多语种 CLIP ViT-B/32，见 DEC-20261221-53）。
const IMAGE_VECTOR_DIM: u32 = 512;

/// W5-A3：可选文本/图片模型的元数据覆盖壳。
///
/// 模型文件仍由 `OnnxEmbedder` 加载（目录来自 `PKE_*_MODEL_DIR` / 随包 `resources/models`）；
/// 若用户选择与默认不同的模型，用 `PKE_EMBED_MODEL_ID` / `PKE_EMBED_DIM` / `PKE_IMAGE_MODEL_ID`
/// 声明它的身份与向量维度。装配层把声明值暴露给 `kb_meta.vector_model/vector_dim`、
/// 新库默认设置与检索的自动重建判定（`search::ensure_vectors` 发现不一致会自动重建）；
/// 同时校验实际输出向量长度与声明一致，不一致直接 `EMBED_FAILED`，不把不同维度的向量写进索引。
struct ConfiguredEmbedder {
    inner: Arc<dyn Embedder>,
    model_id: String,
    dim: u32,
    image_model_id: String,
}

fn env_text(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

impl ConfiguredEmbedder {
    fn from_env(inner: Arc<dyn Embedder>) -> Self {
        let model_id =
            env_text("PKE_EMBED_MODEL_ID").unwrap_or_else(|| inner.model_id().to_owned());
        let dim = env_text("PKE_EMBED_DIM")
            .and_then(|value| value.parse::<u32>().ok())
            .filter(|value| *value > 0)
            .unwrap_or_else(|| inner.dim());
        let image_model_id =
            env_text("PKE_IMAGE_MODEL_ID").unwrap_or_else(|| inner.image_model_id().to_owned());
        Self {
            inner,
            model_id,
            dim,
            image_model_id,
        }
    }

    fn check_dim(&self, vector: &[f32], expected: u32, what: &str) -> AppResult<()> {
        if vector.len() as u32 == expected {
            Ok(())
        } else {
            Err(AppError::new(
                ErrorCode::EmbedFailed,
                format!(
                    "{what} dimension mismatch: configured {expected}, model produced {}",
                    vector.len()
                ),
            ))
        }
    }
}

#[async_trait::async_trait]
impl Embedder for ConfiguredEmbedder {
    async fn embed_chunks(&self, chunks: &[DocumentChunk]) -> AppResult<Vec<EmbeddedChunk>> {
        let embedded = self.inner.embed_chunks(chunks).await?;
        for item in &embedded {
            self.check_dim(&item.vector, self.dim, "text embedding")?;
        }
        Ok(embedded)
    }

    async fn embed_image_chunks(&self, images: &[ImageRef]) -> AppResult<Vec<EmbeddedChunk>> {
        let embedded = self.inner.embed_image_chunks(images).await?;
        for item in &embedded {
            self.check_dim(&item.vector, IMAGE_VECTOR_DIM, "image embedding")?;
        }
        Ok(embedded)
    }

    async fn embed_query(&self, text: &str) -> AppResult<Vec<f32>> {
        let vector = self.inner.embed_query(text).await?;
        self.check_dim(&vector, self.dim, "text query embedding")?;
        Ok(vector)
    }

    async fn embed_image_query(&self, text: &str) -> AppResult<Vec<f32>> {
        let vector = self.inner.embed_image_query(text).await?;
        self.check_dim(&vector, IMAGE_VECTOR_DIM, "image query embedding")?;
        Ok(vector)
    }

    fn dim(&self) -> u32 {
        self.dim
    }

    fn model_id(&self) -> &str {
        &self.model_id
    }

    fn supports_images(&self) -> bool {
        self.inner.supports_images()
    }

    fn image_model_id(&self) -> &str {
        &self.image_model_id
    }
}

/// 串行化索引重建（同进程并发检索只让一个去重建）。
static REBUILD_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// 未打开任何库时的统一错误（契约没有 `KB_NOT_OPEN`，用 `KB_NOT_FOUND`）。
fn no_open_kb() -> AppError {
    AppError::new(ErrorCode::KbNotFound, "no knowledge base is open")
}

/// 历史写入端口的外壳适配：把 `search::HistoryRecorder` 接到 `HistoryServiceImpl`
/// （依赖矩阵不允许 `search` 直接依赖 `history`，由外壳注入）。
///
/// W5-B1：桌面端默认用后台单线程写历史（FIFO、失败只记日志），检索命令不再等待
/// SQLite 写事务提交（`synchronous=FULL` 下每次提交都 fsync，是 P-04 并发延迟尖峰来源）；
/// 写线程不可用时退回同步写入（语义保持一致）。
/// 历史写入任务（携带当时的库 id 与数据库路径：切换知识库后仍写回对应库）。
struct HistoryWriteJob {
    kb_id: String,
    db_path: String,
    record: HistoryRecord,
    limit: HistoryLimit,
}

struct SearchHistoryRecorder {
    kb_id: String,
    db_path: String,
    limit: HistoryLimit,
    async_writer: Option<std::sync::mpsc::Sender<HistoryWriteJob>>,
    sync: Option<HistoryServiceImpl<SqliteKbRepo>>,
}

#[async_trait::async_trait]
impl HistoryRecorder for SearchHistoryRecorder {
    async fn record(&self, record: HistoryRecord) -> AppResult<()> {
        if let Some(writer) = &self.async_writer {
            return writer
                .send(HistoryWriteJob {
                    kb_id: self.kb_id.clone(),
                    db_path: self.db_path.clone(),
                    record,
                    limit: self.limit,
                })
                .map_err(|_| {
                    AppError::new(ErrorCode::Internal, "history writer thread is unavailable")
                });
        }
        if let Some(history) = &self.sync {
            return history.record(record).await;
        }
        Ok(())
    }
}

/// 启动后台历史写线程（W5-B1）：单线程按 FIFO 消费，逐条写库并裁剪；失败记日志不冒泡。
///
/// 写线程为每次写入**单独打开一个 SQLite 连接**（WAL 下读写不互相阻塞）：不复用检索主
/// 连接的 Mutex，避免 `synchronous=FULL` 的提交 fsync 卡住并发检索的读取；连接用完即关，
/// 不长期占住 `kb.sqlite3` 句柄（删除知识库不受影响）。
fn spawn_history_writer(receiver: std::sync::mpsc::Receiver<HistoryWriteJob>) -> bool {
    std::thread::Builder::new()
        .name("pke-history-writer".to_owned())
        .spawn(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                eprintln!("[search] history writer runtime init failed");
                return;
            };
            while let Ok(job) = receiver.recv() {
                let repo = match SqliteKbRepo::open_existing(
                    &job.kb_id,
                    std::path::Path::new(&job.db_path),
                ) {
                    Ok(repo) => Arc::new(repo),
                    Err(error) => {
                        // 库可能刚被删除/尚未迁移完成：忽略本条（历史写入失败不影响检索）。
                        eprintln!(
                            "[search] history writer open failed: {}",
                            error.code.as_str()
                        );
                        continue;
                    }
                };
                if let Err(error) = repo.set_synchronous_normal() {
                    eprintln!(
                        "[search] history writer pragma failed: {}",
                        error.code.as_str()
                    );
                }
                let service = HistoryServiceImpl::new(repo).with_limit(job.limit);
                if let Err(error) = runtime.block_on(service.record(job.record)) {
                    eprintln!("[search] history record failed: {}", error.code.as_str());
                }
            }
        })
        .is_ok()
}

/// 检索服务装配（W5-B1：命令层与性能基准共用同一路径，测量覆盖真实命令开销）。
///
/// 每次检索都按当前设置/密钥即时解析 LLM 配置；索引模型一致性检查走
/// [`ensure_index_matches_model`]（W5-B1 起热路径带缓存，仅在模型/collection 变化时重建）。
pub async fn build_search_service(
    services: &Services,
) -> AppResult<SearchServiceImpl<SqliteKbRepo>> {
    build_search_service_inner(services, true).await
}

/// 极简模式装配（W5-B1）：不解析 LLM 网关/密钥（极简检索不调用 LLM，避免每次检索都
/// 读系统凭据库并新建 HTTP 客户端）。总结/测试模式仍用 [`build_search_service`]。
pub async fn build_minimal_search_service(
    services: &Services,
) -> AppResult<SearchServiceImpl<SqliteKbRepo>> {
    build_search_service_inner(services, false).await
}

async fn build_search_service_inner(
    services: &Services,
    with_llm: bool,
) -> AppResult<SearchServiceImpl<SqliteKbRepo>> {
    let started = std::time::Instant::now();
    let repo = services.kb.current_repo().ok_or_else(no_open_kb)?;
    let ensure_started = std::time::Instant::now();
    ensure_index_matches_model(services, &repo).await?;
    let ensure_ms = ensure_started.elapsed().as_secs_f64() * 1000.0;
    let limit = services.settings.get_app().await?.storage.history_limit;
    let current = services.kb.current().ok_or_else(no_open_kb)?;
    let db_path = std::path::Path::new(&current.root_dir)
        .join("kb.sqlite3")
        .to_string_lossy()
        .to_string();
    let history: Arc<dyn HistoryRecorder> = Arc::new(SearchHistoryRecorder {
        kb_id: current.kb_id.clone(),
        db_path,
        limit,
        async_writer: services
            .history_writer_ready
            .then(|| services.history_tx.clone()),
        sync: if services.history_writer_ready {
            None
        } else {
            Some(HistoryServiceImpl::new(repo.clone()).with_limit(limit))
        },
    });
    let service =
        SearchServiceImpl::with_vector(repo, services.index.clone(), services.embedder.clone())
            .with_cancels(services.search_cancels.clone())
            .with_history(history);
    let service = if with_llm {
        let (llm, llm_cfg) = resolve_llm(&services.settings).await?;
        match llm {
            Some(gateway) => service.with_llm(gateway, llm_cfg),
            None => service,
        }
    } else {
        service
    };
    if std::env::var("PKE_PERF_LOG").ok().as_deref() == Some("1") {
        eprintln!(
            "[perf] search_prepare llm={with_llm} ensure={ensure_ms:.1}ms total={:.1}ms",
            started.elapsed().as_secs_f64() * 1000.0
        );
    }
    Ok(service)
}

/// 旧库的 `kb_meta.vector_model/vector_dim` 与当前嵌入器不一致时，
/// 在首次检索前自动用真实语义模型重建该库的向量索引（一次，之后元数据对齐不再触发）。
///
/// 同时覆盖 collection 布局过旧（缺 `image` 命名向量）的情况：`ensure_collection` 返回
/// `INDEX_VERSION_MISMATCH` → 触发重建。W5-B1：collection 检查结果由 `IndexStore` 缓存，
/// 热路径不再每次检索都打 Qdrant HTTP 探活。
pub async fn ensure_index_matches_model(
    services: &Services,
    repo: &Arc<SqliteKbRepo>,
) -> AppResult<()> {
    let current = services.kb.current().ok_or_else(no_open_kb)?;
    let cfg = VectorCfg {
        collection: perknow_index::collection_name(&current.kb_id),
        dim: services.embedder.dim(),
        distance: Distance::Cosine,
        on_disk: true,
    };
    // W5-B1 热路径：本进程内该库 collection 已按当前模型/维度校验过（且元数据已被对齐）
    // → 无需再查 kb_meta 或 Qdrant。
    if services.index.collection_verified(&current.kb_id, &cfg) {
        return Ok(());
    }
    let meta = match repo.kb_meta_get(&current.kb_id)? {
        Some(meta) => meta,
        None => return Ok(()),
    };
    // 模型/维度一致但 collection 还是旧布局（缺 image 命名向量）时也重建。
    let collection_ready = services
        .index
        .ensure_collection(&current.kb_id, &cfg)
        .await
        .is_ok();
    let model_matches = meta.vector_model == services.embedder.model_id()
        && meta.vector_dim == services.embedder.dim();
    if model_matches && collection_ready {
        return Ok(());
    }
    let _guard = REBUILD_LOCK.lock().await;
    let Some(meta) = repo.kb_meta_get(&current.kb_id)? else {
        return Ok(());
    };
    let collection_ready = services
        .index
        .ensure_collection(&current.kb_id, &cfg)
        .await
        .is_ok();
    if meta.vector_model == services.embedder.model_id()
        && meta.vector_dim == services.embedder.dim()
        && collection_ready
    {
        return Ok(());
    }
    rebuild_vectors(
        repo.as_ref(),
        services.index.as_ref(),
        services.embedder.as_ref(),
        &current.kb_id,
    )
    .await?;
    Ok(())
}

/// 外壳适配：把 `perknow_settings::SecretProvider` 接到 `perknow_llm::SecretProvider`
/// （依赖矩阵不允许 `llm` 依赖 `settings`，DEC-20261220-49）。
struct SettingsSecretAdapter {
    settings: Arc<SettingsServiceImpl>,
}

impl perknow_llm::SecretProvider for SettingsSecretAdapter {
    fn get_llm_secret(&self, provider: &str) -> AppResult<String> {
        perknow_settings::SecretProvider::get_llm_secret(self.settings.as_ref(), provider)
    }

    fn has_llm_secret(&self, provider: &str) -> AppResult<bool> {
        perknow_settings::SecretProvider::has_llm_secret(self.settings.as_ref(), provider)
    }
}

/// 解析当前生效的 LLM 网关与配置（每次检索 / `llm_probe` 时调用，设置或密钥变更即时生效）。
///
/// 顺序（W3-B1 + 0.1.5）：
/// 1. `AppSettings.llm.enabled=true`：配置来自 `AppSettings.llm.cfg`，密钥经注入的
///    `SecretProvider` 从系统凭据库实时读取（未存密钥/未填 base_url/model → 不配置，总结降级）；
/// 2. `enabled=false`（默认）：开发兜底读本机环境变量 `PKE_LLM_BASE_URL`/`PKE_LLM_MODEL`/
///    `PKE_LLM_API_KEY`/可选 `PKE_LLM_TIMEOUT_MS`（密钥不入库、不打印，本机 `E:/dev/llm.env`）；
/// 3. 都没有 → `None`（总结模式按契约降级 `LLM_NOT_CONFIGURED`）。
pub async fn resolve_llm(
    settings: &Arc<SettingsServiceImpl>,
) -> AppResult<(Option<Arc<dyn LlmGateway>>, LlmCfg)> {
    let app = settings.get_app().await?;
    let cfg = app.llm.cfg.clone();
    if app.llm.enabled {
        let mut cfg = cfg;
        if cfg.base_url.trim().is_empty() || cfg.model.trim().is_empty() {
            eprintln!(
                "[llm] settings llm.enabled is true but base_url/model is empty; gateway disabled"
            );
            cfg.has_key = false;
            return Ok((None, cfg));
        }
        let provider = provider_slug(cfg.provider);
        let has_secret =
            perknow_settings::SecretProvider::has_llm_secret(settings.as_ref(), provider)
                .unwrap_or(false);
        if !has_secret {
            eprintln!(
                "[llm] settings llm.enabled is true but no api key is stored; gateway disabled"
            );
            cfg.has_key = false;
            return Ok((None, cfg));
        }
        let secrets: Arc<dyn perknow_llm::SecretProvider> = Arc::new(SettingsSecretAdapter {
            settings: settings.clone(),
        });
        return match OpenAiCompatGateway::with_secret_provider(&cfg, secrets) {
            Ok(gateway) => {
                cfg.has_key = true;
                Ok((Some(Arc::new(gateway)), cfg))
            }
            Err(error) => {
                eprintln!("[llm] settings gateway disabled: {}", error.code.as_str());
                cfg.has_key = false;
                Ok((None, cfg))
            }
        };
    }
    Ok(build_llm_from_env())
}

/// 开发兜底：从本机环境变量读配置与密钥（不入库、不打印）。
///
/// 变量：`PKE_LLM_BASE_URL`（如 `https://api.deepseek.com`）、`PKE_LLM_MODEL`（如 `deepseek-chat`）、
/// `PKE_LLM_API_KEY`、可选 `PKE_LLM_TIMEOUT_MS`。三者缺一回 `None`（总结模式按契约降级）。
fn build_llm_from_env() -> (Option<Arc<dyn LlmGateway>>, LlmCfg) {
    let base_url = std::env::var("PKE_LLM_BASE_URL")
        .ok()
        .map(|value| value.trim().to_owned())
        .unwrap_or_default();
    let model = std::env::var("PKE_LLM_MODEL")
        .ok()
        .map(|value| value.trim().to_owned())
        .unwrap_or_default();
    let api_key = std::env::var("PKE_LLM_API_KEY")
        .ok()
        .map(|value| value.trim().to_owned())
        .unwrap_or_default();
    let timeout_ms = std::env::var("PKE_LLM_TIMEOUT_MS")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(60_000);
    let mut cfg = LlmCfg {
        provider: LlmProvider::OpenaiCompat,
        base_url,
        model,
        timeout_ms,
        max_tokens: None,
        has_key: !api_key.is_empty(),
    };
    if cfg.base_url.is_empty() || cfg.model.is_empty() || api_key.is_empty() {
        if !api_key.is_empty() || !cfg.base_url.is_empty() {
            eprintln!("[llm] incomplete PKE_LLM_* env config; gateway disabled (summary degrades)");
        }
        return (None, cfg);
    }
    match OpenAiCompatGateway::new(&cfg, api_key) {
        Ok(gateway) => (Some(Arc::new(gateway)), cfg),
        Err(error) => {
            eprintln!("[llm] gateway disabled: {}", error.code.as_str());
            cfg.has_key = false;
            (None, cfg)
        }
    }
}

/// 外壳适配（fs/sync 的 `KbLocator`）：只暴露“当前打开的知识库”。
struct OpenKbLocator {
    kb: Arc<KbServiceImpl>,
}

impl KbLocator for OpenKbLocator {
    fn locate(&self, kb_id: &str) -> AppResult<KbHandle> {
        let current = self.kb.current().ok_or_else(|| {
            AppError::new(ErrorCode::KbNotFound, "no knowledge base is currently open")
        })?;
        if current.kb_id != kb_id {
            return Err(AppError::new(
                ErrorCode::KbNotFound,
                "requested knowledge base is not the currently open one",
            ));
        }
        let repo = self.kb.current_repo().ok_or_else(|| {
            AppError::new(
                ErrorCode::KbNotFound,
                "the open knowledge base has no metadata repository",
            )
        })?;
        Ok(KbHandle {
            kb_id: kb_id.to_owned(),
            root_dir: PathBuf::from(&current.root_dir),
            files_root: PathBuf::from(&current.files_root),
            repo,
        })
    }
}

/// 外壳适配（`fs_refresh` 的 `RefreshScheduler`）：把目录对账交给同步任务。
struct SyncRefreshScheduler {
    sync: Arc<SyncServiceImpl>,
}

#[async_trait::async_trait]
impl RefreshScheduler for SyncRefreshScheduler {
    async fn schedule(&self, kb_id: &str, scope: SyncScope) -> AppResult<SyncTask> {
        self.sync.trigger(kb_id, scope).await
    }
}

/// 命令层共享的服务集合（由 `setup` 创建并 `manage` 进 Tauri）。
pub struct Services {
    /// 知识库服务。
    pub kb: Arc<KbServiceImpl>,
    /// 设置服务。
    pub settings: Arc<SettingsServiceImpl>,
    /// 索引/检索（W2：Qdrant 已安装时启用向量通道，否则 BM25-only 降级）。
    pub index: Arc<IndexStore>,
    /// 嵌入器（W3-B5）：真实多语种语义模型（`distiluse-base-multilingual-cased-v2-int8`）。
    pub embedder: Arc<dyn Embedder>,
    /// 在途检索请求的取消登记表（`search_cancel` 用）。
    pub search_cancels: Arc<SearchCancels>,
    /// 文件系统服务（W2-C2：`fs_*` 命令；写入后发 `SyncEvent{active}`）。
    pub fs: Arc<FsServiceImpl>,
    /// 同步服务（W2-C1/C3：手动触发/状态/周期 + 增量执行）。
    pub sync: Arc<SyncServiceImpl>,
    /// 路径。
    pub paths: AppPaths,
    /// W5-B1：后台历史写线程通道（FIFO）；`history_writer_ready=false` 时走同步写入回退。
    history_tx: std::sync::mpsc::Sender<HistoryWriteJob>,
    history_writer_ready: bool,
}

impl Services {
    /// 组装：建目录 → 打开应用库（跑迁移）→ 构造设置/知识库服务。
    pub fn new(event_sink: Arc<dyn EventSink>, app_data: PathBuf) -> Result<Self, String> {
        let paths = AppPaths::resolve(app_data);
        paths
            .ensure_dirs()
            .map_err(|error| format!("cannot prepare app data directory: {error}"))?;

        let repo: Arc<dyn AppRepo> = Arc::new(
            SqliteAppRepo::open(&paths.app_database())
                .map_err(|error| format!("cannot open app database: {error}"))?,
        );
        let settings = Arc::new(SettingsServiceImpl::new(
            repo.clone(),
            paths.storage_root.clone(),
            event_sink.clone(),
        ));
        // W5-A1：随包资源。ORT 动态库/模型缺失时给出明确错误；Qdrant 缺失按 BM25-only 降级。
        ensure_bundled_ort();
        seed_qdrant(&paths);
        let index = Arc::new(IndexStore::with_qdrant_if_installed(&paths.app_data));
        let embedder = build_embedder(&paths)?;
        let search_cancels = Arc::new(SearchCancels::new());
        let parser: Arc<dyn DocumentParser> = Arc::new(SidecarParser::new(ParserConfig::new(
            sidecar_config(&paths),
            paths.storage_root.clone(),
        )));
        let chunker: Arc<dyn Chunker> = Arc::new(RecursiveChunker);
        let index_service: Arc<dyn IndexService> = index.clone();
        let kb = Arc::new(
            KbServiceImpl::new(
                repo.clone(),
                settings.clone(),
                event_sink.clone(),
                paths.storage_root.clone(),
            )
            .with_ingest(parser.clone(), chunker.clone(), index_service)
            .with_embedder(embedder.clone()),
        );
        // W2-C1/C2：fs 发出 active 事件、sync 消费；fs_refresh 复用 sync 任务（进度走 sync://progress）。
        let locator: Arc<dyn KbLocator> = Arc::new(OpenKbLocator { kb: kb.clone() });
        let (history_tx, history_rx) = std::sync::mpsc::channel::<HistoryWriteJob>();
        let history_writer_ready = spawn_history_writer(history_rx);
        let sync_service = Arc::new(SyncServiceImpl::new(
            locator.clone(),
            repo,
            parser,
            chunker,
            Some(embedder.clone()),
            index.clone(),
            event_sink,
        ));
        let refresh_scheduler: Arc<dyn RefreshScheduler> = Arc::new(SyncRefreshScheduler {
            sync: sync_service.clone(),
        });
        let fs_service = Arc::new(FsServiceImpl::new(
            locator,
            sync_service.clone(),
            refresh_scheduler,
        ));
        Ok(Self {
            kb,
            settings,
            index,
            embedder,
            search_cancels,
            fs: fs_service,
            sync: sync_service,
            paths,
            history_tx,
            history_writer_ready,
        })
    }

    /// 启动预热（W5-B1/W6）：只预热文本查询嵌入与 Qdrant（图片塔改为首次使用才加载，
    /// 见 DEC-20261227-65）；不阻塞窗口创建，失败只记录日志。
    pub async fn prewarm(&self) {
        use std::time::Instant;
        let started = Instant::now();
        let text_started = Instant::now();
        let text_ok = match self.embedder.embed_query("perknow warmup").await {
            Ok(_) => true,
            Err(error) => {
                eprintln!(
                    "[perf] prewarm text embedding failed: {}",
                    error.code.as_str()
                );
                false
            }
        };
        let text_ms = text_started.elapsed().as_secs_f64() * 1000.0;
        let qdrant_started = Instant::now();
        let index = self.index.clone();
        let qdrant_ok = tokio::task::spawn_blocking(move || index.ensure_qdrant())
            .await
            .ok()
            .and_then(|result| result.ok())
            .map(|port| port.is_some())
            .unwrap_or(false);
        let qdrant_ms = qdrant_started.elapsed().as_secs_f64() * 1000.0;
        // W6（P-05/P-06）：图片塔延迟加载——prewarm 只预热文本模型与 Qdrant，不再触碰 CLIP 塔。
        eprintln!(
            "[perf] prewarm text={text_ms:.1}ms text_ok={text_ok} qdrant={qdrant_ms:.1}ms qdrant_ok={qdrant_ok} total={:.1}ms model={} image_model={} (image tower lazy)",
            started.elapsed().as_secs_f64() * 1000.0,
            self.embedder.model_id(),
            self.embedder.image_model_id()
        );
    }

    /// 当前生效的知识库根目录（默认值；设置里改过时以设置为准由设置服务负责）。
    pub fn default_storage_root(&self) -> &Path {
        self.paths.storage_root.as_path()
    }
}
