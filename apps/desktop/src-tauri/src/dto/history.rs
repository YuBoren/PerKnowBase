//! `history_*` 命令的入参/出参 DTO（`contracts/interface-contracts.md` §4，载荷键固定为 `payload`）。

use perknow_contracts::{HistoryFilter, Timestamp};
use serde::{Deserialize, Serialize};

/// `history_list` 的入参。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryListPayload {
    /// 知识库 id。
    pub kb_id: String,
    /// 筛选条件（SQL 层生效）。
    #[serde(default)]
    pub filter: HistoryFilter,
    /// 偏移量。
    #[serde(default)]
    pub offset: u32,
    /// 每页条数（≤200；0 按 200 处理）。
    #[serde(default)]
    pub limit: u32,
}

/// `history_delete` 的入参。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryDeletePayload {
    /// 知识库 id。
    pub kb_id: String,
    /// 要删除的历史 id 列表。
    pub ids: Vec<String>,
}

/// `history_clear` 的入参。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryClearPayload {
    /// 知识库 id。
    pub kb_id: String,
    /// 只清除该时刻（不含）之前的历史；缺省清空全部。
    #[serde(default)]
    pub before: Option<Timestamp>,
}

/// `history_get` 的入参。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryGetPayload {
    /// 知识库 id。
    pub kb_id: String,
    /// 历史记录 id。
    pub id: String,
}

/// `history_delete` / `history_clear` 的出参。
#[derive(Debug, Clone, Serialize)]
pub struct HistoryDeleted {
    /// 实际删除条数。
    pub deleted: u32,
}
