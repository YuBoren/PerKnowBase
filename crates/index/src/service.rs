//! `IndexService` 实现：Tantivy（BM25）+ Qdrant（向量）双通道。
//!
//! W2 行为：
//! - `ensure_collection`：建 Tantivy 目录；配了 Qdrant 时启动进程并建/校验 collection。
//! - `upsert`：批内全部带向量 → 先 Qdrant 再 Tantivy（双写）；全部为空向量 → 只写 Tantivy
//!   （BM25-only 降级）；混着来 → `INDEX_UNAVAILABLE`（不允许半写）。
//! - `search_vector`：Qdrant REST `points/search`。
//! - `delete` / `update_path`：两路同步（Qdrant 不存在时为 no-op）。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use perknow_contracts::{
    AppError, AppResult, Bm25Query, ErrorCode, IndexHealth, IndexItem, PathUpdate, Retriever,
    ScoredChunk, VectorCfg, VectorQuery,
};

use crate::bm25::TantivyIndex;
use crate::model::{Bm25Hit, VectorHit};
use crate::ports::IndexService;
use crate::proc::QdrantProcess;
use crate::qdrant;

/// 富 BM25 命中端口：给 `perknow-search` 用，多带 `rel_path`/`file_type`/`source_location`。
///
/// 契约里的 `IndexService::search_bm25` 仍只回 `ScoredChunk`（三条字段），
/// 该端口是同一份索引数据的高信息量视图，不改变契约语义。
pub trait Bm25Searcher: Send + Sync {
    /// 按查询串检索，返回按分数降序的命中（含路径与定位符）。
    fn search_bm25_hits(&self, kb_id: &str, query: &str, limit: u32) -> AppResult<Vec<Bm25Hit>>;
}

/// 富向量命中端口：与 `Bm25Searcher` 对称，供 RRF 融合时复用路径/定位符。
pub trait VectorSearcher: Send + Sync {
    /// 向量检索；返回带 payload 元信息的命中（按分数降序）。
    fn search_vector_hits(&self, kb_id: &str, q: &VectorQuery) -> AppResult<Vec<VectorHit>>;
}

/// 索引门面：Tantivy（必需）+ Qdrant（可选）。
pub struct IndexStore {
    tantivy: TantivyIndex,
    qdrant: Option<QdrantProcess>,
}

impl IndexStore {
    /// W1 生产装配（BM25-only）：索引落 `<app_data>/tantivy`，不启用 Qdrant。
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

