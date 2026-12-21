//! OpenAI 兼容 `LlmGateway` 实现（DeepSeek / OpenAI / 本地兼容服务）。
//!
//! 端点约定：`base_url` 为 `https://api.deepseek.com` 或 `https://api.openai.com/v1` 这类前缀，
//! 补全走 `POST {base_url}/chat/completions`，探测走 `GET {base_url}/models`。
//!
//! 错误映射（`contracts/interface-contracts.md` §2）：
//! - 401/403 → `LLM_AUTH_FAILED`（不重试）
//! - 429 → `LLM_RATE_LIMITED`（退避重试）
//! - 408/504/请求超时 → `LLM_TIMEOUT`（退避重试）
//! - 5xx/连接失败 → 退避重试，耗尽后 `LLM_RESPONSE_INVALID`
//! - 响应缺字段/非 JSON → `LLM_RESPONSE_INVALID`
//!
//! 密钥只存在于本结构的内存字段中：不实现 `Debug`、不写入任何错误文本或请求 URL。

use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use perknow_contracts::{
    AppError, AppResult, ErrorCode, FinishReason, LlmCfg, LlmProbeResult, LlmRequest, LlmResponse,
    LlmRole, Usage,
};
use serde_json::{json, Value};

use crate::gateway::{LlmGateway, SecretProvider};

/// 最多次尝试次数：1 次首调 + 至多 3 次退避重试（契约「退避 ≤3 次」）。
pub const MAX_ATTEMPTS: u32 = 4;
/// 首次退避间隔；翻倍至 [`MAX_BACKOFF`] 封顶。
const BASE_BACKOFF: Duration = Duration::from_millis(250);
const MAX_BACKOFF: Duration = Duration::from_secs(2);
/// 连接超时（远小于补全超时，避免 DNS/建连挂死）。
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// 错误详情最多保留的字符数。
const MAX_DETAIL_CHARS: usize = 160;

/// OpenAI 兼容网关（DeepSeek 实测通过，见 `DEC-20261219-47`）。
pub struct OpenAiCompatGateway {
    client: reqwest::Client,
    base_url: String,
    default_model: String,
    /// 测试/开发兜底密钥（`SecretProvider` 未注入时使用）。
    api_key: String,
    /// 只读密钥端口（0.1.5）：注入时每次调用实时取密钥，支持运行期更换/清除。
    secrets: Option<Arc<dyn SecretProvider>>,
    /// `LlmProvider` 的线上字面值（`openai_compat` 等），用于向 `SecretProvider` 取密钥。
    provider: String,
    default_timeout_ms: u64,
    default_max_tokens: Option<u32>,
}

/// `LlmProvider` → 线上字符串（与 `serde(rename_all = "snake_case")` 一致）。
pub fn provider_slug(provider: perknow_contracts::LlmProvider) -> &'static str {
    use perknow_contracts::LlmProvider;
    match provider {
        LlmProvider::OpenaiCompat => "openai_compat",
        LlmProvider::Ollama => "ollama",
        LlmProvider::LlamaCpp => "llama_cpp",
        LlmProvider::Custom => "custom",
    }
}

impl OpenAiCompatGateway {
    /// 由配置与密钥构造。密钥由装配层注入（不入 `LlmCfg`）；测试/环境变量兜底路径。
    pub fn new(cfg: &LlmCfg, api_key: impl Into<String>) -> AppResult<Self> {
        let base = cfg.base_url.trim().trim_end_matches('/').to_owned();
        if !(base.starts_with("http://") || base.starts_with("https://")) {
            return Err(AppError::new(
                ErrorCode::LlmNotConfigured,
                "llm base_url must start with http:// or https://",
            ));
        }
        let client = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .build()
            .map_err(|_| {
                AppError::new(ErrorCode::LlmNotConfigured, "cannot build llm http client")
            })?;
        let default_timeout_ms = if cfg.timeout_ms == 0 {
            60_000
        } else {
            cfg.timeout_ms
        };
        Ok(Self {
            client,
            base_url: base,
            default_model: cfg.model.trim().to_owned(),
            api_key: api_key.into(),
            secrets: None,
            provider: provider_slug(cfg.provider).to_owned(),
            default_timeout_ms,
            default_max_tokens: cfg.max_tokens,
        })
    }

