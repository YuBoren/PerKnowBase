import { create } from "zustand";

/** `index://status` 的 `state`（与契约同值，仅用于界面展示）。 */
export type IndexState = "idle" | "indexing" | "stale";

type SyncStatusState = {
  indexed: number;
  total: number;
  failed: number;
  state: IndexState;
  /** `sync://progress` 是否有在途任务。 */
  syncing: boolean;
};

/**
 * 同步/索引状态快照。
 *
 * 事件是通知不是数据源（interface-contracts.md §5 规则 1）：订阅方收到事件后
 * 仍应以命令返回的权威状态为准；本 store 只保存最后一帧用于状态栏展示。
 */
export const useSyncStatusStore = create<SyncStatusState>(() => ({
  indexed: 0,
  total: 0,
  failed: 0,
  state: "idle",
  syncing: false,
}));
