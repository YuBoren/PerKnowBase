//! perknow-index（L2）— Qdrant/Tantivy 适配、Qdrant 进程生命周期与端口回退、快照、BM25 分词（唯一索引出口）。
//!
//! Phase-1 / W1 状态：**Tantivy（BM25）通道与 Qdrant 进程管理已落地**；向量通道、快照在 W2/W4。
//!
//! # 契约
//!
//! - `contracts/data-model.md` §3（schema、payload、进程契约 §3.1.1）
//! - `contracts/interface-contracts.md` §3.7（`IndexService`）
//!
//! # 边界
//!
//! - 允许依赖：`perknow-contracts`、`perknow-core`、`tantivy`、`tantivy-jieba`
//! - 禁止：`tauri`、`rusqlite`、`perknow-storage`、`perknow-pipeline`（BAN-04/BAN-13）
//! - 公共 API 只从本文件 `pub use`（BAN-09）；错误统一 `perknow_contracts::AppError`。

#![deny(unsafe_code)]
#![warn(rust_2018_idioms)]

mod bm25;
mod model;
mod ports;
mod proc;
mod qdrant;
mod service;

pub use bm25::TantivyIndex;
pub use model::{field_names as bm25_field_names, Bm25Fields, Bm25Hit, VectorHit, JIEBA_TOKENIZER};
pub use ports::IndexService;
pub use proc::{QdrantProcess, RuntimeInfo};
pub use qdrant::collection_name;
pub use service::{Bm25Searcher, IndexStore, SharedIndex, VectorSearcher};
