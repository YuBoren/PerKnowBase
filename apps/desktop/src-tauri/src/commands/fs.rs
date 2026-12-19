//! `fs_*` 命令（owner：C；`contracts/interface-contracts.md` §4）。
//!
//! 每个函数只做三件事：DTO → `FileSystemService` 调用 → `AppError` 返回；不含循环、路径拼接、
//! hash 计算（BAN-06）。路径安全、磁盘操作与 `SyncEvent{source: Active}` 都在 `perknow-fs`。

use std::path::PathBuf;

use perknow_contracts::{
    AddResult, AppResult, ChildPage, MoveResult, OperationHandle, Page, RemoveResult, TextPreview,
};
use perknow_fs::FileSystemService;
use tauri::State;

use crate::dto::fs::{
    FsAddFilesPayload, FsAddFolderPayload, FsListChildrenPayload, FsMovePayload, FsOpenPayload,
    FsReadTextPayload, FsRefreshPayload, FsRemovePayload, FsRevealPayload,
};
use crate::services::Services;

/// 列出目录直接子节点（读方法，不改库）。
#[tauri::command]
pub async fn fs_list_children(
    payload: FsListChildrenPayload,
    services: State<'_, Services>,
) -> AppResult<ChildPage> {
    let page = Page {
        offset: payload.offset.unwrap_or(0),
        limit: payload.limit.unwrap_or(200),
    };
    services
        .fs
        .list_children(&payload.kb_id, &payload.rel_dir, page)
        .await
}

/// 复制外部文件到库内（同内容跳过；重名不覆盖）。
#[tauri::command]
pub async fn fs_add_files(
    payload: FsAddFilesPayload,
    services: State<'_, Services>,
) -> AppResult<AddResult> {
    let sources: Vec<PathBuf> = payload
        .source_paths
        .into_iter()
        .map(PathBuf::from)
        .collect();
    services
        .fs
        .add_files(&payload.kb_id, &payload.target_rel_dir, &sources)
        .await
}

/// 递归复制外部文件夹（保留目录结构）。
#[tauri::command]
pub async fn fs_add_folder(
    payload: FsAddFolderPayload,
    services: State<'_, Services>,
) -> AppResult<AddResult> {
    let source = PathBuf::from(&payload.source_path);
    services
        .fs
        .add_folder(&payload.kb_id, &payload.target_rel_dir, &source)
        .await
}

/// 删除文件/目录（先删磁盘，再发 active delete 事件）。
#[tauri::command]
pub async fn fs_remove(
    payload: FsRemovePayload,
    services: State<'_, Services>,
) -> AppResult<RemoveResult> {
    services.fs.remove(&payload.kb_id, &payload.rel_paths).await
}

/// 同库内移动/重命名（只改名，不重新解析）。
#[tauri::command]
pub async fn fs_move(
    payload: FsMovePayload,
    services: State<'_, Services>,
) -> AppResult<MoveResult> {
    services.fs.move_entries(&payload.kb_id, &payload.ops).await
}

/// 用系统默认应用打开（`at` 本期只作提示）。
#[tauri::command]
pub async fn fs_open(payload: FsOpenPayload, services: State<'_, Services>) -> AppResult<()> {
    services
        .fs
        .open_external(&payload.kb_id, &payload.rel_path, payload.at)
        .await
}

/// 在系统资源管理器中定位（任一路径缺失即失败）。
#[tauri::command]
pub async fn fs_reveal(payload: FsRevealPayload, services: State<'_, Services>) -> AppResult<()> {
    services.fs.reveal(&payload.kb_id, &payload.rel_paths).await
}

/// 读取文件文本预览（内置查看器用于跳转到命中行）。
#[tauri::command]
pub async fn fs_read_text(
    payload: FsReadTextPayload,
    services: State<'_, Services>,
) -> AppResult<TextPreview> {
    services
        .fs
        .read_text(
            &payload.kb_id,
            &payload.rel_path,
            payload.max_bytes.unwrap_or(512 * 1024),
        )
        .await
}

/// 全量/按目录对账：交给同步任务，返回长任务句柄（进度走 `sync://progress`）。
#[tauri::command]
pub async fn fs_refresh(
    payload: FsRefreshPayload,
    services: State<'_, Services>,
) -> AppResult<OperationHandle> {
    services.fs.refresh(&payload.kb_id, payload.rel_dir).await
}