    /// 仅当 Qdrant 二进制已安装（`<app_data>/qdrant/bin/qdrant(.exe)`）才启用向量通道，
    /// 否则退回 BM25-only —— 这是「向量引擎不可用」时的明确降级。
    pub fn with_qdrant_if_installed(app_data: &Path) -> Self {
        let process = QdrantProcess::new(app_data);
        if process.binary_path().is_file() {
            Self::with_qdrant(app_data)
        } else {
            Self::new(app_data)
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

    /// 向量通道是否启用。
    pub fn has_vector_channel(&self) -> bool {
        self.qdrant.is_some()
    }

    /// 启动 Qdrant 并返回端口（W2 装配后由 `apps/desktop` 在启动期调用）。
    pub fn ensure_qdrant(&self) -> AppResult<Option<u16>> {
        match self.qdrant.as_ref() {
            Some(process) => process.ensure_started().map(Some),
            None => Ok(None),
        }
    }

    /// 重建某个知识库的向量集合（W3-B5）：删除旧 collection 再按新配置创建。
    ///
    /// 用于嵌入模型或维度变更后的索引重建；Tantivy 侧不动（调用方随后重写同 id 文档）。
    /// 未启用 Qdrant → `INDEX_UNAVAILABLE`（不静默当成功）。
    pub async fn recreate_collection(&self, kb_id: &str, cfg: &VectorCfg) -> AppResult<()> {
        self.tantivy.ensure(kb_id)?;
        let (port, _) = self.require_qdrant()?;
        let collection = qdrant::collection_name(kb_id);
        qdrant::delete_collection(port, &collection)?;
        let mut fresh = cfg.clone();
        fresh.collection = collection;
        qdrant::ensure_collection(port, &fresh)
    }

    /// 取端口；未启用 → `INDEX_UNAVAILABLE`。
    fn require_qdrant(&self) -> AppResult<(u16, &QdrantProcess)> {
        match self.qdrant.as_ref() {
            Some(process) => process.ensure_started().map(|port| (port, process)),
            None => Err(AppError::new(
                ErrorCode::IndexUnavailable,
                "vector channel is not enabled (BM25-only build)",
            )),
        }
    }
}

impl Bm25Searcher for IndexStore {
    fn search_bm25_hits(&self, kb_id: &str, query: &str, limit: u32) -> AppResult<Vec<Bm25Hit>> {
        self.tantivy.search(kb_id, query, limit)
    }
}

impl VectorSearcher for IndexStore {
    fn search_vector_hits(&self, kb_id: &str, q: &VectorQuery) -> AppResult<Vec<VectorHit>> {
        let (port, _) = self.require_qdrant()?;
        qdrant::search(port, &qdrant::collection_name(kb_id), q)
    }
}

#[async_trait]
impl IndexService for IndexStore {
    async fn ensure_collection(&self, kb_id: &str, cfg: &VectorCfg) -> AppResult<()> {
        self.tantivy.ensure(kb_id)?;
        if let Some(process) = self.qdrant.as_ref() {
            let port = process.ensure_started()?;
            qdrant::ensure_collection(port, cfg)?;
        }
        Ok(())
    }

    async fn upsert(&self, kb_id: &str, items: &[IndexItem]) -> AppResult<()> {
        if items.is_empty() {
            return Ok(());
        }
        let with_vectors = items.iter().filter(|item| !item.vector.is_empty()).count();
        if with_vectors == 0 {
            // 全空向量：BM25-only（嵌入模型不可用时的降级路径，不写 Qdrant）。
            return self.tantivy.upsert(kb_id, items);
        }
        if with_vectors != items.len() {
            return Err(AppError::new(
                ErrorCode::IndexUnavailable,
                "mixed batch: some items have vectors and some do not; refusing to half-write",
            ));
        }
        let (port, _) = self.require_qdrant()?;
        // 双写顺序：先 Qdrant upsert，再 Tantivy commit；任一失败都返回 INDEX_UNAVAILABLE。
        qdrant::upsert_points(port, &qdrant::collection_name(kb_id), items)?;
        self.tantivy.upsert(kb_id, items)?;
        Ok(())
    }

    async fn delete(&self, kb_id: &str, chunk_ids: &[String]) -> AppResult<()> {
        if chunk_ids.is_empty() {
            return Ok(());
        }
        if self.qdrant.is_some() {
            // 双写的另一路：Qdrant 起不来必须报错，不能只删 Tantivy 让两路静默分叉
            // （否则向量侧残留旧点：移动后仍命中旧路径、删除后点数虚高）。
            let (port, _) = self.require_qdrant()?;
            qdrant::delete_points(port, &qdrant::collection_name(kb_id), chunk_ids)?;
        }
        self.tantivy.delete(kb_id, chunk_ids)
    }

    async fn update_path(&self, kb_id: &str, items: &[PathUpdate]) -> AppResult<()> {
        if items.is_empty() {
            return Ok(());
        }
        if self.qdrant.is_some() {
            let (port, _) = self.require_qdrant()?;
            qdrant::update_rel_path(port, &qdrant::collection_name(kb_id), items)?;
        }
        self.tantivy.update_path(kb_id, items)
    }

    async fn search_vector(&self, kb_id: &str, q: &VectorQuery) -> AppResult<Vec<ScoredChunk>> {
        let hits = self.search_vector_hits(kb_id, q)?;
        Ok(qdrant::to_scored(hits))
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
        let (qdrant_ok, collections) = match self.qdrant.as_ref() {
            Some(process) => {
                let ok = process.health();
                let names = process
                    .port()
                    .and_then(|port| qdrant::list_collections(port).ok())
                    .unwrap_or_default();
                (ok, names)
            }
            None => (false, Vec::new()),
        };
        let tantivy_ok = self.tantivy.root().is_dir();
        Ok(IndexHealth {
            qdrant_ok,
            tantivy_ok,
            collections,
            error: None,
        })
    }
}

/// 便于装配层以 trait object 持有（`Arc<dyn IndexService>`）。
pub type SharedIndex = Arc<dyn IndexService>;
