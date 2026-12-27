//! `SearchService` / `Retriever` 实现：BM25 + 向量 + RRF（W2）。
//!
//! 数据来源的分工（避免两套文本源，BAN-07）：
//! - BM25 命中：`perknow-index` 的 Tantivy 结果（含 `rel_path`/`file_type`/`source_location`）；
//! - 向量命中：`perknow-index` 的 Qdrant 结果（payload 里同样带回这些字段）；
//! - 预览与块类型：元数据库 `chunk.content`（唯一正文来源）；
//! - `index_version`：`kb_meta.index_version`，供前端发现陈旧。
//!
//! 融合规则（`interface-contracts.md` §7.3）：BM25(top50) + Vector(top50) → RRF → 过滤/截断。
//! 降级：
//! - `Bm25Only`：只走 BM25；
//! - `VectorOnly`：只走向量，向量通道不可用 → `INDEX_UNAVAILABLE`；
//! - `Hybrid`：任一路不可用/失败 → 单路返回并置 `degraded=true` + 警告；
//! - 无 embedding 模型 / 无 Qdrant 都属「向量通道不可用」，不影响 BM25。

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use async_trait::async_trait;
use perknow_contracts::{
    AppError, AppResult, ChunkType, Citation, DocumentChunk, ErrorCode, FileKind, HistoryHit,
    HistoryRecord, HybridSpec, LlmCfg, LlmMessage, LlmRequest, LlmRole, PromptPackage,
    RetrievalStats, RetrieverScores, SearchFilters, SearchHit, SearchMode, SearchOptions,
    SearchRequest, SearchResult, SearchScope, SearchWarning, SourceLocation, SummaryResponse,
    VectorQuery,
};
use perknow_core::{from_rfc3339_ms, new_id, now_rfc3339_ms, CancelToken};
use perknow_index::{Bm25Hit, Bm25Searcher, IndexStore, VectorHit, VectorSearcher};
use perknow_llm::LlmGateway;
use perknow_pipeline::Embedder;
use perknow_storage::MetadataRepo;

use crate::ports::{HistoryRecorder, PromptBuilder, Retriever, SearchService};
use crate::prompt::{degraded_summary, PromptBuilderImpl};

/// 查询串长度上限（`data-model.md` §2.7）。
const MAX_QUERY_CHARS: usize = 500;
/// `top_k` 允许范围（`data-model.md` §2.7）。
const MAX_TOP_K: u32 = 50;
/// 融合候选上限（`interface-contracts.md` §7.3：两路各取 50）。
const CANDIDATE_LIMIT: u32 = 50;
/// 带过滤条件时的最大候选抓取量（分批放大，直到凑够 50 条过滤后命中或索引耗尽）。
const MAX_FILTER_FETCH: u32 = 2000;
/// 预览下限/上限（`contracts/schemas/app-settings.schema.json` 的 `display.preview_chars`）。
const MIN_PREVIEW_CHARS: u32 = 80;
const MAX_PREVIEW_CHARS: u32 = 2000;
/// 单条命中最多返回的高亮区间数，防止预览里同词高频时把数组撑爆。
const MAX_HIGHLIGHTS: usize = 32;
/// RRF 权重和容差（`data-model.md` §2.7）。
const WEIGHT_TOLERANCE: f32 = 1e-3;

/// 在途请求的取消登记表（`search_cancel` 命令通过它找到对应令牌）。
#[derive(Default)]
pub struct SearchCancels {
    inner: Mutex<HashMap<String, CancelToken>>,
}

impl SearchCancels {
    /// 新建空登记表。
    pub fn new() -> Self {
        Self::default()
    }

    /// 登记一个请求的取消令牌。
    pub fn register(&self, request_id: &str, token: CancelToken) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.insert(request_id.to_owned(), token);
        }
    }

    /// 请求结束（成功/失败/取消）后注销。
    pub fn unregister(&self, request_id: &str) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.remove(request_id);
        }
    }

    /// 取消一个在途请求；未知 id 返回 `false`（命令层幂等返回 `Ok`）。
    pub fn cancel(&self, request_id: &str) -> bool {
        if let Ok(guard) = self.inner.lock() {
            if let Some(token) = guard.get(request_id) {
                token.cancel();
                return true;
            }
        }
        false
    }
}

/// 注销守卫：请求无论怎么结束都会把登记表里的条目清掉。
struct CancelGuard<'a> {
    registry: &'a SearchCancels,
    request_id: String,
}

impl Drop for CancelGuard<'_> {
    fn drop(&mut self) {
        self.registry.unregister(&self.request_id);
    }
}

/// 检索服务实现。
pub struct SearchServiceImpl<R: MetadataRepo> {
    repo: Arc<R>,
    index: Arc<dyn Bm25Searcher>,
    /// 向量通道：`(searcher, embedder)`，两者都就绪才启用。
    vector: Option<(Arc<dyn VectorSearcher>, Arc<dyn Embedder>)>,
    /// LLM 网关与配置；未挂载时总结模式按契约降级。
    llm: Option<(Arc<dyn LlmGateway>, LlmCfg)>,
    cancels: Option<Arc<SearchCancels>>,
    /// 历史写入端口（W3-B2）：未挂载时不写历史。
    history: Option<Arc<dyn HistoryRecorder>>,
    prompt: PromptBuilderImpl,
}

impl<R: MetadataRepo> SearchServiceImpl<R> {
    /// 构造（BM25-only，W1 入口，保留给测试与降级场景）。
    pub fn new(repo: Arc<R>, index: Arc<dyn Bm25Searcher>) -> Self {
        Self {
            repo,
            index,
            vector: None,
            llm: None,
            cancels: None,
            history: None,
            prompt: PromptBuilderImpl::default(),
        }
    }

