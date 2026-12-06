//! # perknow-storage（L2）— 唯一 SQL 出口
//!
//! Phase-1 / W1 落地内容：
//! - 连接与事务（`conn`）：WAL、外键、5s 忙等待；PRAGMA 只在这里设置。
//! - 迁移 runner（`migrations`）：app / kb 两条链，编译期嵌入脚本，账本 + checksum 校验。
//! - 应用库（`app_repo`）：`app_settings` 单行 + `kb_registry` 注册表（[AppRepo]）。
//! - 知识库库（`kb_repo`）：`kb_meta`/`file_*`/`chunk_*`（[MetadataRepo]）+ 库级设置读写。
//!
//! 边界（`contracts/architecture-boundaries.md` §2）：只依赖 `perknow-contracts`/`perknow-core`；
//! 禁止 `tauri`/`qdrant-client`/`tantivy`/`ort` 与任何 L3（BAN-03）。

#![deny(unsafe_code)]
#![warn(rust_2018_idioms)]

mod app_repo;
mod conn;
mod error;
mod kb_repo;
mod migrations;
mod ports;
mod wire;

pub use app_repo::SqliteAppRepo;
pub use conn::{open as open_database, open_readonly, with_transaction};
pub use kb_repo::SqliteKbRepo;
pub use migrations::{
    applied_version, run_app, run_kb, Migration, APP_LEDGER, APP_MIGRATIONS, KB_LEDGER,
    KB_MIGRATIONS, SUPPORTED_SCHEMA_VERSION,
};
pub use ports::{AppRepo, HashRecord, MetadataRepo, RepoTx};
