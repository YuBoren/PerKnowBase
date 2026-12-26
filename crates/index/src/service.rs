//! `IndexService` 实现：Tantivy（BM25）+ Qdrant（向量）双通道。
//!
//! W2 行为：
//! - `ensure_collection`：建 Tantivy 目录；配了 Qdrant 时启动进程并建/校验 collection。
//! - `upsert`：批内全部带向量 → 先 Qdrant 再 Tantivy（双写）；全部为空向量 → 只写 Tantivy
//!   （BM25-only 降级）；混着来 → `INDEX_UNAVAILABLE`（不允许半写）。
//! - `search_vector`：Qdrant REST `points/search`。
//! - `delete` / `update_path`：两路同步（Qdrant 不存在时为 no-op）。

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use perknow_contracts::{
    AppError, AppResult, Bm25Query, ErrorCode, IndexHealth, IndexItem, PathUpdate, Retriever,
    ScoredChunk, SearchFilters, VectorCfg, VectorQuery,
};

use crate::bm25::TantivyIndex;
use crate::model::{validate_kb_id, Bm25Hit, VectorHit};
use crate::ports::IndexService;
use crate::proc::QdrantProcess;
use crate::qdrant;

/// 快照目录内的 Qdrant collection 快照文件名（`data-model.md` §6 的 `kb/index/qdrant.snapshot`）。
const QDRANT_SNAPSHOT_FILE: &str = "qdrant.snapshot";
/// 下载过程中的临时文件名（校验通过后再原子改名）。
const QDRANT_SNAPSHOT_PART: &str = "qdrant.snapshot.part";
/// 快照目录内的 Tantivy 子目录名（`data-model.md` §6 的 `kb/index/tantivy/`）。
const TANTIVY_SNAPSHOT_DIR: &str = "tantivy";

/// 富 BM25 命中端口：给 `perknow-search` 用，多带 `rel_path`/`file_type`/`source_location`。
///
/// 契约里的 `IndexService::search_bm25` 仍只回 `ScoredChunk`（三条字段），
/// 该端口是同一份索引数据的高信息量视图，不改变契约语义。
pub trait Bm25Searcher: Send + Sync {
    /// 按查询串检索，返回按分数降序的命中（含路径与定位符）。
    fn search_bm25_hits(&self, kb_id: &str, query: &str, limit: u32) -> AppResult<Vec<Bm25Hit>>;
    /// 带过滤条件的检索（W4-B2）：`file_types`/`rel_path_prefix` 下推到 Tantivy；
    /// 默认实现忽略过滤，供测试替身使用。
    fn search_bm25_hits_filtered(
        &self,
        kb_id: &str,
        query: &str,
        limit: u32,
        _filters: Option<&SearchFilters>,
    ) -> AppResult<Vec<Bm25Hit>> {
        self.search_bm25_hits(kb_id, query, limit)
    }
}

/// 富向量命中端口：与 `Bm25Searcher` 对称，供 RRF 融合时复用路径/定位符。
pub trait VectorSearcher: Send + Sync {
    /// 文本向量检索（`content` 命名向量）；返回带 payload 元信息的命中（按分数降序）。
    fn search_vector_hits(&self, kb_id: &str, q: &VectorQuery) -> AppResult<Vec<VectorHit>>;
    /// 图片向量检索（`image` 命名向量，W4-B2 以文搜图）；默认返回 `INDEX_UNAVAILABLE`。
    fn search_image_vector_hits(
        &self,
        _kb_id: &str,
        _q: &VectorQuery,
    ) -> AppResult<Vec<VectorHit>> {
        Err(AppError::new(
            ErrorCode::IndexUnavailable,
            "image vector search is not supported by this index",
        ))
    }
}

/// 索引门面：Tantivy（必需）+ Qdrant（可选）。
pub struct IndexStore {
    tantivy: TantivyIndex,
    qdrant: Option<QdrantProcess>,
    /// W5-B1：已校验通过的 collection 规格缓存（`kb_id -> VectorCfg`）。
    ///
    /// 热路径（每次检索的 `ensure_index_matches_model`）因此不再重复打 Qdrant HTTP；
    /// `recreate_collection` / `restore` 会先失效该库缓存。
    verified: Mutex<HashMap<String, VectorCfg>>,
}

impl IndexStore {
    /// W1 生产装配（BM25-only）：索引落 `<app_data>/tantivy`，不启用 Qdrant。
    pub fn new(app_data: &Path) -> Self {
        Self {
            tantivy: TantivyIndex::new(app_data.join("tantivy")),
            qdrant: None,
            verified: Mutex::new(HashMap::new()),
        }
    }

