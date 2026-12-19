//! SQLite 连接与事务：PRAGMA 集中在这里，其他模块不直接建连接。
//!
//! PRAGMA 来自 `contracts/data-model.md` §4 表头：`journal_mode=WAL`、`foreign_keys=ON`、
//! `busy_timeout=5000`。用 `execute_batch` 执行（会丢弃 `PRAGMA` 的返回行）。

use std::path::Path;

use perknow_contracts::{AppError, AppResult, ErrorCode};
use rusqlite::{Connection, OpenFlags, Transaction};

use crate::error;

/// 打开/创建数据库并配置 PRAGMA。
pub fn open(path: &Path) -> AppResult<Connection> {
    let conn = Connection::open(path).map_err(|_| error::open_failed())?;
    configure(&conn)?;
    Ok(conn)
}

/// 只读打开已存在的库：不建文件、不跑迁移、不改 journal 模式。
pub fn open_readonly(path: &Path) -> AppResult<Connection> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|_| AppError::new(ErrorCode::PathNotFound, "database file is missing"))?;
    conn.execute_batch("PRAGMA busy_timeout=5000; PRAGMA temp_store=MEMORY;")
        .map_err(error::db)?;
    Ok(conn)
}

/// 写前设置：WAL + 外键 + 5s 忙等待 + 临时表/排序走内存
/// （受限环境下系统 TEMP 不可写，级联删除排序会报 `unable to open database file`）。
fn configure(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000; PRAGMA temp_store=MEMORY;",
    )
    .map_err(error::db)
}

/// 单事务执行闭包：闭包返回 `Err` 时整体回滚（`Transaction` drop 即回滚）。
pub fn with_transaction<T>(
    conn: &mut Connection,
    f: impl FnOnce(&Transaction<'_>) -> AppResult<T>,
) -> AppResult<T> {
    let tx = conn.transaction().map_err(error::db)?;
    let value = f(&tx)?;
    tx.commit().map_err(error::db)?;
    Ok(value)
}
