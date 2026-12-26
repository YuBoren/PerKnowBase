import { useCallback, useState } from "react";

import { toAppError } from "../../lib/errors";
import { commands } from "../../lib/tauri-api";
import type { AppError, AppSettings } from "../../lib/tauri-api";

/**
 * 设置导入/导出（W4-D2）：`settings_export` / `settings_import` + 剪贴板复制。
 * 导出返回 JSON 文本由调用方展示；导入成功后经 `onImported` 通知刷新（如 LLM 面板）。
 */
export function useSettingsTransfer(onImported?: (settings: AppSettings) => void | Promise<void>) {
  const [exported, setExported] = useState<string | null>(null);
  const [importText, setImportText] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<AppError | null>(null);

  const exportSettings = useCallback(async () => {
    setBusy(true);
    setError(null);
    try {
      const result = await commands.settings_export();
      setExported(result.json);
    } catch (failure) {
      setError(toAppError(failure));
    } finally {
      setBusy(false);
    }
  }, []);

  const copy = useCallback(async (): Promise<boolean> => {
    if (!exported) {
      return false;
    }
    try {
      await navigator.clipboard.writeText(exported);
      return true;
    } catch {
      return false;
    }
  }, [exported]);

  const importSettings = useCallback(async (): Promise<boolean> => {
    setBusy(true);
    setError(null);
    try {
      const imported = await commands.settings_import({ json: importText });
      setImportText("");
      await onImported?.(imported);
      return true;
    } catch (failure) {
      setError(toAppError(failure));
      return false;
    } finally {
      setBusy(false);
    }
  }, [importText, onImported]);

  return { exported, importText, setImportText, busy, error, exportSettings, copy, importSettings };
}
