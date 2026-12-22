import { useCallback, useEffect, useState } from "react";

import { toAppError } from "../../lib/errors";
import { commands } from "../../lib/tauri-api";
import type { AppError, AppSettings } from "../../lib/tauri-api";

/** 通用组（UI 外观）。 */
export type GeneralSettingsInput = {
  theme: string;
  locale: string;
};

/** 高级组（展示/检索/监听）。 */
export type AdvancedSettingsInput = {
  previewChars: number;
  topK: number;
  rrfK: number;
  intervalSecs: number;
  activeSync: boolean;
};

/**
 * 通用/高级设置读写（W4-D2）：`settings_get_app` / `settings_update_app` 的 display/search/watch/ui 组。
 * 密钥与 LLM 组由 `useLlmSettings` 负责，本 hook 不触碰 `llm`/`storage`。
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
      const updated = await commands.settings_update_app({
        storage: null,
        watch: { interval_secs: input.intervalSecs, active_sync: input.activeSync },
        search: { default_hybrid: null, top_k: input.topK, rrf_k: input.rrfK },
        display: { top_k_options: null, preview_chars: input.previewChars },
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
