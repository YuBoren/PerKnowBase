//! `kb.sqlite3` 实现（[`MetadataRepo`]）：元数据、文件/哈希、块，以及事务句柄。
//!
//! W1 落地：`kb_meta` 读写、`file_node`/`file_hash`/`chunk` 的增删查、`tx`。
//! 同步任务、历史、融合日志、重构断点的表已存在，但实现随调用方在 W2+ 补齐；
//! 未实现的方法返回 `INTERNAL`（不返回假成功，避免上层误判）。

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use perknow_contracts::{
    AppError, AppResult, DocumentChunk, ErrorCode, FileError, FileNode, HistoryFilter, HistoryHit,
    HistoryPage, HistoryRecord, IndexStatus, KbMetaRow, KbSettings, MergeJournalEntry, MergeOpRow,
    ParseStatus, RebuildStateRow, SourceLocation, SyncTask, SCHEMA_VERSION,
};
use perknow_core::now_ms;
use rusqlite::types::Value as SqlValue;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Transaction};

use crate::conn;
use crate::error;
use crate::migrations;
use crate::ports::{HashRecord, MetadataRepo, RepoTx};
use crate::wire;

const FILE_COLUMNS: &str = "file_id, kb_id, parent_id, rel_path, name, kind, is_dir, ext, size, mtime, \
     content_hash, parse_status, index_status, error_code, error_message, metadata, created_at, updated_at";

const FILE_UPSERT_SQL: &str = "INSERT INTO file_node \
       (file_id, kb_id, parent_id, rel_path, name, kind, is_dir, ext, size, mtime, content_hash, \
        parse_status, index_status, error_code, error_message, metadata, created_at, updated_at) \
     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18) \
     ON CONFLICT(file_id) DO UPDATE SET \
        parent_id = excluded.parent_id, rel_path = excluded.rel_path, name = excluded.name, \
        kind = excluded.kind, is_dir = excluded.is_dir, ext = excluded.ext, \
        size = excluded.size, mtime = excluded.mtime, \
        content_hash = excluded.content_hash, parse_status = excluded.parse_status, \
        index_status = excluded.index_status, error_code = excluded.error_code, \
        error_message = excluded.error_message, metadata = excluded.metadata, \
        updated_at = excluded.updated_at";

const CHUNK_INSERT_SQL: &str = "INSERT INTO chunk \
       (chunk_id, kb_id, file_id, seq, content, content_hash, source_location, chunk_type, \
        parent_id, token_count, metadata, created_at) \
     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)";

/// `history` 行原始形态（DB 列在 [`history_from_row`] 转成契约类型）。
struct HistoryRow {
    history_id: String,
    kb_id: String,
    query: String,
    mode: String,
    hybrid: String,
    top_k: i64,
    result_summary: String,
    hit_count: i64,
    degraded: i64,
    created_at: i64,
    summary_json: Option<String>,
    prompt_json: Option<String>,
}

fn read_history_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<HistoryRow> {
    Ok(HistoryRow {
        history_id: row.get(0)?,
        kb_id: row.get(1)?,
        query: row.get(2)?,
        mode: row.get(3)?,
        hybrid: row.get(4)?,
        top_k: row.get(5)?,
        result_summary: row.get(6)?,
        hit_count: row.get(7)?,
        degraded: row.get(8)?,
        created_at: row.get(9)?,
        summary_json: row.get(10)?,
        prompt_json: row.get(11)?,
    })
}

/// 组装一条历史记录；`alive` 按当前 `chunk` 表现算（软引用：快照不随文件变更改写）。
fn history_from_row(conn: &Connection, row: HistoryRow) -> AppResult<HistoryRecord> {
    let hits = history_hits(conn, &row.kb_id, &row.history_id)?;
    Ok(HistoryRecord {
        history_id: row.history_id,
        kb_id: row.kb_id,
        query: row.query,
        mode: wire::enum_from_string(&row.mode)?,
        hybrid: wire::from_json(&row.hybrid)?,
        top_k: row.top_k.max(0) as u32,
        result_summary: row.result_summary,
        hit_count: row.hit_count.max(0) as u32,
        degraded: row.degraded != 0,
        hits,
        created_at: wire::ts(row.created_at),
        summary: row
            .summary_json
            .as_deref()
            .map(wire::from_json)
            .transpose()?,
        prompt: row
            .prompt_json
            .as_deref()
            .map(wire::from_json)
            .transpose()?,
    })
}

/// 读一条历史的命中快照。
///
/// `alive` 语义：文件当前仍存在且内容未变。块表在文件删除/修改时会删旧建新（`chunk_id` 每次
/// 重解析都会变化），因此「快照里的 `chunk_id` 仍在 `chunk` 表中」等价于「文件存在且 hash
/// 未变」；`file_id`/`rel_path` 快照字段本身永不改写。
fn history_hits(conn: &Connection, kb_id: &str, history_id: &str) -> AppResult<Vec<HistoryHit>> {
    let mut statement = conn
        .prepare(
            "SELECT hh.rank, hh.chunk_id, hh.file_id, hh.rel_path, hh.file_type, \
                    hh.source_location, hh.preview, hh.score, \
                    CASE WHEN EXISTS (SELECT 1 FROM chunk c \
                                      WHERE c.kb_id = ?2 AND c.chunk_id = hh.chunk_id) \
                         THEN 1 ELSE 0 END \
             FROM history_hit hh WHERE hh.history_id = ?1 ORDER BY hh.rank ASC",
        )
        .map_err(error::db)?;
    let mapped = statement
        .query_map(params![history_id, kb_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, f64>(7)?,
                row.get::<_, i64>(8)?,
            ))
        })
        .map_err(error::db)?;
    let raw = mapped.collect::<Result<Vec<_>, _>>().map_err(error::db)?;
    let mut hits = Vec::with_capacity(raw.len());
    for (rank, chunk_id, file_id, rel_path, file_type, source_location, preview, score, alive) in
        raw
    {
        hits.push(HistoryHit {
            chunk_id,
            file_id,
            rel_path,
            file_type: wire::enum_from_string(&file_type)?,
            source_location: wire::from_json(&source_location)?,
            preview,
            score: score as f32,
            rank: rank.max(0) as u32,
            alive: alive != 0,
        });
    }
    Ok(hits)
}

/// `kb.sqlite3` 连接持有者：一个知识库一个实例。
pub struct SqliteKbRepo {
    kb_id: String,
    conn: Mutex<Connection>,
}

impl SqliteKbRepo {
    /// 打开（必要时创建）知识库库并执行 kb 迁移链；库版本高于应用支持 → `KB_SCHEMA_TOO_NEW`。
    pub fn open(kb_id: &str, path: &Path) -> AppResult<Self> {
        let mut conn = conn::open(path)?;
        // 先跑本应用的链，再读账本实际最高版本：导入自更新版本的库必须拒绝打开。
        migrations::run_kb(&mut conn)?;
        let applied = migrations::applied_version(&conn, migrations::KB_LEDGER)?;
        if applied > SCHEMA_VERSION {
            return Err(AppError::new(
                ErrorCode::KbSchemaTooNew,
                "knowledge base schema is newer than this application supports",
            ));
        }
        Ok(Self {
            kb_id: kb_id.to_owned(),
            conn: Mutex::new(conn),
        })
    }

    /// 打开已存在的库，**不执行迁移**（读设置等只读路径用；写路径必须用 [`Self::open`]）。
    pub fn open_existing(kb_id: &str, path: &Path) -> AppResult<Self> {
        let conn = conn::open(path)?;
        Ok(Self {
            kb_id: kb_id.to_owned(),
            conn: Mutex::new(conn),
        })
    }

    /// W5-B1：把当前连接切到 `synchronous=NORMAL`（仅历史后台写线程使用）。
    ///
    /// WAL 下 `NORMAL` 不与应用崩溃数据损坏风险挂钩，但提交不再每次 fsync；历史记录是
    /// 「失败可忽略」的检索附属数据，用它换取并发检索不被写盘抖动拖慢。
    pub fn set_synchronous_normal(&self) -> AppResult<()> {
        let guard = self.lock()?;
        guard
            .execute_batch("PRAGMA synchronous=NORMAL;")
            .map_err(error::db)
    }