    /// 构造并装配向量通道（嵌入器 + 向量检索器）。
    pub fn with_vector(repo: Arc<R>, index: Arc<IndexStore>, embedder: Arc<dyn Embedder>) -> Self {
        let bm25: Arc<dyn Bm25Searcher> = index.clone();
        let vectors: Arc<dyn VectorSearcher> = index;
        Self {
            repo,
            index: bm25,
            vector: Some((vectors, embedder)),
            llm: None,
            cancels: None,
            history: None,
            prompt: PromptBuilderImpl::default(),
        }
    }

    /// 挂上 LLM 网关与配置：`summarize` 走真实补全；未挂载时按契约降级。
    pub fn with_llm(mut self, gateway: Arc<dyn LlmGateway>, cfg: LlmCfg) -> Self {
        self.llm = Some((gateway, cfg));
        self
    }

    /// 挂上在途请求登记表（由命令层共享同一个实例）。
    pub fn with_cancels(mut self, cancels: Arc<SearchCancels>) -> Self {
        self.cancels = Some(cancels);
        self
    }

    /// 挂上历史写入端口（W3-B2）：检索成功后写一条历史，失败只记错误码、不影响结果。
    pub fn with_history(mut self, history: Arc<dyn HistoryRecorder>) -> Self {
        self.history = Some(history);
        self
    }

    /// 检索成功后写历史（失败不影响返回：只记录错误码，不打正文/查询）。
    async fn record_history(
        &self,
        req: &SearchRequest,
        result: &SearchResult,
        mode: SearchMode,
        degraded: bool,
        snapshots: HistorySnapshots<'_>,
    ) {
        let Some(recorder) = self.history.as_ref() else {
            return;
        };
        let record = build_history_record(req, result, mode, degraded, snapshots);
        if let Err(error) = recorder.record(record).await {
            eprintln!("[search] history record failed: {}", error.code.as_str());
        }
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
        if let HybridSpec::Hybrid { weights, rrf_k } = &req.hybrid {
            let sum = weights.bm25 + weights.vector;
            if weights.bm25 < 0.0 || weights.vector < 0.0 || (sum - 1.0).abs() > WEIGHT_TOLERANCE {
                return Err(invalid("hybrid weights must be >= 0 and sum to 1"));
            }
            if !(10..=200).contains(rrf_k) {
                return Err(invalid("rrf_k must be within 10..=200"));
            }
        }
        Ok(())
    }

    /// 向量通道是否完整（嵌入器 + 检索器）。
    pub fn has_vector_channel(&self) -> bool {
        self.vector.is_some()
    }

    /// BM25 召回（W3-B5 起不再做小词表查询扩展：语义召回由真实多语种嵌入模型承担）。
    ///
    /// W4-B2：带过滤时 `file_types`/`rel_path_prefix` 下推到 Tantivy，
    /// `chunk_types`/`mtime_after` 在融合前按元数据库补齐；分批放大候选直到凑够 `limit` 条。
    fn bm25_hits(
        &self,
        kb_id: &str,
        query: &str,
        limit: u32,
        filters: Option<&SearchFilters>,
    ) -> AppResult<Vec<Bm25Hit>> {
        if !has_active_filters(filters) {
            return self
                .index
                .search_bm25_hits_filtered(kb_id, query, limit, filters);
        }
        let filters = filters.expect("active filters");
        let mut fetch = limit.max(1);
        loop {
            let raw = self
                .index
                .search_bm25_hits_filtered(kb_id, query, fetch, Some(filters))?;
            let exhausted = raw.len() < fetch as usize;
            let mut kept = Vec::with_capacity(limit as usize);
            for hit in raw {
                if self.passes_filters_full(
                    kb_id,
                    &hit.chunk_id,
                    &hit.rel_path,
                    hit.file_type,
                    filters,
                )? {
                    kept.push(hit);
                    if kept.len() >= limit as usize {
                        break;
                    }
                }
            }
            if kept.len() >= limit as usize || exhausted || fetch >= MAX_FILTER_FETCH {
                return Ok(kept);
            }
            fetch = (fetch.saturating_mul(2)).min(MAX_FILTER_FETCH);
        }
    }

