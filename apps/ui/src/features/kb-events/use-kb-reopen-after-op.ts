import { listen } from "@tauri-apps/api/event";
import { useEffect } from "react";

import type { EventPayloads } from "../../lib/tauri-api";
import { commands } from "../../lib/tauri-api";
import { useAppStore } from "../../lib/store/app-store";

/**
 * W6：`kb_rebuild` / `kb_merge` 在后端开始前会 `take_opened()` 关闭当前打开库（避免写锁冲突），
 * 完成后不会自动恢复 → 前端 store 仍显示“当前”，但后端 `current()` 为 None（浏览/检索/设置
 * 命令报 `KB_NOT_FOUND`）。这里在后端终态事件后自动 `kb_switch` 恢复；若原库已不存在
 * （move 合并删除了源库）则清空当前库指针。
 */
export function useKbReopenAfterOp(): void {
  useEffect(() => {
    let disposed = false;
    let stop: (() => void) | null = null;
    void listen<EventPayloads["kb://op-done"]>("kb://op-done", (event) => {
      const payload = event.payload;
      if (payload.kind !== "kb_rebuild" && payload.kind !== "kb_merge") {
        return;
      }
      const kbId = useAppStore.getState().kbId;
      if (!kbId) {
        return;
      }
      void (async () => {
        try {
          await commands.kb_switch({ kb_id: kbId });
        } catch {
          if (!disposed && useAppStore.getState().kbId === kbId) {
            useAppStore.getState().setKbId(null);
          }
        }
      })();
    })
      .then((unlisten) => {
        if (disposed) {
          unlisten();
          return;
        }
        stop = unlisten;
      })
      .catch((error) => {
        console.warn("subscribe kb://op-done (reopen) failed", error);
      });
    return () => {
      disposed = true;
      stop?.();
    };
  }, []);
}
