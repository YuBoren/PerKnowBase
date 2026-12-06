//! `app.sqlite3` 的实现：应用设置 + 知识库注册表（`contracts/data-model.md` §4.1）。
//!
//! 只有本文件拼这两个表的 SQL；其他 crate 通过 [`crate::ports::AppRepo`] 访问。

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use perknow_contracts::{
    AppError, AppResult, AppSettings, ErrorCode, KbStats, KbStatus, KbSummary, CONTRACT_VERSION,
};
use perknow_core::now_ms;
use rusqlite::{params, Connection, OptionalExtension};

use crate::conn;
use crate::error;
use crate::migrations;
use crate::ports::AppRepo;
use crate::wire;

/// 注册表查询列（顺序与 [`RawRegistry`] 一致）。
const REGISTRY_COLUMNS: &str = "kb_id, name, root_dir, status, app_version, schema_version, \
     last_opened_at, stats_files, stats_chunks, size_bytes";

/// `app.sqlite3` 连接持有者：一个进程内串行访问（`Mutex`）。
pub struct SqliteAppRepo {
    conn: Mutex<Connection>,
}

impl SqliteAppRepo {
    /// 打开（必要时创建）应用库并执行 app 迁移链。
    pub fn open(path: &Path) -> AppResult<Self> {
        let mut conn = conn::open(path)?;
        migrations::run_app(&mut conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn lock(&self) -> AppResult<MutexGuard<'_, Connection>> {
        self.conn.lock().map_err(|_| error::poisoned())
    }
}

/// 注册表行的原始形态（字符串/整数，转换在 Rust 侧做，失败即 `KB_CORRUPTED`）。
struct RawRegistry {
    kb_id: String,
    name: String,
    root_dir: String,
    status: String,
    app_version: String,
    schema_version: i64,
    last_opened_at: Option<i64>,
    stats_files: i64,
    stats_chunks: i64,
    size_bytes: i64,
}

impl RawRegistry {
    fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            kb_id: row.get(0)?,
            name: row.get(1)?,
            root_dir: row.get(2)?,
            status: row.get(3)?,
            app_version: row.get(4)?,
            schema_version: row.get(5)?,
            last_opened_at: row.get(6)?,
            stats_files: row.get(7)?,
            stats_chunks: row.get(8)?,
            size_bytes: row.get(9)?,
        })
    }

    fn into_summary(self) -> AppResult<KbSummary> {
        Ok(KbSummary {
            kb_id: self.kb_id,
            name: self.name,
            root_dir: self.root_dir,
            status: wire::enum_from_string::<KbStatus>(&self.status)?,
            last_opened_at: self.last_opened_at.map(wire::ts),
            stats: KbStats {
                files: self.stats_files.max(0) as u64,
                chunks: self.stats_chunks.max(0) as u64,
                // 注册表不缓存向量数/失败数（列见 data-model §4.1），由 kb_list 后续按库统计补。
                vectors: 0,
                fail_count: 0,
                size_bytes: self.size_bytes.max(0) as u64,
            },
            app_version: self.app_version,
            schema_version: self.schema_version.max(0) as u32,
            in_flight_op: None,
        })
    }
}

impl AppRepo for SqliteAppRepo {
    fn app_settings_get(&self) -> AppResult<Option<AppSettings>> {
        let guard = self.lock()?;
        let row: Option<String> = guard
            .query_row("SELECT json FROM app_settings WHERE id = 1", [], |row| {
                row.get(0)
            })
            .optional()
            .map_err(error::db)?;
        match row {
            Some(json) => Ok(Some(wire::from_json::<AppSettings>(&json)?)),
            None => Ok(None),
        }
    }

    fn app_settings_put(&self, settings: &AppSettings) -> AppResult<()> {
        let json = wire::to_json(settings)?;
        let guard = self.lock()?;
        guard
            .execute(
                "INSERT INTO app_settings (id, json, updated_at) VALUES (1, ?1, ?2) \
                 ON CONFLICT(id) DO UPDATE SET json = excluded.json, updated_at = excluded.updated_at",
                params![json, now_ms()],
            )
            .map_err(error::db)?;
        Ok(())
    }

    fn registry_list(&self) -> AppResult<Vec<KbSummary>> {
        let guard = self.lock()?;
        let sql = format!(
            "SELECT {REGISTRY_COLUMNS} FROM kb_registry \
             ORDER BY CASE WHEN last_opened_at IS NULL THEN 1 ELSE 0 END, \
                      last_opened_at DESC, name"
        );
        let mut statement = guard.prepare(&sql).map_err(error::db)?;
        let rows = statement
            .query_map([], RawRegistry::read)
            .map_err(error::db)?;
        let mut summaries = Vec::new();
        for row in rows {
            summaries.push(row.map_err(error::db)?.into_summary()?);
        }
        Ok(summaries)
    }

    fn registry_get(&self, kb_id: &str) -> AppResult<Option<KbSummary>> {
        let guard = self.lock()?;
        let sql = format!("SELECT {REGISTRY_COLUMNS} FROM kb_registry WHERE kb_id = ?1");
        let row = guard
            .query_row(&sql, params![kb_id], RawRegistry::read)
            .optional()
            .map_err(error::db)?;
        match row {
            Some(raw) => Ok(Some(raw.into_summary()?)),
            None => Ok(None),
        }
    }

