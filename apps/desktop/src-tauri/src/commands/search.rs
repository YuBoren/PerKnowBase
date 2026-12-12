//! `search_*` 命令（W1 只注册 `search_minimal`；summary/test 在 W3）。
//!
//! 命令层只做：取当前打开的库 → 取该库的 `MetadataRepo` 与共享 BM25 索引 →
//! 调 `SearchService`（BAN-06：不解析、不拼 prompt、不碰索引实现）。

use std::sync::Arc;

use perknow_contracts::{AppError, AppResult, ErrorCode, SearchRequest, SearchResult};
use perknow_core::CancelToken;
use perknow_index::Bm25Searcher;
use perknow_search::{SearchService, SearchServiceImpl};
use tauri::State;

use crate::services::Services;

/// 极简模式检索（W1：BM25 单路）。
#[tauri::command]
pub async fn search_minimal(
    payload: SearchRequest,
    services: State<'_, Services>,
) -> AppResult<SearchResult> {
    let current = services.kb.current().ok_or_else(no_open_kb)?;
    if current.kb_id != payload.kb_id {
        return Err(AppError::new(
            ErrorCode::KbNotFound,
            "requested knowledge base is not the one currently open",
        ));
    }
    let repo = services.kb.current_repo().ok_or_else(no_open_kb)?;
    let index: Arc<dyn Bm25Searcher> = services.index.clone();
    let search = SearchServiceImpl::new(repo, index);
    search.search(payload, CancelToken::new()).await
}

/// 未打开任何库时的统一错误（契约没有 `KB_NOT_OPEN`，用 `KB_NOT_FOUND`）。
fn no_open_kb() -> AppError {
    AppError::new(ErrorCode::KbNotFound, "no knowledge base is open")
}
