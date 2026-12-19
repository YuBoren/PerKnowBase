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
/// Windows 下直接调用 `ShellExecuteW`（与 Obsidian/Electron 的默认打开同属 Windows Shell 入口），
/// 不创建 `cmd.exe`/`explorer.exe`/`powershell.exe` 子进程；受限的普通权限终端无法派生子进程时也能打开。
pub fn open_default(path: &Path) -> AppResult<()> {
    system_open(path).map_err(|error| {
        AppError::new(
            ErrorCode::IoError,
            format!("cannot open the file with the system application: {error}"),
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
    system_open(folder).map_err(|error| {
        AppError::new(
            ErrorCode::IoError,
            format!("cannot reveal the file with the system application: {error}"),
        )
    })
}

#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
fn system_open(path: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let wide = |value: &std::ffi::OsStr| -> Vec<u16> {
        value.encode_wide().chain(std::iter::once(0)).collect()
    };
    let file = wide(path.as_os_str());
    let verb = wide(std::ffi::OsStr::new("open"));
    let directory = path.parent().map(|parent| wide(parent.as_os_str()));
    let directory_ptr = directory
        .as_ref()
        .map(|value| value.as_ptr())
        .unwrap_or(std::ptr::null());
    // SAFETY: 所有字符串都是在本作用域内有效的 NUL 结尾 UTF-16 缓冲区；ShellExecuteW 不保留这些指针。
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            directory_ptr,
            SW_SHOWNORMAL,
        )
    };
    if result as isize > 32 {
        Ok(())
    } else {
        Err(std::io::Error::from_raw_os_error(result as i32))
    }
}

#[cfg(not(target_os = "windows"))]
fn system_open(path: &Path) -> std::io::Result<()> {
    open::that(path)
}
