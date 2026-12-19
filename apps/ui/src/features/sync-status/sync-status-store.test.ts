import { beforeEach, describe, expect, it } from "vitest";

import { useSyncStatusStore } from "./sync-status-store";

beforeEach(() => {
  useSyncStatusStore.getState().reset();
});

describe("sync-status store", () => {
  it("applies index://status payload", () => {
    useSyncStatusStore.getState().applyIndexStatus({
      kb_id: "kb-1",
      indexed: 12n,
      total: 30n,
      failed: 2,
      state: "indexing",
      last_error: null,
    });
    const state = useSyncStatusStore.getState();
    expect(state.indexed).toBe(12);
    expect(state.total).toBe(30);
    expect(state.failed).toBe(2);
    expect(state.state).toBe("indexing");
  });

  it("marks syncing when progress has unknown total", () => {
    useSyncStatusStore.getState().applySyncProgress({
      kb_id: "kb-1",
      task_id: "t1",
      phase: "parse",
      done: 3,
      total: 0,
      current_path: null,
    });
    expect(useSyncStatusStore.getState().syncing).toBe(true);
  });

  it("marks not syncing when done reaches a known total", () => {
    useSyncStatusStore.getState().applySyncProgress({
      kb_id: "kb-1",
      task_id: "t1",
      phase: "indexing",
      done: 5,
      total: 5,
      current_path: null,
    });
    expect(useSyncStatusStore.getState().syncing).toBe(false);
  });

  it("marks run finished for an empty sync task", () => {
    useSyncStatusStore.getState().applySyncProgress({
      kb_id: "kb-1",
      task_id: "t1",
      phase: "done",
      done: 0,
      total: 0,
      current_path: null,
    });
    expect(useSyncStatusStore.getState().syncing).toBe(false);
  });
});
