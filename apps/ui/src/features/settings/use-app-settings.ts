import { useCallback, useEffect, useState } from "react";

import { toAppError } from "../../lib/errors";
import { commands } from "../../lib/tauri-api";
import type { AppError, AppSettings, HybridSpec } from "../../lib/tauri-api";

/** 通用组（UI 外观）。 */
export type GeneralSettingsInput = {
  theme: string;
  locale: string;
};

/** 高级组（存储/历史/展示/检索/监听）。 */
export type AdvancedSettingsInput = {
  previewChars: number;
  topK: number;
  topKOptions: number[];
  rrfK: number;
  intervalSecs: number;
  activeSync: boolean;
  hybridKind: "hybrid" | "bm25_only" | "vector_only";
  bm25Weight: number;
  vectorWeight: number;
  storageRoot: string;
  historyMaxItems: number;
  historyMaxBytes: number;
};

/**
 * 通用/高级设置读写（W4-D2）：`settings_get_app` / `settings_update_app` 的
 * storage/display/search/watch/ui 组。密钥与 LLM 组由 `useLlmSettings` 负责。
 */
export function useAppSettings() {
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const load = useCallback(async () => {
    setError(null);
    try {
      setSettings(await commands.settings_get_app());
    } catch (failure) {
      setError(toAppError(failure));
    }
  }, []);

  const saveGeneral = useCallback(async (input: GeneralSettingsInput): Promise<boolean> => {
    setSaving(true);
    setError(null);
    setNotice(null);
    try {
      const updated = await commands.settings_update_app({
        storage: null,
        watch: null,
        search: null,
        display: null,
        llm: null,
        ui: { locale: input.locale, theme: input.theme },
      });
      setSettings(updated);
      setNotice("已保存通用设置。");
      return true;
    } catch (failure) {
      setError(toAppError(failure));
      return false;
    } finally {
      setSaving(false);
    }
  }, []);

  const saveAdvanced = useCallback(async (input: AdvancedSettingsInput): Promise<boolean> => {
    setSaving(true);
    setError(null);
    setNotice(null);
    try {
      const defaultHybrid: HybridSpec =
        input.hybridKind === "hybrid"
          ? {
              kind: "hybrid",
              weights: { bm25: input.bm25Weight, vector: input.vectorWeight },
              rrf_k: input.rrfK,
            }
          : { kind: input.hybridKind };
      const updated = await commands.settings_update_app({
        storage: {
          storage_root: input.storageRoot.trim(),
          history_limit: {
            max_items: input.historyMaxItems,
            max_bytes: input.historyMaxBytes,
          },
        },
        watch: { interval_secs: input.intervalSecs, active_sync: input.activeSync },
        search: { default_hybrid: defaultHybrid, top_k: input.topK, rrf_k: input.rrfK },
        display: {
          top_k_options: input.topKOptions,
          preview_chars: input.previewChars,
        },
        llm: null,
        ui: null,
      });
      setSettings(updated);
      setNotice("已保存高级设置。");
      return true;
    } catch (failure) {
      setError(toAppError(failure));
      return false;
    } finally {
      setSaving(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  return { settings, saving, error, notice, load, saveGeneral, saveAdvanced };
}
