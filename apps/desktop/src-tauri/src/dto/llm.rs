//! `llm_probe` 的入参 DTO（`contracts/interface-contracts.md` §4，载荷键 `payload`）。

use perknow_contracts::LlmCfg;
use serde::Deserialize;

/// `llm_probe`：`{cfg?}`；`cfg` 缺省时用当前生效配置，只做探测不改变持久化设置。
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LlmProbePayload {
    /// 探测用配置（可只覆盖 base_url/model/timeout_ms；密钥仍取自当前装配的网关）。
    #[serde(default)]
    pub cfg: Option<LlmCfg>,
}
