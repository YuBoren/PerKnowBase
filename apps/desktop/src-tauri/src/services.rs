//! 应用服务装配：路径、应用库、设置服务、知识库服务。
//!
//! 只有外壳做“组装”（L4 的职责）；每个服务自己的依赖由构造参数注入，便于测试时替换。
//! 事件出口由 `events::TauriEventSink` 提供，全仓唯一 emit 点（BAN-05）。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use perknow_core::EventSink;
use perknow_kb::KbServiceImpl;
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
        std::fs::create_dir_all(&self.app_data)?;
        std::fs::create_dir_all(&self.storage_root)?;
        std::fs::create_dir_all(self.app_data.join("logs"))?;
        std::fs::create_dir_all(self.app_data.join("tmp"))?;
        Ok(())
    }

    /// `<app_data>/app.sqlite3`。
    pub fn app_database(&self) -> PathBuf {
        self.app_data.join("app.sqlite3")
    }
}

/// 命令层共享的服务集合（由 `setup` 创建并 `manage` 进 Tauri）。
pub struct Services {
    /// 知识库服务。
    pub kb: Arc<KbServiceImpl>,
    /// 设置服务。
    pub settings: Arc<SettingsServiceImpl>,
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
        let kb = Arc::new(KbServiceImpl::new(
            repo,
            settings.clone(),
            event_sink,
            paths.storage_root.clone(),
        ));
        Ok(Self {
            kb,
            settings,
            paths,
        })
    }

    /// 当前生效的知识库根目录（默认值；设置里改过时以设置为准由设置服务负责）。
    pub fn default_storage_root(&self) -> &Path {
        self.paths.storage_root.as_path()
    }
}
