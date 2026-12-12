//! perknow-search（L3）— `SearchService` 三模式编排、BM25+向量+RRF、`PromptBuilder`、引用校验。
//!
//! Phase-1 / W1 状态：**极简模式（BM25 单路）已落地**；混合检索 + RRF 在 W2，
//! `PromptBuilder` / LLM 总结在 W3，历史写入在 W2。
//!
//! # 契约
//!
//! - `contracts/interface-contracts.md` §3.8 / §7.3
//! - `contracts/data-model.md` §2.7 / §2.8
//!
//! # 边界
//!
//! - 允许依赖：`contracts`、`core`、`storage`、`index`、`llm`
//! - 禁止：`tauri`、`pipeline`（禁止解析）、`kb`、`fs`、`sync`
//! - 公共 API 只从本文件 `pub use`（BAN-09）；错误统一 `perknow_contracts::AppError`。

#![deny(unsafe_code)]
#![warn(rust_2018_idioms)]

mod ports;
mod service;

pub use ports::{Retriever, SearchService};
pub use service::SearchServiceImpl;
