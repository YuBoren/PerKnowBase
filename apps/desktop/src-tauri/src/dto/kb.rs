//! `kb_*` 命令的入参 DTO（`contracts/interface-contracts.md` §4，载荷键固定为 `payload`）。
//!
//! 规则：DTO 用 `deny_unknown_fields`，前端多传字段立即报错（§1.8）。

use serde::Deserialize;

/// 只带 `kb_id` 的命令：`kb_open`/`kb_close`/`kb_switch`/`settings_get_kb`。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KbIdPayload {
    /// 知识库 id。
    pub kb_id: String,
}

/// 只带 `op_id` 的命令：`kb_cancel_op`。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KbOpIdPayload {
    /// 操作 id。
    pub op_id: String,
}

/// `kb_delete` 的入参：`keep_export` 默认 `false`（D-4）。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KbDeletePayload {
    /// 知识库 id。
    pub kb_id: String,
    /// 删除前是否先导出到默认位置。
    #[serde(default)]
    pub keep_export: Option<bool>,
}
