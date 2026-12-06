import { listen } from "@tauri-apps/api/event";
import { useEffect } from "react";

import type { EventPayloads } from "../../lib/tauri-api";
import { useSyncStatusStore } from "./sync-status-store";

/**
 * 订阅 `sync://progress` 与 `index://status`，写入状态栏 store。
 * 订阅集中在 features/sync-status（docs/project-structure.md §4.2 规则 4），页面不直接 `listen`。
 */
export function useSyncEvents(): void {
  useEffect(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];

    async function subscribe() {
      const stopIndex = await listen<EventPayloads["index://status"]>(
        "index://status",
        (event) => {
          useSyncStatusStore.getState().applyIndexStatus(event.payload);
        },
      );
      const stopSync = await listen<EventPayloads["sync://progress"]>(
        "sync://progress",
        (event) => {
          useSyncStatusStore.getState().applySyncProgress(event.payload);
        },
      );
      if (disposed) {
        stopIndex();
        stopSync();
        return;
      }
      unlisteners.push(stopIndex, stopSync);
    }

    void subscribe().catch((error) => {
      // `listen` 在纯 vite（非 Tauri）环境会失败；忽略，状态栏维持默认值。
      console.warn("subscribe sync/index events failed", error);
    });

    return () => {
      disposed = true;
      for (const stop of unlisteners) {
        stop();
      }
    };
  }, []);
}
