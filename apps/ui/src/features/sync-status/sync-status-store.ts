import { create } from "zustand";

import type { IndexState, IndexStatusEvent, SyncProgressEvent } from "../../lib/tauri-api";

type SyncStatusState = {
  indexed: number;
  total: number;
  failed: number;
  state: IndexState;
  /** `sync://progress` 是否有在途任务。 */
  syncing: boolean;
  applyIndexStatus: (event: IndexStatusEvent) => void;
  applySyncProgress: (event: SyncProgressEvent) => void;
  reset: () => void;
};

const INITIAL = {
  indexed: 0,
  total: 0,
  failed: 0,
  state: "idle" as IndexState,
  syncing: false,
};

/**
 * 同步/索引状态快照。
 *
 * 事件是通知不是数据源（interface-contracts.md §5 规则 1）：订阅方收到事件后
 * 仍应以命令返回的权威状态为准；本 store 只保存最后一帧用于状态栏展示。
 */
export const useSyncStatusStore = create<SyncStatusState>((set) => ({
  ...INITIAL,
  applyIndexStatus: (event) =>
    set({
      indexed: Number(event.indexed),
      total: Number(event.total),
      failed: event.failed,
      state: event.state,
    }),
  applySyncProgress: (event) =>
    // `phase=done` 是终态（空任务 finalize 时 total=0，不能只看计数）；已知总数时 done>=total 也视为结束。
    set({
      syncing:
        event.phase !== "done" && !(event.total > 0 && event.done >= event.total),
    }),
  reset: () => set(INITIAL),
}));
