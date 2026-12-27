//! `kb_*` 命令（owner：A）。
//!
//! 每个函数只做三件事：DTO → 服务调用 → `AppError` 返回；不含循环、路径拼接、hash 计算（BAN-06）。

use perknow_contracts::{
    AppError, CreateKbRequest, ErrorCode, ExportRequest, ImportKbRequest, KbSummary, KnowledgeBase,
    MergeRequest, OperationHandle, SyncScope,
};
use perknow_kb::KnowledgeBaseService;
use perknow_sync::SyncService;
use tauri::State;

use crate::dto::kb::{KbDeletePayload, KbIdPayload, KbOpIdPayload};
use crate::services::Services;

/// W6：同步（解析/嵌入/写索引）与融合/重建共用同一套索引/嵌入资源，并行会互相干扰
/// （实测：融合中途手动刷新 → 同步任务卡在 running、占住 running_task_id，之后刷新永远
/// SYNC_IN_PROGRESS）。融合/重建前先确认没有同步任务在跑（否则 KB_BUSY），再停掉 watcher。
async fn ensure_sync_idle(services: &Services, kb_id: &str) -> Result<(), AppError> {
    let status = services.sync.status(kb_id).await?;
    if status.running_task_id.is_some() {
        return Err(AppError::new(
            ErrorCode::KbBusy,
            "a sync task is running for this knowledge base; wait for it to finish before merging or rebuilding",
        ));
    }
    Ok(())
}

/// 列出已注册的知识库。
#[tauri::command]
pub async fn kb_list(services: State<'_, Services>) -> Result<Vec<KbSummary>, AppError> {
    services.kb.list().await
}

/// 从目录建库：复制副本 → 建库 → 注册（解析/索引随编排接入，W1 后半段）。
#[tauri::command]
pub async fn kb_create(
    payload: CreateKbRequest,
    services: State<'_, Services>,
) -> Result<OperationHandle, AppError> {
    services.kb.create(payload).await
}

/// 打开已注册库（成功后 best-effort 挂被动监听；watcher 失败不影响打开）。
#[tauri::command]
pub async fn kb_open(
    payload: KbIdPayload,
    services: State<'_, Services>,
) -> Result<KnowledgeBase, AppError> {
    let kb = services.kb.open(&payload.kb_id).await?;
    if let Err(error) = services.sync.start(&kb.kb_id).await {
        tracing::warn!(
            code = error.code.as_str(),
            "sync watcher did not start after kb_open"
        );
    }
    // 打开库即做一次增量对账：拾取应用关闭期间的外部变化，并让迁移/解析器升级标记的
    // stale 文件（如旧 DOCX 逻辑行号 → 页级定位）在后台重解析；忙时由 watcher/周期兜底接管。
    if let Err(error) = services.sync.trigger(&kb.kb_id, SyncScope::All).await {
        tracing::debug!(
            code = error.code.as_str(),
            "initial sync reconcile was not scheduled after kb_open"
        );
    }
    Ok(kb)
}

/// 关闭当前库（未打开时幂等；先停被动监听，已入队任务继续完成）。
#[tauri::command]
pub async fn kb_close(payload: KbIdPayload, services: State<'_, Services>) -> Result<(), AppError> {
    let _ = services.sync.stop(&payload.kb_id).await;
    services.kb.close(&payload.kb_id).await
}

/// 切换当前库；失败恢复旧库。成功后停旧库 watcher、挂新库 watcher。
#[tauri::command]
pub async fn kb_switch(
    payload: KbIdPayload,
    services: State<'_, Services>,
) -> Result<KnowledgeBase, AppError> {
    let previous = services.kb.current().map(|kb| kb.kb_id);
    let kb = services.kb.switch(&payload.kb_id).await?;
    if let Some(previous) = previous {
        if previous != kb.kb_id {
            let _ = services.sync.stop(&previous).await;
        }
    }
    if let Err(error) = services.sync.start(&kb.kb_id).await {
        tracing::warn!(
            code = error.code.as_str(),
            "sync watcher did not start after kb_switch"
        );
    }
    if let Err(error) = services.sync.trigger(&kb.kb_id, SyncScope::All).await {
        tracing::debug!(
            code = error.code.as_str(),
            "initial sync reconcile was not scheduled after kb_switch"
        );
    }
    Ok(kb)
}

/// 导出当前打开的知识库（ZIP + manifest + 校验和）。
#[tauri::command]
pub async fn kb_export(
    payload: ExportRequest,
    services: State<'_, Services>,
) -> Result<OperationHandle, AppError> {
    services.kb.export(payload).await
}

/// 导入导出包为新库。
#[tauri::command]
pub async fn kb_import(
    payload: ImportKbRequest,
    services: State<'_, Services>,
) -> Result<OperationHandle, AppError> {
    services.kb.import(payload).await
}

/// 融合两个知识库（复制/移动；完成/失败通过 `kb://op-done` 通知）。
#[tauri::command]
pub async fn kb_merge(
    payload: MergeRequest,
    services: State<'_, Services>,
) -> Result<OperationHandle, AppError> {
    ensure_sync_idle(services.inner(), &payload.source_kb_id).await?;
    ensure_sync_idle(services.inner(), &payload.target_kb_id).await?;
    let _ = services.sync.stop(&payload.source_kb_id).await;
    let _ = services.sync.stop(&payload.target_kb_id).await;
    services.kb.merge(payload).await
}

/// 按当前设置重建索引（命令只带 kb_id；服务端据设置差异生成 RebuildPlan）。
#[tauri::command]
pub async fn kb_rebuild(
    payload: KbIdPayload,
    services: State<'_, Services>,
) -> Result<OperationHandle, AppError> {
    ensure_sync_idle(services.inner(), &payload.kb_id).await?;
    let _ = services.sync.stop(&payload.kb_id).await;
    services.kb.rebuild_for_kb(&payload.kb_id).await
}

/// 取消长任务（幂等；未知/已完成返回 Ok）。也接受 sync 任务 id（`fs_refresh` 的 op_id 即 task_id）。
#[tauri::command]
pub async fn kb_cancel_op(
    payload: KbOpIdPayload,
    services: State<'_, Services>,
) -> Result<(), AppError> {
    services.kb.cancel(&payload.op_id).await?;
    // W5-C1：同步任务取消（事件批次/手动/周期/fs_refresh 统一按 task_id）；未知 id 返回 false，幂等。
    let _ = services.sync.cancel_task(&payload.op_id);
    Ok(())
}

/// 删除知识库（先停该库 watcher；删除失败且库仍打开时恢复 watcher）。
#[tauri::command]
pub async fn kb_delete(
    payload: KbDeletePayload,
    services: State<'_, Services>,
) -> Result<OperationHandle, AppError> {
    let _ = services.sync.stop(&payload.kb_id).await;
    let result = services
        .kb
        .delete(&payload.kb_id, payload.keep_export)
        .await;
    if result.is_err()
        && services
            .kb
            .current()
            .map(|kb| kb.kb_id == payload.kb_id)
            .unwrap_or(false)
    {
        let _ = services.sync.start(&payload.kb_id).await;
    }
    result
}
