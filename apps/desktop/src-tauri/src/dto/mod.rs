//! 命令入参 DTO。
//!
//! 规则（`interface-contracts.md` §1.8）：命令入参用独立 DTO 并 `deny_unknown_fields`，
//! 不直接收领域对象。**领域结构**定义在 `perknow-contracts`（唯一类型事实源），本模块只放
//! 命令专用的“载荷外壳”（如 `{kb_id}`、`{kb_id, patch}`），避免出现两套字段。

pub mod fs;
pub mod history;
pub mod kb;
pub mod llm;
pub mod search;
pub mod settings;
pub mod sync;
