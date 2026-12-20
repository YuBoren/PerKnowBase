//! # perknow-llm（L2，owner：B）
//!
//! OpenAI 兼容 LLM 网关（`contracts/interface-contracts.md` §3.8）：
//! - [`LlmGateway`]：`complete`（单次补全，含超时与退避重试）与 `probe`（连通性探测）；
//! - [`OpenAiCompatGateway`]：DeepSeek / OpenAI / 本地 Ollama 等兼容 `/chat/completions` 的服务。
//!
//! # 边界
//!
//! - 允许依赖：`perknow-contracts`、`perknow-core`；外部仅 `reqwest`（rustls）、`serde_json`。
//! - 禁止：`tauri`、`rusqlite`、`qdrant-client`、`tantivy`、任一 L3。
//! - 密钥只经 [`SecretProvider`] 或构造函数注入，不进入 `LlmCfg`/`LlmRequest`/`LlmResponse`、
//!   日志或错误文本（BAN-16）。
//! - 公共 API 只从本文件 `pub use`（BAN-09）。

#![deny(unsafe_code)]
#![warn(rust_2018_idioms)]

mod gateway;
mod openai;

pub use gateway::{LlmGateway, SecretProvider};
pub use openai::{provider_slug, OpenAiCompatGateway, MAX_ATTEMPTS};