    /// 读库级设置；`settings` 缺行 → `KB_CORRUPTED`（建库/迁移必须写入该行）。
    pub fn settings_get(&self) -> AppResult<KbSettings> {
        let guard = self.lock()?;
        let row: Option<String> = guard
            .query_row(
                "SELECT json FROM settings WHERE kb_id = ?1",
                params![self.kb_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(error::db)?;
        match row {
            Some(json) => wire::from_json::<KbSettings>(&json),
            None => Err(error::corrupted(
                "settings row is missing (kb.sqlite3 was not initialised correctly)",
            )),
        }
    }

    /// 写库级设置（单行）。
    pub fn settings_put(&self, settings: &KbSettings) -> AppResult<()> {
        let json = wire::to_json(settings)?;
        let guard = self.lock()?;
        guard
            .execute(
                "INSERT INTO settings (kb_id, json, updated_at) VALUES (?1, ?2, ?3) \
                 ON CONFLICT(kb_id) DO UPDATE SET json = excluded.json, updated_at = excluded.updated_at",
                params![self.kb_id, json, now_ms()],
            )
            .map_err(error::db)?;
        Ok(())
    }

    /// 写入/更新 `kb_meta`（建库与状态变更用）。
    pub fn meta_put(&self, meta: &KbMetaRow) -> AppResult<()> {
        let status = wire::enum_to_string(&meta.status)?;
        let snapshot = wire::to_json(&meta.settings_snapshot)?;
        let guard = self.lock()?;
        guard
            .execute(
                "INSERT INTO kb_meta \
                   (kb_id, name, root_dir, status, created_at, updated_at, schema_version, \
                    contract_version, app_version, index_version, vector_model, vector_dim, \
                    settings_snapshot, stats_files, stats_chunks, stats_vectors, stats_failed) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17) \
                 ON CONFLICT(kb_id) DO UPDATE SET \
                    name = excluded.name, root_dir = excluded.root_dir, status = excluded.status, \
                    updated_at = excluded.updated_at, schema_version = excluded.schema_version, \
                    contract_version = excluded.contract_version, \
                    app_version = excluded.app_version, index_version = excluded.index_version, \
                    vector_model = excluded.vector_model, vector_dim = excluded.vector_dim, \
                    settings_snapshot = excluded.settings_snapshot, \
                    stats_files = excluded.stats_files, stats_chunks = excluded.stats_chunks, \
                    stats_vectors = excluded.stats_vectors, stats_failed = excluded.stats_failed",
                params![
                    meta.kb_id,
                    meta.name,
                    meta.root_dir,
                    status,
                    meta.created_at,
                    meta.updated_at,
                    meta.schema_version as i64,
                    meta.contract_version,
                    meta.app_version,
                    meta.index_version as i64,
                    meta.vector_model,
                    meta.vector_dim as i64,
                    snapshot,
                    meta.stats_files as i64,
                    meta.stats_chunks as i64,
                    meta.stats_vectors as i64,
                    meta.stats_failed as i64,
                ],
            )
            .map_err(error::db)?;
        Ok(())
    }

    /// `files/` 下的文件节点数（不含目录的精确判断见 0.1.2 的 `is_dir` 议题）。
    pub fn file_count(&self) -> AppResult<u64> {
        let guard = self.lock()?;
        let count: i64 = guard
            .query_row(
                "SELECT COUNT(*) FROM file_node WHERE kb_id = ?1",
                params![self.kb_id],
                |row| row.get(0),
            )
            .map_err(error::db)?;
        Ok(count.max(0) as u64)
    }

    /// 校验库版本不高于应用支持版本。
    pub fn ensure_supported(&self) -> AppResult<()> {
        let guard = self.lock()?;
        let applied = migrations::applied_version(&guard, migrations::KB_LEDGER)?;
        if applied > SCHEMA_VERSION {
            return Err(AppError::new(
                ErrorCode::KbSchemaTooNew,
                "knowledge base schema is newer than this application supports",
            ));
        }
        Ok(())
    }

    /// 导入后重建索引前清空文件/块/哈希（保留设置、历史与元数据）。
    pub fn reset_files(&self) -> AppResult<()> {
        let mut guard = self.lock()?;
        let tx = guard.transaction().map_err(error::db)?;
        for sql in [
            "DELETE FROM chunk WHERE kb_id = ?1",
            "DELETE FROM file_node WHERE kb_id = ?1",
            "DELETE FROM file_hash WHERE kb_id = ?1",
        ] {
            tx.execute(sql, params![self.kb_id]).map_err(error::db)?;
        }
        tx.execute(
            "UPDATE kb_meta SET stats_files = 0, stats_chunks = 0, stats_vectors = 0, \
                               stats_failed = 0, updated_at = ?2 WHERE kb_id = ?1",
            params![self.kb_id, now_ms()],
        )
        .map_err(error::db)?;
        tx.commit().map_err(error::db)?;
        Ok(())
    }

    /// 按表内真实行数刷新 `kb_meta` 的统计（入库/导入/同步收尾调用）。
    pub fn stats_refresh(&self) -> AppResult<()> {
        let guard = self.lock()?;
        guard
            .execute(
                "UPDATE kb_meta SET \
                   stats_files = (SELECT COUNT(*) FROM file_node WHERE kb_id = ?1), \
                   stats_chunks = (SELECT COUNT(*) FROM chunk WHERE kb_id = ?1), \
                   stats_vectors = (SELECT COUNT(*) FROM chunk c JOIN file_node f ON f.file_id = c.file_id \
                                    WHERE c.kb_id = ?1 AND f.index_status = 'indexed' AND f.parse_status = 'parsed'), \
                   stats_failed = (SELECT COUNT(*) FROM file_node WHERE kb_id = ?1 \
                                   AND (parse_status = 'failed' OR index_status = 'failed')), \
                   updated_at = ?2 \
                 WHERE kb_id = ?1",
                params![self.kb_id, now_ms()],
            )
            .map_err(error::db)?;
        Ok(())
    }

    /// 导出前把 WAL 合并回主库，保证打包到的 `kb.sqlite3` 是自包含的。
    pub fn checkpoint_wal(&self) -> AppResult<()> {
        let guard = self.lock()?;
        guard
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .map_err(error::db)?;
        Ok(())
    }

    /// 导入后把整个库的主键从旧 `kb_id` 改成新 `kb_id`（导出→导入视为“新库”）。
    ///
    /// 同时更新 `root_dir`/`name`/`status=ready`/`updated_at`；成功后本句柄改用新 id。
    pub fn rekey(&mut self, new_kb_id: &str, root_dir: &str, name: &str) -> AppResult<()> {
        let old_kb_id = self.kb_id.clone();
        {
            let mut guard = self.lock()?;
            let tx = guard.transaction().map_err(error::db)?;
            if old_kb_id != new_kb_id {
                // 主键表：先改 `kb_meta` 再改 `settings`，其余表按 `kb_id` 批量改。
                let updated = tx
                    .execute(
                        "UPDATE kb_meta SET kb_id = ?1 WHERE kb_id = ?2",
                        params![new_kb_id, old_kb_id],
                    )
                    .map_err(error::db)?;
                if updated == 0 {
                    return Err(AppError::new(
                        ErrorCode::KbCorrupted,
                        "kb_meta row is missing (imported archive is not a knowledge base)",
                    ));
                }
                tx.execute(
                    "UPDATE settings SET kb_id = ?1 WHERE kb_id = ?2",
                    params![new_kb_id, old_kb_id],
                )
                .map_err(error::db)?;
                for sql in [
                    "UPDATE file_node SET kb_id = ?1 WHERE kb_id = ?2",
                    "UPDATE file_hash SET kb_id = ?1 WHERE kb_id = ?2",
                    "UPDATE chunk SET kb_id = ?1 WHERE kb_id = ?2",
                    "UPDATE sync_task SET kb_id = ?1 WHERE kb_id = ?2",
                    "UPDATE history SET kb_id = ?1 WHERE kb_id = ?2",
                    "UPDATE rebuild_state SET kb_id = ?1 WHERE kb_id = ?2",
                    "UPDATE merge_op SET source_kb_id = CASE WHEN source_kb_id = ?2 THEN ?1 ELSE source_kb_id END,
                                        target_kb_id = CASE WHEN target_kb_id = ?2 THEN ?1 ELSE target_kb_id END
                     WHERE source_kb_id = ?2 OR target_kb_id = ?2",
                    "UPDATE merge_journal SET kb_id_src = CASE WHEN kb_id_src = ?2 THEN ?1 ELSE kb_id_src END,
                                             kb_id_dst = CASE WHEN kb_id_dst = ?2 THEN ?1 ELSE kb_id_dst END
                     WHERE kb_id_src = ?2 OR kb_id_dst = ?2",
                ] {
                    tx.execute(sql, params![new_kb_id, old_kb_id])
                        .map_err(error::db)?;
                }
            }
            tx.execute(
                "UPDATE kb_meta SET root_dir = ?1, name = ?2, status = 'ready', updated_at = ?3
                 WHERE kb_id = ?4",
                params![root_dir, name, now_ms(), new_kb_id],
            )
            .map_err(error::db)?;
            tx.commit().map_err(error::db)?;
        }
        self.kb_id = new_kb_id.to_owned();
        Ok(())
    }
    /// 读重构断点行（测试/恢复用）。
    pub fn rebuild_state_get(&self, kb_id: &str) -> AppResult<Option<RebuildStateRow>> {
        let guard = self.lock()?;
        let row = guard
            .query_row(
                "SELECT kb_id, op_id, reason, step, done, total, started_at, updated_at \
                 FROM rebuild_state WHERE kb_id = ?1",
                params![kb_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, i64>(4)?,
                        row.get::<_, i64>(5)?,
                        row.get::<_, i64>(6)?,
                        row.get::<_, i64>(7)?,
                    ))
                },
            )
            .optional()
            .map_err(error::db)?;
        match row {
            Some((kb_id, op_id, reason, step, done, total, started_at, updated_at)) => {
                Ok(Some(RebuildStateRow {
                    kb_id,
                    op_id,
                    reason: wire::enum_from_string(&reason)?,
                    step: wire::enum_from_string(&step)?,
                    done: done.max(0) as u32,
                    total: total.max(0) as u32,
                    started_at,
                    updated_at,
                }))
            }
            None => Ok(None),
        }
    }