    async fn vector_hits(
        &self,
        kb_id: &str,
        query: &str,
        limit: u32,
        filters: Option<&SearchFilters>,
    ) -> AppResult<Vec<VectorHit>> {
        let Some((searcher, embedder)) = self.vector.as_ref() else {
            return Err(AppError::new(
                ErrorCode::IndexUnavailable,
                "embedding model or vector channel is not available",
            ));
        };
        let text_vector = embedder.embed_query(query).await?;
        if text_vector.is_empty() {
            return Err(AppError::new(
                ErrorCode::IndexUnavailable,
                "embedding model returned an empty query vector",
            ));
        }
        // 图片通道：装配了视觉塔且库内确实有图片块时，才用多语种 CLIP 文本塔生成查询向量
        // （512 维），与文本向量各自检索同名向量后按秩融合（W5-B1：纯文本库跳过 CLIP 查询
        // 推理，显著降低 P-01/P-04 热路径延迟；无图片块时该通道不可能有命中）。
        // W6 修复：过滤条件不允许 image 块时（例如 UI 的“文本”筛选）不走向量图片通道——
        // 既避免无关的抽取图/独立图混入文本结果，也避免为此加载 CLIP 图片塔。
        let image_chunks_allowed = filters
            .map(|f| f.chunk_types.is_empty() || f.chunk_types.contains(&ChunkType::Image))
            .unwrap_or(true);
        let want_image_channel = embedder.supports_images()
            && image_chunks_allowed
            && self.repo.has_image_chunks(kb_id)?;
        let image_vector = if want_image_channel {
            let vector = embedder.embed_image_query(query).await?;
            if vector.is_empty() {
                return Err(AppError::new(
                    ErrorCode::IndexUnavailable,
                    "image embedding model returned an empty query vector",
                ));
            }
            Some(vector)
        } else {
            None
        };
        let active = has_active_filters(filters);
        let mut fetch = limit.max(1);
        loop {
            let text_query = VectorQuery {
                vector: text_vector.clone(),
                top_k: fetch,
                filters: filters.cloned(),
            };
            let text_hits = searcher.search_vector_hits(kb_id, &text_query)?;
            let image_query = image_vector.as_ref().map(|vector| VectorQuery {
                vector: vector.clone(),
                top_k: fetch,
                filters: filters.cloned(),
            });
            let image_hits = match image_query.as_ref() {
                Some(q) => searcher.search_image_vector_hits(kb_id, q)?,
                None => Vec::new(),
            };
            let text_exhausted = text_hits.len() < fetch as usize;
            let image_exhausted = image_vector.is_none() || image_hits.len() < fetch as usize;
            let merged = merge_vector_hits(text_hits, image_hits);
            if !active {
                return Ok(merged.into_iter().take(limit as usize).collect());
            }
            let filters = filters.expect("active filters");
            let mut kept = Vec::with_capacity(limit as usize);
            for hit in merged {
                if self.passes_filters_full(
                    kb_id,
                    &hit.chunk_id,
                    &hit.rel_path,
                    hit.file_type,
                    filters,
                )? {
                    kept.push(hit);
                    if kept.len() >= limit as usize {
                        break;
                    }
                }
            }
            if kept.len() >= limit as usize
                || (text_exhausted && image_exhausted)
                || fetch >= MAX_FILTER_FETCH
            {
                return Ok(kept);
            }
            fetch = (fetch.saturating_mul(2)).min(MAX_FILTER_FETCH);
        }
    }

