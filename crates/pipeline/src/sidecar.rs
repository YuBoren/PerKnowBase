//! sidecar 进程与 NDJSON JSON-RPC 传输（`contracts/interface-contracts.md` §6）。
//!
//! 职责：
//!
//! - 按需启动（首个解析请求）；`initialize` 协商协议版本；崩溃后下一次调用自动重启。
//! - 单飞：一个进程内同时只有一个请求（排队在编排层，§6.4.5）；取消时发 `cancel`，
//!   2 秒内未完成则杀进程并返回 `CANCELLED`。
//! - 日志走 stderr 并逐行脱敏转发（BAN-16：只记录 sidecar 自己的日志行，不拼正文）。
//!
//! 不做：进程空闲回收（§6.4.4）、多 worker（§6.4.5 的 `max_parallel`）——W2 实现。

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use perknow_contracts::{AppError, AppResult, ErrorCode};
use perknow_core::{internal_error, io_error, kind_name, CancelToken};
use serde_json::{json, Value};

/// sidecar 协议版本（§6.5，与 `contract_version` 独立）。
pub const PROTOCOL_VERSION: &str = "1.0";

/// sidecar 启动配置。由外壳（`apps/desktop`）按部署形态构造，库内不硬编码路径（BAN-19）。
#[derive(Debug, Clone)]
pub struct SidecarConfig {
    /// 可执行程序，生产为打包的 sidecar；开发态为 `python`/`python3`。
    pub program: String,
    /// 程序参数，默认 `-m perknow_parsers --mode native`。
    pub args: Vec<String>,
    /// 开发态 `python/parsers/src`（写成 `PYTHONPATH`）；生产不需要。
    pub python_path: Option<PathBuf>,
    /// 应用版本，写进 `initialize.app_version`。
    pub app_version: String,
    /// 模型/临时文件根（`initialize.cache_root`；解析缓存不在这里，见 §7）。
    pub cache_root: Option<PathBuf>,
    /// 期望的协议版本。
    pub protocol_version: String,
    /// sidecar 日志级别。
    pub log_level: String,
    /// sidecar 内并发上限（§6.4.5，默认 2）。
    pub max_parallel: u32,
    /// 启动（含 initialize）超时；首次可放宽到 120s。
    pub start_timeout: Duration,
    /// 单次 `parse_file` 超时。
    pub request_timeout: Duration,
}

impl SidecarConfig {
    /// 开发态默认值：`python -m perknow_parsers --mode native`。
    pub fn development(python_path: Option<PathBuf>) -> Self {
        let program = if cfg!(windows) { "python" } else { "python3" }.to_owned();
        Self {
            program,
            args: vec![
                "-m".to_owned(),
                "perknow_parsers".to_owned(),
                "--mode".to_owned(),
                "native".to_owned(),
            ],
            python_path,
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
            cache_root: None,
            protocol_version: PROTOCOL_VERSION.to_owned(),
            log_level: "info".to_owned(),
            max_parallel: 2,
            start_timeout: Duration::from_secs(20),
            // W6：大 PDF（如 548 页、10MB，开启图片抽取）本地解析耗时实测 >100s；60s 会使其
            // PARSER_UNAVAILABLE(timeout) 直接失败、整份文件不进索引。放宽到 300s（仍可经 kb_cancel_op 取消）。
            request_timeout: Duration::from_secs(300),
        }
    }
}

impl Default for SidecarConfig {
    fn default() -> Self {
        Self::development(None)
    }
}

/// 一次 sidecar 会话（进程 + 单飞请求）。
pub(crate) struct SidecarTransport {
    config: SidecarConfig,
    process: Option<Process>,
    stdout_thread: Option<JoinHandle<()>>,
    stderr_thread: Option<JoinHandle<()>>,
    seq: u64,
}

struct Process {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
}

impl SidecarTransport {
    pub(crate) fn new(config: SidecarConfig) -> Self {
        Self {
            config,
            process: None,
            stdout_thread: None,
            stderr_thread: None,
            seq: 0,
        }
    }

    /// 发送一个请求并等待对应响应；失败时进程状态由内部复位（下次调用重启）。
    pub(crate) fn call(
        &mut self,
        method: &str,
        params: Value,
        cancel: Option<&CancelToken>,
        timeout: Duration,
    ) -> AppResult<Value> {
        self.ensure_started()?;
        self.send_and_wait(method, params, cancel, timeout)
    }

    /// 探活（10s 超时）。
    pub(crate) fn health(&mut self) -> AppResult<Value> {
        self.call("health", json!({}), None, Duration::from_secs(10))
    }

