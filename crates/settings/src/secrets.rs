//! LLM 密钥存储（W3-A2）：系统凭据库（`keyring`）+ 内存实现（测试）。
//!
//! - 文本密钥只进系统凭据库（Windows Credential Manager / macOS Keychain / Linux keyutils），
//!   **不写 SQLite / 设置 JSON / 日志 / 事件**；
//! - `has_key` 是 `AppSettings.llm.cfg` 的只读派生位，写入/清除密钥时同步更新；
//! - 读取端口 `SecretProvider` 只给 Rust 侧 LlmGateway 用（W3-X1 / 0.1.5），不暴露为 Tauri 命令。

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use perknow_contracts::{AppError, AppResult, ErrorCode};

/// 密钥后端（`set_llm_secret` 与 `SecretProvider` 的底层实现）。
pub trait SecretStore: Send + Sync {
    /// 写入或覆盖密钥。
    fn set(&self, provider: &str, secret: &str) -> AppResult<()>;
    /// 读取密钥；未配置返回 `None`。
    fn get(&self, provider: &str) -> AppResult<Option<String>>;
    /// 清除密钥（幂等）。
    fn delete(&self, provider: &str) -> AppResult<()>;
}

/// 只读密钥端口（Rust 侧）：由外壳把 `Arc<dyn SecretProvider>` 交给 B 的 `LlmGateway`。
///
/// `llm` crate 不依赖 `settings`（依赖矩阵），因此端口单独声明；**不得**经 Tauri 命令暴露。
pub trait SecretProvider: Send + Sync {
    /// 取明文密钥；未配置 → `LLM_NOT_CONFIGURED`。调用方不得记录或回显。
    fn get_llm_secret(&self, provider: &str) -> AppResult<String>;
    /// 是否已配置（等价于 `LlmCfg.has_key`）。
    fn has_llm_secret(&self, provider: &str) -> AppResult<bool>;
}

const KEYRING_SERVICE: &str = "PerKnowBase.llm";

/// 系统凭据库实现（`keyring` 3.x）。
#[derive(Debug, Default, Clone, Copy)]
pub struct KeyringSecretStore;

impl KeyringSecretStore {
    /// 新建。
    pub fn new() -> Self {
        Self
    }
}

fn keyring_entry(provider: &str) -> AppResult<keyring::Entry> {
    let user = format!("llm:{provider}");
    keyring::Entry::new(KEYRING_SERVICE, &user).map_err(keyring_error)
}

fn keyring_error(error: keyring::Error) -> AppError {
    AppError::new(
        ErrorCode::Internal,
        format!("system credential store is unavailable: {error}"),
    )
}

impl SecretStore for KeyringSecretStore {
    fn set(&self, provider: &str, secret: &str) -> AppResult<()> {
        keyring_entry(provider)?
            .set_password(secret)
            .map_err(keyring_error)
    }

    fn get(&self, provider: &str) -> AppResult<Option<String>> {
        match keyring_entry(provider)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(keyring_error(error)),
        }
    }

    fn delete(&self, provider: &str) -> AppResult<()> {
        match keyring_entry(provider)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(keyring_error(error)),
        }
    }
}

/// 内存实现：单元测试与无系统凭据库环境用（**不持久化**）。
#[derive(Debug, Default)]
pub struct MemorySecretStore {
    secrets: Mutex<HashMap<String, String>>,
}

impl MemorySecretStore {
    /// 新建空存储。
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> AppResult<std::sync::MutexGuard<'_, HashMap<String, String>>> {
        self.secrets
            .lock()
            .map_err(|_| AppError::new(ErrorCode::Internal, "secret store lock poisoned"))
    }
}

impl SecretStore for MemorySecretStore {
    fn set(&self, provider: &str, secret: &str) -> AppResult<()> {
        self.lock()?.insert(provider.to_owned(), secret.to_owned());
        Ok(())
    }

    fn get(&self, provider: &str) -> AppResult<Option<String>> {
        Ok(self.lock()?.get(provider).cloned())
    }

    fn delete(&self, provider: &str) -> AppResult<()> {
        self.lock()?.remove(provider);
        Ok(())
    }
}

/// 校验 `provider` 是契约 `LlmProvider` 的取值之一。
pub fn validate_provider(provider: &str) -> AppResult<()> {
    match provider {
        "openai_compat" | "ollama" | "llama_cpp" | "custom" => Ok(()),
        other => Err(AppError::new(
            ErrorCode::SettingsInvalid,
            format!("unknown LLM provider '{other}'"),
        )),
    }
}

/// 共享的 `Arc<dyn SecretStore>` 便捷构造。
pub fn shared(store: impl SecretStore + 'static) -> Arc<dyn SecretStore> {
    Arc::new(store)
}
