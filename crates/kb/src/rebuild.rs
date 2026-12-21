//! W4-A2 `kb_rebuild` 初版编排（`interface-contracts.md` §3.1/§7.4）。
//!
//! 流程：ClearCache（删 `<kb>/cache`）→ 按旧 chunk id 删索引项 → 清空 file_node/chunk/file_hash →
//! `ingest_files` 用**当前设置**重新解析/分块/嵌入/建索引 → Verify（统计回读 + `settings_snapshot` 对齐）。
//! 每步写 `rebuild_state`（`rebuild_state_put`）；成功清行，失败/取消保留断点供观测与幂等重跑。
//! 说明：初版的「续跑」= 重跑整库重建（幂等）；真正从断点步骤继续留 W5 细化。

use std::path::Path;

use perknow_contracts::{
    AppError, AppResult, ErrorCode, RebuildPlan, RebuildStateRow, RebuildStep,
};
use perknow_core::{now_ms, CancelToken};
use perknow_index::IndexService;
use perknow_pipeline::{Chunker, DocumentParser, Embedder};
use perknow_storage::{MetadataRepo, SqliteKbRepo};

use crate::ingest::ingest_files;

/// 重建所需的管线端口（由 `KbServiceImpl` 注入）。
pub struct RebuildDeps<'a> {
    /// 解析器。
    pub parser: &'a dyn DocumentParser,
    /// 分块器。
    pub chunker: &'a dyn Chunker,
    /// 索引服务。
    pub index: &'a dyn IndexService,
    /// 嵌入器（None = 仅 BM25）。
    pub embedder: Option<&'a dyn Embedder>,
}

/// 重建结果摘要（写入 `kb://op-done.result`）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RebuildOutcome {
    /// 成功入库（解析+分块+嵌入+索引）的文件数。
    pub files: u32,
    /// 失败文件数。
    pub failed: u32,
    /// 跳过（不支持的格式）数。
    pub skipped: u32,
    /// 非致命的清理告警数（如旧索引项删除失败——元数据库仍是权威）。
    pub warnings: u32,
}

/// 在后台线程的 tokio 运行时里 `block_on`。
pub async fn run_rebuild(
    plan: &RebuildPlan,
    root: &Path,
    deps: &RebuildDeps<'_>,
    cancel: &CancelToken,
    progress: &dyn Fn(&str, u32, u32),
) -> AppResult<RebuildOutcome> {
    let kb_id = plan.kb_id.as_str();
    let repo = SqliteKbRepo::open_existing(kb_id, &root.join("kb.sqlite3"))?;
    let started_at = now_ms();
    let mut state = RebuildStateRow {
        kb_id: kb_id.to_owned(),
        op_id: plan.op_id.clone(),
        reason: plan.reason,
        step: RebuildStep::ClearCache,
        done: 0,
        total: 0,
        started_at,
        updated_at: started_at,
    };
    repo.rebuild_state_put(&state)?;
    cancel.check()?;

    // 1) ClearCache：删解析缓存目录（不存在则 no-op）。
    progress("clear_cache", 0, 0);
    let cache = root.join("cache");
    if cache.exists() {
        let _ = std::fs::remove_dir_all(&cache);
    }

    // 旧索引项：按 chunk id 删除（失败只记告警；元数据库是权威，检索会丢弃未知命中）。
    let old_ids = repo.all_chunk_ids()?;
    let mut warnings = 0u32;
    if !old_ids.is_empty() {
        progress("clear_index", 0, old_ids.len() as u32);
        if deps.index.delete(kb_id, &old_ids).await.is_err() {
            warnings += 1;
        }
    }

    // 2) Reparse/Rechunk/Reembed/Reindex：元数据清空后按当前设置整库重新入库。
    state.step = RebuildStep::Reparse;
    state.updated_at = now_ms();
    repo.rebuild_state_put(&state)?;
    cancel.check()?;
    repo.reset_files()?;
    progress("reparse", 0, 0);

    state.step = RebuildStep::Rechunk;
    state.updated_at = now_ms();
    repo.rebuild_state_put(&state)?;
    state.step = RebuildStep::Reembed;
    state.updated_at = now_ms();
    repo.rebuild_state_put(&state)?;
    state.step = RebuildStep::Reindex;
    state.updated_at = now_ms();
    repo.rebuild_state_put(&state)?;

    let ingest_progress = |done: u32, total: u32| progress("reindex", done, total);
    let summary = ingest_files(
        kb_id,
        root,
        deps.parser,
        deps.chunker,
        deps.index,
        deps.embedder,
        cancel,
        &ingest_progress,
    )
    .await?;

    // 3) Verify：统计回读 + settings_snapshot 对齐到当前设置（下次不再报同一差异）。
    state.step = RebuildStep::Verify;
    state.updated_at = now_ms();
    repo.rebuild_state_put(&state)?;
    repo.stats_refresh()?;
    let settings = repo.settings_get()?;
    repo.meta_update_settings_snapshot(&settings)?;
    let meta = repo.kb_meta_get(kb_id)?.ok_or_else(|| {
        AppError::new(
            ErrorCode::KbCorrupted,
            "kb_meta row is missing after rebuild",
        )
    })?;
    state.done = meta.stats_files.min(u32::MAX as u64) as u32;
    state.total = state.done;
    state.updated_at = now_ms();
    let _ = repo.rebuild_state_put(&state);
    if summary.failed == 0 {
        repo.rebuild_state_clear()?;
    }
    progress("verify", 1, 1);

    Ok(RebuildOutcome {
        files: summary.indexed,
        failed: summary.failed,
        skipped: summary.skipped,
        warnings,
    })
}
