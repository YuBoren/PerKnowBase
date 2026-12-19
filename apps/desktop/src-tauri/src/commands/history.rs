//! `history_*` 命令（W3-B2：列表/删除/清空/读取）。
//!
//! 命令层只做：确认当前打开的库 → 取该库的 `MetadataRepo` → 调 `HistoryServiceImpl`
//! （BAN-06：不拼 SQL、不碰快照实现）。

use perknow_contracts::{AppError, AppResult, ErrorCode, HistoryPage, HistoryRecord};
use perknow_history::{HistoryService, HistoryServiceImpl};
use perknow_storage::SqliteKbRepo;
use tauri::State;

use crate::dto::history::{
    HistoryClearPayload, HistoryDeletePayload, HistoryDeleted, HistoryGetPayload,
    HistoryListPayload,
};
use crate::services::Services;

/// 历史列表（`created_at` 降序分页；`filter` 支持 query/mode/from/to）。
#[tauri::command]
pub async fn history_list(
    payload: HistoryListPayload,
    services: State<'_, Services>,
) -> AppResult<HistoryPage> {
    ensure_open_kb(&payload.kb_id, &services)?;
    build_history(&services)?
        .list(
            &payload.kb_id,
            payload.filter,
            payload.offset,
            payload.limit,
        )
        .await
}

/// 删除指定历史（幂等）。
#[tauri::command]
pub async fn history_delete(
    payload: HistoryDeletePayload,
    services: State<'_, Services>,
) -> AppResult<HistoryDeleted> {
    ensure_open_kb(&payload.kb_id, &services)?;
    let deleted = build_history(&services)?
        .delete(&payload.kb_id, &payload.ids)
        .await?;
    Ok(HistoryDeleted {
        deleted: deleted as u32,
    })
}

/// 清除历史（`before` 缺省清空全部；返回删除条数）。
#[tauri::command]
pub async fn history_clear(
    payload: HistoryClearPayload,
    services: State<'_, Services>,
) -> AppResult<HistoryDeleted> {
    ensure_open_kb(&payload.kb_id, &services)?;
    let deleted = build_history(&services)?
        .clear(&payload.kb_id, payload.before)
        .await?;
    Ok(HistoryDeleted {
        deleted: deleted as u32,
    })
}

/// 读单条历史（不存在 → `PATH_NOT_FOUND`；快照悬空不报错，返回 `alive=false`）。
#[tauri::command]
pub async fn history_get(
    payload: HistoryGetPayload,
    services: State<'_, Services>,
) -> AppResult<HistoryRecord> {
    ensure_open_kb(&payload.kb_id, &services)?;
    build_history(&services)?
        .get(&payload.kb_id, &payload.id)
        .await
}

/// 取当前打开库的历史服务。
fn build_history(services: &State<'_, Services>) -> AppResult<HistoryServiceImpl<SqliteKbRepo>> {
    let repo = services.kb.current_repo().ok_or_else(no_open_kb)?;
    Ok(HistoryServiceImpl::new(repo))
}

fn ensure_open_kb(kb_id: &str, services: &State<'_, Services>) -> AppResult<()> {
    let current = services.kb.current().ok_or_else(no_open_kb)?;
    if current.kb_id != kb_id {
        return Err(AppError::new(
            ErrorCode::KbNotFound,
            "requested knowledge base is not the one currently open",
        ));
    }
    Ok(())
}

/// 未打开任何库时的统一错误（契约没有 `KB_NOT_OPEN`，用 `KB_NOT_FOUND`）。
fn no_open_kb() -> AppError {
    AppError::new(ErrorCode::KbNotFound, "no knowledge base is open")
}