    /// 优雅关闭；失败也保证进程被杀掉。
    pub(crate) fn shutdown(&mut self) {
        if self.process.is_some() {
            let _ = self.send_and_wait("shutdown", json!({}), None, Duration::from_millis(500));
        }
        self.kill();
    }

    fn next_id(&mut self) -> String {
        self.seq += 1;
        format!("req-{}-{}", std::process::id(), self.seq)
    }

    fn ensure_started(&mut self) -> AppResult<()> {
        if self.process.is_some() {
            return Ok(());
        }
        self.spawn()?;
        self.initialize()
    }

    fn spawn(&mut self) -> AppResult<()> {
        let mut command = Command::new(&self.config.program);
        command.args(&self.config.args);
        if let Some(path) = &self.config.python_path {
            command.env("PYTHONPATH", path);
        }
        command.env("PYTHONIOENCODING", "utf-8");
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // W6：GUI 进程（便携包/desktop）启动控制台程序 python.exe 时不要弹黑窗。
        // 不设置时每个 sidecar（解析）子进程都会弹出一个 python.exe 控制台窗口；
        // 用户关闭该窗口会杀掉解析进程 → 解析失败/重试再弹窗。
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }

        let mut child = command.spawn().map_err(|error| {
            // 不拼路径（BAN-16）：只报 error kind。
            AppError::new(
                ErrorCode::ParserUnavailable,
                format!("cannot start parser sidecar: {}", kind_name(error.kind())),
            )
        })?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| internal_error("sidecar stdin was not piped"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| internal_error("sidecar stdout was not piped"))?;
        let stderr = child.stderr.take();

