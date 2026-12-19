//! `sync_*` 命令的入参 DTO（`contracts/interface-contracts.md` §4）。

use perknow_contracts::SyncScope;
use serde::Deserialize;

/// `sync_trigger`：手动触发一次同步。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyncTriggerPayload {
    /// 知识库 id。
    pub kb_id: String,
    /// 范围：`{"kind":"all"}` 或 `{"kind":"paths","rel_paths":[...]}`。
    pub scope: SyncScope,
}

/// `sync_status`：只读快照。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyncStatusPayload {
    /// 知识库 id。
    pub kb_id: String,
}

/// `sync_set_interval`：设置被动监听周期（10..=3600 秒）。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyncSetIntervalPayload {
    /// 知识库 id。
    pub kb_id: String,
    /// 周期秒数。
    pub secs: u32,
}
