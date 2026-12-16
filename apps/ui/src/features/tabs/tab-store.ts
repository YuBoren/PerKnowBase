import { create } from "zustand";

import type { AppError, SearchResult } from "../../lib/tauri-api";

/** 契约固定上限（`AppSettings.ui.max_tabs = 5`，见 data-model.md §2.14）。 */
export const MAX_TABS = 5;

/** 单个标签的检索状态机。 */
export type SearchStatus = "idle" | "searching" | "succeeded" | "error";

export type SearchTab = {
  /** 标签 id（同时作为 `SearchRequest.tab_id`）。 */
  id: string;
  title: string;
  /** 该标签的查询串（每 tab 独立状态）。 */
  query: string;
  status: SearchStatus;
  result: SearchResult | null;
  error: AppError | null;
  /** 结果列表滚动位置（每 tab 独立，切换标签不串位）。 */
  scrollTop: number;
};

type TabState = {
  tabs: SearchTab[];
  activeTabId: string | null;
  /** 打开标签；超过 `MAX_TABS` 时返回 `null`（调用方提示用户先关闭）。 */
  openTab: (title: string) => string | null;
  closeTab: (id: string) => void;
  activateTab: (id: string) => void;
  setQuery: (id: string, query: string) => void;
  beginSearch: (id: string) => void;
  finishSearch: (id: string, result: SearchResult) => void;
  failSearch: (id: string, error: AppError) => void;
  setScrollTop: (id: string, scrollTop: number) => void;
};

let seq = 0;

/** 新建标签 id：会话内递增即可，不参与契约（请求 id 用 UUIDv7）。 */
function nextTabId(): string {
  seq += 1;
  return `tab-${seq}`;
}

function patchTab(tabs: SearchTab[], id: string, patch: Partial<SearchTab>): SearchTab[] {
  return tabs.map((tab) => (tab.id === id ? { ...tab, ...patch } : tab));
}

/**
 * 搜索工作区标签（≤5，DEC-20261026-08 的 `tab_id` 隔离要求）。
 * 每个 tab 独立保存查询、检索状态与结果，绝不把可变的检索状态放到全局 store。
 */
export const useTabStore = create<TabState>((set, get) => ({
  tabs: [],
  activeTabId: null,
  openTab: (title) => {
    if (get().tabs.length >= MAX_TABS) {
      return null;
    }
    const id = nextTabId();
    set((state) => ({
      tabs: [
        ...state.tabs,
        { id, title, query: "", status: "idle", result: null, error: null, scrollTop: 0 },
      ],
      activeTabId: id,
    }));
    return id;
  },
  closeTab: (id) => {
    set((state) => {
      const tabs = state.tabs.filter((tab) => tab.id !== id);
      const activeTabId =
        state.activeTabId === id ? (tabs.at(-1)?.id ?? null) : state.activeTabId;
      return { tabs, activeTabId };
    });
  },
  activateTab: (id) => {
    set({ activeTabId: id });
  },
  setQuery: (id, query) => {
    set((state) => ({ tabs: patchTab(state.tabs, id, { query }) }));
  },
  beginSearch: (id) => {
    // 新一轮检索：清错误并把结果区滚回顶部（旧结果与旧滚动位置一并作废）。
    set((state) => ({
      tabs: patchTab(state.tabs, id, { status: "searching", error: null, scrollTop: 0 }),
    }));
  },
  finishSearch: (id, result) => {
    set((state) => ({ tabs: patchTab(state.tabs, id, { status: "succeeded", result, error: null }) }));
  },
  failSearch: (id, error) => {
    set((state) => ({ tabs: patchTab(state.tabs, id, { status: "error", error, result: null }) }));
  },
  setScrollTop: (id, scrollTop) => {
    set((state) => ({ tabs: patchTab(state.tabs, id, { scrollTop }) }));
  },
}));

/** 仅供测试复位（`useTabStore.setState` 也可），保持 id 从 tab-1 开始。 */
export function resetTabStoreForTest(): void {
  seq = 0;
  useTabStore.setState({ tabs: [], activeTabId: null });
}
