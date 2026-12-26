//! # perknow-desktop（L4 外壳）
//!
//! 只做四件事：参数反序列化 → 调 L3 服务 trait → `AppError` 映射 → 返回 DTO。
//! **不得**出现解析/分块/prompt 拼接/hash 计算/重试编排（BAN-06），也不得直接 `use` 引擎库。
//!
//! 装配在 `services`（建目录 → 打开应用库 → 构造设置/知识库服务），命令在 `commands`，
//! 事件唯一 emit 点在 `events`，打开中的库由知识库服务自己持有（`state` 预留给在途操作表）。

#![deny(unsafe_code)]

pub mod commands;
pub mod dto;
pub mod error;
pub mod events;
pub mod services;
pub mod state;

use std::sync::Arc;

use perknow_core::EventSink;
use tauri::Manager;

/// 创建应用数据目录及其子目录（幂等）。
fn ensure_app_dirs(root: &std::path::Path) -> std::io::Result<()> {
    for path in [
        root.to_path_buf(),
        root.join("kbs"),
        root.join("logs"),
        root.join("tmp"),
        root.join("webview2"),
    ] {
        std::fs::create_dir_all(&path).map_err(|error| {
            std::io::Error::new(error.kind(), format!("create {}: {error}", path.display()))
        })?;
    }
    // 目录可能已存在但当前进程无写权限（例如受限终端/沙箱）；用探针文件验证真实可写性。
    let probe = root.join(".write-probe");
    std::fs::write(&probe, b"probe").map_err(|error| {
        std::io::Error::new(error.kind(), format!("write {}: {error}", probe.display()))
    })?;
    let _ = std::fs::remove_file(&probe);
    Ok(())
}

/// 解析默认 AppData；dev 下若当前执行环境禁止写 AppData，退回仓库/当前目录的 `.tmp/appdata`。
fn resolve_default_app_data<R: tauri::Runtime>(
    app: &tauri::App<R>,
) -> Result<std::path::PathBuf, String> {
    let default = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("cannot resolve app data directory: {error}"))?;
    match ensure_app_dirs(&default) {
        Ok(()) => Ok(default),
        Err(error) => {
            #[cfg(debug_assertions)]
            {
                let fallback = std::env::current_dir()
                    .map_err(|cwd| format!("cannot resolve current directory: {cwd}"))?
                    .join(".tmp")
                    .join("appdata");
                ensure_app_dirs(&fallback).map_err(|fallback_error| {
                    format!(
                        "cannot prepare app data {} ({error}); fallback {} also failed: {fallback_error}",
                        default.display(),
                        fallback.display()
                    )
                })?;
                eprintln!(
                    "warning: cannot write app data {} ({error}); using dev fallback {}",
                    default.display(),
                    fallback.display()
                );
                Ok(fallback)
            }
            #[cfg(not(debug_assertions))]
            {
                Err(format!(
                    "cannot prepare app data {}: {error}",
                    default.display()
                ))
            }
        }
    }
}

/// 打包产物自检（W5-A1/A2）：`PerKnowBase.exe --self-check [--self-check-out <file>]`。
/// 不启动 Tauri 窗口；检查随包资源（ORT/模型/Qdrant）并尝试真正构建嵌入器。
/// 退出码：0 = 通过；2 = 资源/模型缺失或不可用。报告默认写到 `<app_data>/self-check.json`。
fn run_self_check() -> ! {
    use std::io::Write as _;
    use std::path::PathBuf;
    let args: Vec<String> = std::env::args().collect();
    let out_arg = args
        .iter()
        .position(|arg| arg == "--self-check-out")
        .and_then(|index| args.get(index + 1))
        .map(PathBuf::from);
    let app_data = std::env::var_os("PERKNOW_APP_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            if let Some(base) = std::env::var_os("APPDATA") {
                return PathBuf::from(base).join("com.perknowbase.desktop");
            }
            if let Some(base) = std::env::var_os("HOME") {
                return PathBuf::from(base)
                    .join(".local")
                    .join("share")
                    .join("com.perknowbase.desktop");
            }
            std::env::temp_dir().join("perknowbase-self-check")
        });
    let out = out_arg.unwrap_or_else(|| app_data.join("self-check.json"));
    let (ok, report) = services::self_check(app_data);
    if let Some(parent) = out.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let text = serde_json::to_string_pretty(&report).unwrap_or_else(|_| report.to_string());
    let _ = std::fs::write(&out, &text);
    // GUI 子系统下 stdout 可能不可见；退出码与报告文件才是权威。
    let _ = writeln!(std::io::stdout(), "{text}");
    std::process::exit(if ok { 0 } else { 2 });
}

