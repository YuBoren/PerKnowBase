//! # perknow-kb（L3）
//!
//! `KnowledgeBaseService`（`contracts/interface-contracts.md` §3.1）：建库/打开/切换/关闭/删除，
//! 以及后续的导入导出/融合/重构编排。
//!
//! Phase-1 / W1 状态：
//! - 已实现：`list`（含 `missing` 自愈）、`create`（复制 → 建库 → 注册 → 解析/分块/BM25 索引 → 事件）、
//!   `open`（校验 + 最近打开时间）、`close`、`switch`（失败回滚）、`delete`（删副本 + 注册表）。
//! - 未实现：`import`/`export`（W2）、`merge`/`rebuild`（W3）、`exclude_globs`（随解析管线）。
//!
//! 边界：允许依赖 `contracts`/`core`/`storage`/`settings`/`pipeline`/`index`（W2 起加 `fs`/`sync`）；
//! 禁止 `tauri` 与 `perknow-search`（禁止编排检索）。

#![deny(unsafe_code)]
#![warn(rust_2018_idioms)]

mod archive;
mod ingest;
mod merge;
mod rebuild;
mod service;

pub use archive::{export_kb, import_kb, ExportOutcome, ImportedKb};
pub use ingest::{ingest_files, ingest_paths, IngestSummary};
pub use merge::{run_merge, MergeDeps, MergeOutcome};
pub use rebuild::{run_rebuild, RebuildDeps, RebuildOutcome};
pub use service::{KbServiceImpl, KnowledgeBaseService};
