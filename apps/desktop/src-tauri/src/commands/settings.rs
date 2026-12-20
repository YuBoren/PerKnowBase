//! `settings_*` 命令（owner：A）。只做 DTO → 服务 → `AppError`。

use perknow_contracts::{
    AppError, AppSettings, AppSettingsPatch, KbSettings, UpdateKbSettingsResult,
};
use perknow_settings::SettingsService;
use tauri::State;

use crate::dto::kb::KbIdPayload;
use crate::dto::settings::{JsonPayload, KbSettingsPayload, SecretPayload};
use crate::services::Services;

/// 读应用设置（密钥只返回 `has_key`）。
#[tauri::command]
pub async fn settings_get_app(services: State<'_, Services>) -> Result<AppSettings, AppError> {
    services.settings.get_app().await
}

/// 局部更新应用设置。
#[tauri::command]
pub async fn settings_update_app(
    payload: AppSettingsPatch,
    services: State<'_, Services>,
) -> Result<AppSettings, AppError> {
    services.settings.update_app(payload).await
}

/// 读库级设置（不要求库已打开）。
#[tauri::command]
pub async fn settings_get_kb(
    payload: KbIdPayload,
    services: State<'_, Services>,
) -> Result<KbSettings, AppError> {
    services.settings.get_kb(&payload.kb_id).await
}

/// 局部更新库级设置；返回 `requires_rebuild`/`plan`，不自动重建。
#[tauri::command]
pub async fn settings_update_kb(
    payload: KbSettingsPayload,
    services: State<'_, Services>,
) -> Result<UpdateKbSettingsResult, AppError> {
    services
        .settings
        .update_kb(&payload.kb_id, payload.patch)
        .await
}

/// 写入/清除 LLM 密钥（空串清除）；只回写 `has_key` 位，明文不回显、不记日志。
#[tauri::command]
pub async fn settings_set_llm_secret(
    payload: SecretPayload,
    services: State<'_, Services>,
) -> Result<(), AppError> {
    services
        .settings
        .set_llm_secret(&payload.provider, &payload.secret)
        .await
}

/// 导出应用设置 JSON（脱敏）。
#[tauri::command]
pub async fn settings_export(services: State<'_, Services>) -> Result<serde_json::Value, AppError> {
    let json = services.settings.export_json().await?;
    Ok(serde_json::json!({ "json": json }))
}

/// 导入应用设置 JSON（拒绝未知字段，不覆盖密钥）。
#[tauri::command]
pub async fn settings_import(
    payload: JsonPayload,
    services: State<'_, Services>,
) -> Result<AppSettings, AppError> {
    services.settings.import_json(&payload.json).await
}
