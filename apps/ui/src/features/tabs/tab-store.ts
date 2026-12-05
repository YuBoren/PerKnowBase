import { create } from "zustand";

/** 契约固定上限（`AppSettings.ui.max_tabs = 5`，见 data-model.md §2.14）。 */
export const MAX_TABS = 5;

export type SearchTab = {
  /** 标签 id（同时作为 `SearchRequest.tab_id`）。 */
  id: string;
  title: string;
  /** 该标签的查询串（每 tab 独立状态）。 */
  query: string;
};

type TabState = {
  tabs: SearchTab[];
  activeTabId: string | null;
  /** 打开标签；超过 `MAX_TABS` 时返回 `null`（调用方提示用户先关闭）。 */
  openTab: (title: string) => string | null;
  closeTab: (id: string) => void;
  activateTab: (id: string) => void;
  setQuery: (id: string, query: string) => void;
};

let seq = 0;

/** 新建标签 id：会话内递增即可，不参与契约（请求 id 用 UUIDv7）。 */
function nextTabId(): string {
  seq += 1;
  return `tab-${seq}`;
}

/**
 * 搜索工作区标签（≤5，DEC-20261026-08 的 `tab_id` 隔离要求）。
 * 每个 tab 独立保存查询与（Phase-1）结果，绝不把可变的检索状态放到全局 store。
 */
export const useTabStore = create<TabState>((set, get) => ({
  tabs: [],
  activeTabId: null,
  openTab: (title) => {
    if (get().tabs.length >= MAX_TABS) {
      return null;
    }
    const id = nextTabId();
    set((s) => ({ tabs: [...s.tabs, { id, title, query: "" }], activeTabId: id }));
    return id;
  },
  closeTab: (id) => {
    set((s) => {
      const tabs = s.tabs.filter((tab) => tab.id !== id);
      const activeTabId =
        s.activeTabId === id ? (tabs.at(-1)?.id ?? null) : s.activeTabId;
      return { tabs, activeTabId };
    });
  },
  activateTab: (id) => {
    set({ activeTabId: id });
  },
  setQuery: (id, query) => {
    set((s) => ({ tabs: s.tabs.map((tab) => (tab.id === id ? { ...tab, query } : tab)) }));
  },
}));

/** 仅供测试复位（`useTabStore.setState` 也可），保持 id 从 tab-1 开始。 */
export function resetTabStoreForTest(): void {
  seq = 0;
  useTabStore.setState({ tabs: [], activeTabId: null });
}
