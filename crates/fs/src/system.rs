//! 交给操作系统打开/定位文件（`fs_open` / `fs_reveal`）。
//!
//! 只做“尽力而为”的默认应用打开：`at`（行号/页码/图片提示）在 W2 不传给外部应用
//! （Windows/macOS/Linux 没有统一协议），由 UI 自行展示定位信息；路径校验与存在性判断在
//! 调用方完成（`fs` 只收已校验的绝对路径）。
//!
//! 错误不泄露路径（BAN-16）：只返回 `IO_ERROR` 与动作名。

use std::path::Path;
use std::process::Command;

use perknow_contracts::{AppError, AppResult, ErrorCode};

/// 用系统默认应用打开文件。
pub fn open_default(path: &Path) -> AppResult<()> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        // `start` 经 shell 关联打开文件；比直接拉起 explorer 更少受 DDE/权限上下文影响。
        let mut command = Command::new("cmd");
        command.raw_arg(format!("/C start \"\" \"{}\"", path.display()));
        launch(command, "open")
    }
    #[cfg(target_os = "macos")]
    {
        let mut command = Command::new("open");
        command.arg(path);
        launch(command, "open")
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let mut command = Command::new("xdg-open");
        command.arg(path);
        launch(command, "open")
    }
}

/// 在系统资源管理器中定位（选中该文件/目录）。
pub fn reveal(path: &Path) -> AppResult<()> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        // 打开文件所在文件夹（文件取父目录）；同样走 shell start，避免 explorer /select 在受限权限下静默失败。
        let folder = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        let mut command = Command::new("cmd");
        command.raw_arg(format!("/C start \"\" \"{}\"", folder.display()));
        launch(command, "reveal")
    }
    #[cfg(target_os = "macos")]
    {
        let mut command = Command::new("open");
        command.args(["-R"]).arg(path);
        launch(command, "reveal")
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let parent = path.parent().unwrap_or(path);
        let mut command = Command::new("xdg-open");
        command.arg(parent);
        launch(command, "reveal")
    }
}

/// 启动并立即返回（不等待外部应用退出）。
fn launch(mut command: Command, action: &str) -> AppResult<()> {
    command.spawn().map(|_child| ()).map_err(|_| {
        AppError::new(
            ErrorCode::IoError,
            format!("cannot {action} the file with the system application"),
        )
    })
}
