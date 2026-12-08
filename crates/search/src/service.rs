//! `SearchService` / `Retriever` 实现（W1：BM25 单路 + 降级规则）。
//!
//! 数据来源的分工（避免两套文本源，BAN-07）：
//! - 命中集合与排序：`perknow-index` 的 BM25 结果（含 `rel_path`/`file_type`/`source_location`）；
//! - 预览与块类型：元数据库 `chunk.content`（唯一正文来源）；
//! - `index_version`：`kb_meta.index_version`，供前端发现陈旧。
//!
//! W1 未实现：向量通道（W2）、RRF 融合（W2）、PromptBuilder / LLM（W3）、历史写入（W2）。

use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use perknow_contracts::{
    AppError, AppResult, ErrorCode, HybridSpec, RetrievalStats, RetrieverScores, SearchHit,
    SearchMode, SearchOptions, SearchRequest, SearchResult, SearchScope, SearchWarning,
    SummaryResponse,
};
use perknow_core::CancelToken;
use perknow_index::Bm25Searcher;
use perknow_storage::MetadataRepo;

use crate::ports::{Retriever, SearchService};

/// 查询串长度上限（`data-model.md` §2.7）。
const MAX_QUERY_CHARS: usize = 500;
/// `top_k` 允许范围（`data-model.md` §2.7）。
const MAX_TOP_K: u32 = 50;
/// 预览下限/上限（`contracts/schemas/app-settings.schema.json` 的 `display.preview_chars`）。
const MIN_PREVIEW_CHARS: u32 = 80;
const MAX_PREVIEW_CHARS: u32 = 2000;
/// 单条命中最多返回的高亮区间数，防止预览里同词高频时把数组撑爆。
const MAX_HIGHLIGHTS: usize = 32;

/// 检索服务实现。
pub struct SearchServiceImpl<R: MetadataRepo> {
    repo: Arc<R>,
    index: Arc<dyn Bm25Searcher>,
}

impl<R: MetadataRepo> SearchServiceImpl<R> {
    /// 构造：仓库用于预览与 `index_version`，索引用于 BM25。
    pub fn new(repo: Arc<R>, index: Arc<dyn Bm25Searcher>) -> Self {
        Self { repo, index }
    }

    /// 校验请求（`SEARCH_INVALID_REQUEST`），与命令层保持同一套约束。
    fn validate(&self, req: &SearchRequest) -> AppResult<()> {
        let query = req.query.trim();
        if query.is_empty() || query.chars().count() > MAX_QUERY_CHARS {
            return Err(invalid("query must be 1..=500 chars after trimming"));
        }
        if req.top_k == 0 || req.top_k > MAX_TOP_K {
            return Err(invalid("top_k must be 1..=50"));
        }
        if matches!(req.scope, SearchScope::Global) {
            return Err(invalid("global search is reserved for a later version"));
        }
        Ok(())
    }
}

impl<R: MetadataRepo> Retriever for SearchServiceImpl<R> {
    fn retrieve(&self, req: &SearchRequest) -> AppResult<SearchResult> {
        let started = Instant::now();
        self.validate(req)?;

        let mut warnings = Vec::new();
        let mut degraded = false;

        match &req.hybrid {
            HybridSpec::Bm25Only => {}
            HybridSpec::Hybrid { .. } => {
                // W1 没有向量通道：按契约「向量不可用走单路」降级，而不是报错。
                degraded = true;
                warnings.push(SearchWarning {
                    code: "VECTOR_CHANNEL_UNAVAILABLE".to_owned(),
                    message: "vector retrieval is not enabled yet; this result is BM25 only"
                        .to_owned(),
                });
            }
            HybridSpec::VectorOnly => {
                // 明确只要向量：不能偷偷返回 BM25，否则调用方会误判语义。
                return Err(AppError::new(
                    ErrorCode::IndexUnavailable,
                    "vector retrieval is not enabled yet (W2)",
                ));
            }
        }

        let hits = self
            .index
            .search_bm25_hits(&req.kb_id, req.query.trim(), req.top_k)?;
        let candidates = hits.len() as u32;

        let mut search_hits = Vec::with_capacity(hits.len());
        for (rank, hit) in hits.into_iter().enumerate() {
            // 索引可能比元数据库新/旧：拿不到块的命中直接跳过，避免返回空预览的假命中。
            let Some(chunk) = self.repo.chunk_get(&req.kb_id, &hit.chunk_id)? else {
                continue;
            };
            let (preview, preview_truncated) =
                build_preview(&chunk.content, &req.options, &req.query);
            search_hits.push(SearchHit {
                chunk_id: hit.chunk_id,
                file_id: hit.file_id,
                rel_path: hit.rel_path,
                file_type: hit.file_type,
                // 定位符以元数据库为权威（索引里的可能是旧值）。
                source_location: chunk.source_location,
                highlight_ranges: highlight_ranges(&preview, &req.query),
                preview,
                preview_truncated,
                score: hit.score,
                rank: rank as u32,
                retriever_scores: RetrieverScores {
                    bm25: Some(hit.score),
                    vector: None,
                },
                chunk_type: chunk.chunk_type,
            });
        }

        let index_version = self
            .repo
            .kb_meta_get(&req.kb_id)?
            .map(|meta| meta.index_version)
            .unwrap_or(0);

        Ok(SearchResult {
            request_id: req.request_id.clone(),
            kb_id: req.kb_id.clone(),
            mode: req.mode,
            query: req.query.clone(),
            retrieval: RetrievalStats {
                bm25_candidates: candidates,
                vector_candidates: 0,
                fused: search_hits.len() as u32,
                degraded,
            },
            hits: search_hits,
            elapsed_ms: started.elapsed().as_millis() as u64,
            index_version,
            warnings,
        })
    }
}

