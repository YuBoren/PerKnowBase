//! `IndexService` 实现：W1 落 Tantivy 的 BM25 通道，Qdrant 通道随 W2 的向量索引补齐。
//!
//! W1 的边界（写进本文件是为了让后来者一眼看清缺口，不是为了绕过契约）：
//! - `upsert` 只写 Tantivy；`IndexItem.vector` 非空时按「向量通道尚未接入」处理（W2 补）。
//! - `search_vector` / `snapshot` / `restore` 返回明确错误，不做半成品。
//! - `ensure_collection` 只准备 Tantivy 目录；Qdrant collection 由 W2 的 `ensure_collection` 创建。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use perknow_contracts::{
    AppResult, Bm25Query, ErrorCode, IndexHealth, IndexItem, PathUpdate, Retriever, ScoredChunk,
    VectorCfg, VectorQuery,
};

use crate::bm25::TantivyIndex;
use crate::model::Bm25Hit;
use crate::ports::IndexService;
use crate::proc::QdrantProcess;

/// 富 BM25 命中端口：给 `perknow-search` 用，多带 `rel_path`/`file_type`/`source_location`。
///
/// 契约里的 `IndexService::search_bm25` 仍只回 `ScoredChunk`（三条字段），
/// 该端口是同一份索引数据的高信息量视图，不改变契约语义。
pub trait Bm25Searcher: Send + Sync {
    /// 按查询串检索，返回按分数降序的命中（含路径与定位符）。
    fn search_bm25_hits(&self, kb_id: &str, query: &str, limit: u32) -> AppResult<Vec<Bm25Hit>>;
}

/// 索引门面：Tantivy（必需）+ Qdrant（W2 起启用）。
pub struct IndexStore {
    tantivy: TantivyIndex,
    qdrant: Option<QdrantProcess>,
}

impl IndexStore {
    /// W1 生产装配：索引落 `<app_data>/tantivy`，**不含 Qdrant**（向量通道在 W2 才启用）。
    ///
    /// 这样 `ensure_collection` 的语义是诚实的：W1 它只建 Tantivy，不会假装向量库就绪。
    pub fn new(app_data: &Path) -> Self {
        Self {
            tantivy: TantivyIndex::new(app_data.join("tantivy")),
            qdrant: None,
        }
    }

    /// W2 装配：同时接管 `<app_data>/qdrant` 的进程生命周期。
    pub fn with_qdrant(app_data: &Path) -> Self {
        Self {
            tantivy: TantivyIndex::new(app_data.join("tantivy")),
            qdrant: Some(QdrantProcess::new(app_data)),
        }
    }

    /// 只启用 BM25（单元测试 / 无 Qdrant 二进制的环境）。
    pub fn bm25_only(tantivy_root: impl Into<PathBuf>) -> Self {
        Self {
            tantivy: TantivyIndex::new(tantivy_root),
            qdrant: None,
        }
    }

    /// Tantivy 部分（测试与维护用）。
    pub fn tantivy(&self) -> &TantivyIndex {
        &self.tantivy
    }

    /// Qdrant 进程句柄（未启用返回 `None`）。
    pub fn qdrant(&self) -> Option<&QdrantProcess> {
        self.qdrant.as_ref()
    }

    /// 启动 Qdrant 并返回端口（W2 装配后由 `apps/desktop` 在启动期调用）。
    ///
    /// W1 不调用：`IndexStore::new` 根本没配 Qdrant，避免「进程管理代码从未被生产路径使用」。
    pub fn ensure_qdrant(&self) -> AppResult<Option<u16>> {
        match self.qdrant.as_ref() {
            Some(process) => process.ensure_started().map(Some),
            None => Ok(None),
        }
    }
}

impl Bm25Searcher for IndexStore {
    fn search_bm25_hits(&self, kb_id: &str, query: &str, limit: u32) -> AppResult<Vec<Bm25Hit>> {
        self.tantivy.search(kb_id, query, limit)
    }
}

#[async_trait]
impl IndexService for IndexStore {
    async fn ensure_collection(&self, kb_id: &str, _cfg: &VectorCfg) -> AppResult<()> {
        self.tantivy.ensure(kb_id)?;
        if self.qdrant.is_some() {
            // 显式失败而不是「假装建好」：配了 Qdrant 就意味着调用方期待向量库就绪，
            // 而 collection 创建（含 dim/model 校验）属 W2，见 data-model.md §3.1。
            return Err(perknow_contracts::AppError::new(
                ErrorCode::IndexUnavailable,
                "qdrant collection creation lands in W2; use IndexStore::new (BM25 only) in W1",
            ));
        }
        Ok(())
    }

    async fn upsert(&self, kb_id: &str, items: &[IndexItem]) -> AppResult<()> {
        if items.is_empty() {
            return Ok(());
        }
        // W1 没有向量通道：带向量的批次必须**显式拒收**，不能静默丢弃后报成功
        // （契约 §3.7：任一失败不得只写一半报成功）。
        if items.iter().any(|item| !item.vector.is_empty()) {
            return Err(perknow_contracts::AppError::new(
                ErrorCode::IndexUnavailable,
                "vector payload requires the W2 index channel; W1 only stores BM25",
            ));
        }
        self.tantivy.upsert(kb_id, items)?;
        Ok(())
    }

    async fn delete(&self, kb_id: &str, chunk_ids: &[String]) -> AppResult<()> {
        self.tantivy.delete(kb_id, chunk_ids)
    }

    async fn update_path(&self, kb_id: &str, items: &[PathUpdate]) -> AppResult<()> {
        self.tantivy.update_path(kb_id, items)
    }

    async fn search_vector(&self, _kb_id: &str, _q: &VectorQuery) -> AppResult<Vec<ScoredChunk>> {
        // W2 落地向量通道；W1 明确报错，避免「静默返回空」掩盖问题。
        Err(perknow_contracts::AppError::new(
            ErrorCode::IndexUnavailable,
            "vector search is not available until W2 (BM25 only in W1)",
        ))
    }

    async fn search_bm25(&self, kb_id: &str, q: &Bm25Query) -> AppResult<Vec<ScoredChunk>> {
        let hits = self.tantivy.search(kb_id, &q.query, q.top_k)?;
        Ok(hits
            .into_iter()
            .map(|hit| ScoredChunk {
                chunk_id: hit.chunk_id,
                score: hit.score,
                retriever: Retriever::Bm25,
            })
            .collect())
    }

    async fn snapshot(&self, _kb_id: &str, _out: &Path) -> AppResult<()> {
        Err(perknow_core::not_implemented("index snapshot (W4)"))
    }

    async fn restore(&self, _kb_id: &str, _snapshot: &Path) -> AppResult<()> {
        Err(perknow_core::not_implemented("index restore (W4)"))
    }

    async fn health(&self) -> AppResult<IndexHealth> {
        let qdrant_ok = self.qdrant.as_ref().map(|p| p.health()).unwrap_or(false);
        let tantivy_ok = self.tantivy.root().is_dir();
        Ok(IndexHealth {
            qdrant_ok,
            tantivy_ok,
            collections: Vec::new(),
            error: None,
        })
    }
}

/// 便于装配层以 trait object 持有（`Arc<dyn IndexService>`）。
pub type SharedIndex = Arc<dyn IndexService>;
