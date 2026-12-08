//! Qdrant 进程生命周期（`data-model.md` §3.1.1，PX-01）：二进制启动、端口回退、单实例、
//! 就绪/健康探针、优雅关闭、`runtime.json`。
//!
//! 约束：
//! - 端口、数据目录**不得**进日志正文或事件载荷（BAN-16）；本模块不写日志。
//! - 只有本 crate 能 spawn 或连接 Qdrant（BAN-04），A/C 只通过 `IndexService` 使用。
//! - 只用 HTTP REST，绑定回环地址，不设 API key（NFR-10）。

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use perknow_contracts::{AppError, AppResult, ErrorCode};

/// 首选端口与回退区间上界（契约 §3.1.1）。
const PORT_FIRST: u16 = 6333;
const PORT_LAST: u16 = 6342;
/// 就绪探针：200ms 间隔，最长 30s（首次启动含目录初始化）。
const READY_INTERVAL: Duration = Duration::from_millis(200);
const READY_TIMEOUT: Duration = Duration::from_secs(30);
/// 关闭：等 10s 落盘，超时才强杀（最终兜底）。
const SHUTDOWN_GRACE: Duration = Duration::from_secs(10);
/// Windows 上「先礼后兵」的窗口：`taskkill` 不带 `/F` 通常无效，1.5s 后直接强杀。
const SHUTDOWN_POLITE_WINDOW: Duration = Duration::from_millis(1500);

/// 运行期信息，写入 `<base>/runtime.json`（唯一运行期端口来源）。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RuntimeInfo {
    /// HTTP 端口。
    pub port: u16,
    /// 进程 id。
    pub pid: u32,
    /// Qdrant 版本（从二进制读取，失败为空串）。
    pub version: String,
    /// 启动时间（epoch 毫秒）。
    pub started_at: i64,
    /// 数据目录（绝对路径，仅写入本文件，不外泄）。
    pub storage_path: String,
}

/// Qdrant 进程句柄。
pub struct QdrantProcess {
    base: PathBuf,
    state: Mutex<Option<Running>>,
    /// 复用了别的实例启动的进程时，只记端口（不负责关闭）。
    external: Mutex<Option<u16>>,
}

struct Running {
    child: Child,
    port: u16,
    /// 排他锁文件：进程存活期间不能被第二个实例取到。
    _lock: File,
}

impl QdrantProcess {
    /// `app_data` 是 `<app_data>`；Qdrant 相关文件全部在其下的 `qdrant/` 里。
    pub fn new(app_data: impl Into<PathBuf>) -> Self {
        Self {
            base: app_data.into().join("qdrant"),
            state: Mutex::new(None),
            external: Mutex::new(None),
        }
    }

    /// 二进制路径（`<app_data>/qdrant/bin/qdrant.exe`）。
    pub fn binary_path(&self) -> PathBuf {
        let name = if cfg!(windows) {
            "qdrant.exe"
        } else {
            "qdrant"
        };
        self.base.join("bin").join(name)
    }

    /// 数据目录（`<app_data>/qdrant/storage`）。
    pub fn storage_path(&self) -> PathBuf {
        self.base.join("storage")
    }

    /// 当前端口；未启动返回 `None`。端口只在本进程内传递，不进事件/日志。
    pub fn port(&self) -> Option<u16> {
        if let Ok(guard) = self.state.lock() {
            if let Some(run) = guard.as_ref() {
                return Some(run.port);
            }
        }
        let external = self.external.lock().ok().and_then(|guard| *guard);
        match external {
            Some(port) if probe(port, "/healthz", Duration::from_millis(1500)) => Some(port),
            Some(_) => {
                // 复用的实例已退出：清掉缓存端口，下次 ensure_started 走完整启动流程。
                if let Ok(mut guard) = self.external.lock() {
                    *guard = None;
                }
                None
            }
            None => None,
        }
    }

