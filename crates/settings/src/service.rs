//! `SettingsService` 的实现（`contracts/interface-contracts.md` §3.2）。
//!
//! W1 范围：应用级/库级设置的读取、局部更新、导入导出；密钥存储随设置面板（W3）接入，
//! 现在 `set_llm_secret` 明确返回 `INTERNAL`，不假装成功。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use perknow_contracts::{
    AppError, AppResult, AppSettings, AppSettingsPatch, ErrorCode, Event, IndexState,
    IndexStatusEvent, KbChangeKind, KbChangedEvent, KbSettings, KbSettingsPatch, RebuildPlan,
    RebuildStep, UpdateKbSettingsResult,
};
use perknow_core::{new_op_id, EventSink};
use perknow_storage::{AppRepo, SqliteKbRepo};

use crate::defaults::default_app_settings;
use crate::patch::{apply_app_patch, apply_kb_patch, invalid, validate_app_settings};
use crate::secrets::{validate_provider, KeyringSecretStore, SecretProvider, SecretStore};

/// 设置服务端口（`contracts/interface-contracts.md` §3.2）。
#[async_trait]
pub trait SettingsService: Send + Sync {
    /// 读应用设置；`app_settings` 行缺失时返回默认值（不写库）。
    async fn get_app(&self) -> AppResult<AppSettings>;
    /// 局部更新应用设置（成功后写库，返回脱敏全量）。
    async fn update_app(&self, patch: AppSettingsPatch) -> AppResult<AppSettings>;
    /// 读库级设置：`kb_id` 必须已注册，**不要求已打开**。
    async fn get_kb(&self, kb_id: &str) -> AppResult<KbSettings>;
    /// 局部更新库级设置：返回 `requires_rebuild`/`plan`，**不自动重建**。
    async fn update_kb(
        &self,
        kb_id: &str,
        patch: KbSettingsPatch,
    ) -> AppResult<UpdateKbSettingsResult>;
    /// 导出应用设置 JSON（脱敏、字段顺序稳定）。
    async fn export_json(&self) -> AppResult<String>;
    /// 导入应用设置 JSON：拒绝未知字段，不覆盖已存密钥。
    async fn import_json(&self, json: &str) -> AppResult<AppSettings>;
    /// 写入/清除 LLM 密钥（W3 接入系统凭据库后实现）。
    async fn set_llm_secret(&self, provider: &str, secret: &str) -> AppResult<()>;
}

/// 设置服务实现：应用库走 [`AppRepo`]，库级设置直接读写对应 `kb.sqlite3`（不要求库已打开）。
pub struct SettingsServiceImpl {
    app: Arc<dyn AppRepo>,
    storage_root: PathBuf,
    events: Arc<dyn EventSink>,
    /// LLM 密钥后端：默认系统凭据库；测试用 `with_secret_store` 注入内存实现。
    secrets: Arc<dyn SecretStore>,
}

impl SettingsServiceImpl {
    /// 构造：`storage_root` 用于生成默认值；事件用于 `kb://changed(settings)`；密钥走系统凭据库。
    pub fn new(app: Arc<dyn AppRepo>, storage_root: PathBuf, events: Arc<dyn EventSink>) -> Self {
        Self {
            app,
            storage_root,
            events,
            secrets: Arc::new(KeyringSecretStore::new()),
        }
    }

    /// 替换密钥后端（测试/无系统凭据库环境）。
    pub fn with_secret_store(mut self, secrets: Arc<dyn SecretStore>) -> Self {
        self.secrets = secrets;
        self
    }

    fn load_app(&self) -> AppResult<AppSettings> {
        let mut settings = match self.app.app_settings_get()? {
            Some(settings) => Ok(settings),
            None => Ok(default_app_settings(&self.storage_root)),
        }?;
        // W4 验收续修：active_sync 固定为 true（保留字段兼容旧 JSON，不再作为开关）。
        settings.watch.active_sync = true;
        Ok(settings)
    }

    fn open_kb_repo(&self, kb_id: &str) -> AppResult<SqliteKbRepo> {
        let summary = self.app.registry_get(kb_id)?.ok_or_else(|| {
            AppError::new(ErrorCode::KbNotFound, "knowledge base is not registered")
        })?;
        SqliteKbRepo::open_existing(kb_id, &kb_database_path(&summary.root_dir))
    }
}

#[async_trait]
impl SettingsService for SettingsServiceImpl {
    async fn get_app(&self) -> AppResult<AppSettings> {
        self.load_app()
    }

    async fn update_app(&self, patch: AppSettingsPatch) -> AppResult<AppSettings> {
        let current = self.load_app()?;
        let mut next = apply_app_patch(current, patch)?;
        next.watch.active_sync = true;
        self.app.app_settings_put(&next)?;
        Ok(next)
    }

    async fn get_kb(&self, kb_id: &str) -> AppResult<KbSettings> {
        let repo = self.open_kb_repo(kb_id)?;
        repo.settings_get()
    }