    /// 全库所有块的 id（重建索引前按 id 删除旧文档/向量点）。
    pub fn all_chunk_ids(&self) -> AppResult<Vec<String>> {
        let guard = self.lock()?;
        let mut statement = guard
            .prepare("SELECT chunk_id FROM chunk WHERE kb_id = ?1")
            .map_err(error::db)?;
        let rows = statement
            .query_map(params![self.kb_id], |row| row.get::<_, String>(0))
            .map_err(error::db)?;
        let mut ids = Vec::new();
        for row in rows {
            ids.push(row.map_err(error::db)?);
        }
        Ok(ids)
    }

    /// 重建成功：清掉该库的断点行（失败/取消时保留，供观测与重跑）。
    pub fn rebuild_state_clear(&self) -> AppResult<()> {
        let guard = self.lock()?;
        guard
            .execute(
                "DELETE FROM rebuild_state WHERE kb_id = ?1",
                params![self.kb_id],
            )
            .map_err(error::db)?;
        Ok(())
    }

    /// 重建成功：把当前库级设置写回 `kb_meta.settings_snapshot`（并同步向量模型/维度），
    /// 这样下次 `collect_rebuild_reasons(meta.settings_snapshot, settings)` 不再重复报差异。
    pub fn meta_update_settings_snapshot(&self, settings: &KbSettings) -> AppResult<()> {
        let json = wire::to_json(settings)?;
        let guard = self.lock()?;
        guard
            .execute(
                "UPDATE kb_meta SET settings_snapshot = ?2, vector_model = ?3, vector_dim = ?4, \
                                   updated_at = ?5 WHERE kb_id = ?1",
                params![
                    self.kb_id,
                    json,
                    settings.embedding.model_id,
                    i64::from(settings.embedding.dim),
                    now_ms()
                ],
            )
            .map_err(error::db)?;
        Ok(())
    }

    /// 索引恢复失败且无法立即重建时：把全部文件节点标成 `stale`（检索据此提示重建）。
    pub fn mark_index_stale(&self) -> AppResult<()> {
        let guard = self.lock()?;
        guard
            .execute(
                "UPDATE file_node SET index_status = 'stale' WHERE kb_id = ?1 AND is_dir = 0",
                params![self.kb_id],
            )
            .map_err(error::db)?;
        Ok(())
    }

    /// 读融合操作行（测试/恢复用）。
    pub fn merge_op_get(&self, op_id: &str) -> AppResult<Option<MergeOpRow>> {
        let guard = self.lock()?;
        let row = guard
            .query_row(
                "SELECT op_id, source_kb_id, target_kb_id, target_rel_dir, mode, conflict, \
                        status, entry_count, done_count, error, created_at, finished_at \
                 FROM merge_op WHERE op_id = ?1",
                params![op_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, String>(6)?,
                        row.get::<_, i64>(7)?,
                        row.get::<_, i64>(8)?,
                        row.get::<_, Option<String>>(9)?,
                        row.get::<_, i64>(10)?,
                        row.get::<_, Option<i64>>(11)?,
                    ))
                },
            )
            .optional()
            .map_err(error::db)?;
        match row {
            Some((
                op_id,
                source_kb_id,
                target_kb_id,
                target_rel_dir,
                mode,
                conflict,
                status,
                entry_count,
                done_count,
                error_json,
                created_at,
                finished_at,
            )) => {
                let error_value = match error_json {
                    Some(text) => Some(
                        serde_json::from_str(&text)
                            .map_err(|_| error::corrupted("invalid json column: merge_op.error"))?,
                    ),
                    None => None,
                };
                Ok(Some(MergeOpRow {
                    op_id,
                    source_kb_id,
                    target_kb_id,
                    target_rel_dir,
                    mode: wire::enum_from_string(&mode)?,
                    conflict: wire::enum_from_string(&conflict)?,
                    status: wire::enum_from_string(&status)?,
                    entry_count: entry_count.max(0) as u32,
                    done_count: done_count.max(0) as u32,
                    error: error_value,
                    created_at,
                    finished_at,
                }))
            }
            None => Ok(None),
        }
    }

    /// 读一次融合的全部 journal 条目（按 seq 升序）。
    pub fn journal_entries(&self, op_id: &str) -> AppResult<Vec<MergeJournalEntry>> {
        let guard = self.lock()?;
        let mut statement = guard
            .prepare(
                "SELECT entry_id, op_id, seq, action, source_path, target_path, status, created_at \
                 FROM merge_journal WHERE op_id = ?1 ORDER BY seq",
            )
            .map_err(error::db)?;
        let rows = statement
            .query_map(params![op_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, i64>(7)?,
                ))
            })
            .map_err(error::db)?;
        let mut entries = Vec::new();
        for row in rows {
            let (entry_id, op_id, seq, action, source_path, target_path, status, created_at) =
                row.map_err(error::db)?;
            entries.push(MergeJournalEntry {
                entry_id,
                op_id,
                seq: seq.max(0) as u32,
                action: wire::enum_from_string(&action)?,
                source_path,
                target_path,
                status: wire::enum_from_string(&status)?,
                created_at: wire::ts(created_at),
            });
        }
        Ok(entries)
    }

    fn lock(&self) -> AppResult<MutexGuard<'_, Connection>> {
        self.conn.lock().map_err(|_| error::poisoned())
    }
}

struct RawMeta {
    kb_id: String,
    name: String,
    root_dir: String,
    status: String,
    created_at: i64,
    updated_at: i64,
    schema_version: i64,
    contract_version: String,
    app_version: String,
    index_version: i64,
    vector_model: String,
    vector_dim: i64,
    settings_snapshot: String,
    stats_files: i64,
    stats_chunks: i64,
    stats_vectors: i64,
    stats_failed: i64,
}

impl RawMeta {
    fn into_row(self) -> AppResult<KbMetaRow> {
        Ok(KbMetaRow {
            kb_id: self.kb_id,
            name: self.name,
            root_dir: self.root_dir,
            status: wire::enum_from_string(&self.status)?,
            created_at: self.created_at,
            updated_at: self.updated_at,
            schema_version: self.schema_version.max(0) as u32,
            contract_version: self.contract_version,
            app_version: self.app_version,
            index_version: self.index_version.max(0) as u64,
            vector_model: self.vector_model,
            vector_dim: self.vector_dim.max(0) as u32,
            settings_snapshot: wire::from_json::<KbSettings>(&self.settings_snapshot)?,
            stats_files: self.stats_files.max(0) as u64,
            stats_chunks: self.stats_chunks.max(0) as u64,
            stats_vectors: self.stats_vectors.max(0) as u64,
            stats_failed: self.stats_failed.max(0) as u32,
        })
    }
}

struct RawFile {
    file_id: String,
    kb_id: String,
    parent_id: Option<String>,
    rel_path: String,
    name: String,
    kind: String,
    is_dir: i64,
    ext: Option<String>,
    size: i64,
    mtime: i64,
    content_hash: Option<String>,
    parse_status: String,
    index_status: String,
    error_code: Option<String>,
    error_message: Option<String>,
    metadata: Option<String>,
    created_at: i64,
    updated_at: i64,
}

