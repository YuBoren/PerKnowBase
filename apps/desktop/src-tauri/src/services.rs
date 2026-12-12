//! 应用服务装配：路径、应用库、设置服务、知识库服务。
//!
//! 只有外壳做“组装”（L4 的职责）；每个服务自己的依赖由构造参数注入，便于测试时替换。
//! 事件出口由 `events::TauriEventSink` 提供，全仓唯一 emit 点（BAN-05）。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use perknow_core::EventSink;
use perknow_index::{IndexService, IndexStore};
use perknow_kb::KbServiceImpl;
use perknow_pipeline::{
    Chunker, DocumentParser, ParserConfig, RecursiveChunker, SidecarConfig, SidecarParser,
};
use perknow_settings::SettingsServiceImpl;
use perknow_storage::{AppRepo, SqliteAppRepo};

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

/// 命令层共享的服务集合（由 `setup` 创建并 `manage` 进 Tauri）。
pub struct Services {
    /// 知识库服务。
    pub kb: Arc<KbServiceImpl>,
    /// 设置服务。
    pub settings: Arc<SettingsServiceImpl>,
    /// 索引/检索（W1：BM25；W2 加 Qdrant）。
    pub index: Arc<IndexStore>,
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
        let index = Arc::new(IndexStore::new(&paths.app_data));
        let parser: Arc<dyn DocumentParser> = Arc::new(SidecarParser::new(ParserConfig::new(
            sidecar_config(&paths),
            paths.storage_root.clone(),
        )));
        let chunker: Arc<dyn Chunker> = Arc::new(RecursiveChunker);
        let index_service: Arc<dyn IndexService> = index.clone();
        let kb = Arc::new(
            KbServiceImpl::new(
                repo,
                settings.clone(),
                event_sink,
                paths.storage_root.clone(),
            )
            .with_ingest(parser, chunker, index_service),
        );
        Ok(Self {
            kb,
            settings,
            index,
            paths,
        })
    }

    /// 当前生效的知识库根目录（默认值；设置里改过时以设置为准由设置服务负责）。
    pub fn default_storage_root(&self) -> &Path {
        self.paths.storage_root.as_path()
    }
}
