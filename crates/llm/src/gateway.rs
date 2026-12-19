//! LLM 网关端口（`contracts/interface-contracts.md` §3.8）。

use async_trait::async_trait;
use perknow_contracts::{AppResult, LlmCfg, LlmProbeResult, LlmRequest, LlmResponse};

/// LLM 网关：OpenAI 兼容补全 + 连通性探测。
///
/// 密钥由装配层通过构造参数注入（`settings_set_llm_secret` 的凭据库落地前，
/// 开发期由本机环境变量注入），**不进入任何请求/响应结构、日志或错误文本**。
#[async_trait]
pub trait LlmGateway: Send + Sync {
    /// 单次补全：超时/重试由本层处理；`stream=false`；密钥不进日志/错误详情。
    async fn complete(&self, req: LlmRequest) -> AppResult<LlmResponse>;
    /// 连通性探测：不改变持久化配置；失败返回对应 `LLM_*`，不重试。
    async fn probe(&self, cfg: &LlmCfg) -> AppResult<LlmProbeResult>;
}
