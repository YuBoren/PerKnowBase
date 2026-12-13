import { listen } from "@tauri-apps/api/event";
import { useEffect } from "react";

import type { EventPayloads } from "../../lib/tauri-api";

/**
 * 订阅 `kb://op-progress`（建库/导入/导出等长任务的阶段进度）。
 * 事件只是通知；`kb_list.in_flight_op` 与 `kb://op-done` 才是权威状态。
 */
export function useKbOpProgress(
  onProgress: (event: EventPayloads["kb://op-progress"]) => void,
): void {
  useEffect(() => {
    let disposed = false;
    let stop: (() => void) | null = null;

    void listen<EventPayloads["kb://op-progress"]>("kb://op-progress", (event) => {
      onProgress(event.payload);
    })
      .then((unlisten) => {
        if (disposed) {
          unlisten();
          return;
        }
        stop = unlisten;
      })
      .catch((error) => {
        console.warn("subscribe kb://op-progress failed", error);
      });

    return () => {
      disposed = true;
      stop?.();
    };
  }, [onProgress]);
}
