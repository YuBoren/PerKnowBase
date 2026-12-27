import { create } from "zustand";

import type { SearchTypeFilter } from "../search/search-request";
import type {
  AppError,
  PromptPackage,
  SearchMode,
  SearchResult,
  SummaryResponse,
} from "../../lib/tauri-api";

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
  /** 该标签当前选择的检索模式（每 tab 独立，`minimal|summary|test`）。 */
  mode: SearchMode;
  status: SearchStatus;
  /** 极简模式结果（`search_minimal`）。 */
  result: SearchResult | null;
  /** 总结模式结果（`search_summary`）。 */
  summary: SummaryResponse | null;
  /** 测试模式结果（`search_test`）。 */
  prompt: PromptPackage | null;
  error: AppError | null;
  /** 结果列表滚动位置（每 tab 独立，切换标签不串位）。 */
  scrollTop: number;
  /** 历史「复现」标记：为 true 时检索页挂载后自动执行一次，随后清除。 */
  autoRun: boolean;
  /** 本次检索的返回条数覆盖；null 表示使用应用设置 `search.top_k`。 */
  topK: number | null;
  /** 本次检索的粗粒度类型筛选（所有模式生效）。 */
  typeFilter: SearchTypeFilter;
};

type TabState = {
  tabs: SearchTab[];
  activeTabId: string | null;
  /** 打开标签；超过 `MAX_TABS` 时返回 `null`（调用方提示用户先关闭）。 */
  openTab: (title: string) => string | null;
  /** 历史「复现」：新建标签并预填查询/模式，置 `autoRun` 供检索页自动执行；超过上限返回 `null`。 */
  openReproduceTab: (title: string, query: string, mode: SearchMode) => string | null;
  /** 清除 `autoRun`（自动执行消费后调用，避免重入）。 */
  clearAutoRun: (id: string) => void;
  closeTab: (id: string) => void;
  activateTab: (id: string) => void;
  setQuery: (id: string, query: string) => void;
  /** 切换检索模式：作废当前结果，回到待检索态（查询串保留）。 */
  setMode: (id: string, mode: SearchMode) => void;
  setTopK: (id: string, topK: number | null) => void;
  setTypeFilter: (id: string, typeFilter: SearchTypeFilter) => void;
  beginSearch: (id: string) => void;
  finishSearch: (id: string, result: SearchResult) => void;
  finishSummary: (id: string, summary: SummaryResponse) => void;
  finishPrompt: (id: string, prompt: PromptPackage) => void;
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

/** 新建标签的初始字段（除 id/title 外，集中一处保证各动作清空态一致）。 */
function freshTab(id: string, title: string): SearchTab {
  return {
    id,
    title,
    query: "",
    mode: "minimal",
    status: "idle",
    result: null,
    summary: null,
    prompt: null,
    error: null,
    scrollTop: 0,
    autoRun: false,
    topK: null,
    typeFilter: "text",
  };
}

/**
 * 搜索工作区标签（≤5，DEC-20261026-08 的 `tab_id` 隔离要求）。
 * 每个 tab 独立保存查询、模式、检索状态与结果，绝不把可变的检索状态放到全局 store。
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
      tabs: [...state.tabs, freshTab(id, title)],
      activeTabId: id,
    }));
    return id;
  },
  openReproduceTab: (title, query, mode) => {
    if (get().tabs.length >= MAX_TABS) {
      return null;
    }
    const id = nextTabId();
    set((state) => ({
      tabs: [...state.tabs, { ...freshTab(id, title), query, mode, autoRun: true }],
      activeTabId: id,
    }));
    return id;
  },
  clearAutoRun: (id) => {
    set((state) => ({ tabs: patchTab(state.tabs, id, { autoRun: false }) }));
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
  setMode: (id, mode) => {
    set((state) => ({
      tabs: state.tabs.map((tab) =>
        tab.id === id && tab.mode !== mode
          ? {
              ...tab,
              mode,
              status: "idle",
              result: null,
              summary: null,
              prompt: null,
              error: null,
              scrollTop: 0,
            }
          : tab,
      ),
    }));
  },
  setTopK: (id, topK) => {
    set((state) => ({ tabs: patchTab(state.tabs, id, { topK }) }));
  },
  setTypeFilter: (id, typeFilter) => {
    set((state) => ({ tabs: patchTab(state.tabs, id, { typeFilter }) }));
  },
  beginSearch: (id) => {
    // 新一轮检索：清错误、清三种模式的结果并把结果区滚回顶部。
    set((state) => ({
      tabs: patchTab(state.tabs, id, {
        status: "searching",
        result: null,
        summary: null,
        prompt: null,
        error: null,
        scrollTop: 0,
      }),
    }));
  },
  finishSearch: (id, result) => {
    set((state) => ({
      tabs: patchTab(state.tabs, id, { status: "succeeded", result, summary: null, prompt: null, error: null }),
    }));
  },
  finishSummary: (id, summary) => {
    set((state) => ({
      tabs: patchTab(state.tabs, id, { status: "succeeded", summary, result: null, prompt: null, error: null }),
    }));
  },
  finishPrompt: (id, prompt) => {
    set((state) => ({
      tabs: patchTab(state.tabs, id, { status: "succeeded", prompt, result: null, summary: null, error: null }),
    }));
  },
  failSearch: (id, error) => {
    set((state) => ({
      tabs: patchTab(state.tabs, id, { status: "error", error, result: null, summary: null, prompt: null }),
    }));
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
