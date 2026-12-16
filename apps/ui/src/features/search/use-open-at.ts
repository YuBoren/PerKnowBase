import { useCallback } from "react";

import { toAppError } from "../../lib/errors";
import { useAppStore } from "../../lib/store/app-store";
import { commands } from "../../lib/tauri-api";
import type { SearchHit } from "../../lib/tauri-api";

export type OpenAtResult = { ok: true } | { ok: false; code: string };

/**
 * 统一“打开命中位置”跳转（docs/project-structure.md §4.2 规则 5）：
 * 所有可跳转结果都经 `fs_open`，保证行/页/图片行为一致。
 * 失败时带回错误码，调用方据此区分“原文件已变更”（`PATH_NOT_FOUND`）与其它失败。
 */
export function useOpenAt() {
  return useCallback(async (hit: SearchHit): Promise<OpenAtResult> => {
    const kbId = useAppStore.getState().kbId;
    if (!kbId) {
      return { ok: false, code: "KB_NOT_FOUND" };
    }
    try {
      await commands.fs_open({ kb_id: kbId, rel_path: hit.rel_path, at: hit.source_location });
      return { ok: true };
    } catch (error) {
      return { ok: false, code: toAppError(error).code };
    }
  }, []);
}
