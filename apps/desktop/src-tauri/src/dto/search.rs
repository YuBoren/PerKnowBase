//! `search_*` 命令的入参 DTO（`contracts/interface-contracts.md` §4，载荷键固定为 `payload`）。

use serde::Deserialize;

/// `search_cancel` 的入参。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SearchCancelPayload {
    /// 要取消的检索请求 id（前端生成的 `request_id`）。
    pub request_id: String,
}
