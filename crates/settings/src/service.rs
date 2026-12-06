//! `SettingsService` 的实现（`contracts/interface-contracts.md` §3.2）。
//!
//! W1 范围：应用级/库级设置的读取、局部更新、导入导出；密钥存储随设置面板（W3）接入，
//! 现在 `set_llm_secret` 明确返回 `INTERNAL`，不假装成功。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use perknow_contracts::{
    AppError, AppResult, AppSettings, AppSettingsPatch, ErrorCode, Event, KbChangedEvent,
    KbChangeKind, KbSettings, KbSettingsPatch, RebuildPlan, RebuildStep, UpdateKbSettingsResult,
};
use perknow_core::{new_op_id, EventSink};
use perknow_storage::{AppRepo, SqliteKbRepo};

use crate::defaults::default_app_settings;
use crate::patch::{apply_app_patch, apply_kb_patch, invalid, validate_app_settings};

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
}

impl SettingsServiceImpl {
    /// 构造：`storage_root` 用于生成默认值；事件用于 `kb://changed(settings)`。
    pub fn new(app: Arc<dyn AppRepo>, storage_root: PathBuf, events: Arc<dyn EventSink>) -> Self {
        Self {
            app,
            storage_root,
            events,
        }
    }

    fn load_app(&self) -> AppResult<AppSettings> {
        match self.app.app_settings_get()? {
            Some(settings) => Ok(settings),
            None => Ok(default_app_settings(&self.storage_root)),
        }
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
        let next = apply_app_patch(current, patch)?;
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
        let value: serde_json::Value = serde_json::from_str(json)
            .map_err(|_| invalid("settings json is not valid JSON"))?;
        check_app_settings_keys(&value)?;
        let mut imported: AppSettings = serde_json::from_value(value)
            .map_err(|_| invalid("settings json does not match AppSettings"))?;

        // 密钥不导出也不导入：保留已存状态，避免“导入把密钥清空”。
        let existing = self.load_app()?;
        imported.llm.cfg.has_key = existing.llm.cfg.has_key;

        validate_app_settings(&imported)?;
        self.app.app_settings_put(&imported)?;
        Ok(imported)
    }

    async fn set_llm_secret(&self, _provider: &str, _secret: &str) -> AppResult<()> {
        Err(AppError::new(
            ErrorCode::Internal,
            "LLM secret storage is not available yet (settings panel lands in W3)",
        ))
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
                return Err(invalid(&format!(
                    "unknown settings field '{scope}.{key}'"
                )));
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
