//! 迁移 runner：两条链（app / kb）、账本、checksum 校验。
//!
//! 规则见 `crates/storage/migrations/README.md` 与 `contracts/data-model.md` §4.4：
//! - 脚本用 `include_str!` 在编译期嵌入，运行时不依赖源码目录（安装包也能跑）。
//! - 账本记录 `(version, applied_at, checksum)`；checksum 不符说明历史脚本被改过 → `KB_CORRUPTED`。
//! - 脚本里的 `PRAGMA` 行在事务内非法（`journal_mode` 不能在事务中改），因此执行前剥离；
//!   PRAGMA 由 `conn::open` 统一设置。

use perknow_contracts::{AppResult, SCHEMA_VERSION};
use perknow_core::{now_ms, sha256_hex};
use rusqlite::{params, Connection};

use crate::error;

/// 一个迁移脚本。
#[derive(Debug, Clone, Copy)]
pub struct Migration {
    /// 版本号（= 文件名前缀）。
    pub version: u32,
    /// 文件名，便于日志（不含路径）。
    pub name: &'static str,
    /// 脚本正文。
    pub sql: &'static str,
}

/// 应用级链。
pub const APP_MIGRATIONS: &[Migration] = &[Migration {
    version: 1,
    name: "0001_init",
    sql: include_str!("../migrations/app/0001_init.sql"),
}];

/// 知识库链。
pub const KB_MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "0001_init",
        sql: include_str!("../migrations/kb/0001_init.sql"),
    },
    Migration {
        version: 2,
        name: "0002_file_is_dir",
        sql: include_str!("../migrations/kb/0002_file_is_dir.sql"),
    },
    Migration {
        version: 3,
        name: "0003_history_snapshots",
        sql: include_str!("../migrations/kb/0003_history_snapshots.sql"),
    },
];

/// 应用级库的账本表名。
pub const APP_LEDGER: &str = "app_schema_migrations";
/// 知识库的账本表名。
pub const KB_LEDGER: &str = "schema_migrations";

/// 执行 app 链，返回已应用的最高版本。
pub fn run_app(conn: &mut Connection) -> AppResult<u32> {
    run_chain(conn, APP_LEDGER, APP_MIGRATIONS)
}

/// 执行 kb 链，返回已应用的最高版本。
pub fn run_kb(conn: &mut Connection) -> AppResult<u32> {
    run_chain(conn, KB_LEDGER, KB_MIGRATIONS)
}

/// 读账本最高版本（不执行迁移）；表不存在视为 0。
pub fn applied_version(conn: &Connection, ledger: &str) -> AppResult<u32> {
    let sql = format!("SELECT COALESCE(MAX(version), 0) FROM {ledger}");
    match conn.query_row(&sql, [], |row| row.get::<_, u32>(0)) {
        Ok(version) => Ok(version),
        // 空库还没有账本表：视为未迁移。
        Err(rusqlite::Error::SqliteFailure(_, _)) => Ok(0),
        Err(source) => Err(error::db(source)),
    }
}

fn run_chain(conn: &mut Connection, ledger: &str, chain: &[Migration]) -> AppResult<u32> {
    let create = format!(
        "CREATE TABLE IF NOT EXISTS {ledger} (version INTEGER PRIMARY KEY, applied_at INTEGER NOT NULL, checksum TEXT NOT NULL)"
    );
    conn.execute_batch(&create).map_err(error::db)?;

    let applied = applied_entries(conn, ledger)?;
    for migration in chain {
        let checksum = sha256_hex(migration.sql.as_bytes());
        if let Some(known) = applied.iter().find(|(v, _)| *v == migration.version) {
            if known.1 != checksum {
                return Err(error::corrupted(
                    "migration checksum mismatch (migration scripts must not be modified)",
                ));
            }
            continue;
        }
        let body = strip_pragmas(migration.sql);
        let tx = conn.transaction().map_err(error::db)?;
        tx.execute_batch(&body).map_err(error::db)?;
        let insert =
            format!("INSERT INTO {ledger} (version, applied_at, checksum) VALUES (?1, ?2, ?3)");
        tx.execute(&insert, params![migration.version, now_ms(), checksum])
            .map_err(error::db)?;
        tx.commit().map_err(error::db)?;
    }

    Ok(chain.iter().map(|m| m.version).max().unwrap_or(0))
}

fn applied_entries(conn: &Connection, ledger: &str) -> AppResult<Vec<(u32, String)>> {
    let sql = format!("SELECT version, checksum FROM {ledger} ORDER BY version");
    let mut statement = conn.prepare(&sql).map_err(error::db)?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, u32>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(error::db)?;
    let mut entries = Vec::new();
    for row in rows {
        entries.push(row.map_err(error::db)?);
    }
    Ok(entries)
}