    async fn update_kb(
        &self,
        kb_id: &str,
        patch: KbSettingsPatch,
    ) -> AppResult<UpdateKbSettingsResult> {
        let repo = self.open_kb_repo(kb_id)?;
        let current = repo.settings_get()?;
        let outcome = apply_kb_patch(current, patch)?;

        let plan = match outcome.reason {
            Some(reason) if outcome.requires_rebuild => {
                let affected_files = repo.file_count().unwrap_or(0).min(u32::MAX as u64) as u32;
                Some(RebuildPlan {
                    kb_id: kb_id.to_owned(),
                    op_id: new_op_id(),
                    reason,
                    reasons_detail: outcome.reasons.clone(),
                    steps: vec![
                        RebuildStep::ClearCache,
                        RebuildStep::Reparse,
                        RebuildStep::Rechunk,
                        RebuildStep::Reembed,
                        RebuildStep::Reindex,
                        RebuildStep::Verify,
                    ],
                    affected_files,
                    eta_ms: None,
                    requires_confirm: true,
                })
            }
            _ => None,
        };

        repo.settings_put(&outcome.settings)?;
        self.events.emit(Event::kb_changed(&KbChangedEvent {
            kb_id: kb_id.to_owned(),
            what: KbChangeKind::Settings,
        }));
        // W6：分块/嵌入设置改了但重建尚未执行 → 底部状态栏显示“索引需重建”（之前从无 index://status 事件）。
        if outcome.requires_rebuild {
            let _ = self.events.emit(Event::index_status(&IndexStatusEvent {
                kb_id: kb_id.to_owned(),
                indexed: 0,
                total: 0,
                failed: 0,
                state: IndexState::Stale,
                last_error: None,
            }));
        }

        Ok(UpdateKbSettingsResult {
            settings: outcome.settings,
            requires_rebuild: outcome.requires_rebuild,
            plan,
        })
    }

    async fn export_json(&self) -> AppResult<String> {
        let settings = self.load_app()?;
        serde_json::to_string_pretty(&settings)
            .map_err(|_| AppError::internal("cannot serialise app settings"))
    }

    async fn import_json(&self, json: &str) -> AppResult<AppSettings> {
        let value: serde_json::Value =
            serde_json::from_str(json).map_err(|_| invalid("settings json is not valid JSON"))?;
        check_app_settings_keys(&value)?;
        let mut imported: AppSettings = serde_json::from_value(value)
            .map_err(|_| invalid("settings json does not match AppSettings"))?;
        imported.watch.active_sync = true;

        // 密钥不导出也不导入：保留已存状态，避免“导入把密钥清空”。
        let existing = self.load_app()?;
        imported.llm.cfg.has_key = existing.llm.cfg.has_key;

        validate_app_settings(&imported)?;
        self.app.app_settings_put(&imported)?;
        Ok(imported)
    }

    async fn set_llm_secret(&self, provider: &str, secret: &str) -> AppResult<()> {
        let provider = provider.trim();
        validate_provider(provider)?;
        let mut settings = self.load_app()?;
        if secret.is_empty() {
            // 空串 = 清除（契约 §3.2）。
            self.secrets.delete(provider)?;
            settings.llm.cfg.has_key = false;
        } else {
            self.secrets.set(provider, secret)?;
            settings.llm.cfg.has_key = true;
        }
        // 只持久化 `has_key` 位；明文密钥从不进入 app_settings/日志/事件。
        self.app.app_settings_put(&settings)?;
        Ok(())
    }
}

impl SecretProvider for SettingsServiceImpl {
    fn get_llm_secret(&self, provider: &str) -> AppResult<String> {
        validate_provider(provider)?;
        match self.secrets.get(provider)? {
            Some(secret) => Ok(secret),
            None => Err(AppError::new(
                ErrorCode::LlmNotConfigured,
                "no LLM secret is configured for this provider",
            )),
        }
    }

    fn has_llm_secret(&self, provider: &str) -> AppResult<bool> {
        validate_provider(provider)?;
        Ok(self.secrets.get(provider)?.is_some())
    }
}

fn kb_database_path(root_dir: &str) -> PathBuf {
    Path::new(root_dir).join("kb.sqlite3")
}

