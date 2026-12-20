//! `llm_probe` 命令（owner：B）：连通性探测，不改变持久化配置。
//!
//! 配置来自 `AppSettings.llm`（或开发兜底环境变量）；密钥由 `SecretProvider` 注入网关，
//! 这里只传配置、不接触明文。

use perknow_contracts::{AppError, AppResult, ErrorCode, LlmProbeResult};
use tauri::State;

use crate::dto::llm::LlmProbePayload;
use crate::services::{resolve_llm, Services};

/// 探测 LLM 端点是否连通且鉴权通过（不重试；失败返回 `LLM_*`）。
#[tauri::command]
pub async fn llm_probe(
    payload: LlmProbePayload,
    services: State<'_, Services>,
) -> AppResult<LlmProbeResult> {
    let (gateway, base) = resolve_llm(&services.settings).await?;
    let Some(gateway) = gateway else {
        return Err(AppError::new(
            ErrorCode::LlmNotConfigured,
            "llm gateway is not configured; enable llm in settings and store an api key",
        ));
    };
    let cfg = match payload.cfg {
        Some(mut cfg) => {
            if cfg.base_url.trim().is_empty() {
                cfg.base_url = base.base_url.clone();
            }
            if cfg.model.trim().is_empty() {
                cfg.model = base.model.clone();
            }
            if cfg.timeout_ms == 0 {
                cfg.timeout_ms = base.timeout_ms;
            }
            cfg.has_key = true;
            cfg
        }
        None => base,
    };
    gateway.probe(&cfg).await
}