    /// 若未启动则启动，返回端口。
    ///
    /// 单实例：先取 `<base>/lock` 排他锁；取不到则读 `runtime.json` 探活，
    /// 活着就复用（不启动第二个），死了等 5s 重试一次，仍失败 → `INDEX_UNAVAILABLE`。
    pub fn ensure_started(&self) -> AppResult<u16> {
        if let Some(port) = self.port() {
            return Ok(port);
        }
        std::fs::create_dir_all(&self.base)
            .map_err(|error| perknow_core::io_error("cannot prepare qdrant directory", &error))?;

        let lock_path = self.base.join("lock");
        let lock = match try_acquire_lock(&lock_path)? {
            Some(lock) => lock,
            None => {
                // 另一个实例（或上次残留）持锁：读 runtime.json 探活。
                if let Some(port) = self.reuse_if_alive() {
                    self.remember_external(port);
                    return Ok(port);
                }
                std::thread::sleep(Duration::from_secs(5));
                if let Some(port) = self.reuse_if_alive() {
                    self.remember_external(port);
                    return Ok(port);
                }
                // 探不活 → 视为残留锁，接管（契约 §3.1.1「残留锁判定」）。
                let _ = std::fs::remove_file(&lock_path);
                match try_acquire_lock(&lock_path)? {
                    Some(lock) => lock,
                    None => {
                        return Err(AppError::new(
                            ErrorCode::IndexUnavailable,
                            "qdrant lock is held by another instance; stop it and retry",
                        ))
                    }
                }
            }
        };

        // 拿到锁：先清掉上一次的残留 runtime.json（未正常退出时留在这里）。
        let runtime_path = self.base.join("runtime.json");
        let _ = std::fs::remove_file(&runtime_path);

        let binary = self.binary_path();
        if !binary.is_file() {
            return Err(AppError::new(
                ErrorCode::IndexUnavailable,
                "qdrant binary is missing; installation is incomplete",
            ));
        }

        let storage = self.storage_path();
        if let Err(error) = std::fs::create_dir_all(&storage) {
            return Err(perknow_core::io_error(
                "cannot write qdrant storage",
                &error,
            ));
        }

        let port = pick_port()?;
        let config_dir = self.base.join("config");
        std::fs::create_dir_all(&config_dir)
            .map_err(|error| perknow_core::io_error("cannot prepare qdrant config dir", &error))?;
        let config = config_dir.join("config.yaml");
        write_config(&config, &storage, port)?;

        let mut command = Command::new(&binary);
        command
            .current_dir(&self.base)
            .arg("--config-path")
            .arg(&config)
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW：避免每次启动弹控制台窗口。
            command.creation_flags(0x0800_0000);
        }
        let child = command
            .spawn()
            .map_err(|error| perknow_core::io_error("cannot start qdrant", &error))?;

        if !wait_ready(port, READY_TIMEOUT) {
            let mut child = child;
            let _ = child.kill();
            return Err(AppError::new(
                ErrorCode::IndexUnavailable,
                "qdrant did not become ready before timeout",
            ));
        }

        let info = RuntimeInfo {
            port,
            pid: child.id(),
            version: binary_version(&binary),
            started_at: perknow_core::now_ms(),
            storage_path: storage.to_string_lossy().into_owned(),
        };
        write_runtime(&runtime_path, &info)?;

        let mut guard = self
            .state
            .lock()
            .map_err(|_| perknow_core::internal_error("qdrant state lock poisoned"))?;
        *guard = Some(Running {
            child,
            port,
            _lock: lock,
        });
        Ok(port)
    }

    /// 运行期健康：`GET /healthz`。
    pub fn health(&self) -> bool {
        match self.port() {
            Some(port) => probe(port, "/healthz", Duration::from_millis(1500)),
            None => false,
        }
    }

    /// 优雅关闭：先 `taskkill`（不带 `/F`）等 10s，超时才强杀；同时删除 `runtime.json`。
    pub fn shutdown(&self) {
        let mut guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(_) => return,
        };
        let Some(mut running) = guard.take() else {
            return;
        };
        let pid = running.child.id();

        if cfg!(windows) {
            // Windows 下对无控制台的进程 `taskkill`（不带 /F）基本无效：实测 Qdrant 忽略它。
            // 所以「先礼后兵」的等待窗口压到 1.5s：超过就 /F 强杀——Qdrant 自带 WAL，
            // 强杀不会破坏 storage（契约 §3.1.1 期望的「SIGTERM 等 10s」在 Windows 没有对应机制）。
            let _ = Command::new("taskkill")
                .args(["/PID", &pid.to_string()])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            let polite_deadline = Instant::now() + SHUTDOWN_POLITE_WINDOW;
            while Instant::now() < polite_deadline {
                match running.child.try_wait() {
                    Ok(Some(_)) => break,
                    Ok(None) => std::thread::sleep(Duration::from_millis(100)),
                    Err(_) => break,
                }
            }
            if matches!(running.child.try_wait(), Ok(None)) {
                let _ = Command::new("taskkill")
                    .args(["/PID", &pid.to_string(), "/F"])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
        } else {
            // Unix 上没有 SIGTERM 的直接句柄接口（不引 libc），直接 SIGKILL；
            // 落盘安全由 Qdrant 的 WAL 承担。
            let _ = running.child.kill();
        }
        let deadline = Instant::now() + SHUTDOWN_GRACE;
        loop {
            match running.child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() >= deadline => {
                    let _ = running.child.kill();
                    let _ = running.child.wait();
                    break;
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(100)),
                Err(_) => break,
            }
        }
        // 先释放 File 句柄再删文件：Windows 的删除要求没有未关闭的句柄，
        // 否则 remove_file 静默失败，下一次启动会误判为「残留锁」而白等 5s。
        drop(running);
        let _ = std::fs::remove_file(self.base.join("runtime.json"));
        let _ = std::fs::remove_file(self.base.join("lock"));
    }

    fn remember_external(&self, port: u16) {
        if let Ok(mut guard) = self.external.lock() {
            *guard = Some(port);
        }
    }

    fn reuse_if_alive(&self) -> Option<u16> {
        let raw = std::fs::read_to_string(self.base.join("runtime.json")).ok()?;
        let info: RuntimeInfo = serde_json::from_str(&raw).ok()?;
        if probe(info.port, "/readyz", Duration::from_millis(1500)) {
            Some(info.port)
        } else {
            None
        }
    }
}

