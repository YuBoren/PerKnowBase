import { beforeEach, describe, expect, it } from "vitest";

import type { AppError, SearchResult } from "../../lib/tauri-api";
import { MAX_TABS, resetTabStoreForTest, useTabStore } from "./tab-store";

const EMPTY_RESULT: SearchResult = {
  request_id: "r1",
  kb_id: "kb-1",
  mode: "minimal",
  query: "q",
  hits: [],
  elapsed_ms: 1n,
  index_version: 0n,
  retrieval: { bm25_candidates: 0, vector_candidates: 0, fused: 0, degraded: false },
  warnings: [],
};

const NOT_FOUND: AppError = {
  code: "KB_NOT_FOUND",
  message: "知识库不存在",
  details: null,
  retryable: false,
  correlation_id: "",
  user_message_key: "error.kb.not_found",
};

beforeEach(() => {
  resetTabStoreForTest();
});

describe("tab store", () => {
  it("opens a tab and makes it active", () => {
    const id = useTabStore.getState().openTab("检索 1");
    expect(id).toBe("tab-1");
    expect(useTabStore.getState().activeTabId).toBe("tab-1");
    expect(useTabStore.getState().tabs).toHaveLength(1);
  });

  it("refuses to exceed MAX_TABS", () => {
    for (let i = 0; i < MAX_TABS; i += 1) {
      expect(useTabStore.getState().openTab(`tab ${i}`)).not.toBeNull();
    }
    expect(useTabStore.getState().openTab("one too many")).toBeNull();
    expect(useTabStore.getState().tabs).toHaveLength(MAX_TABS);
  });

  it("activates the previous tab when the active one closes", () => {
    const first = useTabStore.getState().openTab("first");
    const second = useTabStore.getState().openTab("second");
    expect(second).toBe("tab-2");
    useTabStore.getState().closeTab(second!);
    expect(useTabStore.getState().activeTabId).toBe(first);
  });

  it("keeps query text per tab", () => {
    const first = useTabStore.getState().openTab("first")!;
    const second = useTabStore.getState().openTab("second")!;
    useTabStore.getState().setQuery(first, "alpha");
    useTabStore.getState().setQuery(second, "beta");
    const tabs = useTabStore.getState().tabs;
    expect(tabs.find((tab) => tab.id === first)?.query).toBe("alpha");
    expect(tabs.find((tab) => tab.id === second)?.query).toBe("beta");
  });

  it("tracks per-tab search state through success and failure", () => {
    const tab = useTabStore.getState().openTab("first")!;

    useTabStore.getState().beginSearch(tab);
    expect(useTabStore.getState().tabs.find((t) => t.id === tab)?.status).toBe("searching");

    useTabStore.getState().finishSearch(tab, EMPTY_RESULT);
    const afterSuccess = useTabStore.getState().tabs.find((t) => t.id === tab);
    expect(afterSuccess?.status).toBe("succeeded");
    expect(afterSuccess?.result).toBe(EMPTY_RESULT);

    useTabStore.getState().failSearch(tab, NOT_FOUND);
    const afterFailure = useTabStore.getState().tabs.find((t) => t.id === tab);
    expect(afterFailure?.status).toBe("error");
    expect(afterFailure?.error).toBe(NOT_FOUND);
    expect(afterFailure?.result).toBeNull();
  });

  it("keeps scroll position per tab", () => {
    const first = useTabStore.getState().openTab("first")!;
    const second = useTabStore.getState().openTab("second")!;

    expect(useTabStore.getState().tabs.find((t) => t.id === first)?.scrollTop).toBe(0);

    useTabStore.getState().setScrollTop(first, 420);
    useTabStore.getState().setScrollTop(second, 120);

    const tabs = useTabStore.getState().tabs;
    expect(tabs.find((t) => t.id === first)?.scrollTop).toBe(420);
    expect(tabs.find((t) => t.id === second)?.scrollTop).toBe(120);
  });

  it("resets scroll position when a new search starts", () => {
    const tab = useTabStore.getState().openTab("first")!;
    useTabStore.getState().setScrollTop(tab, 420);
    expect(useTabStore.getState().tabs.find((t) => t.id === tab)?.scrollTop).toBe(420);

    useTabStore.getState().beginSearch(tab);
    expect(useTabStore.getState().tabs.find((t) => t.id === tab)?.scrollTop).toBe(0);
  });
});
