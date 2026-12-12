//! 索引服务端口（`contracts/interface-contracts.md` §3.7）。
//!
//! 唯一索引出口：C 的增量同步、A 的建库/融合、B 的检索都只通过本 trait 触碰
//! Qdrant/Tantivy（BAN-04）。签名逐字对齐契约，改动必须走契约变更。

use std::path::Path;

use async_trait::async_trait;
use perknow_contracts::{
    AppResult, Bm25Query, IndexHealth, IndexItem, PathUpdate, ScoredChunk, VectorCfg, VectorQuery,
};

/// 索引服务（Qdrant + Tantivy 双写）。
#[async_trait]
pub trait IndexService: Send + Sync {
    /// 幂等：collection 已存在且配置一致则 no-op；不存在则创建；维度/模型不一致 → `INDEX_VERSION_MISMATCH`。
    async fn ensure_collection(&self, kb_id: &str, cfg: &VectorCfg) -> AppResult<()>;
    /// 批量双写：先 Qdrant upsert，再 Tantivy commit；按 `chunk_id` 幂等；空切片 no-op。
    /// 任一失败 → 标 `index_status=stale` 并返回 `INDEX_UNAVAILABLE`（可重试），不得只写一半报成功。
    async fn upsert(&self, kb_id: &str, items: &[IndexItem]) -> AppResult<()>;
    /// 按 `chunk_id` 删除；不存在的 id 忽略；幂等。
    async fn delete(&self, kb_id: &str, chunk_ids: &[String]) -> AppResult<()>;
    /// 移动：批量更新 payload，并对 Tantivy 执行 delete+add（`content` 由调用方从 `chunk.content` 取）；幂等。
    async fn update_path(&self, kb_id: &str, items: &[PathUpdate]) -> AppResult<()>;
    /// 只读向量检索：返回按分数降序的 `ScoredChunk`（不含预览）；`top_k` 由调用方裁剪。
    async fn search_vector(&self, kb_id: &str, q: &VectorQuery) -> AppResult<Vec<ScoredChunk>>;
    /// 只读 BM25 检索：语料必须来自 `chunk.content`；返回按分数降序的 `ScoredChunk`（不含预览）。
    async fn search_bm25(&self, kb_id: &str, q: &Bm25Query) -> AppResult<Vec<ScoredChunk>>;
    /// 导出 collection 快照到 `out`；不改动现有索引。
    async fn snapshot(&self, kb_id: &str, out: &Path) -> AppResult<()>;
    /// 从快照恢复：调用方保证无并发写；失败后索引标记 `stale`，由上层决定重建。
    async fn restore(&self, kb_id: &str, snapshot: &Path) -> AppResult<()>;
    /// 只读健康检查：Qdrant/Tantivy 可用性与 collection 状态。
    async fn health(&self) -> AppResult<IndexHealth>;
}
