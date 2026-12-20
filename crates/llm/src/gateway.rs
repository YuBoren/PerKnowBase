//! LLM 网关端口（`contracts/interface-contracts.md` §3.8）。

use async_trait::async_trait;
use perknow_contracts::{AppResult, LlmCfg, LlmProbeResult, LlmRequest, LlmResponse};

/// LLM 网关：OpenAI 兼容补全 + 连通性探测。
///
/// 密钥来源（`contracts/interface-contracts.md` §3.2，0.1.5）：
/// - 生产：装配层注入 [`SecretProvider`]（由 `perknow-settings` 的系统凭据库实现），
///   每次调用时取明文，密钥变更后无需重建网关；
/// - 测试/开发：仍支持构造参数直接注入密钥（环境变量兜底，DEC-20261219-47 ④）。
///
/// 密钥**不进入任何请求/响应结构、日志或错误文本**。
#[async_trait]
pub trait LlmGateway: Send + Sync {
    /// 单次补全：超时/重试由本层处理；`stream=false`；密钥不进日志/错误详情。
    async fn complete(&self, req: LlmRequest) -> AppResult<LlmResponse>;
    /// 连通性探测：不改变持久化配置；失败返回对应 `LLM_*`，不重试。
    async fn probe(&self, cfg: &LlmCfg) -> AppResult<LlmProbeResult>;
}

/// 只读密钥端口（`contracts/interface-contracts.md` §3.2 的 Rust-only 端口）。
///
/// 为什么在 `perknow-llm` 也声明一份：`llm` 不依赖 `perknow-settings`（依赖矩阵），
/// 外壳把 `perknow-settings::SecretProvider` 适配到本端口再注入网关。
/// **不得**暴露为 Tauri 命令；实现方不得记录或回显明文。
pub trait SecretProvider: Send + Sync {
    /// 取明文密钥；未配置 → `LLM_NOT_CONFIGURED`。
    fn get_llm_secret(&self, provider: &str) -> AppResult<String>;
    /// 是否已配置（等价于 `LlmCfg.has_key`）。
    fn has_llm_secret(&self, provider: &str) -> AppResult<bool>;
}
