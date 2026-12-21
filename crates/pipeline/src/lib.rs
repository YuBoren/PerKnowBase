//! perknow-pipeline（L2）— 解析侧能力：`DocumentParser`（native sidecar 客户端）、
//! `Chunker`（纯函数、确定性）、`Embedder`（W1 数据通路；ONNX 后端见 DEC）、解析缓存读写。
//!
//! # 契约
//!
//! - `contracts/interface-contracts.md` §3.5（端口）、§6（sidecar 协议）
//! - `contracts/data-model.md` §2.4/§2.5/§2.6（产物/块/嵌入）、§7（缓存布局）
//!
//! # 边界（BAN-13）
//!
//! - 允许依赖：`perknow-contracts`、`perknow-core`、`perknow-storage`（仅端口）
//! - 禁止：`tauri`、`qdrant-client`、`tantivy`、任一 L3；不得调用 `perknow-index`
//! - 公共 API 只从本文件 `pub use`（BAN-09）；错误统一 `perknow_contracts::AppError`
//!
//! # W3 状态（2026-12-19）
//!
//! - `SidecarParser`：spawn `python -m perknow_parsers --mode native`，走 §6 JSON-RPC；
//!   支持 initialize/health/parse_file/cancel/shutdown、超时、崩溃重启、取消、缓存命中。
//! - `RecursiveChunker`：确定性分块（块边界优先段落/换行，代码块按行），带 `source_location`。
//! - **`OnnxEmbedder::semantic_model`（W3-B5 生产嵌入）**：`distiluse-base-multilingual-cased-v2`
//!   int8 量化 ONNX（多语种语义，768 维）+ 纯 Rust BERT WordPiece 分词；模型目录由
//!   `PKE_EMBED_MODEL_DIR` / `<app_data>/models/<name>/` 提供，不入库（DEC-20261219-48）。
//! - `OnnxEmbedder::interim` / `HashingEmbedder`：W1 占位（仅测试与兼容），不再是生产装配。
//! - 端口签名与契约的偏差（`Chunker` 需 `kb_id`、`Embedder` 需产出向量）见 DEC-20261211-32。

#![deny(unsafe_code)]
#![warn(rust_2018_idioms)]

mod chunker;
mod embedding;
mod kinds;
mod onnx;
mod parser;
mod ports;
mod sidecar;
mod wordpiece;

pub use chunker::RecursiveChunker;
pub use embedding::{EmbeddedChunk, HashingEmbedder, HASH_EMBEDDER_MODEL_ID};
pub use kinds::{extension_of, kind_from_extension, kind_slug, supports_native};
pub use onnx::{
    OnnxEmbedder, IMAGE_MODEL_DIM, IMAGE_MODEL_DIR_NAME, IMAGE_MODEL_ID, ONNX_FEATURE_DIM,
    ONNX_INTERIM_DIM, ONNX_INTERIM_MODEL_FILE, ONNX_INTERIM_MODEL_ID, SEMANTIC_MODEL_DIM,
    SEMANTIC_MODEL_DIR_NAME, SEMANTIC_MODEL_FILE, SEMANTIC_MODEL_ID, SEMANTIC_VOCAB_FILE,
};
pub use parser::{ParserConfig, SidecarParser};
pub use ports::{Chunker, DocumentParser, Embedder};
pub use sidecar::SidecarConfig;
pub use wordpiece::BertWordPiece;
