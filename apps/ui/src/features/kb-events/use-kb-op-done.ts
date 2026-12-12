import { listen } from "@tauri-apps/api/event";
import { useEffect } from "react";

import type { EventPayloads } from "../../lib/tauri-api";

/**
 * 订阅 `kb://op-done`（建库/删除等长任务终态）。
 * 页面用它把后端失败原因显示出来，而不是只靠列表轮询“猜”任务是否成功。
 */
export function useKbOpDone(onDone: (event: EventPayloads["kb://op-done"]) => void): void {
  useEffect(() => {
    let disposed = false;
    let stop: (() => void) | null = null;

    void listen<EventPayloads["kb://op-done"]>("kb://op-done", (event) => {
      onDone(event.payload);
    })
      .then((unlisten) => {
        if (disposed) {
          unlisten();
          return;
        }
        stop = unlisten;
      })
      .catch((error) => {
        console.warn("subscribe kb://op-done failed", error);
      });

    return () => {
      disposed = true;
      stop?.();
    };
  }, [onDone]);
}
