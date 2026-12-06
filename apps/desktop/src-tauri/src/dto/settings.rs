//! `settings_*` 命令的入参 DTO（载荷键 `payload`）。

use perknow_contracts::KbSettingsPatch;
use serde::Deserialize;

/// `settings_update_kb`：`{kb_id, patch}`。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KbSettingsPayload {
    /// 知识库 id。
    pub kb_id: String,
    /// 字段级补丁。
    pub patch: KbSettingsPatch,
}

/// `settings_import`：`{json}`。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JsonPayload {
    /// 设置 JSON 文本。
    pub json: String,
}

/// `settings_set_llm_secret`：`{provider, secret}`（W3 注册命令后启用）。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecretPayload {
    /// 提供方标识。
    pub provider: String,
    /// 密钥明文（只进系统凭据库，不入库/日志）。
    pub secret: String,
}
