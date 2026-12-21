import type { LlmProvider } from "../../lib/tauri-api";

/** 供设置面板下拉框使用的 provider 选项（值即 `LlmProvider` 枚举序列化字面）。 */
export const LLM_PROVIDER_OPTIONS: ReadonlyArray<{ value: LlmProvider; label: string }> = [
  { value: "open_ai_compat", label: "OpenAI 兼容" },
  { value: "ollama", label: "Ollama" },
  { value: "llama_cpp", label: "llama.cpp" },
  { value: "custom", label: "自定义" },
];

/**
 * 密钥存储用的 provider 字面值。
 *
 * `settings_set_llm_secret` 的 `validate_provider` 接受 `openai_compat`（settings/secrets.rs），
 * 而 `LlmProvider` 枚举序列化为 `open_ai_compat`（crates/contracts/llm.rs 的 snake_case）。
 * 两者不一致（契约文档 §3.2 写作 `openai_compat`），这里做一次映射让密钥与配置对齐。
 */
export function secretProviderSlug(provider: LlmProvider): string {
  if (provider === "open_ai_compat") {
    return "openai_compat";
  }
  return provider;
}
