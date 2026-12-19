//! 交给操作系统打开/定位文件（`fs_open` / `fs_reveal`）。
//!
//! 只做“尽力而为”的默认应用打开：`at`（行号/页码/图片提示）在 W2 不传给外部应用
//! （Windows/macOS/Linux 没有统一协议），由 UI 自行展示定位信息；路径校验与存在性判断在
//! 调用方完成（`fs` 只收已校验的绝对路径）。
//!
//! 错误不泄露路径（BAN-16）：只返回 `IO_ERROR` 与动作名。

use std::path::Path;

use perknow_contracts::{AppError, AppResult, ErrorCode};

/// 用系统默认应用打开文件/文件夹。
///
/// 使用 `open` crate：Windows 下直接调用 ShellExecute（与 Obsidian/Electron 的默认打开同一类系统入口），
/// 不再派生 `cmd.exe`/`explorer.exe` 子进程——受限的普通权限终端无法创建这些子进程时，仍可由 shell 关联打开。
pub fn open_default(path: &Path) -> AppResult<()> {
    open::that(path).map_err(|_| {
        AppError::new(
            ErrorCode::IoError,
            "cannot open the file with the system application",
        )
    })
}

/// 在系统资源管理器中打开该文件/目录所在位置（文件打开其父目录）。
pub fn reveal(path: &Path) -> AppResult<()> {
    let folder = if path.is_dir() {
        path
    } else {
        path.parent().unwrap_or(path)
    };
    open::that(folder).map_err(|_| {
        AppError::new(
            ErrorCode::IoError,
            "cannot reveal the file with the system application",
        )
    })
}
