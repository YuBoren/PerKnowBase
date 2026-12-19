//! perknow-fs（L3）— `FileSystemService`：知识依据浏览/增删/移动/打开、路径安全、发 `SyncEvent{source:active}`。
//!
//! # 契约
//!
//! - `contracts/interface-contracts.md` §3.4（服务）、§4（命令 `fs_*`）
//! - `contracts/data-model.md` §1.2/§2.2（文件节点）、§5.4（同步事件）
//!
//! # 边界
//!
//! - 允许依赖：`contracts`、`core`、`storage`
//! - 禁止：`tauri`、`pipeline`、`index`、`sync`、`search`、`kb`
//! - 写磁盘成功后才发 `SyncEvent{source: Active}`；**不直接**调 index/pipeline（由 `sync` 消费事件）。
//! - 文件树维护（目录节点 + `parent_id`）在本 crate 的 `tree` 模块；目录节点的判定
//!   在 0.1.3 的 `is_dir` 落地前用 `kind=other, ext=null, content_hash=null, parse_status=skipped` 表示
//!   （见 `tree::is_dir_node`）。
//!
//! # 注入点（由外壳提供）
//!
//! - `KbLocator`：按 `kb_id` 取当前打开知识库的根目录与共享 `MetadataRepo` 连接；
//! - `SyncEventSink`：把 `SyncEvent` 交给同步服务（fs 不依赖 sync）；
//! - `RefreshScheduler`：`fs_refresh` 把对账交给同步任务执行。

#![deny(unsafe_code)]
#![warn(rust_2018_idioms)]

pub mod ports;
pub mod service;
pub mod system;
pub mod tree;

pub use ports::{FileSystemService, KbHandle, KbLocator, RefreshScheduler, SyncEventSink};
pub use service::FsServiceImpl;