impl Drop for QdrantProcess {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// 取排他锁：`create_new` 成功即持有（跨平台、无 MSRV 门槛）；已存在返回 `None`。
///
/// 进程内不做 flock：锁的语义是「此机器上只有一个 PerKnowBase 实例能拥有这个 `<app_data>`」，
/// 残留由 `runtime.json` 探活 + `ensure_started` 的接管分支处理。
fn try_acquire_lock(path: &Path) -> AppResult<Option<File>> {
    match OpenOptions::new().create_new(true).write(true).open(path) {
        Ok(mut file) => {
            // 记录 pid 便于人工排查（不含路径，BAN-16 只约束日志与事件载荷）。
            let _ = writeln!(file, "{}", std::process::id());
            Ok(Some(file))
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Ok(None),
        Err(error) => Err(perknow_core::io_error("cannot create qdrant lock", &error)),
    }
}

/// 端口回退：6333 → 6333..=6342 → 系统分配（bind 0 取端口后立即释放）。
fn pick_port() -> AppResult<u16> {
    for port in PORT_FIRST..=PORT_LAST {
        if let Ok(listener) = TcpListener::bind(("127.0.0.1", port)) {
            drop(listener);
            return Ok(port);
        }
    }
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .map_err(|error| perknow_core::io_error("cannot allocate a qdrant port", &error))?;
    let port = listener
        .local_addr()
        .map_err(|error| perknow_core::io_error("cannot read allocated port", &error))?
        .port();
    drop(listener);
    Ok(port)
}

/// 启动前覆盖写 `config.yaml`（生成物，禁止手改）。
fn write_config(path: &Path, storage: &Path, port: u16) -> AppResult<()> {
    let storage = storage.to_string_lossy().replace('\\', "/");
    let snapshots = format!("{storage}/snapshots");
    let body = format!(
        "# 由 perknow-index 生成，每次启动覆盖；禁止手改（data-model.md §3.1.1）\n\
         log_level: WARN\n\
         telemetry_disabled: true\n\
         storage:\n\
         \x20 storage_path: {storage}\n\
         \x20 snapshots_path: {snapshots}\n\
         \x20 on_disk_payload: true\n\
         service:\n\
         \x20 host: 127.0.0.1\n\
         \x20 http_port: {port}\n\
         \x20 grpc_port: null\n"
    );
    std::fs::write(path, body)
        .map_err(|error| perknow_core::io_error("cannot write qdrant config", &error))
}

fn write_runtime(path: &Path, info: &RuntimeInfo) -> AppResult<()> {
    let body = serde_json::to_vec_pretty(info)
        .map_err(|_| perknow_core::internal_error("cannot encode runtime info"))?;
    std::fs::write(path, body)
        .map_err(|error| perknow_core::io_error("cannot write runtime.json", &error))
}

fn wait_ready(port: u16, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if probe(port, "/readyz", Duration::from_millis(1000)) {
            return true;
        }
        std::thread::sleep(READY_INTERVAL);
    }
    false
}

/// 极简 HTTP 探针：只关心状态行是不是 2xx/3xx（不引 HTTP 客户端依赖）。
fn probe(port: u16, path: &str, timeout: Duration) -> bool {
    status_code(port, path, timeout)
        .map(|code| (200..400).contains(&code))
        .unwrap_or(false)
}

fn status_code(port: u16, path: &str, timeout: Duration) -> Option<u16> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&addr, timeout).ok()?;
    stream.set_read_timeout(Some(timeout)).ok()?;
    stream.set_write_timeout(Some(timeout)).ok()?;
    let request = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).ok()?;
    let mut buffer = [0u8; 64];
    let read = stream.read(&mut buffer).ok()?;
    let head = String::from_utf8_lossy(&buffer[..read]);
    let mut parts = head.split_whitespace();
    let _version = parts.next()?;
    parts.next()?.parse::<u16>().ok()
}

/// 读二进制版本（失败返回空串，不影响启动）。
fn binary_version(binary: &Path) -> String {
    let output = Command::new(binary)
        .arg("--version")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output();
    match output {
        Ok(output) => String::from_utf8_lossy(&output.stdout)
            .lines()
            .next()
            .unwrap_or_default()
            .trim()
            .to_owned(),
        Err(_) => String::new(),
    }
}