    /// 融合前补过滤：块类型（Tantivy/Qdrant 未下推）与 `mtime_after`（元数据库权威）。
    fn passes_filters_full(
        &self,
        kb_id: &str,
        chunk_id: &str,
        rel_path: &str,
        file_type: FileKind,
        filters: &SearchFilters,
    ) -> AppResult<bool> {
        if !filters.file_types.is_empty() && !filters.file_types.contains(&file_type) {
            return Ok(false);
        }
        if let Some(prefix) = filters
            .rel_path_prefix
            .as_deref()
            .map(str::trim)
            .filter(|prefix| !prefix.is_empty())
        {
            if !rel_path.starts_with(prefix) {
                return Ok(false);
            }
        }
        let Some(chunk) = self.repo.chunk_get(kb_id, chunk_id)? else {
            return Ok(false);
        };
        if !filters.chunk_types.is_empty() && !filters.chunk_types.contains(&chunk.chunk_type) {
            return Ok(false);
        }
        if let Some(after) = filters.mtime_after.as_deref() {
            let Some(after_ms) = from_rfc3339_ms(after) else {
                return Err(invalid(
                    "filters.mtime_after is not a valid RFC 3339 timestamp",
                ));
            };
            let Some(file) = self.repo.file_get(kb_id, rel_path)? else {
                return Ok(false);
            };
            let Some(mtime_ms) = from_rfc3339_ms(&file.mtime) else {
                return Ok(false);
            };
            if mtime_ms < after_ms {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

/// 一条候选（融合前的中间态）。
struct Candidate {
    chunk_id: String,
    bm25: Option<Bm25Hit>,
    vector: Option<VectorHit>,
    score: f32,
}

#[async_trait]
impl<R: MetadataRepo> Retriever for SearchServiceImpl<R> {
    async fn retrieve(&self, req: &SearchRequest) -> AppResult<SearchResult> {
        let started = Instant::now();
        self.validate(req)?;

        let mut warnings = Vec::new();

        // 1) 决定通道。单路也取 top50 候选：过滤在融合之后做（W2 后过滤），
        //    只取 top_k 条再过滤会在有 filters 时静默少返回（§7.3 两路各 top50）。
        //    Hybrid 权重为 0 的通道不调用，也不因它不可用而标降级。
        let (bm25_limit, vector_limit, want_bm25, want_vector, hybrid_params) = match &req.hybrid {
            HybridSpec::Bm25Only => (CANDIDATE_LIMIT, 0, true, false, None),
            HybridSpec::VectorOnly => (0, CANDIDATE_LIMIT, false, true, None),
            HybridSpec::Hybrid { weights, rrf_k } => (
                CANDIDATE_LIMIT,
                CANDIDATE_LIMIT,
                weights.bm25 > 0.0,
                weights.vector > 0.0,
                Some((weights.bm25, weights.vector, *rrf_k)),
            ),
        };

        // 2) 两路候选（W5-B1：先发起向量查询的嵌入，让并发检索的查询在同一批里合批推理，
        //    再做同步的 BM25/Tantivy 检索；总延迟不变，5 标签并发的嵌入不再错峰多次推理）。
        let vector_result: Option<AppResult<Vec<VectorHit>>> = if want_vector {
            Some(
                self.vector_hits(
                    &req.kb_id,
                    req.query.trim(),
                    vector_limit.max(1),
                    req.filters.as_ref(),
                )
                .await,
            )
        } else {
            None
        };
        // W6：中文↔英文术语/人名别名扩展只用于 BM25（向量仍用原查询，避免稀释语义向量）。
        let bm25_query = crate::glossary::expand_bilingual_query(req.query.trim());
        let bm25_result: Option<AppResult<Vec<Bm25Hit>>> = if want_bm25 {
            Some(self.bm25_hits(
                &req.kb_id,
                &bm25_query,
                bm25_limit.max(1),
                req.filters.as_ref(),
            ))
        } else {
            None
        };

        // 3) 单路模式：错误直接抛
        match &req.hybrid {
            HybridSpec::Bm25Only => {
                let hits = bm25_result.ok_or_else(|| invalid("missing bm25 result"))??;
                let count = hits.len() as u32;
                let candidates = fuse_single_bm25(hits);
                return self.build_result(req, candidates, count, 0, false, warnings, started);
            }
            HybridSpec::VectorOnly => {
                let hits = vector_result.ok_or_else(|| invalid("missing vector result"))??;
                let count = hits.len() as u32;
                let candidates = fuse_single_vector(hits);
                return self.build_result(req, candidates, 0, count, false, warnings, started);
            }
            HybridSpec::Hybrid { .. } => {}
        }

        // 4) Hybrid：两路取结果并做降级判断
        let (w_bm25, w_vector, rrf_k) = hybrid_params.unwrap_or((0.5, 0.5, 60));
        let bm25_hits = match bm25_result {
            Some(Ok(hits)) => Some(hits),
            Some(Err(error)) => {
                warnings.push(SearchWarning {
                    code: "BM25_CHANNEL_UNAVAILABLE".to_owned(),
                    message: format!("bm25 retrieval failed: {}", error.code.as_str()),
                });
                None
            }
            None => None,
        };
        let vector_hits = match vector_result {
            Some(Ok(hits)) => Some(hits),
            Some(Err(error)) => {
                warnings.push(SearchWarning {
                    code: "VECTOR_CHANNEL_UNAVAILABLE".to_owned(),
                    message: vector_unavailable_reason(&error),
                });
                None
            }
            None => None,
        };

        let bm25_count = bm25_hits.as_ref().map_or(0, |h| h.len() as u32);
        let vector_count = vector_hits.as_ref().map_or(0, |h| h.len() as u32);

        match (bm25_hits, vector_hits) {
            (Some(bm25), Some(vectors)) => {
                let candidates = fuse_rrf(bm25, vectors, w_bm25, w_vector, rrf_k);
                self.build_result(
                    req,
                    candidates,
                    bm25_count,
                    vector_count,
                    false,
                    warnings,
                    started,
                )
            }
            (Some(bm25), None) => {
                // 只有「本该走向量」时才叫降级；权重为 0 时不走向量是预期，不标 degraded。
                let degraded = w_vector > 0.0;
                let candidates = fuse_single_bm25(bm25);
                self.build_result(req, candidates, bm25_count, 0, degraded, warnings, started)
            }
            (None, Some(vectors)) => {
                let degraded = w_bm25 > 0.0;
                let candidates = fuse_single_vector(vectors);
                self.build_result(
                    req,
                    candidates,
                    0,
                    vector_count,
                    degraded,
                    warnings,
                    started,
                )
            }
            (None, None) => Err(AppError::new(
                ErrorCode::IndexUnavailable,
                "both bm25 and vector retrieval channels are unavailable",
            )),
        }
    }
}

/// 是否存在任何生效的过滤条件（空 vec / null / 空串都视为未设置）。
fn has_active_filters(filters: Option<&SearchFilters>) -> bool {
    let Some(filters) = filters else {
        return false;
    };
    !filters.file_types.is_empty()
        || !filters.chunk_types.is_empty()
        || filters
            .rel_path_prefix
            .as_deref()
            .map(str::trim)
            .map(|prefix| !prefix.is_empty())
            .unwrap_or(false)
        || filters.mtime_after.is_some()
}

/// 文本向量与图片向量两路命中按秩融合（各自空间分数不可直接比较，用 RRF 秩合并）。
fn merge_vector_hits(text_hits: Vec<VectorHit>, image_hits: Vec<VectorHit>) -> Vec<VectorHit> {
    if image_hits.is_empty() {
        return text_hits;
    }
    if text_hits.is_empty() {
        return image_hits;
    }
    const K: f32 = 60.0;
    let mut merged: Vec<(f32, VectorHit)> = Vec::with_capacity(text_hits.len() + image_hits.len());
    for (rank, hit) in text_hits.into_iter().enumerate() {
        merged.push((1.0 / (K + rank as f32 + 1.0), hit));
    }
    for (rank, hit) in image_hits.into_iter().enumerate() {
        let weight = 1.0 / (K + rank as f32 + 1.0);
        if let Some(existing) = merged
            .iter_mut()
            .find(|(_, item)| item.chunk_id == hit.chunk_id)
        {
            existing.0 += weight;
        } else {
            merged.push((weight, hit));
        }
    }
    merged.sort_by(|(left_score, left), (right_score, right)| {
        right_score
            .total_cmp(left_score)
            .then_with(|| left.chunk_id.cmp(&right.chunk_id))
    });
    merged.into_iter().map(|(_, hit)| hit).collect()
}

fn vector_unavailable_reason(error: &AppError) -> String {
    match error.code {
        ErrorCode::ModelNotReady => "embedding model is not ready; falling back to BM25".to_owned(),
        ErrorCode::IndexUnavailable => {
            "vector channel is unavailable; falling back to BM25".to_owned()
        }
        _ => format!("vector retrieval failed: {}", error.code.as_str()),
    }
}

fn fuse_single_bm25(hits: Vec<Bm25Hit>) -> Vec<Candidate> {
    hits.into_iter()
        .map(|hit| Candidate {
            score: hit.score,
            chunk_id: hit.chunk_id.clone(),
            bm25: Some(hit),
            vector: None,
        })
        .collect()
}

fn fuse_single_vector(hits: Vec<VectorHit>) -> Vec<Candidate> {
    hits.into_iter()
        .map(|hit| Candidate {
            score: hit.score,
            chunk_id: hit.chunk_id.clone(),
            bm25: None,
            vector: Some(hit),
        })
        .collect()
}

/// 加权 RRF：`score = w_bm25/(k + rank_bm25) + w_vector/(k + rank_vector)`，rank 从 1 开始。
fn fuse_rrf(
    bm25_hits: Vec<Bm25Hit>,
    vector_hits: Vec<VectorHit>,
    w_bm25: f32,
    w_vector: f32,
    rrf_k: u32,
) -> Vec<Candidate> {
    let k = rrf_k as f32;
    let mut merged: HashMap<String, Candidate> = HashMap::new();

    for (rank, hit) in bm25_hits.into_iter().enumerate() {
        let contribution = w_bm25 / (k + (rank as f32 + 1.0));
        let chunk_id = hit.chunk_id.clone();
        match merged.entry(chunk_id) {
            std::collections::hash_map::Entry::Occupied(mut entry) => {
                entry.get_mut().bm25 = Some(hit);
                entry.get_mut().score += contribution;
            }
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(Candidate {
                    chunk_id: hit.chunk_id.clone(),
                    bm25: Some(hit),
                    vector: None,
                    score: contribution,
                });
            }
        }
    }
    for (rank, hit) in vector_hits.into_iter().enumerate() {
        let contribution = w_vector / (k + (rank as f32 + 1.0));
        let chunk_id = hit.chunk_id.clone();
        match merged.entry(chunk_id) {
            std::collections::hash_map::Entry::Occupied(mut entry) => {
                entry.get_mut().vector = Some(hit);
                entry.get_mut().score += contribution;
            }
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(Candidate {
                    chunk_id: hit.chunk_id.clone(),
                    bm25: None,
                    vector: Some(hit),
                    score: contribution,
                });
            }
        }
    }

    let mut candidates: Vec<Candidate> = merged.into_values().collect();
    candidates.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.chunk_id.cmp(&b.chunk_id))
    });
    candidates
}