/// 去掉脚本里的 `PRAGMA` 行（事务内不允许改 journal_mode）。
fn strip_pragmas(sql: &str) -> String {
    let kept: Vec<&str> = sql
        .lines()
        .filter(|line| !line.trim_start().to_ascii_uppercase().starts_with("PRAGMA"))
        .collect();
    let mut body = kept.join("\n");
    body.push('\n');
    body
}

/// 本 crate 支持的库表版本上限（与 `SCHEMA_VERSION` 一致，供 KB_SCHEMA_TOO_NEW 判定）。
pub const SUPPORTED_SCHEMA_VERSION: u32 = SCHEMA_VERSION;

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::{params, Connection};

    fn memory() -> Connection {
        Connection::open_in_memory().expect("in-memory sqlite")
    }

    #[test]
    fn app_chain_creates_registry_and_is_idempotent() {
        let mut conn = memory();
        assert_eq!(run_app(&mut conn).expect("first run"), 1);
        assert_eq!(run_app(&mut conn).expect("second run"), 1);

        let found: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='kb_registry'",
                [],
                |row| row.get(0),
            )
            .expect("count tables");
        assert_eq!(found, 1);
    }

    #[test]
    fn kb_chain_creates_core_tables() {
        let mut conn = memory();
        assert_eq!(run_kb(&mut conn).expect("migrate"), 3);
        for table in ["kb_meta", "file_node", "file_hash", "chunk", "settings"] {
            let found: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name = ?1",
                    params![table],
                    |row| row.get(0),
                )
                .expect("count tables");
            assert_eq!(found, 1, "missing table {table}");
        }
        assert_eq!(
            applied_version(&conn, KB_LEDGER).expect("applied version"),
            3
        );
        let has_is_dir: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('file_node') WHERE name = 'is_dir'",
                [],
                |row| row.get(0),
            )
            .expect("is_dir column");
        assert_eq!(has_is_dir, 1);
        for column in ["summary_json", "prompt_json"] {
            let found: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM pragma_table_info('history') WHERE name = ?1",
                    params![column],
                    |row| row.get(0),
                )
                .expect("history column");
            assert_eq!(found, 1, "missing history column {column}");
        }
    }

    #[test]
    fn modified_script_is_rejected() {
        let mut conn = memory();
        run_kb(&mut conn).expect("migrate");
        conn.execute("UPDATE schema_migrations SET checksum = 'deadbeef'", [])
            .expect("tamper ledger");
        let error = run_kb(&mut conn).expect_err("checksum mismatch must fail");
        assert_eq!(error.code, perknow_contracts::ErrorCode::KbCorrupted);
    }

    #[test]
    fn migration_0003_marks_legacy_docx_with_valid_enum_values() {
        let conn = memory();
        conn.execute_batch(
            "CREATE TABLE history (history_id TEXT PRIMARY KEY);
             CREATE TABLE file_node (file_id TEXT PRIMARY KEY, kind TEXT NOT NULL, \
                 parse_status TEXT NOT NULL, index_status TEXT NOT NULL);
             INSERT INTO file_node VALUES ('old-docx', 'docx', 'parsed', 'indexed');
             INSERT INTO file_node VALUES ('md', 'markdown', 'parsed', 'indexed');
             INSERT INTO file_node VALUES ('failed-docx', 'docx', 'failed', 'indexed');",
        )
        .expect("old schema");
        let sql = KB_MIGRATIONS
            .iter()
            .find(|migration| migration.version == 3)
            .expect("migration 3")
            .sql;
        conn.execute_batch(sql).expect("apply 0003");

        let status: (String, String) = conn
            .query_row(
                "SELECT parse_status, index_status FROM file_node WHERE file_id = 'old-docx'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("docx status");
        assert_eq!(status, ("pending".to_owned(), "stale".to_owned()));
        let untouched: (String, String) = conn
            .query_row(
                "SELECT parse_status, index_status FROM file_node WHERE file_id = 'md'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("md status");
        assert_eq!(untouched, ("parsed".to_owned(), "indexed".to_owned()));
        let failed: String = conn
            .query_row(
                "SELECT parse_status FROM file_node WHERE file_id = 'failed-docx'",
                [],
                |row| row.get(0),
            )
            .expect("failed status");
        assert_eq!(failed, "failed");
        for column in ["summary_json", "prompt_json"] {
            let found: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM pragma_table_info('history') WHERE name = ?1",
                    params![column],
                    |row| row.get(0),
                )
                .expect("history column");
            assert_eq!(found, 1);
        }
    }
}
