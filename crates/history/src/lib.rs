//! perknow-history（L3）— `HistoryService`：历史写入/查询/删除/裁剪、软引用轻量快照。
//!
//! # 契约
//!
//! - `contracts/interface-contracts.md` §3.8（`HistoryService` 与 `history_*` 命令）
//! - `contracts/data-model.md` §2.13（`HistoryRecord`/`HistoryHit`/软引用规则）、§4.2（`history`/`history_hit` 表）
//!
//! # 边界
//!
//! - 允许依赖：`contracts`、`core`、`storage`
//! - 禁止：`tauri`、`index`、`llm`、`search`、`kb`
//! - 公共 API 只从本文件 `pub use`（BAN-09）；错误统一 `perknow_contracts::AppError`。
//!
//! # 软引用
//!
//! 历史快照保存当次命中的 `chunk_id`/`file_id`/`rel_path` 等，**永不随文件变更改写**。
//! 读取时 `alive` 由存储层按当前 `chunk` 表现算：文件删除或内容变化都会重建块（`chunk_id`
//! 每次重解析都会变化），因此快照块仍在块表中 ⇔ 文件仍存在且内容未变；`alive=false` 的
//! 条目由 UI 置灰并禁止跳转。`history_get` 对悬空快照不报错，返回 `alive=false` 的标记。

#![deny(unsafe_code)]
#![warn(rust_2018_idioms)]

mod service;

pub use service::{HistoryService, HistoryServiceImpl};