impl<R: MetadataRepo> SearchServiceImpl<R> {
    #[allow(clippy::too_many_arguments)]
    fn build_result(
        &self,
        req: &SearchRequest,
        candidates: Vec<Candidate>,
        bm25_candidates: u32,
        vector_candidates: u32,
        degraded: bool,
        warnings: Vec<SearchWarning>,
        started: Instant,
    ) -> AppResult<SearchResult> {
        let top_k = req.top_k as usize;
        // W5-B1：候选块的元数据一次批量查询取回（替代逐个 `chunk_get`），并发检索时显著
        // 减少 SQLite 锁竞争。
        let candidate_ids: Vec<String> = candidates.iter().map(|c| c.chunk_id.clone()).collect();
        let mut chunks_by_id: HashMap<String, DocumentChunk> = self
            .repo
            .chunk_get_many(&req.kb_id, &candidate_ids)?
            .into_iter()
            .map(|chunk| (chunk.chunk_id.clone(), chunk))
            .collect();
        let mut hits: Vec<SearchHit> = Vec::with_capacity(top_k);
        for candidate in candidates {
            if hits.len() >= top_k {
                break;
            }
            // 索引可能比元数据库新/旧：拿不到块的命中直接跳过，避免返回空预览的假命中。
            let Some(chunk) = chunks_by_id.remove(&candidate.chunk_id) else {
                continue;
            };
            let (rel_path, file_type) = match (candidate.bm25.as_ref(), candidate.vector.as_ref()) {
                (Some(hit), _) => (hit.rel_path.clone(), hit.file_type),
                (None, Some(hit)) => (hit.rel_path.clone(), hit.file_type),
                (None, None) => continue,
            };
            // 独立图片块的 content/source_location.file 都是其 rel_path。历史版本改名时只更新了
            // file_node/索引，导致旧库中这两个字段仍是旧名；此处按权威 rel_path 纠正（抽取图的
            // assets/... 定位保持不变，历史快照仍不改写）。
            let stale_standalone_image = chunk.chunk_type == ChunkType::Image
                && matches!(&chunk.source_location,
                    SourceLocation::Image { file } if !file.starts_with("assets/") && (file != &rel_path || chunk.content != rel_path));
            let (preview_content, source_location) = if stale_standalone_image {
                (
                    rel_path.clone(),
                    SourceLocation::Image {
                        file: rel_path.clone(),
                    },
                )
            } else {
                (chunk.content.clone(), chunk.source_location.clone())
            };
            let (preview, preview_truncated) =
                build_preview(&preview_content, &req.options, &req.query);
            let mut hit = SearchHit {
                chunk_id: candidate.chunk_id,
                file_id: chunk.file_id.clone(),
                rel_path,
                file_type,
                // 定位符以元数据库为权威（索引里的可能是旧值）。
                source_location,
                highlight_ranges: highlight_ranges(&preview, &req.query),
                preview,
                preview_truncated,
                score: candidate.score,
                // rank 在过滤之后再定，保证 0-based 连续（契约 §2.7）。
                rank: 0,
                retriever_scores: RetrieverScores {
                    bm25: candidate.bm25.as_ref().map(|h| h.score),
                    vector: candidate.vector.as_ref().map(|h| h.score),
                },
                chunk_type: chunk.chunk_type,
            };
            if !passes_filters(&hit, req.filters.as_ref()) {
                continue;
            }
            hit.rank = hits.len() as u32;
            hits.push(hit);
        }

        let meta = self.repo.kb_meta_get(&req.kb_id)?;
        let Some(meta) = meta else {
            // 契约 §1：`kb_id` 未注册 → `KB_NOT_FOUND`；不能拿 0 当「未知」糊过去。
            return Err(AppError::new(
                ErrorCode::KbNotFound,
                "knowledge base is not registered",
            ));
        };

        Ok(SearchResult {
            request_id: req.request_id.clone(),
            kb_id: req.kb_id.clone(),
            mode: req.mode,
            query: req.query.clone(),
            retrieval: RetrievalStats {
                bm25_candidates,
                vector_candidates,
                fused: hits.len() as u32,
                degraded,
            },
            hits,
            elapsed_ms: started.elapsed().as_millis() as u64,
            index_version: meta.index_version,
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
        let _guard = self.cancels.as_ref().map(|registry| {
            registry.register(&req.request_id, cancel.clone());
            CancelGuard {
                registry: registry.as_ref(),
                request_id: req.request_id.clone(),
            }
        });
        let result = self.retrieve(&req).await?;
        if cancel.is_cancelled() {
            return Err(cancelled());
        }
        self.record_history(
            &req,
            &result,
            SearchMode::Minimal,
            result.retrieval.degraded,
            HistorySnapshots::default(),
        )
        .await;
        Ok(result)
    }

    async fn summarize(
        &self,
        req: SearchRequest,
        cancel: CancelToken,
    ) -> AppResult<SummaryResponse> {
        if cancel.is_cancelled() {
            return Err(cancelled());
        }
        if !matches!(req.mode, SearchMode::Summary) {
            return Err(invalid("search_summary requires mode=summary"));
        }
        // 与 `search` 一致登记取消令牌：`search_cancel` 才能取消在途的总结请求（W3 接 LLM 后尤为需要）。
        let _guard = self.cancels.as_ref().map(|registry| {
            registry.register(&req.request_id, cancel.clone());
            CancelGuard {
                registry: registry.as_ref(),
                request_id: req.request_id.clone(),
            }
        });
        let started = Instant::now();
        // 提示词构造需要较完整的正文：摘要/测试模式强制带上预览并把上限拉满。
        let mut prompt_req = req.clone();
        prompt_req.options = SearchOptions {
            include_preview: true,
            preview_chars: MAX_PREVIEW_CHARS,
        };
        let result = self.retrieve(&prompt_req).await?;
        if cancel.is_cancelled() {
            return Err(cancelled());
        }
        let package = self.prompt.build(&result, SearchMode::Summary)?;
        let elapsed = || started.elapsed().as_millis() as u64;
        let Some((gateway, cfg)) = self.llm.as_ref() else {
            // 契约降级：未配置 LLM 网关 → 拼接上下文 + `LLM_NOT_CONFIGURED`。
            let summary = degraded_summary(&result, elapsed());
            self.record_history(
                &req,
                &result,
                SearchMode::Summary,
                true,
                HistorySnapshots {
                    summary_answer: Some(&summary.answer),
                    summary: Some(&summary),
                    prompt: None,
                },
            )
            .await;
            return Ok(summary);
        };
        if cancel.is_cancelled() {
            return Err(cancelled());
        }
        // `rendered_prompt` 首部就是 instructions；系统消息已带 instructions，用户消息去掉重复段。
        let user_prompt = package
            .rendered_prompt
            .strip_prefix(&package.instructions)
            .unwrap_or(&package.rendered_prompt)
            .trim_start()
            .to_owned();
        let request = LlmRequest {
            model: cfg.model.clone(),
            messages: vec![
                LlmMessage {
                    role: LlmRole::System,
                    content: package.instructions.clone(),
                },
                LlmMessage {
                    role: LlmRole::User,
                    content: user_prompt,
                },
            ],
            temperature: SUMMARY_TEMPERATURE,
            max_tokens: cfg.max_tokens,
            stream: false,
            timeout_ms: cfg.timeout_ms,
        };
        let response = match gateway.complete(request).await {
            Ok(response) => response,
            Err(error) => {
                // 契约降级：调用失败 → 拼接上下文，错误码进 warnings（不含密钥/正文）。
                let mut degraded = degraded_summary(&result, elapsed());
                degraded.degrade_reason = Some(format!(
                    "LLM 调用失败（{}），已降级为拼接上下文",
                    error.code.as_str()
                ));
                degraded.warnings = vec![SearchWarning {
                    code: "LLM_CALL_FAILED".to_owned(),
                    message: format!("llm call failed: {}", error.code.as_str()),
                }];
                self.record_history(
                    &req,
                    &result,
                    SearchMode::Summary,
                    true,
                    HistorySnapshots {
                        summary_answer: Some(&degraded.answer),
                        summary: Some(&degraded),
                        prompt: None,
                    },
                )
                .await;
                return Ok(degraded);
            }
        };
        if cancel.is_cancelled() {
            return Err(cancelled());
        }
        match summary_from_answer(&result, &package, cfg, response, elapsed()) {
            Some(summary) => {
                self.record_history(
                    &req,
                    &result,
                    SearchMode::Summary,
                    summary.degraded,
                    HistorySnapshots {
                        summary_answer: Some(&summary.answer),
                        summary: Some(&summary),
                        prompt: None,
                    },
                )
                .await;
                Ok(summary)
            }
            None => {
                let mut degraded = degraded_summary(&result, elapsed());
                degraded.degrade_reason =
                    Some("LLM 回答的 [n] 引用缺失或越界，已降级为拼接上下文".to_owned());
                degraded.warnings = vec![SearchWarning {
                    code: "LLM_CITATIONS_INVALID".to_owned(),
                    message: "llm answer has missing or out-of-range [n] citations; returned concatenated context"
                        .to_owned(),
                }];
                self.record_history(
                    &req,
                    &result,
                    SearchMode::Summary,
                    true,
                    HistorySnapshots {
                        summary_answer: Some(&degraded.answer),
                        summary: Some(&degraded),
                        prompt: None,
                    },
                )
                .await;
                Ok(degraded)
            }
        }
    }

    async fn build_prompt(&self, req: SearchRequest) -> AppResult<PromptPackage> {
        if !matches!(req.mode, SearchMode::Test) {
            return Err(invalid("search_test requires mode=test"));
        }
        // `build_prompt` 的 trait 签名没有 `cancel` 入参，这里自建令牌并登记，
        // 让 `search_cancel` 也能取消在途的测试模式请求。
        let cancel = CancelToken::new();
        let _guard = self.cancels.as_ref().map(|registry| {
            registry.register(&req.request_id, cancel.clone());
            CancelGuard {
                registry: registry.as_ref(),
                request_id: req.request_id.clone(),
            }
        });
        let mut prompt_req = req.clone();
        prompt_req.options = SearchOptions {
            include_preview: true,
            preview_chars: MAX_PREVIEW_CHARS,
        };
        let result = self.retrieve(&prompt_req).await?;
        if cancel.is_cancelled() {
            return Err(cancelled());
        }
        let package = self.prompt.build(&result, SearchMode::Test)?;
        self.record_history(
            &req,
            &result,
            SearchMode::Test,
            result.retrieval.degraded,
            HistorySnapshots {
                summary_answer: None,
                summary: None,
                prompt: Some(&package),
            },
        )
        .await;
        Ok(package)
    }

    async fn cancel(&self, request_id: &str) -> AppResult<()> {
        if let Some(registry) = self.cancels.as_ref() {
            registry.cancel(request_id);
        }
        // 未知/已完成 id 幂等返回 Ok（契约 §3.8）。
        Ok(())
    }
}

/// 总结模式温度（偏低，减少自由发挥）。
const SUMMARY_TEMPERATURE: f32 = 0.2;

/// 从 LLM 回答里解析 `[n]` 引用号（按首次出现顺序去重）。
fn extract_refs(answer: &str) -> Vec<u32> {
    let bytes = answer.as_bytes();
    let mut refs = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'[' {
            let mut end = index + 1;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            if end > index + 1 && end < bytes.len() && bytes[end] == b']' {
                if let Ok(text) = std::str::from_utf8(&bytes[index + 1..end]) {
                    if let Ok(value) = text.parse::<u32>() {
                        if !refs.contains(&value) {
                            refs.push(value);
                        }
                    }
                }
                index = end + 1;
                continue;
            }
        }
        index += 1;
    }
    refs
}

/// 校验 LLM 回答里的 `[n]` 引用并组装 `SummaryResponse`。
///
/// 引用缺失或越界一律返回 `None`（调用方降级为拼接上下文）；`quote` 截断到 200 字（契约 §2.8）。
fn summary_from_answer(
    result: &SearchResult,
    package: &PromptPackage,
    cfg: &LlmCfg,
    response: perknow_contracts::LlmResponse,
    elapsed_ms: u64,
) -> Option<SummaryResponse> {
    let refs = extract_refs(&response.content);
    if refs.is_empty() {
        return None;
    }
    let total_blocks = package.context_blocks.len() as u32;
    let mut citations = Vec::with_capacity(refs.len());
    for ref_no in refs {
        if ref_no == 0 || ref_no > total_blocks {
            return None;
        }
        let block = package
            .context_blocks
            .iter()
            .find(|block| block.ref_no == ref_no)?;
        let chunk_id = package.hit_refs.get((ref_no - 1) as usize)?;
        let hit = result.hits.iter().find(|hit| &hit.chunk_id == chunk_id)?;
        citations.push(Citation {
            ref_no,
            chunk_id: hit.chunk_id.clone(),
            file_id: hit.file_id.clone(),
            rel_path: hit.rel_path.clone(),
            source_location: hit.source_location.clone(),
            quote: Some(block.text.chars().take(200).collect()),
        });
    }
    Some(SummaryResponse {
        request_id: result.request_id.clone(),
        answer: response.content.trim().to_owned(),
        citations,
        degraded: false,
        degrade_reason: None,
        usage: response.usage,
        elapsed_ms,
        model: if response.model.trim().is_empty() {
            cfg.model.clone()
        } else {
            response.model
        },
        warnings: Vec::new(),
    })
}

fn invalid(message: &'static str) -> AppError {
    AppError::new(ErrorCode::SearchInvalidRequest, message)
}

/// 历史快照上限（`data-model.md` §2.13：hits ≤20、preview ≤240 字、result_summary ≤200 字）。
const HISTORY_SNAPSHOT_HITS: usize = 20;
const HISTORY_PREVIEW_CHARS: usize = 240;
const HISTORY_SUMMARY_CHARS: usize = 200;

/// 写历史时附带的模式专属完整快照（0.1.7）。
#[derive(Default)]
struct HistorySnapshots<'a> {
    summary_answer: Option<&'a str>,
    summary: Option<&'a SummaryResponse>,
    prompt: Option<&'a PromptPackage>,
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

/// 由请求 + 检索结果组装历史记录（软引用轻量快照；`alive` 初值 true，读取时按当前块表重算）。
fn build_history_record(
    req: &SearchRequest,
    result: &SearchResult,
    mode: SearchMode,
    degraded: bool,
    snapshots: HistorySnapshots<'_>,
) -> HistoryRecord {
    // 总结模式保存当时答案的纯文本摘要（≤200 字，不存 LLM 全文）；极简/测试模式保存
    // 前三条预览快照的摘要。历史复现直接展示它，不再重新调用检索或 LLM。
    let mut excerpt = match snapshots
        .summary_answer
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        Some(answer) => truncate_chars(answer, HISTORY_SUMMARY_CHARS),
        None => result
            .hits
            .iter()
            .take(3)
            .map(|hit| truncate_chars(hit.preview.trim(), 60))
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join(" / "),
    };
    if excerpt.is_empty() {
        excerpt = format!("{} hits", result.hits.len());
    }
    let hits = result
        .hits
        .iter()
        .take(HISTORY_SNAPSHOT_HITS)
        .map(|hit| HistoryHit {
            chunk_id: hit.chunk_id.clone(),
            file_id: hit.file_id.clone(),
            rel_path: hit.rel_path.clone(),
            file_type: hit.file_type,
            source_location: hit.source_location.clone(),
            preview: truncate_chars(&hit.preview, HISTORY_PREVIEW_CHARS),
            score: hit.score,
            rank: hit.rank,
            alive: true,
        })
        .collect();
    HistoryRecord {
        history_id: new_id(),
        kb_id: req.kb_id.clone(),
        query: req.query.clone(),
        mode,
        hybrid: req.hybrid.clone(),
        top_k: req.top_k,
        result_summary: truncate_chars(&excerpt, HISTORY_SUMMARY_CHARS),
        hit_count: result.hits.len() as u32,
        degraded,
        hits,
        created_at: now_rfc3339_ms(),
        summary: snapshots.summary.cloned(),
        prompt: snapshots.prompt.cloned(),
    }
}

