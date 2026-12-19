//! `HistoryService` 实现（W3-B2）。
//!
//! 只做编排与约束校验；SQL 全部经 `perknow_storage::MetadataRepo`（BAN-03 唯一 SQL 出口）。

use std::sync::Arc;

use async_trait::async_trait;
use perknow_contracts::{
    AppError, AppResult, ErrorCode, HistoryFilter, HistoryLimit, HistoryPage, HistoryRecord,
    Timestamp,
};
use perknow_storage::MetadataRepo;

/// 分页上限（`interface-contracts.md` §1.6：`limit <= 200`）。
const MAX_PAGE_LIMIT: u32 = 200;
/// 单条历史命中快照上限（`data-model.md` §2.13）。
const MAX_SNAPSHOT_HITS: usize = 20;

/// 历史服务端口（`contracts/interface-contracts.md` §3.8）。
#[async_trait]
pub trait HistoryService: Send + Sync {
    /// 写一条历史（含 hits 快照）；配置了 `history_limit` 时随后按上限裁剪。
    /// 由检索服务在成功后调用，失败可忽略、不影响检索结果。
    async fn record(&self, rec: HistoryRecord) -> AppResult<()>;
    /// 按 `created_at` 降序分页；`filter` 在 SQL 层生效；返回 `total/has_more`。
    async fn list(
        &self,
        kb_id: &str,
        f: HistoryFilter,
        offset: u32,
        limit: u32,
    ) -> AppResult<HistoryPage>;
    /// 读单条历史（含快照）；不存在 → `PATH_NOT_FOUND`；快照悬空不报错，`alive=false`。
    async fn get(&self, kb_id: &str, id: &str) -> AppResult<HistoryRecord>;
    /// 删除指定历史；返回删除条数；幂等。
    async fn delete(&self, kb_id: &str, ids: &[String]) -> AppResult<usize>;
    /// 从旧到新裁剪：先按条数、再按 `max_bytes`；返回删除条数；幂等。
    async fn trim(&self, kb_id: &str, keep: u32, max_bytes: u64) -> AppResult<u32>;
}

/// 历史服务实现（每库一个 `MetadataRepo`）。
pub struct HistoryServiceImpl<R: MetadataRepo> {
    repo: Arc<R>,
    /// 应用级 `storage.history_limit`（`AppSettings`）；`None` 时 `record` 不自动裁剪。
    /// 外壳从 `SettingsService::get_app()` 读取后注入。
    limit: Option<HistoryLimit>,
}

impl<R: MetadataRepo> HistoryServiceImpl<R> {
    /// 构造：注入该库的元数据仓库。
    pub fn new(repo: Arc<R>) -> Self {
        Self { repo, limit: None }
    }

    /// 配置自动裁剪上限（应用设置的 `storage.history_limit`）。
    pub fn with_limit(mut self, limit: HistoryLimit) -> Self {
        self.limit = Some(limit);
        self
    }

    /// 命令 `history_clear` 的语义：清除 `before` 之前（严格早于 `before`）的历史；
    /// `before=None` 清空全部。返回删除条数。
    ///
    /// 契约的 `HistoryService` 端口只有 `delete(ids)`，这里通过分页枚举 id 后复用 `delete`，
    /// 保持“唯一 SQL 出口在 storage”。
    pub async fn clear(&self, kb_id: &str, before: Option<Timestamp>) -> AppResult<usize> {
        let before_ms = match before.as_deref() {
            Some(text) => Some(perknow_core::from_rfc3339_ms(text).ok_or_else(|| {
                AppError::new(
                    ErrorCode::SearchInvalidRequest,
                    "before must be an RFC 3339 timestamp",
                )
            })?),
            None => None,
        };
        let mut deleted = 0usize;
        loop {
            let filter = HistoryFilter {
                query: None,
                mode: None,
                from: None,
                // `history_list` 的 `to` 是闭区间；`before` 语义是“早于该时刻”，
                // 用 `before_ms - 1` 把边界转成闭区间上限（毫秒精度）。
                to: before_ms.map(|ms| perknow_core::to_rfc3339_ms(ms.saturating_sub(1))),
            };
            let page = self.repo.history_list(kb_id, filter, 0, MAX_PAGE_LIMIT)?;
            let ids: Vec<String> = page.items.into_iter().map(|item| item.history_id).collect();
            if ids.is_empty() {
                break;
            }
            let removed = self.repo.history_delete(kb_id, &ids)?;
            deleted += removed;
            if removed == 0 {
                break;
            }
        }
        Ok(deleted)
    }
}

#[async_trait]
impl<R: MetadataRepo> HistoryService for HistoryServiceImpl<R> {
    async fn record(&self, rec: HistoryRecord) -> AppResult<()> {
        if rec.history_id.trim().is_empty() {
            return Err(AppError::new(
                ErrorCode::Internal,
                "history record id must not be empty",
            ));
        }
        if rec.query.trim().is_empty() {
            return Err(AppError::new(
                ErrorCode::SearchInvalidRequest,
                "history query must not be empty",
            ));
        }
        if rec.hits.len() > MAX_SNAPSHOT_HITS {
            return Err(AppError::new(
                ErrorCode::Internal,
                "history snapshot must not exceed 20 hits",
            ));
        }
        let kb_id = rec.kb_id.clone();
        self.repo.history_insert(&rec)?;
        if let Some(limit) = self.limit {
            self.repo
                .history_trim(&kb_id, limit.max_items, limit.max_bytes.max(1))?;
        }
        Ok(())
    }

    async fn list(
        &self,
        kb_id: &str,
        f: HistoryFilter,
        offset: u32,
        limit: u32,
    ) -> AppResult<HistoryPage> {
        let limit = if limit == 0 {
            MAX_PAGE_LIMIT
        } else {
            limit.min(MAX_PAGE_LIMIT)
        };
        self.repo.history_list(kb_id, f, offset, limit)
    }

    async fn get(&self, kb_id: &str, id: &str) -> AppResult<HistoryRecord> {
        self.repo
            .history_get(kb_id, id)?
            .ok_or_else(|| AppError::new(ErrorCode::PathNotFound, "history record does not exist"))
    }

    async fn delete(&self, kb_id: &str, ids: &[String]) -> AppResult<usize> {
        self.repo.history_delete(kb_id, ids)
    }

    async fn trim(&self, kb_id: &str, keep: u32, max_bytes: u64) -> AppResult<u32> {
        self.repo.history_trim(kb_id, keep, max_bytes)
    }
}