/// 拒绝未知字段（契约要求导入时拒绝未知字段；serde 默认会忽略）。
fn check_app_settings_keys(value: &serde_json::Value) -> AppResult<()> {
    use serde_json::Value;

    fn reject(value: &Value, allowed: &[&str], scope: &str) -> AppResult<()> {
        let Some(object) = value.as_object() else {
            return Ok(());
        };
        for key in object.keys() {
            if !allowed.contains(&key.as_str()) {
                return Err(invalid(&format!("unknown settings field '{scope}.{key}'")));
            }
        }
        Ok(())
    }

    reject(
        value,
        &["storage", "watch", "search", "display", "llm", "ui"],
        "settings",
    )?;
    if let Some(group) = value.get("storage") {
        reject(group, &["storage_root", "history_limit"], "storage")?;
        if let Some(limit) = group.get("history_limit") {
            reject(limit, &["max_items", "max_bytes"], "storage.history_limit")?;
        }
    }
    if let Some(group) = value.get("watch") {
        reject(group, &["interval_secs", "active_sync"], "watch")?;
    }
    if let Some(group) = value.get("search") {
        reject(group, &["default_hybrid", "top_k", "rrf_k"], "search")?;
    }
    if let Some(group) = value.get("display") {
        reject(group, &["top_k_options", "preview_chars"], "display")?;
    }
    if let Some(group) = value.get("llm") {
        reject(
            group,
            &[
                "provider",
                "base_url",
                "model",
                "timeout_ms",
                "max_tokens",
                "has_key",
                "enabled",
            ],
            "llm",
        )?;
    }
    if let Some(group) = value.get("ui") {
        reject(group, &["max_tabs", "locale", "theme"], "ui")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::MemorySecretStore;
    use perknow_core::NoopEventSink;
    use perknow_storage::SqliteAppRepo;

    fn service(store: Arc<MemorySecretStore>) -> SettingsServiceImpl {
        let app: Arc<dyn AppRepo> =
            Arc::new(SqliteAppRepo::open(Path::new(":memory:")).expect("open app db"));
        let events: Arc<dyn EventSink> = Arc::new(NoopEventSink);
        SettingsServiceImpl::new(app, PathBuf::from("/tmp/perknow-settings-test"), events)
            .with_secret_store(store)
    }

    #[tokio::test]
    async fn secret_set_and_clear_only_persists_has_key() {
        let store = Arc::new(MemorySecretStore::new());
        let svc = service(store.clone());
        assert!(!svc.get_app().await.expect("get").llm.cfg.has_key);

        svc.set_llm_secret("openai_compat", "sk-test-secret")
            .await
            .expect("set");
        assert!(svc.get_app().await.expect("get").llm.cfg.has_key);
        assert_eq!(
            svc.get_llm_secret("openai_compat").expect("read"),
            "sk-test-secret"
        );
        assert!(svc.has_llm_secret("openai_compat").expect("has"));
        assert_eq!(
            store.get("openai_compat").expect("store read").as_deref(),
            Some("sk-test-secret")
        );
        let exported = svc.export_json().await.expect("export");
        assert!(
            !exported.contains("sk-test-secret"),
            "export_json must never contain the secret"
        );

        svc.set_llm_secret("openai_compat", "")
            .await
            .expect("clear");
        assert!(!svc.get_app().await.expect("get").llm.cfg.has_key);
        let error = svc.get_llm_secret("openai_compat").expect_err("missing");
        assert_eq!(error.code, ErrorCode::LlmNotConfigured);
    }

    #[tokio::test]
    async fn secret_rejects_unknown_provider() {
        let store = Arc::new(MemorySecretStore::new());
        let svc = service(store);
        let error = svc
            .set_llm_secret("not-a-provider", "x")
            .await
            .expect_err("invalid provider");
        assert_eq!(error.code, ErrorCode::SettingsInvalid);
    }

    #[tokio::test]
    async fn export_import_roundtrip_never_carries_secret() {
        let store = Arc::new(MemorySecretStore::new());
        let svc = service(store.clone());
        svc.set_llm_secret("openai_compat", "sk-top-secret")
            .await
            .expect("set secret");
        let exported = svc.export_json().await.expect("export json");
        assert!(
            !exported.contains("sk-top-secret"),
            "exported JSON must never contain the secret"
        );
        let value: serde_json::Value = serde_json::from_str(&exported).expect("valid json");
        assert!(value
            .get("llm")
            .and_then(|llm| llm.get("has_key"))
            .is_some());

        // 导入到没有密钥的后端：has_key 以“现有状态”为准，不随文件变成 true。
        let store2 = Arc::new(MemorySecretStore::new());
        let svc2 = service(store2);
        let imported = svc2.import_json(&exported).await.expect("import");
        assert!(!imported.llm.cfg.has_key);
        // 原库自己导入：保留 has_key=true，但明文仍只在凭据库。
        let reimported = svc.import_json(&exported).await.expect("reimport");
        assert!(reimported.llm.cfg.has_key);
        assert_eq!(
            svc.get_llm_secret("openai_compat").expect("still stored"),
            "sk-top-secret"
        );

        // 未知字段（例如手写 api_key）必须拒绝。
        let mut bad: serde_json::Value = serde_json::from_str(&exported).expect("json");
        bad["llm"]["api_key"] = serde_json::json!("sk-should-not-be-accepted");
        let error = svc2
            .import_json(&bad.to_string())
            .await
            .expect_err("unknown field must be rejected");
        assert_eq!(error.code, ErrorCode::SettingsInvalid);
        let error = svc2
            .import_json("{not-json")
            .await
            .expect_err("invalid json must be rejected");
        assert_eq!(error.code, ErrorCode::SettingsInvalid);
    }
}
