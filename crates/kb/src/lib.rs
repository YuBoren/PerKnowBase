//! # perknow-kb（L3）
//!
//! `KnowledgeBaseService`（`contracts/interface-contracts.md` §3.1）：建库/打开/切换/关闭/删除，
//! 以及后续的导入导出/融合/重构编排。
//!
//! Phase-1 / W1 状态：
//! - 已实现：`list`（含 `missing` 自愈）、`create`（复制 → 建库 → 注册 → 事件）、`open`（校验 +
//!   最近打开时间）、`close`、`switch`（失败回滚）、`delete`（删副本 + 注册表）。
//! - 未实现：`import`/`export`（W2）、`merge`/`rebuild`（W3）、`exclude_globs`（随解析管线）。
//! - 编排占位：`create` 尚未接解析/分块/嵌入/索引（C/B 在 W1 后半段接入，见 STATUS W1-A4）。
//!
//! 边界：允许依赖 `contracts`/`core`/`storage`/`settings`（及 W2 起的 pipeline/index/fs/sync）；
//! 禁止 `tauri` 与 `perknow-search`（禁止编排检索）。

#![deny(unsafe_code)]
#![warn(rust_2018_idioms)]

mod service;

pub use service::{KbServiceImpl, KnowledgeBaseService};