impl RawFile {
    fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            file_id: row.get(0)?,
            kb_id: row.get(1)?,
            parent_id: row.get(2)?,
            rel_path: row.get(3)?,
            name: row.get(4)?,
            kind: row.get(5)?,
            is_dir: row.get(6)?,
            ext: row.get(7)?,
            size: row.get(8)?,
            mtime: row.get(9)?,
            content_hash: row.get(10)?,
            parse_status: row.get(11)?,
            index_status: row.get(12)?,
            error_code: row.get(13)?,
            error_message: row.get(14)?,
            metadata: row.get(15)?,
            created_at: row.get(16)?,
            updated_at: row.get(17)?,
        })
    }

    fn into_node(self) -> AppResult<FileNode> {
        let error = match (self.error_code, self.error_message) {
            (Some(code), Some(message)) => Some(FileError { code, message }),
            (Some(code), None) => Some(FileError {
                code,
                message: String::new(),
            }),
            _ => None,
        };
        let metadata = match self.metadata {
            Some(text) => Some(
                serde_json::from_str(&text)
                    .map_err(|_| error::corrupted("invalid file metadata json"))?,
            ),
            None => None,
        };
        Ok(FileNode {
            file_id: self.file_id,
            kb_id: self.kb_id,
            parent_id: self.parent_id,
            rel_path: self.rel_path,
            name: self.name,
            kind: wire::enum_from_string(&self.kind)?,
            is_dir: self.is_dir != 0,
            ext: self.ext,
            size: self.size.max(0) as u64,
            mtime: wire::ts(self.mtime),
            content_hash: self.content_hash,
            parse_status: wire::enum_from_string::<ParseStatus>(&self.parse_status)?,
            index_status: wire::enum_from_string::<IndexStatus>(&self.index_status)?,
            error,
            metadata,
            created_at: wire::ts(self.created_at),
            updated_at: wire::ts(self.updated_at),
        })
    }
}

struct RawChunk {
    chunk_id: String,
    kb_id: String,
    file_id: String,
    seq: i64,
    content: String,
    content_hash: String,
    source_location: String,
    chunk_type: String,
    parent_id: Option<String>,
    token_count: Option<i64>,
    metadata: Option<String>,
}

impl RawChunk {
    fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            chunk_id: row.get(0)?,
            kb_id: row.get(1)?,
            file_id: row.get(2)?,
            seq: row.get(3)?,
            content: row.get(4)?,
            content_hash: row.get(5)?,
            source_location: row.get(6)?,
            chunk_type: row.get(7)?,
            parent_id: row.get(8)?,
            token_count: row.get(9)?,
            metadata: row.get(10)?,
        })
    }

    fn into_chunk(self) -> AppResult<DocumentChunk> {
        let metadata = match self.metadata {
            Some(text) => Some(
                serde_json::from_str(&text)
                    .map_err(|_| error::corrupted("invalid chunk metadata json"))?,
            ),
            None => None,
        };
        Ok(DocumentChunk {
            chunk_id: self.chunk_id,
            kb_id: self.kb_id,
            file_id: self.file_id,
            seq: self.seq.max(0) as u32,
            content: self.content,
            content_hash: self.content_hash,
            source_location: wire::from_json(&self.source_location)?,
            chunk_type: wire::enum_from_string(&self.chunk_type)?,
            parent_id: self.parent_id,
            token_count: self.token_count.map(|value| value.max(0) as u32),
            metadata,
        })
    }
}

impl MetadataRepo for SqliteKbRepo {
    fn kb_meta_get(&self, kb_id: &str) -> AppResult<Option<KbMetaRow>> {
        let guard = self.lock()?;
        let row = guard
            .query_row(
                "SELECT kb_id, name, root_dir, status, created_at, updated_at, schema_version, \
                        contract_version, app_version, index_version, vector_model, vector_dim, \
                        settings_snapshot, stats_files, stats_chunks, stats_vectors, stats_failed \
                 FROM kb_meta WHERE kb_id = ?1",
                params![kb_id],
                |row| {
                    Ok(RawMeta {
                        kb_id: row.get(0)?,
                        name: row.get(1)?,
                        root_dir: row.get(2)?,
                        status: row.get(3)?,
                        created_at: row.get(4)?,
                        updated_at: row.get(5)?,
                        schema_version: row.get(6)?,
                        contract_version: row.get(7)?,
                        app_version: row.get(8)?,
                        index_version: row.get(9)?,
                        vector_model: row.get(10)?,
                        vector_dim: row.get(11)?,
                        settings_snapshot: row.get(12)?,
                        stats_files: row.get(13)?,
                        stats_chunks: row.get(14)?,
                        stats_vectors: row.get(15)?,
                        stats_failed: row.get(16)?,
                    })
                },
            )
            .optional()
            .map_err(error::db)?;
        match row {
            Some(raw) => Ok(Some(raw.into_row()?)),
            None => Ok(None),
        }
    }

    fn kb_meta_incr_index_version(&self, kb_id: &str) -> AppResult<u64> {
        let mut guard = self.lock()?;
        let tx = guard.transaction().map_err(error::db)?;
        let updated = tx
            .execute(
                "UPDATE kb_meta SET index_version = index_version + 1, updated_at = ?2 WHERE kb_id = ?1",
                params![kb_id, now_ms()],
            )
            .map_err(error::db)?;
        if updated == 0 {
            return Err(error::corrupted("kb_meta row is missing"));
        }
        let version: i64 = tx
            .query_row(
                "SELECT index_version FROM kb_meta WHERE kb_id = ?1",
                params![kb_id],
                |row| row.get(0),
            )
            .map_err(error::db)?;
        tx.commit().map_err(error::db)?;
        Ok(version.max(0) as u64)
    }

    fn kb_meta_set_vector(&self, kb_id: &str, model_id: &str, dim: u32) -> AppResult<()> {
        let guard = self.lock()?;
        let updated = guard
            .execute(
                "UPDATE kb_meta SET vector_model = ?2, vector_dim = ?3, updated_at = ?4 WHERE kb_id = ?1",
                params![kb_id, model_id, dim as i64, now_ms()],
            )
            .map_err(error::db)?;
        if updated == 0 {
            return Err(error::corrupted("kb_meta row is missing"));
        }
        Ok(())
    }

    fn file_upsert(&self, nodes: &[FileNode]) -> AppResult<()> {
        if nodes.is_empty() {
            return Ok(());
        }
        let mut guard = self.lock()?;
        let tx = guard.transaction().map_err(error::db)?;
        // 父/子同批写入时，外键必须在提交时统一校验。
        tx.execute_batch("PRAGMA defer_foreign_keys = ON;")
            .map_err(error::db)?;
        {
            let mut statement = tx.prepare(FILE_UPSERT_SQL).map_err(error::db)?;
            for node in nodes {
                let kind = wire::enum_to_string(&node.kind)?;
                let parse_status = wire::enum_to_string(&node.parse_status)?;
                let index_status = wire::enum_to_string(&node.index_status)?;
                let metadata = match node.metadata.as_ref() {
                    Some(value) => Some(
                        serde_json::to_string(value)
                            .map_err(|_| error::corrupted("cannot encode file metadata"))?,
                    ),
                    None => None,
                };
                let (error_code, error_message) = match node.error.as_ref() {
                    Some(failure) => (Some(failure.code.clone()), Some(failure.message.clone())),
                    None => (None, None),
                };
                statement
                    .execute(params![
                        node.file_id,
                        node.kb_id,
                        node.parent_id,
                        node.rel_path,
                        node.name,
                        kind,
                        node.is_dir as i64,
                        node.ext,
                        node.size as i64,
                        wire::ts_ms(&node.mtime)?,
                        node.content_hash,
                        parse_status,
                        index_status,
                        error_code,
                        error_message,
                        metadata,
                        wire::ts_ms(&node.created_at)?,
                        wire::ts_ms(&node.updated_at)?,
                    ])
                    .map_err(error::db)?;
            }
        }
        tx.commit().map_err(error::db)?;
        Ok(())
    }

    fn file_get(&self, kb_id: &str, rel_path: &str) -> AppResult<Option<FileNode>> {
        let guard = self.lock()?;
        let sql =
            format!("SELECT {FILE_COLUMNS} FROM file_node WHERE kb_id = ?1 AND rel_path = ?2");
        let row = guard
            .query_row(&sql, params![kb_id, rel_path], RawFile::read)
            .optional()
            .map_err(error::db)?;
        match row {
            Some(raw) => Ok(Some(raw.into_node()?)),
            None => Ok(None),
        }
    }

    fn file_delete(&self, kb_id: &str, paths: &[String]) -> AppResult<usize> {
        if paths.is_empty() {
            return Ok(0);
        }
        let mut guard = self.lock()?;
        let tx = guard.transaction().map_err(error::db)?;
        let mut removed = 0usize;
        {
            let mut statement = tx
                .prepare("DELETE FROM file_node WHERE kb_id = ?1 AND rel_path = ?2")
                .map_err(error::db)?;
            for path in paths {
                removed += statement.execute(params![kb_id, path]).map_err(error::db)?;
            }
        }
        tx.commit().map_err(error::db)?;
        Ok(removed)
    }