/// 契约要求检索取消返回 `SEARCH_CANCELLED`（不是通用的 `CANCELLED`）。
fn cancelled() -> AppError {
    AppError::new(ErrorCode::SearchCancelled, "search cancelled")
}

/// W2 的过滤器做内存后过滤；`mtime_after` 由调用方收到警告（见 §4.4.2 F6）。
fn passes_filters(hit: &SearchHit, filters: Option<&SearchFilters>) -> bool {
    let Some(filters) = filters else {
        return true;
    };
    if !filters.file_types.is_empty() && !filters.file_types.contains(&hit.file_type) {
        return false;
    }
    if !filters.chunk_types.is_empty() && !filters.chunk_types.contains(&hit.chunk_type) {
        return false;
    }
    if let Some(prefix) = filters.rel_path_prefix.as_deref() {
        if !hit.rel_path.starts_with(prefix) {
            return false;
        }
    }
    true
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
///
/// 只在 `preview` 上按**原串字节边界**扫描，不做整串 `to_lowercase()`：
/// 小写化会让 `K`(U+212A)/`ẞ`(U+1E9E) 变短，拿小写串的偏移去切原串会 panic。
fn highlight_ranges(preview: &str, query: &str) -> Vec<(u32, u32)> {
    if preview.is_empty() {
        return Vec::new();
    }
    let mut needles: Vec<String> = Vec::new();
    let whole = query.trim().to_owned();
    if !whole.is_empty() {
        needles.push(whole);
    }
    for term in query.split_whitespace() {
        if term.chars().count() > 1 && !needles.contains(&term.to_owned()) {
            needles.push(term.to_owned());
        }
    }

    let mut ranges: Vec<(u32, u32)> = Vec::new();
    for needle in needles {
        for (start, end) in find_all_ascii_case_insensitive(preview, &needle) {
            if ranges.len() >= MAX_HIGHLIGHTS {
                break;
            }
            ranges.push((start as u32, end as u32));
        }
    }
    ranges.sort_unstable();
    ranges.dedup();
    ranges.truncate(MAX_HIGHLIGHTS);
    ranges
}

/// 在 `haystack` 上找 `needle` 的所有出现；ASCII 忽略大小写，其余按字节精确匹配。
fn find_all_ascii_case_insensitive(haystack: &str, needle: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    if needle.is_empty() {
        return found;
    }
    let needle_chars: Vec<char> = needle.chars().collect();
    let needle_bytes = needle.len();
    if needle_bytes > haystack.len() {
        return found;
    }

    for (start, _) in haystack.char_indices() {
        let end = start + needle_bytes;
        if end > haystack.len() || !haystack.is_char_boundary(end) {
            continue;
        }
        let candidate = &haystack[start..end];
        if candidate.chars().count() != needle_chars.len() {
            continue;
        }
        if candidate
            .chars()
            .zip(needle_chars.iter())
            .all(|(left, right)| left.eq_ignore_ascii_case(right))
        {
            found.push((start, end));
        }
    }
    found
}
