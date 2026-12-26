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
//! - 应用内 `fs_*` 主动事件始终入队（`active_sync` 仅为旧版兼容字段，固定 true）；外部 watcher/passive/周期 tick 始终生效；
//! - 进度：`sync://progress` 的 `phase` 为 `scanning`（开始）→ `indexing`（逐项，≥200ms 节流）→ `done`（终态帧）；
//! - 单文件失败 → `file_node.error` + `partial_failed`；失败/悬空文件在下一次被动事件、周期 All 或手动
//!   触发时自动重试（no-op 条件不满足）；`fs_refresh` 仍复用 `sync_trigger` 的任务（`op_id = task_id`）。
//!
//! # W5-C 质量收敛（DEC-20261226-60）
//!
//! - 任务取消：`SyncServiceImpl::cancel_task(task_id) -> bool`（§3.6 trait 外固有方法；外壳 `kb_cancel_op`
//!   对 fs_refresh 的 `op_id = task_id` 及任何 sync task_id 转发）。取消是协作式安全点：parser.parse 收到
//!   该 token，条目/事件/文件检查点在开始、parse/chunk 后、embed 后与改索引前；进入“删旧点→upsert→
//!   chunk_replace→node indexed”后不响应取消。取消后任务 `cancelled` + `sync://progress done`，
//!   `last_error` 不写；未进索引写的文件回退 `pending/pending,error=null`，旧块/旧索引保留；事件批次
//!   当前+后续事件原序重入队且不自动重启，等下一次触发/周期兜底恢复。
//! - 索引写重试覆盖 process_file upsert/delete、delete_node、move update_path、unsupported 清理；
//!   持续失败 `parse_status=parsed,index_status=stale`，下次对账（no-op 不满足）重试恢复。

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
