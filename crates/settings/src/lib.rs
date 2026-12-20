//! # perknow-settings（L3）
//!
//! `SettingsService`（`contracts/interface-contracts.md` §3.2）：应用级设置（`app.sqlite3`）
//! 与库级设置（每库 `kb.sqlite3`），含默认值、局部更新校验、导入导出、重构判定。
//!
//! Phase-1 / W3 状态：
//! - 已实现：`get_app`/`update_app`/`get_kb`/`update_kb`/`export_json`/`import_json`；
//!   `set_llm_secret`（系统凭据库 `keyring`；空串清除；只回写 `has_key` 位）。
//! - Rust 侧只读端口 `SecretProvider` 供 LlmGateway 取密钥（W3-X1 / 0.1.5）。
//!
//! 边界：只依赖 `perknow-contracts`/`perknow-core`/`perknow-storage`；禁止 `tauri`/`index`/`pipeline`。

#![deny(unsafe_code)]
#![warn(rust_2018_idioms)]

pub mod defaults;
pub mod patch;
pub mod secrets;
mod service;

pub use defaults::{default_app_settings, default_kb_settings, APP_VERSION};
pub use secrets::{KeyringSecretStore, MemorySecretStore, SecretProvider, SecretStore};
pub use service::{SettingsService, SettingsServiceImpl};