    /// 注入只读密钥端口（W3-B1 / 0.1.5）：调用补全/探测时实时向 `SecretProvider` 取密钥。
    ///
    /// 密钥变更/清除后无需重建网关；未配置密钥时返回 `LLM_NOT_CONFIGURED`。
    pub fn with_secret_provider(cfg: &LlmCfg, secrets: Arc<dyn SecretProvider>) -> AppResult<Self> {
        let mut gateway = Self::new(cfg, String::new())?;
        gateway.secrets = Some(secrets);
        gateway.provider = provider_slug(cfg.provider).to_owned();
        Ok(gateway)
    }

    /// 生效的接口基址（不含密钥）。
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// 配置中的默认模型名。
    pub fn default_model(&self) -> &str {
        &self.default_model
    }

    /// 是否已配置密钥（有 `SecretProvider` 时实时查询；查询失败视为未配置）。
    pub fn has_key(&self) -> bool {
        match &self.secrets {
            Some(secrets) => secrets.has_llm_secret(&self.provider).unwrap_or(false),
            None => !self.api_key.is_empty(),
        }
    }

    /// 取本次调用使用的密钥：注入端口优先，其次构造参数。
    fn resolve_key(&self) -> AppResult<String> {
        match &self.secrets {
            Some(secrets) => secrets.get_llm_secret(&self.provider),
            None => Ok(self.api_key.clone()),
        }
    }

    /// 脱敏：去掉可能被服务端回显的密钥、压缩空白、截断长度。
    fn redact(text: &str, api_key: &str) -> String {
        let replaced = if api_key.is_empty() {
            text.to_owned()
        } else {
            text.replace(api_key, "[redacted]")
        };
        let mut cleaned = replaced.split_whitespace().collect::<Vec<_>>().join(" ");
        if cleaned.chars().count() > MAX_DETAIL_CHARS {
            cleaned = cleaned.chars().take(MAX_DETAIL_CHARS).collect::<String>();
            cleaned.push('…');
        }
        cleaned
    }

    fn status_error(&self, status: u16, body: &str, api_key: &str) -> AppError {
        match status {
            401 | 403 => AppError::new(
                ErrorCode::LlmAuthFailed,
                "llm authentication failed; check api key",
            ),
            429 => {
                let detail = Self::redact(&extract_provider_error(body), api_key);
                AppError::new(
                    ErrorCode::LlmRateLimited,
                    format!("llm rate limited: {detail}"),
                )
            }
            408 | 504 => AppError::new(
                ErrorCode::LlmTimeout,
                format!("llm upstream timeout: HTTP {status}"),
            ),
            _ => {
                let detail = Self::redact(&extract_provider_error(body), api_key);
                AppError::new(
                    ErrorCode::LlmResponseInvalid,
                    format!("llm request failed: HTTP {status}: {detail}"),
                )
            }
        }
    }

    fn transport_error(&self, error: &reqwest::Error) -> AppError {
        if error.is_timeout() {
            AppError::new(ErrorCode::LlmTimeout, "llm request timed out")
        } else if error.is_connect() {
            AppError::new(
                ErrorCode::LlmResponseInvalid,
                "cannot connect to llm endpoint",
            )
        } else {
            AppError::new(ErrorCode::LlmResponseInvalid, "llm request failed")
        }
    }

