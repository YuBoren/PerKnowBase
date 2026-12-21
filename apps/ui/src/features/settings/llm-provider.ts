import type { LlmProvider } from "../../lib/tauri-api";

/** 供设置面板下拉框使用的 provider 选项（值即 `LlmProvider` 枚举序列化字面）。 */
export const LLM_PROVIDER_OPTIONS: ReadonlyArray<{ value: LlmProvider; label: string }> = [
  { value: "openai_compat", label: "OpenAI 兼容" },
  { value: "ollama", label: "Ollama" },
  { value: "llama_cpp", label: "llama.cpp" },
  { value: "custom", label: "自定义" },
];