#[async_trait]
impl<R: MetadataRepo> SearchService for SearchServiceImpl<R> {
    async fn search(&self, req: SearchRequest, cancel: CancelToken) -> AppResult<SearchResult> {
        if cancel.is_cancelled() {
            return Err(cancelled());
        }
        if !matches!(req.mode, SearchMode::Minimal) {
            return Err(invalid("search_minimal requires mode=minimal"));
        }
        let result = self.retrieve(&req)?;
        if cancel.is_cancelled() {
            return Err(cancelled());
        }
        // 历史写入属 W2（HistoryService 尚未落地），此处不阻塞返回。
        Ok(result)
    }

    async fn summarize(
        &self,
        _req: SearchRequest,
        _cancel: CancelToken,
    ) -> AppResult<SummaryResponse> {
        Err(perknow_core::not_implemented("summarize (W3)"))
    }

    async fn build_prompt(
        &self,
        _req: SearchRequest,
    ) -> AppResult<perknow_contracts::PromptPackage> {
        Err(perknow_core::not_implemented("build_prompt (W3)"))
    }

    async fn cancel(&self, _request_id: &str) -> AppResult<()> {
        // W1 检索是同步短任务，取消通过 `CancelToken` 在阶段边界生效；命令层幂等返回 Ok。
        Ok(())
    }
}

fn invalid(message: &'static str) -> AppError {
    AppError::new(ErrorCode::SearchInvalidRequest, message)
}

/// 契约要求检索取消返回 `SEARCH_CANCELLED`（不是通用的 `CANCELLED`）。
fn cancelled() -> AppError {
    AppError::new(ErrorCode::SearchCancelled, "search cancelled")
}

/// 预览：按 `preview_chars` 截断（字符边界安全），返回 `(预览, 是否截断)`。
fn build_preview(content: &str, options: &SearchOptions, query: &str) -> (String, bool) {
    if !options.include_preview {
        // 契约要求：`include_preview=false` 时是空串，不得为 null。
        return (String::new(), false);
    }
    let limit = options
        .preview_chars
        .clamp(MIN_PREVIEW_CHARS, MAX_PREVIEW_CHARS) as usize;
    let total_chars = content.chars().count();
    if total_chars <= limit {
        return (content.to_owned(), false);
    }

    // 截断点尽量落在首个命中词上，让预览从命中处开始，而不是永远展示块首。
    let offset = content
        .find(query.trim())
        .map(|byte_index| content[..byte_index].chars().count())
        .filter(|char_index| *char_index > 0 && *char_index + limit <= total_chars)
        .unwrap_or(0);
    let preview: String = content.chars().skip(offset).take(limit).collect();
    (preview, true)
}

/// 高亮区间：预览里查询串（及其空白分隔的词）出现的字节半开区间，最多 `MAX_HIGHLIGHTS` 个。
fn highlight_ranges(preview: &str, query: &str) -> Vec<(u32, u32)> {
    if preview.is_empty() {
        return Vec::new();
    }
    let haystack = preview.to_lowercase();
    let mut needles: Vec<String> = Vec::new();
    let whole = query.trim().to_lowercase();
    if !whole.is_empty() {
        needles.push(whole);
    }
    for term in query.split_whitespace() {
        let term = term.to_lowercase();
        if term.chars().count() > 1 && !needles.contains(&term) {
            needles.push(term);
        }
    }

    let mut ranges: Vec<(u32, u32)> = Vec::new();
    for needle in needles {
        let mut from = 0usize;
        while ranges.len() < MAX_HIGHLIGHTS {
            let Some(relative) = haystack[from..].find(&needle) else {
                break;
            };
            let start = from + relative;
            let end = start + needle.len();
            // 小写化可能改变字节长度（如 İ），此时按原串长度兜底，避免切在字符中间。
            if !preview.is_char_boundary(start) || !preview.is_char_boundary(end) {
                from = start + 1;
                continue;
            }
            ranges.push((start as u32, end as u32));
            from = end.max(start + 1);
        }
    }
    ranges.sort_unstable();
    ranges.dedup();
    ranges
}