    /// 发送请求并在可重试错误上退避重试（最多 `attempts` 次尝试）。
    async fn send_with_retry<F>(
        &self,
        attempts: u32,
        api_key: &str,
        build: F,
    ) -> AppResult<reqwest::Response>
    where
        F: Fn() -> reqwest::RequestBuilder,
    {
        let attempts = attempts.max(1);
        let mut backoff = BASE_BACKOFF;
        let mut last: Option<AppError> = None;
        for attempt in 1..=attempts {
            match build().send().await {
                Ok(response) => {
                    let status = response.status().as_u16();
                    if (200..300).contains(&status) {
                        return Ok(response);
                    }
                    let body = response.text().await.unwrap_or_default();
                    let error = self.status_error(status, &body, api_key);
                    let retryable = matches!(status, 408 | 429) || (500..600).contains(&status);
                    if retryable && attempt < attempts {
                        last = Some(error);
                        tokio::time::sleep(backoff).await;
                        backoff = (backoff * 2).min(MAX_BACKOFF);
                        continue;
                    }
                    return Err(error);
                }
                Err(error) => {
                    let retryable = error.is_timeout() || error.is_connect() || error.is_request();
                    let mapped = self.transport_error(&error);
                    if retryable && attempt < attempts {
                        last = Some(mapped);
                        tokio::time::sleep(backoff).await;
                        backoff = (backoff * 2).min(MAX_BACKOFF);
                        continue;
                    }
                    return Err(mapped);
                }
            }
        }
        Err(last
            .unwrap_or_else(|| AppError::new(ErrorCode::LlmResponseInvalid, "llm request failed")))
    }
}

