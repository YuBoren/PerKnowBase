//! rusqlite 错误 → `AppError` 的唯一转换点（本 crate 是唯一 SQL 出口，BAN-03）。
//!
//! 规则（BAN-16）：错误文本不得带绝对路径；打开文件失败只报“无法打开数据库文件”，不拼接路径。

use perknow_contracts::{AppError, ErrorCode};

/// 数据库执行失败（约束冲突、语法、锁等待超时等）→ `IO_ERROR`（可重试）。
pub(crate) fn db(source: rusqlite::Error) -> AppError {
    AppError::new(ErrorCode::IoError, format!("sqlite: {source}"))
}

/// 打开文件失败 → `IO_ERROR`；不回显路径。
pub(crate) fn open_failed() -> AppError {
    AppError::new(ErrorCode::IoError, "cannot open database file")
}

/// 数据不满足契约（行缺失、JSON 损坏、版本更高）→ 不可重试。
pub(crate) fn corrupted(what: &str) -> AppError {
    AppError::new(ErrorCode::KbCorrupted, what.to_owned())
}

/// 锁中毒（线程 panic 后）→ `INTERNAL`。
pub(crate) fn poisoned() -> AppError {
    AppError::new(ErrorCode::Internal, "database lock poisoned")
}

/// 本阶段尚未实现的端口方法 → `INTERNAL`（W2 起随同步/历史/融合落地）。
pub(crate) fn pending(method: &str) -> AppError {
    AppError::new(
        ErrorCode::Internal,
        format!("MetadataRepo::{method} is not implemented in W1"),
    )
}
