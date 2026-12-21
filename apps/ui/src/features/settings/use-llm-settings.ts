import { useCallback, useEffect, useState } from "react";

import { toAppError } from "../../lib/errors";
import { commands } from "../../lib/tauri-api";
import type {
  AppError,
  AppSettings,
  LlmCfg,
  LlmProbeResult,
  LlmProvider,
} from "../../lib/tauri-api";
import { secretProviderSlug } from "./llm-provider";

/** 保存 LLM 配置所需的字段（密钥单独走 `settings_set_llm_secret`，不经过本结构）。 */
export type LlmSaveInput = {
  provider: LlmProvider;
  baseUrl: string;
  model: string;
  timeoutMs: number;
  maxTokens: number | null;
  enabled: boolean;
};

/**
 * LLM 设置读写（D3）：`settings_get_app` / `settings_update_app` / `settings_set_llm_secret` / `llm_probe`。
 * 密钥只写不回显；`has_key` 只读，写入/清除后重新拉取 `settings_get_app` 刷新。
 */
export function useLlmSettings() {
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [probing, setProbing] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [probeResult, setProbeResult] = useState<LlmProbeResult | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      setSettings(await commands.settings_get_app());
    } catch (failure) {
      setError(toAppError(failure));
    } finally {
      setLoading(false);
    }
  }, []);

  const save = useCallback(async (input: LlmSaveInput): Promise<boolean> => {
    setSaving(true);
    setError(null);
    setNotice(null);
    try {
      const cfg: LlmCfg = {
        provider: input.provider,
        base_url: input.baseUrl.trim(),
        model: input.model.trim(),
        timeout_ms: BigInt(input.timeoutMs),
        max_tokens: input.maxTokens,
        // 密钥不在 patch 里：后端以已存值为准，忽略此位（settings/patch.rs）。
        has_key: false,
      };
      const updated = await commands.settings_update_app({
        storage: null,
        watch: null,
        search: null,
        display: null,
        llm: { cfg, enabled: input.enabled },
        ui: null,
      });
      setSettings(updated);
      setNotice("已保存 LLM 配置。");
      return true;
    } catch (failure) {
      setError(toAppError(failure));
      return false;
    } finally {
      setSaving(false);
    }
  }, []);

  const setSecret = useCallback(
    async (provider: LlmProvider, secret: string): Promise<boolean> => {
      setSaving(true);
      setError(null);
      setNotice(null);
      try {
        await commands.settings_set_llm_secret({
          provider: secretProviderSlug(provider),
          secret,
        });
        setSettings(await commands.settings_get_app());
        setNotice(secret === "" ? "已清除密钥。" : "密钥已保存（不会回显）。");
        return true;
      } catch (failure) {
        setError(toAppError(failure));
        return false;
      } finally {
        setSaving(false);
      }
    },
    [],
  );

  const probe = useCallback(async () => {
    setProbing(true);
    setError(null);
    setProbeResult(null);
    try {
      setProbeResult(await commands.llm_probe({}));
    } catch (failure) {
      setError(toAppError(failure));
    } finally {
      setProbing(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  return { settings, loading, saving, probing, error, notice, probeResult, load, save, setSecret, probe };
}