#[async_trait]
impl LlmGateway for OpenAiCompatGateway {
    async fn complete(&self, req: LlmRequest) -> AppResult<LlmResponse> {
        if req.stream {
            return Err(AppError::new(
                ErrorCode::LlmResponseInvalid,
                "stream=true is not supported in this version",
            ));
        }
        if req.messages.is_empty() {
            return Err(AppError::new(
                ErrorCode::LlmResponseInvalid,
                "messages must not be empty",
            ));
        }
        if !(0.0..=2.0).contains(&req.temperature) {
            return Err(AppError::new(
                ErrorCode::LlmResponseInvalid,
                "temperature must be within 0..=2",
            ));
        }
        let model = if req.model.trim().is_empty() {
            self.default_model.clone()
        } else {
            req.model.trim().to_owned()
        };
        if model.is_empty() {
            return Err(AppError::new(
                ErrorCode::LlmNotConfigured,
                "llm model is not configured",
            ));
        }
        let timeout_ms = if req.timeout_ms == 0 {
            self.default_timeout_ms
        } else {
            req.timeout_ms
        };
        let max_tokens = req.max_tokens.or(self.default_max_tokens);
        let messages: Vec<Value> = req
            .messages
            .iter()
            .map(|message| {
                json!({
                    "role": role_name(message.role),
                    "content": message.content,
                })
            })
            .collect();
        let mut body = json!({
            "model": model,
            "messages": messages,
            "temperature": req.temperature,
            "stream": false,
        });
        if let Some(limit) = max_tokens {
            body["max_tokens"] = json!(limit);
        }

        let url = format!("{}/chat/completions", self.base_url);
        let timeout = Duration::from_millis(timeout_ms.max(1));
        let started = Instant::now();
        let client = &self.client;
        let api_key = self.resolve_key()?;
        let response = self
            .send_with_retry(MAX_ATTEMPTS, &api_key, || {
                client
                    .post(&url)
                    .timeout(timeout)
                    .bearer_auth(&api_key)
                    .json(&body)
            })
            .await?;
        let elapsed_ms = started.elapsed().as_millis() as u64;

        let raw = response
            .text()
            .await
            .map_err(|error| self.transport_error(&error))?;
        let value: Value = serde_json::from_str(&raw).map_err(|_| {
            AppError::new(
                ErrorCode::LlmResponseInvalid,
                "llm response is not valid JSON",
            )
        })?;
        let content = value
            .pointer("/choices/0/message/content")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::LlmResponseInvalid,
                    "llm response is missing message content",
                )
            })?
            .to_owned();
        let model_name = value
            .get("model")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .unwrap_or(model);
        let usage = value.get("usage").and_then(parse_usage);
        let finish_reason = match value
            .pointer("/choices/0/finish_reason")
            .and_then(Value::as_str)
        {
            Some("stop") => FinishReason::Stop,
            Some("length") => FinishReason::Length,
            Some("content_filter") => FinishReason::ContentFilter,
            _ => FinishReason::Error,
        };
        Ok(LlmResponse {
            model: model_name,
            content,
            usage,
            finish_reason,
            elapsed_ms,
        })
    }

    async fn probe(&self, cfg: &LlmCfg) -> AppResult<LlmProbeResult> {
        let trimmed = cfg.base_url.trim().trim_end_matches('/');
        let base = if trimmed.is_empty() {
            self.base_url.clone()
        } else {
            trimmed.to_owned()
        };
        if !(base.starts_with("http://") || base.starts_with("https://")) {
            return Err(AppError::new(
                ErrorCode::LlmNotConfigured,
                "llm base_url must start with http:// or https://",
            ));
        }
        let timeout_ms = if cfg.timeout_ms == 0 {
            self.default_timeout_ms
        } else {
            cfg.timeout_ms
        };
        let timeout = Duration::from_millis(timeout_ms.max(1));
        let url = format!("{base}/models");
        let started = Instant::now();
        let client = &self.client;
        let api_key = self.resolve_key()?;
        let response = self
            .send_with_retry(1, &api_key, || {
                client.get(&url).timeout(timeout).bearer_auth(&api_key)
            })
            .await?;
        let latency_ms = started.elapsed().as_millis() as u64;
        let raw = response
            .text()
            .await
            .map_err(|error| self.transport_error(&error))?;
        let listed = serde_json::from_str::<Value>(&raw).ok().and_then(|value| {
            value
                .pointer("/data")
                .and_then(Value::as_array)
                .and_then(|entries| {
                    entries.iter().find_map(|entry| {
                        entry.get("id").and_then(Value::as_str).map(str::to_owned)
                    })
                })
        });
        let configured = cfg.model.trim();
        let model = if configured.is_empty() {
            listed
        } else {
            Some(configured.to_owned())
        };
        Ok(LlmProbeResult {
            ok: true,
            model,
            latency_ms,
            error: None,
        })
    }
}

fn role_name(role: LlmRole) -> &'static str {
    match role {
        LlmRole::System => "system",
        LlmRole::User => "user",
        LlmRole::Assistant => "assistant",
    }
}

fn parse_usage(value: &Value) -> Option<Usage> {
    let prompt_tokens = value.get("prompt_tokens")?.as_u64()? as u32;
    let completion_tokens = value
        .get("completion_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    let total_tokens = value
        .get("total_tokens")
        .and_then(Value::as_u64)
        .map(|total| total as u32)
        .unwrap_or_else(|| prompt_tokens.saturating_add(completion_tokens));
    Some(Usage {
        prompt_tokens,
        completion_tokens,
        total_tokens,
    })
}

/// 从提供方错误体里取可读原因（只取文本字段，不整段回显 HTML）。
fn extract_provider_error(body: &str) -> String {
    if let Ok(value) = serde_json::from_str::<Value>(body) {
        for pointer in ["/error/message", "/error", "/message", "/detail"] {
            if let Some(text) = value.pointer(pointer).and_then(Value::as_str) {
                let text = text.trim();
                if !text.is_empty() {
                    return text.to_owned();
                }
            }
        }
    }
    let trimmed = body.trim();
    if trimmed.is_empty() {
        "no error details".to_owned()
    } else {
        trimmed.chars().take(MAX_DETAIL_CHARS).collect()
    }
}
