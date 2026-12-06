//! # perknow-settings（L3）
//!
//! `SettingsService`（`contracts/interface-contracts.md` §3.2）：应用级设置（`app.sqlite3`）
//! 与库级设置（每库 `kb.sqlite3`），含默认值、局部更新校验、导入导出、重构判定。
//!
//! Phase-1 / W1 状态：
//! - 已实现：`get_app`/`update_app`/`get_kb`/`update_kb`/`export_json`/`import_json`。
//! - 未实现：`set_llm_secret`（密钥存储随设置面板 W3 接入系统凭据库，见 STATUS §5）。
//!
//! 边界：只依赖 `perknow-contracts`/`perknow-core`/`perknow-storage`；禁止 `tauri`/`index`/`pipeline`。

#![deny(unsafe_code)]
#![warn(rust_2018_idioms)]

pub mod defaults;
pub mod patch;
mod service;

pub use defaults::{default_app_settings, default_kb_settings, APP_VERSION};
pub use service::{SettingsService, SettingsServiceImpl};
