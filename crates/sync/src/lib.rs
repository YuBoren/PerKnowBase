//! perknow-sync（L3）— `SyncService`：手动触发/状态/周期、`SyncRouter` 纯路由、
//! 增量任务执行（解析缓存复用 + create/modify/delete/move 四类事件）、`notify` 被动监听。
//!
//! # 契约
//!
//! - `contracts/interface-contracts.md` §3.6（服务）、§7.2（增量同步时序：去抖 500ms）
//! - `contracts/data-model.md` §2.10 / §5.4（事件、任务、动作表）
//! - DEC-20261221-51（notify 8.2.0 依赖、去抖/兜底/外壳起停）、DEC-20261026-04（监听用 notify）
//!
//! # 边界
//!
//! - 允许依赖：`contracts`、`core`、`storage`、`pipeline`、`index`、`fs`（+ `notify`、`async-trait`、`serde_json`、`tokio`、`tracing`）
//! - 禁止：`tauri`、`kb`、`search`、`llm`、`history`
//! - 公共 API 只从本文件 `pub use`（BAN-09）；错误统一 `perknow_contracts::AppError`。
//!
//! # W3 能力（在 W2 手动同步之上）
//!
//! - `start` 幂等挂 `notify` watcher（递归 watch `<root>/files`）；`stop` 幂等 abort watcher，
//!   已入队/运行中的任务继续到完成；`set_interval` 写 `AppSettings.watch.interval_secs` 并在 watcher
//!   在跑时 abort 重挂（“重排 watcher”）；
//! - watcher 原始事件按路径 500ms 去抖（`watcher.rs`）：create/modify → upsert、remove → delete、
//!   rename(From/To|Both) → move；目录事件 `is_dir=true`，纯目录 Modify 忽略；临时文件忽略；
//! - passive 事件与 fs 的 active 事件进同一队列/执行器（`trigger=watch` / `active`）；
//! - 周期兜底：每 `interval_secs` 在库空闲时起 `trigger=watch`、`scope=All` 的 All 对账任务（忙则跳过）；
//! - `AppSettings.watch.active_sync=false` → 仅跳过应用内 `fs_*` 的主动触发；外部 watcher/passive/周期 tick 始终生效；
//! - 进度：`sync://progress` 的 `phase` 为 `scanning`（开始）→ `indexing`（逐项，≥200ms 节流）→ `done`（终态帧）；
//! - 单文件失败 → `file_node.error` + `partial_failed`；失败/悬空文件在下一次被动事件、周期 All 或手动
//!   触发时自动重试（no-op 条件不满足）；`fs_refresh` 仍复用 `sync_trigger` 的任务（`op_id = task_id`）。

#![deny(unsafe_code)]
#![warn(rust_2018_idioms)]

pub mod ports;
pub mod router;
mod service;
mod watcher;
mod worker;

pub use ports::SyncService;
pub use router::route_event;
pub use service::SyncServiceImpl;
