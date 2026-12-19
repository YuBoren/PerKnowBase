//! 应用服务装配：路径、应用库、设置服务、知识库服务。
//!
//! 只有外壳做“组装”（L4 的职责）；每个服务自己的依赖由构造参数注入，便于测试时替换。
//! 事件出口由 `events::TauriEventSink` 提供，全仓唯一 emit 点（BAN-05）。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use perknow_contracts::{AppError, AppResult, ErrorCode, SyncScope, SyncTask};
use perknow_core::EventSink;
use perknow_fs::{FsServiceImpl, KbHandle, KbLocator, RefreshScheduler};
use perknow_index::{IndexService, IndexStore};
use perknow_kb::KbServiceImpl;
use perknow_pipeline::{
    Chunker, DocumentParser, Embedder, HashingEmbedder, OnnxEmbedder, ParserConfig,
    RecursiveChunker, SidecarConfig, SidecarParser,
};
use perknow_search::SearchCancels;
use perknow_settings::SettingsServiceImpl;
use perknow_storage::{AppRepo, SqliteAppRepo};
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

/// W1 sidecar 配置：优先环境变量；开发态回退到仓库内 `python/parsers/src`。
fn sidecar_config(paths: &AppPaths) -> SidecarConfig {
    let python_path = std::env::var_os("PERKNOW_PARSERS_PYTHONPATH")
        .map(PathBuf::from)
        .or_else(|| {
            let path =
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../python/parsers/src");
            path.is_dir().then_some(path)
        });
    let mut config = SidecarConfig::development(python_path);
    config.cache_root = Some(paths.app_data.join("tmp"));
    config
}

/// 构建嵌入器：优先 ONNX（`OnnxEmbedder::interim`，需要 ORT 运行库）；
/// 运行库/模型不可用时退回 `HashingEmbedder`（确定性，768 维）—— 明确降级，不阻塞建库/检索。
fn build_embedder() -> Result<Arc<dyn Embedder>, String> {
    if let Ok(onnx) = OnnxEmbedder::interim() {
        return Ok(Arc::new(onnx));
    }
    match HashingEmbedder::default_768() {
        Ok(hashing) => Ok(Arc::new(hashing)),
        Err(error) => Err(format!("cannot build embedder: {}", error.message)),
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
    /// 嵌入器（W2-B4）：ONNX 可用优先，否则退回确定性哈希（也是明确降级）。
    pub embedder: Arc<dyn Embedder>,
    /// 在途检索请求的取消登记表（`search_cancel` 用）。
    pub search_cancels: Arc<SearchCancels>,
    /// 文件系统服务（W2-C2：`fs_*` 命令；写入后发 `SyncEvent{active}`）。
    pub fs: Arc<FsServiceImpl>,
    /// 同步服务（W2-C1/C3：手动触发/状态/周期 + 增量执行）。
    pub sync: Arc<SyncServiceImpl>,
    /// 路径。
    pub paths: AppPaths,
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
        let index = Arc::new(IndexStore::with_qdrant_if_installed(&paths.app_data));
        let embedder = build_embedder()?;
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
        })
    }

    /// 当前生效的知识库根目录（默认值；设置里改过时以设置为准由设置服务负责）。
    pub fn default_storage_root(&self) -> &Path {
        self.paths.storage_root.as_path()
    }
}
