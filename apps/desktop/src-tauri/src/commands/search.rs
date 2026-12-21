//! `search_*` 命令（W2：minimal / summary / test / cancel 全注册）。
//!
//! 命令层只做：取当前打开的库 → 取该库的 `MetadataRepo` 与共享索引 →
//! 调 `SearchService`（BAN-06：不解析、不拼 prompt、不碰索引实现）。

use std::sync::Arc;

use perknow_contracts::{
    AppError, AppResult, Distance, ErrorCode, HistoryRecord, PromptPackage, SearchRequest,
    SearchResult, SummaryResponse, VectorCfg,
};
use perknow_core::CancelToken;
use perknow_history::{HistoryService, HistoryServiceImpl};
use perknow_index::IndexService;
use perknow_search::{rebuild_vectors, HistoryRecorder, SearchService, SearchServiceImpl};
use perknow_settings::SettingsService;
use perknow_storage::{MetadataRepo, SqliteKbRepo};
use tauri::State;
use tokio::sync::Mutex;

use crate::dto::search::SearchCancelPayload;
use crate::services::{resolve_llm, Services};

/// 串行化索引重建（同进程并发检索只让一个去重建）。
static REBUILD_LOCK: Mutex<()> = Mutex::const_new(());

/// 极简模式检索（W2：BM25 + 向量 + RRF；向量通道缺失时自动降级）。
#[tauri::command]
pub async fn search_minimal(
    payload: SearchRequest,
    services: State<'_, Services>,
) -> AppResult<SearchResult> {
    ensure_open_kb(&payload.kb_id, &services)?;
    let search = build_service(&services).await?;
    search.search(payload, CancelToken::new()).await
}

/// 总结模式检索（W2：无 LLM 网关时按契约降级返回拼接上下文）。
#[tauri::command]
pub async fn search_summary(
    payload: SearchRequest,
    services: State<'_, Services>,
) -> AppResult<SummaryResponse> {
    ensure_open_kb(&payload.kb_id, &services)?;
    let search = build_service(&services).await?;
    search.summarize(payload, CancelToken::new()).await
}

/// 测试模式：返回可直接复制的增强提示词，不调 LLM。
#[tauri::command]
pub async fn search_test(
    payload: SearchRequest,
    services: State<'_, Services>,
) -> AppResult<PromptPackage> {
    ensure_open_kb(&payload.kb_id, &services)?;
    let search = build_service(&services).await?;
    search.build_prompt(payload).await
}

/// 取消进行中的检索（幂等；未知/已完成 id 返回 `Ok`）。
#[tauri::command]
pub async fn search_cancel(
    payload: SearchCancelPayload,
    services: State<'_, Services>,
) -> AppResult<()> {
    services.search_cancels.cancel(&payload.request_id);
    Ok(())
}

/// 历史写入端口的外壳适配：把 `search::HistoryRecorder` 接到 `HistoryServiceImpl`
/// （依赖矩阵不允许 `search` 直接依赖 `history`，由外壳注入）。
struct SearchHistoryRecorder {
    history: HistoryServiceImpl<SqliteKbRepo>,
}

#[async_trait::async_trait]
impl HistoryRecorder for SearchHistoryRecorder {
    async fn record(&self, record: HistoryRecord) -> AppResult<()> {
        self.history.record(record).await
    }
}

async fn build_service(
    services: &State<'_, Services>,
) -> AppResult<SearchServiceImpl<SqliteKbRepo>> {
    let repo = services.kb.current_repo().ok_or_else(no_open_kb)?;
    ensure_index_matches_model(services, &repo).await?;
    let limit = services.settings.get_app().await?.storage.history_limit;
    let history: Arc<dyn HistoryRecorder> = Arc::new(SearchHistoryRecorder {
        history: HistoryServiceImpl::new(repo.clone()).with_limit(limit),
    });
    let service =
        SearchServiceImpl::with_vector(repo, services.index.clone(), services.embedder.clone())
            .with_cancels(services.search_cancels.clone())
            .with_history(history);
    let (llm, llm_cfg) = resolve_llm(&services.settings).await?;
    Ok(match llm {
        Some(gateway) => service.with_llm(gateway, llm_cfg),
        None => service,
    })
}

/// W3-B5：旧库的 `kb_meta.vector_model/vector_dim` 与当前嵌入器不一致时，
/// 在首次检索前自动用真实语义模型重建该库的向量索引（一次，之后元数据对齐不再触发）。
async fn ensure_index_matches_model(
    services: &State<'_, Services>,
    repo: &Arc<SqliteKbRepo>,
) -> AppResult<()> {
    let current = services.kb.current().ok_or_else(no_open_kb)?;
    let meta = match repo.kb_meta_get(&current.kb_id)? {
        Some(meta) => meta,
        None => return Ok(()),
    };
    let cfg = VectorCfg {
        collection: perknow_index::collection_name(&current.kb_id),
        dim: services.embedder.dim(),
        distance: Distance::Cosine,
        on_disk: true,
    };
    // 模型/维度一致但 collection 还是旧布局（缺 image 命名向量）时也重建。
    let collection_ready = services
        .index
        .ensure_collection(&current.kb_id, &cfg)
        .await
        .is_ok();
    let model_matches = meta.vector_model == services.embedder.model_id()
        && meta.vector_dim == services.embedder.dim();
    if model_matches && collection_ready {
        return Ok(());
    }
    let _guard = REBUILD_LOCK.lock().await;
    let Some(meta) = repo.kb_meta_get(&current.kb_id)? else {
        return Ok(());
    };
    let collection_ready = services
        .index
        .ensure_collection(&current.kb_id, &cfg)
        .await
        .is_ok();
    if meta.vector_model == services.embedder.model_id()
        && meta.vector_dim == services.embedder.dim()
        && collection_ready
    {
        return Ok(());
    }
    rebuild_vectors(
        repo.as_ref(),
        services.index.as_ref(),
        services.embedder.as_ref(),
        &current.kb_id,
    )
    .await?;
    Ok(())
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