        let (sender, receiver) = mpsc::channel::<String>();
        let stdout_thread = std::thread::Builder::new()
            .name("perknow-parser-out".to_owned())
            .spawn(move || {
                let reader = BufReader::new(stdout);
                for line in reader.lines() {
                    match line {
                        Ok(text) => {
                            if sender.send(text).is_err() {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
            })
            .map_err(|error| io_error("spawn parser stdout thread", &error))?;
        let stderr_thread = match stderr {
            Some(handle) => Some(
                std::thread::Builder::new()
                    .name("perknow-parser-err".to_owned())
                    .spawn(move || {
                        let reader = BufReader::new(handle);
                        for line in reader.lines().map_while(Result::ok) {
                            tracing::debug!(target: "perknow_pipeline::sidecar", "{}", line);
                        }
                    })
                    .map_err(|error| io_error("spawn parser stderr thread", &error))?,
            ),
            None => None,
        };

        self.process = Some(Process {
            child,
            stdin,
            lines: receiver,
        });
        self.stdout_thread = Some(stdout_thread);
        self.stderr_thread = stderr_thread;
        Ok(())
    }

    fn initialize(&mut self) -> AppResult<()> {
        let params = json!({
            "protocol_version": &self.config.protocol_version,
            "app_version": &self.config.app_version,
            "cache_root": self
                .config
                .cache_root
                .as_ref()
                .map(|path| path.to_string_lossy().to_string())
                .unwrap_or_default(),
            "log_level": &self.config.log_level,
            "max_parallel": self.config.max_parallel,
        });
        let result = self.send_and_wait("initialize", params, None, self.config.start_timeout)?;
        let version = result
            .get("protocol_version")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if major(version) != major(&self.config.protocol_version) {
            self.kill();
            // §6.3/§6.4：协议 MAJOR 不匹配不参与重启重试。
            let mut error = AppError::new(
                ErrorCode::ParserUnavailable,
                "parser protocol major mismatch",
            );
            error.retryable = false;
            return Err(error);
        }
        Ok(())
    }

    fn send_and_wait(
        &mut self,
        method: &str,
        params: Value,
        cancel: Option<&CancelToken>,
        timeout: Duration,
    ) -> AppResult<Value> {
        let id = self.next_id();
        let frame = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        self.write_frame(&frame)?;
        self.wait_for(&id, cancel, timeout)
    }

    fn write_frame(&mut self, frame: &Value) -> AppResult<()> {
        let mut payload =
            serde_json::to_vec(frame).map_err(|_| internal_error("cannot encode sidecar frame"))?;
        payload.push(b'\n');
        let written = match self.process.as_mut() {
            Some(process) => process
                .stdin
                .write_all(&payload)
                .and_then(|_| process.stdin.flush()),
            None => {
                return Err(AppError::new(
                    ErrorCode::ParserUnavailable,
                    "parser sidecar is not running",
                ))
            }
        };
        if let Err(error) = written {
            self.kill();
            return Err(AppError::new(
                ErrorCode::ParserUnavailable,
                format!(
                    "cannot write to parser sidecar: {}",
                    kind_name(error.kind())
                ),
            ));
        }
        Ok(())
    }

    fn wait_for(
        &mut self,
        id: &str,
        cancel: Option<&CancelToken>,
        timeout: Duration,
    ) -> AppResult<Value> {
        let deadline = Instant::now() + timeout;
        let mut cancel_sent: Option<Instant> = None;
        loop {
            if Instant::now() >= deadline {
                self.kill();
                return Err(AppError::new(
                    ErrorCode::ParserUnavailable,
                    "parser sidecar timed out",
                ));
            }
            if let Some(token) = cancel {
                if token.is_cancelled() && cancel_sent.is_none() {
                    let cancel_id = self.next_id();
                    // 请求与取消都带 id，服务端只需 target 的 id（C-4 兼容 target_id 别名）。
                    let _ = self.write_frame(&json!({
                        "jsonrpc": "2.0",
                        "id": cancel_id,
                        "method": "cancel",
                        "params": { "id": id, "target_id": id },
                    }));
                    cancel_sent = Some(Instant::now());
                }
            }
            let slice =
                Duration::from_millis(50).min(deadline.saturating_duration_since(Instant::now()));
            let received = match self.process.as_ref() {
                Some(process) => process.lines.recv_timeout(slice),
                None => {
                    return Err(AppError::new(
                        ErrorCode::ParserUnavailable,
                        "parser sidecar is not running",
                    ))
                }
            };
            match received {
                Ok(text) => {
                    if text.trim().is_empty() {
                        continue;
                    }
                    let frame: Value = match serde_json::from_str(&text) {
                        Ok(value) => value,
                        Err(_) => {
                            tracing::warn!(target: "perknow_pipeline::sidecar", "丢弃无法解析的 sidecar 帧");
                            continue;
                        }
                    };
                    if frame.get("id").and_then(Value::as_str) != Some(id) {
                        // 例如 cancel 请求的响应：与目标请求无关，忽略。
                        continue;
                    }
                    if let Some(result) = frame.get("result") {
                        if cancel.map(|token| token.is_cancelled()).unwrap_or(false) {
                            return Err(AppError::cancelled());
                        }
                        return Ok(result.clone());
                    }
                    if let Some(error) = frame.get("error") {
                        return Err(map_sidecar_error(error));
                    }
                    return Err(internal_error("sidecar frame has neither result nor error"));
                }
                Err(RecvTimeoutError::Timeout) => {
                    if let Some(sent) = cancel_sent {
                        if sent.elapsed() >= Duration::from_secs(2) {
                            self.kill();
                            return Err(AppError::cancelled());
                        }
                    }
                }
                Err(RecvTimeoutError::Disconnected) => {
                    self.kill();
                    return Err(AppError::new(
                        ErrorCode::ParserUnavailable,
                        "parser sidecar exited unexpectedly",
                    ));
                }
            }
        }
    }

    fn kill(&mut self) {
        if let Some(mut process) = self.process.take() {
            let _ = process.child.kill();
            let _ = process.child.wait();
        }
        if let Some(handle) = self.stdout_thread.take() {
            let _ = handle.join();
        }
        if let Some(handle) = self.stderr_thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for SidecarTransport {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn major(version: &str) -> &str {
    version.split('.').next().unwrap_or_default()
}

/// JSON-RPC 错误帧 → `AppError`（§6.3；-32001 强制不可重试）。
fn map_sidecar_error(error: &Value) -> AppError {
    let code = error.get("code").and_then(Value::as_i64).unwrap_or(-32099);
    let data = error.get("data").cloned();
    let app_code = data
        .as_ref()
        .and_then(|value| value.get("app_code"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let error_code = match code {
        -32001 => ErrorCode::ParserUnavailable,
        -32002 => ErrorCode::Cancelled,
        -32010 => ErrorCode::ParseFailed,
        -32011 => ErrorCode::ParseUnsupported,
        -32012 => ErrorCode::PathNotFound,
        _ => match app_code {
            "PARSER_UNAVAILABLE" => ErrorCode::ParserUnavailable,
            "CANCELLED" => ErrorCode::Cancelled,
            "PARSE_FAILED" => ErrorCode::ParseFailed,
            "PARSE_UNSUPPORTED" => ErrorCode::ParseUnsupported,
            "PATH_NOT_FOUND" => ErrorCode::PathNotFound,
            _ => ErrorCode::Internal,
        },
    };
    let message = error
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("parser sidecar error")
        .to_owned();
    let mut mapped = AppError::new(error_code, message);
    if code == -32001 {
        mapped.retryable = false;
    }
    if let Some(details) = data {
        mapped = mapped.with_details(details);
    }
    mapped
}
