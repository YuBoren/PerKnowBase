import { useCallback } from "react";

import { useAppStore } from "../../lib/store/app-store";
import { commands } from "../../lib/tauri-api";
import type { SearchHit } from "../../lib/tauri-api";

/**
 * 统一“打开命中位置”跳转（docs/project-structure.md §4.2 规则 5）：
 * 所有可跳转结果都经 `fs_open`，保证行/页/图片行为一致。失败返回 `false` 由调用方提示。
 */
export function useOpenAt() {
  return useCallback(async (hit: SearchHit): Promise<boolean> => {
    const kbId = useAppStore.getState().kbId;
    if (!kbId) {
      return false;
    }
    try {
      await commands.fs_open({ kb_id: kbId, rel_path: hit.rel_path, at: hit.source_location });
      return true;
    } catch (error) {
      // `fs_open` 属 C（W1 尚未实现）；失败不阻断结果展示，仅提示。
      console.warn("fs_open failed", error);
      return false;
    }
  }, []);
}
