//! `kb_*` 命令（owner：A）。
//!
//! 每个函数只做三件事：DTO → 服务调用 → `AppError` 返回；不含循环、路径拼接、hash 计算（BAN-06）。

use perknow_contracts::{
    AppError, CreateKbRequest, ExportRequest, ImportKbRequest, KbSummary, KnowledgeBase,
    MergeRequest, OperationHandle,
};
use perknow_kb::KnowledgeBaseService;
use tauri::State;

use crate::dto::kb::{KbDeletePayload, KbIdPayload, KbOpIdPayload};
use crate::services::Services;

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

/// 打开已注册库。
#[tauri::command]
pub async fn kb_open(
    payload: KbIdPayload,
    services: State<'_, Services>,
) -> Result<KnowledgeBase, AppError> {
    services.kb.open(&payload.kb_id).await
}

/// 关闭当前库（未打开时幂等）。
#[tauri::command]
pub async fn kb_close(payload: KbIdPayload, services: State<'_, Services>) -> Result<(), AppError> {
    services.kb.close(&payload.kb_id).await
}

/// 切换当前库；失败恢复旧库。
#[tauri::command]
pub async fn kb_switch(
    payload: KbIdPayload,
    services: State<'_, Services>,
) -> Result<KnowledgeBase, AppError> {
    services.kb.switch(&payload.kb_id).await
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
    services.kb.merge(payload).await
}

/// 取消长任务（幂等；未知/已完成返回 Ok）。
#[tauri::command]
pub async fn kb_cancel_op(
    payload: KbOpIdPayload,
    services: State<'_, Services>,
) -> Result<(), AppError> {
    services.kb.cancel(&payload.op_id).await
}

/// 删除知识库（W1：删副本 + 注册表；`keep_export=true` 在 W2）。
#[tauri::command]
pub async fn kb_delete(
    payload: KbDeletePayload,
    services: State<'_, Services>,
) -> Result<OperationHandle, AppError> {
    services
        .kb
        .delete(&payload.kb_id, payload.keep_export)
        .await
}
