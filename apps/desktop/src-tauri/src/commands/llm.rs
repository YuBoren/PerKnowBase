//! `llm_probe` 命令（owner：B）：连通性探测，不改变持久化配置。
//!
//! 密钥只在装配层注入网关（本机环境变量 / 后续 A 的凭据库），这里只传配置。

use perknow_contracts::{AppError, AppResult, ErrorCode, LlmProbeResult};
use tauri::State;

use crate::dto::llm::LlmProbePayload;
use crate::services::Services;

/// 探测 LLM 端点是否连通且鉴权通过（不重试；失败返回 `LLM_*`）。
#[tauri::command]
pub async fn llm_probe(
    payload: LlmProbePayload,
    services: State<'_, Services>,
) -> AppResult<LlmProbeResult> {
    let Some(gateway) = services.llm.as_ref() else {
        return Err(AppError::new(
            ErrorCode::LlmNotConfigured,
            "llm gateway is not configured; set llm cfg and api key",
        ));
    };
    let base = services.llm_cfg.clone();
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
