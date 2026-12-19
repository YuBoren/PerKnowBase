//! `sync_*` 命令（owner：C；`contracts/interface-contracts.md` §4）。
//!
//! 命令层只做 DTO → `SyncService` → `AppError`（BAN-06）；状态机、路由与增量执行在 `perknow-sync`。

use perknow_contracts::{AppResult, SyncStatus, SyncTask};
use perknow_sync::SyncService;
use tauri::State;

use crate::dto::sync::{SyncSetIntervalPayload, SyncStatusPayload, SyncTriggerPayload};
use crate::services::Services;

/// 手动触发同步（同库同时最多一个运行中任务；否则 `SYNC_IN_PROGRESS`）。
#[tauri::command]
pub async fn sync_trigger(
    payload: SyncTriggerPayload,
    services: State<'_, Services>,
) -> AppResult<SyncTask> {
    services.sync.trigger(&payload.kb_id, payload.scope).await
}

/// 只读快照：运行中任务 / 待处理事件 / 监听状态 / 最近成功与失败。
#[tauri::command]
pub async fn sync_status(
    payload: SyncStatusPayload,
    services: State<'_, Services>,
) -> AppResult<SyncStatus> {
    services.sync.status(&payload.kb_id).await
}

/// 设置被动监听周期（10..=3600 秒；越界 `SETTINGS_INVALID`）。
#[tauri::command]
pub async fn sync_set_interval(
    payload: SyncSetIntervalPayload,
    services: State<'_, Services>,
) -> AppResult<()> {
    services
        .sync
        .set_interval(&payload.kb_id, payload.secs)
        .await
}