    fn registry_put(&self, summary: &KbSummary) -> AppResult<()> {
        let status = wire::enum_to_string(&summary.status)?;
        let last_opened = match summary.last_opened_at.as_deref() {
            Some(text) => Some(wire::ts_ms(text)?),
            None => None,
        };
        let guard = self.lock()?;
        guard
            .execute(
                "INSERT INTO kb_registry \
                   (kb_id, name, root_dir, status, app_version, schema_version, contract_version, \
                    created_at, last_opened_at, stats_files, stats_chunks, size_bytes) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12) \
                 ON CONFLICT(kb_id) DO UPDATE SET \
                   name = excluded.name, root_dir = excluded.root_dir, status = excluded.status, \
                   app_version = excluded.app_version, schema_version = excluded.schema_version, \
                   last_opened_at = excluded.last_opened_at, \
                   stats_files = excluded.stats_files, stats_chunks = excluded.stats_chunks, \
                   size_bytes = excluded.size_bytes",
                params![
                    summary.kb_id,
                    summary.name,
                    summary.root_dir,
                    status,
                    summary.app_version,
                    summary.schema_version as i64,
                    CONTRACT_VERSION,
                    now_ms(),
                    last_opened,
                    summary.stats.files as i64,
                    summary.stats.chunks as i64,
                    summary.stats.size_bytes as i64,
                ],
            )
            .map_err(error::db)?;
        Ok(())
    }

    fn registry_set_status(&self, kb_id: &str, status: KbStatus) -> AppResult<()> {
        let encoded = wire::enum_to_string(&status)?;
        let guard = self.lock()?;
        let updated = guard
            .execute(
                "UPDATE kb_registry SET status = ?2 WHERE kb_id = ?1",
                params![kb_id, encoded],
            )
            .map_err(error::db)?;
        if updated == 0 {
            return Err(AppError::new(
                ErrorCode::KbNotFound,
                "knowledge base is not registered",
            ));
        }
        Ok(())
    }

    fn registry_touch_opened(&self, kb_id: &str) -> AppResult<()> {
        let guard = self.lock()?;
        let updated = guard
            .execute(
                "UPDATE kb_registry SET last_opened_at = ?2 WHERE kb_id = ?1",
                params![kb_id, now_ms()],
            )
            .map_err(error::db)?;
        if updated == 0 {
            return Err(AppError::new(
                ErrorCode::KbNotFound,
                "knowledge base is not registered",
            ));
        }
        Ok(())
    }

    fn registry_delete(&self, kb_id: &str) -> AppResult<usize> {
        let guard = self.lock()?;
        let deleted = guard
            .execute("DELETE FROM kb_registry WHERE kb_id = ?1", params![kb_id])
            .map_err(error::db)?;
        Ok(deleted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> SqliteAppRepo {
        SqliteAppRepo::open(Path::new(":memory:")).expect("open in-memory app db")
    }

    fn summary(kb_id: &str, root_dir: &str) -> KbSummary {
        KbSummary {
            kb_id: kb_id.to_owned(),
            name: "演示库".to_owned(),
            root_dir: root_dir.to_owned(),
            status: KbStatus::Ready,
            last_opened_at: None,
            stats: KbStats::default(),
            app_version: "0.1.0".to_owned(),
            schema_version: 1,
            in_flight_op: None,
        }
    }

    #[test]
    fn registry_roundtrip_and_touch() {
        let repo = repo();
        assert!(repo.registry_get("kb-1").expect("read").is_none());

        repo.registry_put(&summary("kb-1", "/kbs/kb-1"))
            .expect("put");
        let loaded = repo.registry_get("kb-1").expect("read").expect("exists");
        assert_eq!(loaded.name, "演示库");
        assert_eq!(loaded.status, KbStatus::Ready);
        assert!(loaded.last_opened_at.is_none());

        repo.registry_touch_opened("kb-1").expect("touch opened");
        let touched = repo.registry_get("kb-1").expect("read").expect("exists");
        assert!(touched.last_opened_at.is_some());

        repo.registry_set_status("kb-1", KbStatus::Busy)
            .expect("set status");
        let busy = repo.registry_get("kb-1").expect("read").expect("exists");
        assert_eq!(busy.status, KbStatus::Busy);

        assert_eq!(repo.registry_list().expect("list").len(), 1);
        assert_eq!(repo.registry_delete("kb-1").expect("delete"), 1);
        assert!(repo.registry_get("kb-1").expect("read").is_none());
    }

    #[test]
    fn updating_missing_registry_row_reports_not_found() {
        let repo = repo();
        let error = repo
            .registry_set_status("missing", KbStatus::Ready)
            .expect_err("missing row must fail");
        assert_eq!(error.code, ErrorCode::KbNotFound);
        let error = repo
            .registry_touch_opened("missing")
            .expect_err("missing row must fail");
        assert_eq!(error.code, ErrorCode::KbNotFound);
    }
}
