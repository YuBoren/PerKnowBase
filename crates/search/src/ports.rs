//! 检索服务端口（`contracts/interface-contracts.md` §3.8）。
//!
//! `SearchService` 是 UI 唯一入口；`Retriever` 是纯检索（不写历史、不发事件），
//! 供 `SearchService` 与测试复用。改动签名必须走契约变更（0.1.x）。

use async_trait::async_trait;
use perknow_contracts::{
    AppResult, HistoryRecord, PromptPackage, SearchMode, SearchRequest, SearchResult,
    SummaryResponse,
};
use perknow_core::CancelToken;

/// 检索服务：三模式的编排入口。
#[async_trait]
pub trait SearchService: Send + Sync {
    /// 极简模式：混合检索 → 取预览 → `SearchResult`；不调 LLM。
    /// 成功后异步写历史（失败不影响返回）；取消返回 `SEARCH_CANCELLED`。
    async fn search(&self, req: SearchRequest, cancel: CancelToken) -> AppResult<SearchResult>;
    /// 总结模式：检索 → PromptBuilder → LlmGateway → 校验引用 → `SummaryResponse`。
    /// 未配置/调用失败时降级（`degraded=true` + 拼接上下文），错误进 `warnings`。
    async fn summarize(
        &self,
        req: SearchRequest,
        cancel: CancelToken,
    ) -> AppResult<SummaryResponse>;
    /// 测试模式：检索 → PromptBuilder → `PromptPackage`；**不调 LLM**。
    async fn build_prompt(&self, req: SearchRequest) -> AppResult<PromptPackage>;
    /// 取消进行中的检索请求（幂等）；未知/已完成 id 返回 `Ok`。
    async fn cancel(&self, request_id: &str) -> AppResult<()>;
}

/// 纯检索：BM25 + Vector + RRF，返回带 `index_version` 的结果；不写历史、不发事件。
#[async_trait]
pub trait Retriever: Send + Sync {
    /// 执行一次检索。
    async fn retrieve(&self, req: &SearchRequest) -> AppResult<SearchResult>;
}

/// 提示词构造：纯函数——按 `mode` 拼上下文与指令；超预算时截断并置 `truncated=true`；
/// 不调 LLM、不读写库。
pub trait PromptBuilder: Send + Sync {
    /// 由检索结果构造 `PromptPackage`。
    fn build(&self, r: &SearchResult, mode: SearchMode) -> AppResult<PromptPackage>;
}

/// 历史写入端口：检索成功后由 `SearchService` 调用。
///
/// 依赖矩阵（`architecture-boundaries.md` §2）里 `search` 不依赖 `history`、`history` 也不依赖
/// `search`，因此在这里定一个由外壳（`apps/desktop`）适配到 `HistoryService` 的端口；
/// 写入失败不影响检索结果（调用方只记一条不含正文的错误码日志）。
#[async_trait]
pub trait HistoryRecorder: Send + Sync {
    /// 写一条检索历史（含轻量命中快照）。
    async fn record(&self, record: HistoryRecord) -> AppResult<()>;
}
