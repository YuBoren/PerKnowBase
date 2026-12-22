//! 应用服务装配：路径、应用库、设置服务、知识库服务。
//!
//! 只有外壳做“组装”（L4 的职责）；每个服务自己的依赖由构造参数注入，便于测试时替换。
//! 事件出口由 `events::TauriEventSink` 提供，全仓唯一 emit 点（BAN-05）。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use perknow_contracts::{AppError, AppResult, ErrorCode, LlmCfg, LlmProvider, SyncScope, SyncTask};
use perknow_core::EventSink;
use perknow_fs::{FsServiceImpl, KbHandle, KbLocator, RefreshScheduler};
use perknow_index::{IndexService, IndexStore};
use perknow_kb::KbServiceImpl;
use perknow_llm::{provider_slug, LlmGateway, OpenAiCompatGateway};
use perknow_pipeline::{
    Chunker, DocumentParser, Embedder, OnnxEmbedder, ParserConfig, RecursiveChunker, SidecarConfig,
    SidecarParser, IMAGE_MODEL_DIR_NAME, SEMANTIC_MODEL_DIR_NAME,
};
use perknow_search::SearchCancels;
use perknow_settings::{SettingsService, SettingsServiceImpl};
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

/// 语义嵌入模型目录：`PKE_EMBED_MODEL_DIR` 优先，否则 `<app_data>/models/<SEMANTIC_MODEL_DIR_NAME>`。
fn embedding_model_dir(paths: &AppPaths) -> PathBuf {
    match std::env::var_os("PKE_EMBED_MODEL_DIR") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => paths.app_data.join("models").join(SEMANTIC_MODEL_DIR_NAME),
    }
}

/// 图片/跨语种检索模型目录：`PKE_IMAGE_MODEL_DIR` 优先，否则 `<app_data>/models/<IMAGE_MODEL_DIR_NAME>`。
fn image_model_dir(paths: &AppPaths) -> PathBuf {
    match std::env::var_os("PKE_IMAGE_MODEL_DIR") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => paths.app_data.join("models").join(IMAGE_MODEL_DIR_NAME),
    }
}

/// 构建嵌入器（W3-B5 + W4-B2）：文本语义模型（distiluse 768）+ 多语种 CLIP 图片塔（512）。
/// 任一模型目录/ORT 运行库缺失或损坏 → 启动失败并明确报错，**不退回占位/纯文本降级**
/// （`no fallback`；DEC-20261219-48 / DEC-20261221-53）。
fn build_embedder(paths: &AppPaths) -> Result<Arc<dyn Embedder>, String> {
    let text_dir = embedding_model_dir(paths);
    let image_dir = image_model_dir(paths);
    match OnnxEmbedder::semantic_model_with_vision(&text_dir, &image_dir) {
        Ok(embedder) => Ok(Arc::new(embedder)),
        Err(error) => Err(format!(
            "embedding model is unavailable: {} (run scripts/fetch-embedding-model.ps1 or set PKE_EMBED_MODEL_DIR / PKE_IMAGE_MODEL_DIR)",
            error.message
        )),
    }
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
