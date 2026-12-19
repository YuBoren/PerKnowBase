//! perknow-sync（L3）— `SyncService`：手动触发/状态/周期、`SyncRouter` 纯路由、
//! 增量任务执行（解析缓存复用 + create/modify/delete/move 四类事件）。
//!
//! # 契约
//!
//! - `contracts/interface-contracts.md` §3.6（服务）、§7.2（增量同步时序）
//! - `contracts/data-model.md` §2.10 / §5.4（事件、任务、动作表）
//!
//! # 边界
//!
//! - 允许依赖：`contracts`、`core`、`storage`、`pipeline`、`index`、`fs`
//! - 禁止：`tauri`、`kb`、`search`、`llm`、`history`
//! - 公共 API 只从本文件 `pub use`（BAN-09）；错误统一 `perknow_contracts::AppError`。
//!
//! # W2 范围
//!
//! - `trigger`（手动全量/按路径对账）、`status`、`set_interval`、`start`/`stop`（只维护期望的监听状态，
//!   真正的 `notify` watcher 在 W3）；
//! - `fs_*` 的 active `SyncEvent` 由 `SyncEventSink::submit` 入队，自动起 `trigger=active` 任务消费；
//! - 每个文件：`content_hash` 未变且已入库 → 跳过（不调用 parser，**缓存命中不重解析**）；
//!   变化 → `parser.parse`（命中解析缓存时不启动 sidecar）→ `chunker` → `embedder`（可选）→ `index` → `MetadataRepo`；
//! - 任务状态机与动作序列以 `route_event` 为准（纯函数，可单测）。
//!
//! # 已知边界（W2）
//!
//! - `MetadataRepo::sync_task_create/update` 目前是 storage 的占位实现（返回 `INTERNAL`）；
//!   本服务**尽力持久化**（失败只记 debug 日志，不阻断同步），任务状态以内存为准，待 A 补 storage 实现后自动落库；
//! - `fs_refresh` 复用 `sync_trigger` 的任务（`OperationHandle.op_id = SyncTask.task_id`），进度走 `sync://progress`。

#![deny(unsafe_code)]
#![warn(rust_2018_idioms)]

pub mod ports;
pub mod router;
mod service;
mod worker;

pub use ports::SyncService;
pub use router::route_event;
pub use service::SyncServiceImpl;