/// 启动 Tauri 应用（被 `main.rs` 调用）。
pub fn run() {
    // W5-A1/A2：打包产物自检模式（不启动窗口）。
    if std::env::args().any(|arg| arg == "--self-check") {
        run_self_check();
    }

    // WebView2 在 Tauri Builder 构造时就会读取该环境变量，必须在 setup 之前设置。
    // dev 态统一放到工作区 `.tmp`，避免受限环境写 AppData 失败。
    #[cfg(debug_assertions)]
    if std::env::var_os("WEBVIEW2_USER_DATA_FOLDER").is_none() {
        let base = std::env::var_os("PERKNOW_APP_DATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::env::current_dir()
                    .unwrap_or_default()
                    .join(".tmp")
                    .join("appdata")
            });
        let webview = base.join("webview2");
        if std::fs::create_dir_all(&webview).is_ok() {
            std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", webview);
        }
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(state::AppState::default())
        .setup(|app| {
            // 事件出口只在这里构造一次：其他层拿 `Arc<dyn EventSink>`（BAN-05）。
            let sink: Arc<dyn EventSink> =
                Arc::new(events::TauriEventSink::new(app.handle().clone()));
            let app_data = match std::env::var_os("PERKNOW_APP_DATA") {
                Some(path) => {
                    let path = std::path::PathBuf::from(path);
                    ensure_app_dirs(&path).map_err(|error| {
                        format!(
                            "cannot prepare PERKNOW_APP_DATA {}: {error}",
                            path.display()
                        )
                    })?;
                    path
                }
                None => resolve_default_app_data(app)?,
            };
            let services = services::Services::new(sink, app_data.clone())?;
            app.manage(services);
            // W5-B1：后台预热模型与 Qdrant（不阻塞窗口创建）；结果写 `[perf] prewarm` 日志。
            let prewarm_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let services = prewarm_handle.state::<services::Services>();
                services.prewarm().await;
            });
            let window_config = app
                .config()
                .app
                .windows
                .first()
                .cloned()
                .ok_or("missing main window config")?;
            tauri::WebviewWindowBuilder::from_config(app.handle(), &window_config)
                .map_err(|error| format!("cannot build window builder: {error}"))?
                .build()
                .map_err(|error| format!("cannot build main window: {error}"))?;
            Ok(())
        })
        // 命令注册的唯一位置：新增命令必须先改 contracts/interface-contracts.md §4
        // 与 commands/table.rs，再在这里加一行。
        .invoke_handler(tauri::generate_handler![
            commands::app_info::app_info,
            commands::kb::kb_list,
            commands::kb::kb_create,
            commands::kb::kb_open,
            commands::kb::kb_close,
            commands::kb::kb_switch,
            commands::kb::kb_delete,
            commands::kb::kb_export,
            commands::kb::kb_import,
            commands::kb::kb_merge,
            commands::kb::kb_rebuild,
            commands::kb::kb_cancel_op,
            commands::llm::llm_probe,
            commands::search::search_minimal,
            commands::search::search_summary,
            commands::search::search_test,
            commands::search::search_cancel,
            commands::history::history_list,
            commands::history::history_delete,
            commands::history::history_clear,
            commands::history::history_get,
            commands::settings::settings_get_app,
            commands::settings::settings_update_app,
            commands::settings::settings_get_kb,
            commands::settings::settings_update_kb,
            commands::settings::settings_export,
            commands::settings::settings_import,
            commands::settings::settings_set_llm_secret,
            commands::fs::fs_list_children,
            commands::fs::fs_add_files,
            commands::fs::fs_add_folder,
            commands::fs::fs_remove,
            commands::fs::fs_move,
            commands::fs::fs_open,
            commands::fs::fs_reveal,
            commands::fs::fs_refresh,
            commands::fs::fs_read_text,
            commands::sync::sync_trigger,
            commands::sync::sync_status,
            commands::sync::sync_set_interval,
        ])
        .run(tauri::generate_context!())
        .expect("failed to run the PerKnowBase desktop shell");
}