    /// W2 装配：同时接管 `<app_data>/qdrant` 的进程生命周期。
    pub fn with_qdrant(app_data: &Path) -> Self {
        Self {
            tantivy: TantivyIndex::new(app_data.join("tantivy")),
            qdrant: Some(QdrantProcess::new(app_data)),
            verified: Mutex::new(HashMap::new()),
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
            verified: Mutex::new(HashMap::new()),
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
        self.invalidate_collection(kb_id);
        self.tantivy.ensure(kb_id)?;
        let (port, _) = self.require_qdrant()?;
        let collection = qdrant::collection_name(kb_id);
        qdrant::delete_collection(port, &collection)?;
        let mut fresh = cfg.clone();
        fresh.collection = collection;
        qdrant::ensure_collection(port, &fresh)?;
        if let Ok(mut guard) = self.verified.lock() {
            guard.insert(kb_id.to_owned(), fresh);
        }
        Ok(())
    }

    /// 该库的 collection 是否已按当前规格校验通过（W5-B1 热路径快判）。
    pub fn collection_verified(&self, kb_id: &str, cfg: &VectorCfg) -> bool {
        self.verified
            .lock()
            .ok()
            .and_then(|guard| guard.get(kb_id).map(|stored| stored == cfg))
            .unwrap_or(false)
    }

    /// 失效某个库的 collection 校验缓存（重建/恢复前调用）。
    fn invalidate_collection(&self, kb_id: &str) {
        if let Ok(mut guard) = self.verified.lock() {
            guard.remove(kb_id);
        }
    }

    /// 快照主体（同步执行）：Tantivy 复制 + Qdrant collection 快照下载与校验。
    fn snapshot_to(
        &self,
        kb_id: &str,
        tantivy_out: &Path,
        qdrant_out: &Path,
        qdrant_part: &Path,
    ) -> AppResult<()> {
        self.tantivy.snapshot_to(kb_id, tantivy_out)?;
        let Some(process) = self.qdrant.as_ref() else {
            return Ok(());
        };
        let port = process.ensure_started()?;
        let collection = qdrant::collection_name(kb_id);
        // W5-B 快照体积收敛：旧库按 CPU 核数分段会为每个段预分配 32MiB 零页向量/payload 文件；
        // 快照前先 PATCH 优化器目标段数为 1 并等合并完成（超时不阻断，只是快照可能偏大）。
        let _ = qdrant::compact_collection_for_snapshot(port, &collection);
        let Some(info) = qdrant::create_collection_snapshot(port, &collection)? else {
            // collection 尚不存在（无向量数据）：沿用 BM25-only 语义，仅导出 Tantivy。
            return Ok(());
        };
        let downloaded = (|| -> AppResult<()> {
            let (written, actual) =
                qdrant::download_collection_snapshot(port, &collection, &info.name, qdrant_part)?;
            if let Some(expected_size) = info.size {
                if written != expected_size {
                    return Err(AppError::new(
                        ErrorCode::IndexUnavailable,
                        "qdrant snapshot download is incomplete (size mismatch)",
                    ));
                }
            }
            if let Some(expected) = info.checksum.as_deref() {
                if !actual.eq_ignore_ascii_case(expected) {
                    return Err(AppError::new(
                        ErrorCode::IndexUnavailable,
                        "qdrant snapshot checksum mismatch",
                    ));
                }
            }
            fs::rename(qdrant_part, qdrant_out)
                .map_err(|error| perknow_core::io_error("finalise qdrant snapshot", &error))?;
            Ok(())
        })();
        // 服务端临时快照无论下载成功与否都清理，避免占满 snapshots 目录。
        qdrant::delete_collection_snapshot(port, &collection, &info.name);
        let _ = fs::remove_file(qdrant_part);
        downloaded
    }

    /// 恢复主体（同步执行）：Qdrant 覆盖恢复 + payload kb_id 对齐，最后交换 Tantivy 目录。
    fn restore_into(
        &self,
        kb_id: &str,
        qdrant_src: &Path,
        has_qdrant: bool,
        staged: &Path,
    ) -> AppResult<()> {
        if let Some(process) = self.qdrant.as_ref() {
            let port = process.ensure_started()?;
            let collection = qdrant::collection_name(kb_id);
            // 覆盖恢复前先删除目标 collection（包括「快照无向量」时清理旧残留）。
            qdrant::delete_collection(port, &collection)?;
            if has_qdrant {
                qdrant::upload_collection_snapshot(port, &collection, qdrant_src)?;
                qdrant::set_payload_kb_id(port, &collection, kb_id)?;
            }
        } else if has_qdrant {
            return Err(AppError::new(
                ErrorCode::IndexUnavailable,
                "snapshot contains qdrant vectors but the vector channel is not enabled",
            ));
        }
        self.tantivy.commit_restore(kb_id, staged)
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

    fn search_bm25_hits_filtered(
        &self,
        kb_id: &str,
        query: &str,
        limit: u32,
        filters: Option<&SearchFilters>,
    ) -> AppResult<Vec<Bm25Hit>> {
        self.tantivy.search_filtered(kb_id, query, limit, filters)
    }
}

impl VectorSearcher for IndexStore {
    fn search_vector_hits(&self, kb_id: &str, q: &VectorQuery) -> AppResult<Vec<VectorHit>> {
        let (port, _) = self.require_qdrant()?;
        qdrant::search(port, &qdrant::collection_name(kb_id), q)
    }

    fn search_image_vector_hits(&self, kb_id: &str, q: &VectorQuery) -> AppResult<Vec<VectorHit>> {
        let (port, _) = self.require_qdrant()?;
        qdrant::search_image(port, &qdrant::collection_name(kb_id), q)
    }
}

#[async_trait]
impl IndexService for IndexStore {
    async fn ensure_collection(&self, kb_id: &str, cfg: &VectorCfg) -> AppResult<()> {
        // W5-B1 热路径：同一进程内已校验过相同规格的 collection 直接放行（省一次 Qdrant HTTP）。
        if let Ok(guard) = self.verified.lock() {
            if guard.get(kb_id) == Some(cfg) {
                return Ok(());
            }
        }
        self.tantivy.ensure(kb_id)?;
        if let Some(process) = self.qdrant.as_ref() {
            let port = process.ensure_started()?;
            qdrant::ensure_collection(port, cfg)?;
        }
        if let Ok(mut guard) = self.verified.lock() {
            guard.insert(kb_id.to_owned(), cfg.clone());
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
        let hits = self
            .tantivy
            .search_filtered(kb_id, &q.query, q.top_k, q.filters.as_ref())?;
        Ok(hits
            .into_iter()
            .map(|hit| ScoredChunk {
                chunk_id: hit.chunk_id,
                score: hit.score,
                retriever: Retriever::Bm25,
            })
            .collect())
    }

    async fn snapshot(&self, kb_id: &str, out: &Path) -> AppResult<()> {
        validate_kb_id(kb_id)?;
        // 快照目录约定：调用方传一个不存在或空的目录；提前拒绝非空目录，避免覆盖/混入旧文件。
        if out.exists() {
            if !out.is_dir() {
                return Err(AppError::new(
                    ErrorCode::PathConflict,
                    "snapshot destination exists and is not a directory",
                ));
            }
            let mut entries = fs::read_dir(out)
                .map_err(|error| perknow_core::io_error("read snapshot destination", &error))?;
            if entries.next().is_some() {
                return Err(AppError::new(
                    ErrorCode::PathConflict,
                    "snapshot destination directory is not empty",
                ));
            }
        }
        fs::create_dir_all(out)
            .map_err(|error| perknow_core::io_error("create snapshot directory", &error))?;

        let tantivy_out = out.join(TANTIVY_SNAPSHOT_DIR);
        let qdrant_out = out.join(QDRANT_SNAPSHOT_FILE);
        let qdrant_part = out.join(QDRANT_SNAPSHOT_PART);
        let result = self.snapshot_to(kb_id, &tantivy_out, &qdrant_out, &qdrant_part);
        if result.is_err() {
            let _ = fs::remove_dir_all(&tantivy_out);
            let _ = fs::remove_file(&qdrant_out);
            let _ = fs::remove_file(&qdrant_part);
        }
        result
    }

    async fn restore(&self, kb_id: &str, snapshot: &Path) -> AppResult<()> {
        validate_kb_id(kb_id)?;
        if !snapshot.is_dir() {
            return Err(AppError::new(
                ErrorCode::PathNotFound,
                "index snapshot directory does not exist",
            ));
        }
        let tantivy_src = snapshot.join(TANTIVY_SNAPSHOT_DIR);
        if !tantivy_src.is_dir() || !tantivy_src.join("meta.json").is_file() {
            return Err(AppError::new(
                ErrorCode::IndexVersionMismatch,
                "index snapshot is missing its tantivy index; rebuild required",
            ));
        }
        let qdrant_src = snapshot.join(QDRANT_SNAPSHOT_FILE);
        let has_qdrant = qdrant_src.exists();
        if has_qdrant {
            let metadata = fs::metadata(&qdrant_src)
                .map_err(|error| perknow_core::io_error("read qdrant snapshot metadata", &error))?;
            if !metadata.is_file() || metadata.len() == 0 {
                return Err(AppError::new(
                    ErrorCode::IndexVersionMismatch,
                    "qdrant snapshot file is missing or empty; rebuild required",
                ));
            }
            if self.qdrant.is_none() {
                return Err(AppError::new(
                    ErrorCode::IndexUnavailable,
                    "snapshot contains qdrant vectors but the vector channel is not enabled",
                ));
            }
        }

        // 恢复会替换 collection：先失效校验缓存，避免后续 `ensure_collection` 误判为已验证。
        self.invalidate_collection(kb_id);
        // 先校验并暂存 Tantivy（含导入 rekey 的 kb_id 改写），Qdrant 成功后再交换目录。
        let staged = self.tantivy.stage_restore(kb_id, &tantivy_src)?;
        let result = self.restore_into(kb_id, &qdrant_src, has_qdrant, &staged);
        if result.is_err() {
            self.tantivy.discard_staged(&staged);
        }
        result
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
