//! `sync_*` 命令（owner：C；`contracts/interface-contracts.md` §4）。
//!
//! 命令层只做 DTO → `SyncService` → `AppError`（BAN-06）；状态机、路由与增量执行在 `perknow-sync`。

use perknow_contracts::{AppError, AppResult, ErrorCode, KbStatus, SyncStatus, SyncTask};
use perknow_kb::KnowledgeBaseService;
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
    // W6：融合/重建进行中（registry 状态 Busy）时不允许启动同步——并行跑会互相干扰：
    // 实测融合中途手动刷新 → 同步任务卡在 running、占住 running_task_id，之后刷新永远 SYNC_IN_PROGRESS。
    let busy = services
        .kb
        .list()
        .await?
        .into_iter()
        .find(|kb| kb.kb_id == payload.kb_id)
        .map(|kb| kb.status == KbStatus::Busy)
        .unwrap_or(false);
    if busy {
        return Err(AppError::new(
            ErrorCode::KbBusy,
            "knowledge base has an operation in flight (merge/rebuild); wait for it to finish before refreshing",
        ));
    }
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