    fn file_children(
        &self,
        kb_id: &str,
        rel_dir: &str,
        offset: u32,
        limit: u32,
    ) -> AppResult<Vec<FileNode>> {
        let guard = self.lock()?;
        let parent: Option<String> = if rel_dir.is_empty() {
            None
        } else {
            guard
                .query_row(
                    "SELECT file_id FROM file_node WHERE kb_id = ?1 AND rel_path = ?2",
                    params![kb_id, rel_dir],
                    |row| row.get(0),
                )
                .optional()
                .map_err(error::db)?
        };

        let mut nodes = Vec::new();
        match parent {
            Some(parent_id) => {
                let sql = format!(
                    "SELECT {FILE_COLUMNS} FROM file_node \
                     WHERE kb_id = ?1 AND parent_id = ?2 ORDER BY is_dir DESC, rel_path LIMIT ?3 OFFSET ?4"
                );
                let mut statement = guard.prepare(&sql).map_err(error::db)?;
                let rows = statement
                    .query_map(
                        params![kb_id, parent_id, limit as i64, offset as i64],
                        RawFile::read,
                    )
                    .map_err(error::db)?;
                for row in rows {
                    nodes.push(row.map_err(error::db)?.into_node()?);
                }
            }
            None => {
                let sql = format!(
                    "SELECT {FILE_COLUMNS} FROM file_node \
                     WHERE kb_id = ?1 AND parent_id IS NULL ORDER BY is_dir DESC, rel_path LIMIT ?2 OFFSET ?3"
                );
                let mut statement = guard.prepare(&sql).map_err(error::db)?;
                let rows = statement
                    .query_map(params![kb_id, limit as i64, offset as i64], RawFile::read)
                    .map_err(error::db)?;
                for row in rows {
                    nodes.push(row.map_err(error::db)?.into_node()?);
                }
            }
        }
        Ok(nodes)
    }

    fn file_hash_get(&self, kb_id: &str, rel_path: &str) -> AppResult<Option<HashRecord>> {
        let guard = self.lock()?;
        let row = guard
            .query_row(
                "SELECT file_id, content_hash, size, mtime, hashed_at FROM file_hash \
                 WHERE kb_id = ?1 AND rel_path = ?2",
                params![kb_id, rel_path],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, i64>(3)?,
                        row.get::<_, i64>(4)?,
                    ))
                },
            )
            .optional()
            .map_err(error::db)?;
        match row {
            Some((file_id, content_hash, size, mtime, hashed_at)) => Ok(Some(HashRecord {
                kb_id: kb_id.to_owned(),
                rel_path: rel_path.to_owned(),
                file_id,
                content_hash,
                size: size.max(0) as u64,
                mtime,
                hashed_at,
            })),
            None => Ok(None),
        }
    }

    fn file_hash_put(&self, record: &HashRecord) -> AppResult<()> {
        let guard = self.lock()?;
        guard
            .execute(
                "INSERT INTO file_hash (file_id, kb_id, rel_path, content_hash, algorithm, size, mtime, hashed_at) \
                 VALUES (?1, ?2, ?3, ?4, 'sha256', ?5, ?6, ?7) \
                 ON CONFLICT(file_id) DO UPDATE SET \
                    rel_path = excluded.rel_path, content_hash = excluded.content_hash, \
                    size = excluded.size, mtime = excluded.mtime, hashed_at = excluded.hashed_at",
                params![
                    record.file_id,
                    record.kb_id,
                    record.rel_path,
                    record.content_hash,
                    record.size as i64,
                    record.mtime,
                    record.hashed_at,
                ],
            )
            .map_err(error::db)?;
        Ok(())
    }

    fn chunk_replace_file(
        &self,
        kb_id: &str,
        file_id: &str,
        chunks: &[DocumentChunk],
    ) -> AppResult<()> {
        let mut guard = self.lock()?;
        let tx = guard.transaction().map_err(error::db)?;
        // 父子块可能同批写入：外键在提交时统一校验。
        tx.execute_batch("PRAGMA defer_foreign_keys = ON;")
            .map_err(error::db)?;
        tx.execute(
            "DELETE FROM chunk WHERE kb_id = ?1 AND file_id = ?2",
            params![kb_id, file_id],
        )
        .map_err(error::db)?;
        {
            let mut statement = tx.prepare(CHUNK_INSERT_SQL).map_err(error::db)?;
            for chunk in chunks {
                let source_location = wire::to_json(&chunk.source_location)?;
                let chunk_type = wire::enum_to_string(&chunk.chunk_type)?;
                let metadata = match chunk.metadata.as_ref() {
                    Some(value) => Some(
                        serde_json::to_string(value)
                            .map_err(|_| error::corrupted("cannot encode chunk metadata"))?,
                    ),
                    None => None,
                };
                statement
                    .execute(params![
                        chunk.chunk_id,
                        chunk.kb_id,
                        chunk.file_id,
                        chunk.seq as i64,
                        chunk.content,
                        chunk.content_hash,
                        source_location,
                        chunk_type,
                        chunk.parent_id,
                        chunk.token_count.map(|value| value as i64),
                        metadata,
                        now_ms(),
                    ])
                    .map_err(error::db)?;
            }
        }
        tx.execute(
            "UPDATE file_node SET index_status = 'indexing', updated_at = ?3 \
             WHERE kb_id = ?1 AND file_id = ?2",
            params![kb_id, file_id, now_ms()],
        )
        .map_err(error::db)?;
        tx.commit().map_err(error::db)?;
        Ok(())
    }

    fn chunk_get(&self, kb_id: &str, chunk_id: &str) -> AppResult<Option<DocumentChunk>> {
        let guard = self.lock()?;
        let row = guard
            .query_row(
                "SELECT chunk_id, kb_id, file_id, seq, content, content_hash, source_location, \
                        chunk_type, parent_id, token_count, metadata \
                 FROM chunk WHERE kb_id = ?1 AND chunk_id = ?2",
                params![kb_id, chunk_id],
                RawChunk::read,
            )
            .optional()
            .map_err(error::db)?;
        match row {
            Some(raw) => Ok(Some(raw.into_chunk()?)),
            None => Ok(None),
        }
    }

    fn chunk_get_many(&self, kb_id: &str, chunk_ids: &[String]) -> AppResult<Vec<DocumentChunk>> {
        if chunk_ids.is_empty() {
            return Ok(Vec::new());
        }
        let guard = self.lock()?;
        let mut chunks = Vec::with_capacity(chunk_ids.len());
        // SQLite 单语句变量上限 999：按 400 个 id 分批（单次检索候选通常远小于此）。
        for batch in chunk_ids.chunks(400) {
            let placeholders = std::iter::repeat_n("?", batch.len())
                .collect::<Vec<_>>()
                .join(",");
            let sql = format!(
                "SELECT chunk_id, kb_id, file_id, seq, content, content_hash, source_location, \
                        chunk_type, parent_id, token_count, metadata \
                 FROM chunk WHERE kb_id = ?1 AND chunk_id IN ({placeholders})"
            );
            let mut statement = guard.prepare(&sql).map_err(error::db)?;
            let mut params_vec: Vec<&dyn rusqlite::ToSql> = Vec::with_capacity(batch.len() + 1);
            params_vec.push(&kb_id);
            for chunk_id in batch {
                params_vec.push(chunk_id);
            }
            let rows = statement
                .query_map(params_vec.as_slice(), RawChunk::read)
                .map_err(error::db)?;
            for row in rows {
                chunks.push(row.map_err(error::db)?.into_chunk()?);
            }
        }
        Ok(chunks)
    }

    fn chunk_ids_by_file(&self, kb_id: &str, file_id: &str) -> AppResult<Vec<String>> {
        let guard = self.lock()?;
        let mut statement = guard
            .prepare("SELECT chunk_id FROM chunk WHERE kb_id = ?1 AND file_id = ?2 ORDER BY seq")
            .map_err(error::db)?;
        let rows = statement
            .query_map(params![kb_id, file_id], |row| row.get::<_, String>(0))
            .map_err(error::db)?;
        let mut ids = Vec::new();
        for row in rows {
            ids.push(row.map_err(error::db)?);
        }
        Ok(ids)
    }

    fn chunk_update_image_path(&self, kb_id: &str, chunk_id: &str, new_rel: &str) -> AppResult<()> {
        let guard = self.lock()?;
        let location = wire::to_json(&SourceLocation::Image {
            file: new_rel.to_owned(),
        })?;
        guard
            .execute(
                "UPDATE chunk SET content = ?3, content_hash = ?4, source_location = ?5 \
                 WHERE kb_id = ?1 AND chunk_id = ?2",
                params![
                    kb_id,
                    chunk_id,
                    new_rel,
                    perknow_core::content_hash(new_rel),
                    location
                ],
            )
            .map_err(error::db)?;
        Ok(())
    }

    fn has_image_chunks(&self, kb_id: &str) -> AppResult<bool> {
        let guard = self.lock()?;
        let exists: i64 = guard
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM chunk WHERE kb_id = ?1 AND chunk_type = 'image')",
                params![kb_id],
                |row| row.get(0),
            )
            .map_err(error::db)?;
        Ok(exists != 0)
    }

    fn sync_task_create(&self, task: &SyncTask) -> AppResult<()> {
        let guard = self.lock()?;
        let exists: Option<i64> = guard
            .query_row(
                "SELECT 1 FROM sync_task WHERE task_id = ?1",
                params![task.task_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(error::db)?;
        if exists.is_some() {
            return Err(AppError::new(
                ErrorCode::Internal,
                "sync task id already exists",
            ));
        }
        let status = wire::enum_to_string(&task.status)?;
        let trigger = wire::enum_to_string(&task.trigger)?;
        let scope = wire::to_json(&task.scope)?;
        let errors = wire::to_json(&task.errors)?;
        let started_at = task.started_at.as_deref().map(wire::ts_ms).transpose()?;
        let finished_at = task.finished_at.as_deref().map(wire::ts_ms).transpose()?;
        guard
            .execute(
                "INSERT INTO sync_task \
                   (task_id, kb_id, status, trigger, scope, total, done, failed, errors, \
                    created_at, started_at, finished_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    task.task_id,
                    task.kb_id,
                    status,
                    trigger,
                    scope,
                    task.total as i64,
                    task.done as i64,
                    task.failed as i64,
                    errors,
                    wire::ts_ms(&task.created_at)?,
                    started_at,
                    finished_at,
                ],
            )
            .map_err(error::db)?;
        Ok(())
    }

    fn sync_task_update(&self, task: &SyncTask) -> AppResult<()> {
        let guard = self.lock()?;
        let status = wire::enum_to_string(&task.status)?;
        let scope = wire::to_json(&task.scope)?;
        let errors = wire::to_json(&task.errors)?;
        let started_at = task.started_at.as_deref().map(wire::ts_ms).transpose()?;
        let finished_at = task.finished_at.as_deref().map(wire::ts_ms).transpose()?;
        let changed = guard
            .execute(
                "UPDATE sync_task SET status = ?2, scope = ?3, total = ?4, done = ?5, \
                    failed = ?6, errors = ?7, started_at = ?8, finished_at = ?9 \
                 WHERE task_id = ?1",
                params![
                    task.task_id,
                    status,
                    scope,
                    task.total as i64,
                    task.done as i64,
                    task.failed as i64,
                    errors,
                    started_at,
                    finished_at,
                ],
            )
            .map_err(error::db)?;
        if changed == 0 {
            return Err(AppError::new(
                ErrorCode::Internal,
                "sync task id does not exist",
            ));
        }
        Ok(())
    }

    fn history_insert(&self, record: &HistoryRecord) -> AppResult<()> {
        if record.hits.len() > 20 {
            return Err(AppError::new(
                ErrorCode::Internal,
                "history snapshot must not exceed 20 hits",
            ));
        }
        let mode = wire::enum_to_string(&record.mode)?;
        let hybrid = wire::to_json(&record.hybrid)?;
        let created_at = wire::ts_ms(&record.created_at)?;
        let summary_json = record.summary.as_ref().map(wire::to_json).transpose()?;
        let prompt_json = record.prompt.as_ref().map(wire::to_json).transpose()?;
        let mut guard = self.lock()?;
        let tx = guard.transaction().map_err(error::db)?;
        tx.execute(
            "INSERT INTO history \
                (history_id, kb_id, query, mode, hybrid, top_k, result_summary, hit_count, degraded, created_at, \
                 summary_json, prompt_json) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                record.history_id,
                record.kb_id,
                record.query,
                mode,
                hybrid,
                record.top_k as i64,
                record.result_summary,
                record.hit_count as i64,
                record.degraded as i64,
                created_at,
                summary_json,
                prompt_json,
            ],
        )
        .map_err(error::db)?;
        {
            let mut statement = tx
                .prepare(
                    "INSERT INTO history_hit \
                        (history_id, rank, chunk_id, file_id, rel_path, file_type, source_location, preview, score, alive) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                )
                .map_err(error::db)?;
            for hit in &record.hits {
                let file_type = wire::enum_to_string(&hit.file_type)?;
                let source_location = wire::to_json(&hit.source_location)?;
                statement
                    .execute(params![
                        record.history_id,
                        hit.rank as i64,
                        hit.chunk_id,
                        hit.file_id,
                        hit.rel_path,
                        file_type,
                        source_location,
                        hit.preview,
                        hit.score as f64,
                        hit.alive as i64,
                    ])
                    .map_err(error::db)?;
            }
        }
        tx.commit().map_err(error::db)?;
        Ok(())
    }

    fn history_list(
        &self,
        kb_id: &str,
        filter: HistoryFilter,
        offset: u32,
        limit: u32,
    ) -> AppResult<HistoryPage> {
        let mut clauses: Vec<&str> = vec!["h.kb_id = ?"];
        let mut values: Vec<SqlValue> = vec![SqlValue::Text(kb_id.to_owned())];
        if let Some(query) = filter
            .query
            .as_deref()
            .map(str::trim)
            .filter(|query| !query.is_empty())
        {
            let escaped = query
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_");
            clauses.push("h.query LIKE ? ESCAPE '\\'");
            values.push(SqlValue::Text(format!("%{escaped}%")));
        }
        if let Some(mode) = filter.mode.as_ref() {
            clauses.push("h.mode = ?");
            values.push(SqlValue::Text(wire::enum_to_string(mode)?));
        }
        if let Some(from) = filter.from.as_ref() {
            clauses.push("h.created_at >= ?");
            values.push(SqlValue::Integer(wire::ts_ms(from)?));
        }
        if let Some(to) = filter.to.as_ref() {
            clauses.push("h.created_at <= ?");
            values.push(SqlValue::Integer(wire::ts_ms(to)?));
        }
        let where_sql = clauses.join(" AND ");

        let guard = self.lock()?;
        let count_sql = format!("SELECT COUNT(*) FROM history h WHERE {where_sql}");
        let total: i64 = guard
            .query_row(&count_sql, params_from_iter(values.iter()), |row| {
                row.get(0)
            })
            .map_err(error::db)?;
        let list_sql = format!(
            "SELECT h.history_id, h.kb_id, h.query, h.mode, h.hybrid, h.top_k, \
                    h.result_summary, h.hit_count, h.degraded, h.created_at, \
                    NULL AS summary_json, NULL AS prompt_json \
             FROM history h WHERE {where_sql} \
             ORDER BY h.created_at DESC, h.history_id DESC LIMIT ? OFFSET ?"
        );
        let mut list_values = values.clone();
        list_values.push(SqlValue::Integer(limit as i64));
        list_values.push(SqlValue::Integer(offset as i64));
        let rows: Vec<HistoryRow> = {
            let mut statement = guard.prepare(&list_sql).map_err(error::db)?;
            let mapped = statement
                .query_map(params_from_iter(list_values.iter()), read_history_row)
                .map_err(error::db)?;
            mapped.collect::<Result<Vec<_>, _>>().map_err(error::db)?
        };
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(history_from_row(&guard, row)?);
        }
        let total = total.max(0) as u32;
        let has_more = (offset as u64) + (items.len() as u64) < total as u64;
        Ok(HistoryPage {
            items,
            total,
            has_more,
        })
    }

    fn history_get(&self, kb_id: &str, id: &str) -> AppResult<Option<HistoryRecord>> {
        let guard = self.lock()?;
        let row = guard
            .query_row(
                "SELECT history_id, kb_id, query, mode, hybrid, top_k, result_summary, \
                        hit_count, degraded, created_at, summary_json, prompt_json \
                 FROM history WHERE kb_id = ?1 AND history_id = ?2",
                params![kb_id, id],
                read_history_row,
            )
            .optional()
            .map_err(error::db)?;
        match row {
            Some(row) => Ok(Some(history_from_row(&guard, row)?)),
            None => Ok(None),
        }
    }

    fn history_delete(&self, kb_id: &str, ids: &[String]) -> AppResult<usize> {
        if ids.is_empty() {
            return Ok(0);
        }
        let mut guard = self.lock()?;
        let tx = guard.transaction().map_err(error::db)?;
        let mut removed = 0usize;
        {
            let mut statement = tx
                .prepare("DELETE FROM history WHERE kb_id = ?1 AND history_id = ?2")
                .map_err(error::db)?;
            for id in ids {
                removed += statement.execute(params![kb_id, id]).map_err(error::db)?;
            }
        }
        tx.commit().map_err(error::db)?;
        Ok(removed)
    }

    fn history_trim(&self, kb_id: &str, keep: u32, max_bytes: u64) -> AppResult<u32> {
        let mut guard = self.lock()?;
        let tx = guard.transaction().map_err(error::db)?;
        // 快速路径（W5-B1）：先做一次聚合统计，未超限直接返回成功（每次检索写历史都会调用本方法，
        // 历史条数增长后逐行相关子查询开销明显）。
        let (count, row_bytes): (i64, i64) = tx
            .query_row(
                "SELECT COUNT(*), \
                        COALESCE(SUM(LENGTH(CAST(query AS BLOB)) + LENGTH(CAST(mode AS BLOB)) \
                                     + LENGTH(CAST(hybrid AS BLOB)) + LENGTH(CAST(result_summary AS BLOB)) \
                                     + COALESCE(LENGTH(CAST(summary_json AS BLOB)), 0) \
                                     + COALESCE(LENGTH(CAST(prompt_json AS BLOB)), 0)), 0) \
                 FROM history WHERE kb_id = ?1",
                params![kb_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(error::db)?;
        let hit_bytes: i64 = tx
            .query_row(
                "SELECT COALESCE(SUM(LENGTH(CAST(hh.rel_path AS BLOB)) + LENGTH(CAST(hh.file_type AS BLOB)) \
                         + LENGTH(CAST(hh.source_location AS BLOB)) + LENGTH(CAST(hh.preview AS BLOB))), 0) \
                 FROM history_hit hh \
                 WHERE hh.history_id IN (SELECT history_id FROM history WHERE kb_id = ?1)",
                params![kb_id],
                |row| row.get(0),
            )
            .map_err(error::db)?;
        let total_bytes = row_bytes.max(0) as u64 + hit_bytes.max(0) as u64;
        if (count.max(0) as u64) <= u64::from(keep) && total_bytes <= max_bytes {
            tx.commit().map_err(error::db)?;
            return Ok(0);
        }
        // 从旧到新；每条历史的“占用字节”按文本列的 UTF-8 字节数估算（含命中快照）。
        let entries: Vec<(String, u64)> = {
            let mut statement = tx
                .prepare(
                    "SELECT h.history_id, \
                        LENGTH(CAST(h.query AS BLOB)) + LENGTH(CAST(h.mode AS BLOB)) \
                        + LENGTH(CAST(h.hybrid AS BLOB)) + LENGTH(CAST(h.result_summary AS BLOB)) \
                        + COALESCE(LENGTH(CAST(h.summary_json AS BLOB)), 0) \
                        + COALESCE(LENGTH(CAST(h.prompt_json AS BLOB)), 0) \
                        + COALESCE((SELECT SUM(LENGTH(CAST(hh.rel_path AS BLOB)) \
                                              + LENGTH(CAST(hh.file_type AS BLOB)) \
                                              + LENGTH(CAST(hh.source_location AS BLOB)) \
                                              + LENGTH(CAST(hh.preview AS BLOB))) \
                                    FROM history_hit hh WHERE hh.history_id = h.history_id), 0) \
                     FROM history h WHERE h.kb_id = ?1 \
                     ORDER BY h.created_at ASC, h.history_id ASC",
                )
                .map_err(error::db)?;
            let mapped = statement
                .query_map(params![kb_id], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
                })
                .map_err(error::db)?;
            mapped
                .collect::<Result<Vec<_>, _>>()
                .map_err(error::db)?
                .into_iter()
                .map(|(id, bytes)| (id, bytes.max(0) as u64))
                .collect()
        };

        let mut remaining = entries.len();
        let mut cursor = 0usize;
        let mut to_delete: Vec<String> = Vec::new();
        // 1) 条数上限：删除最旧的超出部分。
        let keep = keep as usize;
        while remaining > keep && cursor < entries.len() {
            to_delete.push(entries[cursor].0.clone());
            cursor += 1;
            remaining -= 1;
        }
        // 2) 字节上限：继续从剩下的最旧一条开始删，直到总字节数 ≤ max_bytes。
        let mut total_bytes: u64 = entries[cursor..].iter().map(|(_, bytes)| *bytes).sum();
        while total_bytes > max_bytes && cursor < entries.len() {
            let bytes = entries[cursor].1;
            to_delete.push(entries[cursor].0.clone());
            cursor += 1;
            total_bytes = total_bytes.saturating_sub(bytes);
        }
        if to_delete.is_empty() {
            tx.commit().map_err(error::db)?;
            return Ok(0);
        }
        let mut removed = 0usize;
        {
            let mut statement = tx
                .prepare("DELETE FROM history WHERE kb_id = ?1 AND history_id = ?2")
                .map_err(error::db)?;
            for id in &to_delete {
                removed += statement.execute(params![kb_id, id]).map_err(error::db)?;
            }
        }
        tx.commit().map_err(error::db)?;
        Ok(removed as u32)
    }

    fn journal_append(&self, entry: &MergeJournalEntry) -> AppResult<()> {
        let action = wire::enum_to_string(&entry.action)?;
        let status = wire::enum_to_string(&entry.status)?;
        let created_at = wire::ts_ms(&entry.created_at)?;
        let guard = self.lock()?;
        // merge_journal 的 kb_id_src/kb_id_dst 是 NOT NULL；来源取同一 op 的 merge_op 行。
        let ids = guard
            .query_row(
                "SELECT source_kb_id, target_kb_id FROM merge_op WHERE op_id = ?1",
                params![entry.op_id],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()
            .map_err(error::db)?;
        let (src, dst) =
            ids.ok_or_else(|| error::corrupted("merge_op row is missing for the journal entry"))?;
        guard
            .execute(
                "INSERT INTO merge_journal \
                   (entry_id, op_id, seq, kb_id_src, kb_id_dst, action, source_path, target_path, \
                    status, created_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10) \
                 ON CONFLICT(entry_id) DO UPDATE SET \
                   action = excluded.action, source_path = excluded.source_path, \
                   target_path = excluded.target_path, status = excluded.status",
                params![
                    entry.entry_id,
                    entry.op_id,
                    i64::from(entry.seq),
                    src,
                    dst,
                    action,
                    entry.source_path,
                    entry.target_path,
                    status,
                    created_at,
                ],
            )
            .map_err(error::db)?;
        Ok(())
    }

    fn merge_op_put(&self, op: &MergeOpRow) -> AppResult<()> {
        let mode = wire::enum_to_string(&op.mode)?;
        let conflict = wire::enum_to_string(&op.conflict)?;
        let status = wire::enum_to_string(&op.status)?;
        let error_json = match op.error.as_ref() {
            Some(value) => Some(
                serde_json::to_string(value)
                    .map_err(|_| error::corrupted("cannot encode merge error"))?,
            ),
            None => None,
        };
        let guard = self.lock()?;
        guard
            .execute(
                "INSERT INTO merge_op \
                   (op_id, source_kb_id, target_kb_id, target_rel_dir, mode, conflict, status, \
                    entry_count, done_count, error, created_at, finished_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12) \
                 ON CONFLICT(op_id) DO UPDATE SET \
                   source_kb_id = excluded.source_kb_id, target_kb_id = excluded.target_kb_id, \
                   target_rel_dir = excluded.target_rel_dir, mode = excluded.mode, \
                   conflict = excluded.conflict, status = excluded.status, \
                   entry_count = excluded.entry_count, done_count = excluded.done_count, \
                   error = excluded.error, finished_at = excluded.finished_at",
                params![
                    op.op_id,
                    op.source_kb_id,
                    op.target_kb_id,
                    op.target_rel_dir,
                    mode,
                    conflict,
                    status,
                    i64::from(op.entry_count),
                    i64::from(op.done_count),
                    error_json,
                    op.created_at,
                    op.finished_at,
                ],
            )
            .map_err(error::db)?;
        Ok(())
    }

    fn rebuild_state_put(&self, state: &RebuildStateRow) -> AppResult<()> {
        let reason = wire::enum_to_string(&state.reason)?;
        let step = wire::enum_to_string(&state.step)?;
        let guard = self.lock()?;
        guard
            .execute(
                "INSERT INTO rebuild_state \
                   (kb_id, op_id, reason, step, done, total, started_at, updated_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) \
                 ON CONFLICT(kb_id) DO UPDATE SET \
                   op_id = excluded.op_id, reason = excluded.reason, step = excluded.step, \
                   done = excluded.done, total = excluded.total, \
                   started_at = excluded.started_at, updated_at = excluded.updated_at",
                params![
                    state.kb_id,
                    state.op_id,
                    reason,
                    step,
                    i64::from(state.done),
                    i64::from(state.total),
                    state.started_at,
                    state.updated_at,
                ],
            )
            .map_err(error::db)?;
        Ok(())
    }

    fn tx<T, F>(&self, f: F) -> AppResult<T>
    where
        F: FnOnce(&dyn RepoTx) -> AppResult<T>,
    {
        let mut guard = self.lock()?;
        let tx = guard.transaction().map_err(error::db)?;
        // 句柄的作用域必须显式结束：借用在块结束时失效，之后才能 move `tx` 去 commit。
        // （不要用 `drop(handle)`：`TxHandle` 没有 Drop 实现，clippy 会拒绝 `drop_non_drop`。）
        let value = {
            let handle = TxHandle { tx: &tx };
            f(&handle)?
        };
        tx.commit().map_err(error::db)?;
        Ok(value)
    }
}

/// [`RepoTx`] 的实现：只包住 `rusqlite::Transaction`，不向闭包暴露连接。
struct TxHandle<'a, 'c> {
    /// 保留给 W2+ 通过 `tx` 执行的写操作；W1 的闭包只用它作为能力证明。
    #[allow(dead_code)]
    tx: &'a Transaction<'c>,
}

impl RepoTx for TxHandle<'_, '_> {}

#[cfg(test)]
mod tests {
    use super::*;
    use perknow_contracts::{ChunkType, FileKind, SourceLocation};

    const TS: &str = "2026-12-06T00:00:00.000Z";

    fn repo() -> SqliteKbRepo {
        SqliteKbRepo::open("kb-test", Path::new(":memory:")).expect("open in-memory kb")
    }

    fn node(file_id: &str, rel_path: &str) -> FileNode {
        FileNode {
            file_id: file_id.to_owned(),
            kb_id: "kb-test".to_owned(),
            parent_id: None,
            rel_path: rel_path.to_owned(),
            name: rel_path.to_owned(),
            kind: FileKind::Markdown,
            is_dir: false,
            ext: Some("md".to_owned()),
            size: 12,
            mtime: TS.to_owned(),
            content_hash: Some("a".repeat(64)),
            parse_status: ParseStatus::Parsed,
            index_status: IndexStatus::Pending,
            error: None,
            metadata: None,
            created_at: TS.to_owned(),
            updated_at: TS.to_owned(),
        }
    }

    fn chunk(chunk_id: &str, seq: u32) -> DocumentChunk {
        DocumentChunk {
            chunk_id: chunk_id.to_owned(),
            kb_id: "kb-test".to_owned(),
            file_id: "file-1".to_owned(),
            seq,
            content: "hello".to_owned(),
            content_hash: "b".repeat(64),
            source_location: SourceLocation::Text {
                line_start: 1,
                line_end: 1,
                col_start: 0,
                col_end: 0,
            },
            chunk_type: ChunkType::Text,
            parent_id: None,
            token_count: Some(3),
            metadata: None,
        }
    }

    #[test]
    fn file_node_roundtrip_keeps_timestamps_and_enums() {
        let repo = repo();
        repo.file_upsert(&[node("file-1", "notes/a.md")])
            .expect("upsert file");

        let stored = repo
            .file_get("kb-test", "notes/a.md")
            .expect("read file")
            .expect("file exists");
        assert_eq!(stored.file_id, "file-1");
        assert_eq!(stored.mtime, TS, "mtime must round-trip through epoch ms");
        assert_eq!(stored.kind, FileKind::Markdown);
        assert_eq!(stored.parse_status, ParseStatus::Parsed);

        let children = repo
            .file_children("kb-test", "", 0, 10)
            .expect("list children");
        assert_eq!(children.len(), 1);

        let removed = repo
            .file_delete("kb-test", &["notes/a.md".to_owned()])
            .expect("delete file");
        assert_eq!(removed, 1);
        assert!(repo
            .file_get("kb-test", "notes/a.md")
            .expect("read file")
            .is_none());
    }

    #[test]
    fn chunk_replace_replaces_and_reads_back() {
        let repo = repo();
        repo.file_upsert(&[node("file-1", "notes/a.md")])
            .expect("upsert file");
        repo.chunk_replace_file("kb-test", "file-1", &[chunk("c1", 0), chunk("c2", 1)])
            .expect("replace chunks");

        let ids = repo
            .chunk_ids_by_file("kb-test", "file-1")
            .expect("chunk ids");
        assert_eq!(ids, vec!["c1".to_owned(), "c2".to_owned()]);
        let stored = repo
            .chunk_get("kb-test", "c1")
            .expect("read chunk")
            .expect("chunk exists");
        assert_eq!(stored.content, "hello");
        assert_eq!(stored.source_location, chunk("c1", 0).source_location);

        repo.chunk_replace_file("kb-test", "file-1", &[chunk("c3", 0)])
            .expect("replace chunks again");
        assert_eq!(
            repo.chunk_ids_by_file("kb-test", "file-1")
                .expect("chunk ids"),
            vec!["c3".to_owned()]
        );
    }

    #[test]
    fn file_hash_roundtrip() {
        let repo = repo();
        repo.file_upsert(&[node("file-1", "notes/a.md")])
            .expect("upsert file");
        let record = HashRecord {
            kb_id: "kb-test".to_owned(),
            rel_path: "notes/a.md".to_owned(),
            file_id: "file-1".to_owned(),
            content_hash: "c".repeat(64),
            size: 12,
            mtime: 1_766_000_000_000,
            hashed_at: 1_766_000_001_000,
        };
        repo.file_hash_put(&record).expect("put hash");
        let stored = repo
            .file_hash_get("kb-test", "notes/a.md")
            .expect("read hash")
            .expect("hash exists");
        assert_eq!(stored, record);
    }

    #[test]
    fn meta_incr_index_version_requires_row_and_increments() {
        let repo = repo();
        assert!(
            repo.kb_meta_incr_index_version("kb-test").is_err(),
            "missing kb_meta row must fail"
        );

        {
            let guard = repo.lock().expect("lock connection");
            guard
                .execute(
                    "INSERT INTO kb_meta \
                       (kb_id, name, root_dir, status, created_at, updated_at, schema_version, \
                        contract_version, app_version, index_version, vector_model, vector_dim, \
                        settings_snapshot) \
                     VALUES (?1, 't', '/r', 'ready', 0, 0, 1, '0.1.1', '0.1.0', 0, 'm', 768, '{}')",
                    params!["kb-test"],
                )
                .expect("insert kb_meta");
        }

        assert_eq!(repo.kb_meta_incr_index_version("kb-test").expect("incr"), 1);
        assert_eq!(repo.kb_meta_incr_index_version("kb-test").expect("incr"), 2);
    }

    #[test]
    fn file_children_puts_directories_first() {
        let repo = repo();
        let mut dir = node("dir-1", "z-dir");
        dir.is_dir = true;
        dir.kind = FileKind::Other;
        dir.ext = None;
        dir.size = 0;
        dir.content_hash = None;
        dir.parse_status = ParseStatus::Skipped;
        let file = node("file-1", "a.md");
        repo.file_upsert(&[dir, file]).expect("seed nodes");
        let children = repo.file_children("kb-test", "", 0, 10).expect("children");
        assert_eq!(children.len(), 2);
        assert!(children[0].is_dir);
        assert_eq!(children[0].rel_path, "z-dir");
        assert!(!children[1].is_dir);
    }

    #[test]
    fn sync_task_create_and_update_roundtrip() {
        use perknow_contracts::{SyncScope, SyncTask, SyncTaskStatus, SyncTrigger};
        let repo = repo();
        let mut task = SyncTask {
            task_id: "task-1".to_owned(),
            kb_id: "kb-test".to_owned(),
            status: SyncTaskStatus::Queued,
            scope: SyncScope::All,
            total: 0,
            done: 0,
            failed: 0,
            errors: Vec::new(),
            created_at: TS.to_owned(),
            started_at: None,
            finished_at: None,
            trigger: SyncTrigger::Manual,
        };
        repo.sync_task_create(&task).expect("create task");
        task.status = SyncTaskStatus::Running;
        task.started_at = Some(TS.to_owned());
        repo.sync_task_update(&task).expect("update task");
        {
            let guard = repo.lock().expect("lock");
            let row: (String, String, Option<i64>) = guard
                .query_row(
                    "SELECT status, trigger, started_at FROM sync_task WHERE task_id = 'task-1'",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .expect("read task");
            assert_eq!(row.0, "running");
            assert_eq!(row.1, "manual");
            assert!(row.2.is_some());
        }
        task.status = SyncTaskStatus::Succeeded;
        task.finished_at = Some(TS.to_owned());
        repo.sync_task_update(&task).expect("finish task");
        assert!(repo
            .sync_task_update(&SyncTask {
                task_id: "missing".to_owned(),
                ..task
            })
            .is_err());
    }
}
