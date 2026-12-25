import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";

import { EmptyState } from "../../components/EmptyState";
import { PageHeader } from "../../components/PageHeader";
import { PromptPackageView } from "../../components/PromptPackageView";
import { SearchHitCard } from "../../components/SearchHitCard";
import { SummaryAnswer } from "../../components/SummaryAnswer";
import { TabBar } from "../../components/TabBar";
import { useSearch } from "../../features/search/use-search";
import type { SearchTypeFilter } from "../../features/search/search-request";
import { MAX_TABS, useTabStore } from "../../features/tabs/tab-store";
import type { SearchTab } from "../../features/tabs/tab-store";
import { errorText } from "../../lib/errors";
import { commands } from "../../lib/tauri-api";
import type { AppSettings, SearchMode } from "../../lib/tauri-api";
import { useAppStore } from "../../lib/store/app-store";
import { t } from "../../locales/zh-CN";

/** 三种检索模式的展示顺序与标签（`data-model.md` §5.3）。 */
const SEARCH_MODES: ReadonlyArray<{ value: SearchMode; label: string }> = [
  { value: "minimal", label: t("search.modeMinimal") },
  { value: "summary", label: t("search.modeSummary") },
  { value: "test", label: t("search.modeTest") },
];

/**
 * 检索工作区（owner：D）。
 *
 * 每个标签独立查询串、模式、结果与滚动位置；检索由 `features/search` 的 hook 发起，页面不直接 `invoke`。
 * 三模式：极简（`search_minimal`）渲染命中列表、总结（`search_summary`）渲染带引用的回答、
 * 测试（`search_test`）渲染可复制提示词。
 */
export function SearchWorkspacePage() {
  const tabs = useTabStore((state) => state.tabs);
  const activeTabId = useTabStore((state) => state.activeTabId);
  const openTab = useTabStore((state) => state.openTab);
  const closeTab = useTabStore((state) => state.closeTab);
  const activateTab = useTabStore((state) => state.activateTab);
  const setQuery = useTabStore((state) => state.setQuery);
  const setMode = useTabStore((state) => state.setMode);
  const setTopK = useTabStore((state) => state.setTopK);
  const setTypeFilter = useTabStore((state) => state.setTypeFilter);
  const setScrollTop = useTabStore((state) => state.setScrollTop);
  const clearAutoRun = useTabStore((state) => state.clearAutoRun);
  const kbId = useAppStore((state) => state.kbId);
  const search = useSearch();
  const [appSettings, setAppSettings] = useState<AppSettings | null>(null);

  useEffect(() => {
    void commands.settings_get_app().then(setAppSettings).catch(() => undefined);
  }, []);

  const activeTab = tabs.find((tab) => tab.id === activeTabId);
  const resultsRef = useRef<HTMLDivElement>(null);

  // 历史「复现」自动执行：`openReproduceTab` 置 `autoRun` 后，在此消费并触发检索。
  useEffect(() => {
    const tab = activeTab;
    if (!tab || !kbId || !tab.autoRun || !tab.query.trim()) {
      return;
    }
    clearAutoRun(tab.id);
    void search(tab.id, tab.query, kbId, tab.mode, {
      topK: tab.topK,
      typeFilter: tab.typeFilter,
    });
  }, [activeTab, kbId, search, clearAutoRun]);

  // 切换标签后在绘制前恢复其结果滚动位置（新检索时 `beginSearch` 已把 store 滚动位清 0，
  // “检索中”短内容也会让浏览器自动把滚动钳到顶部，无需在此显式处理）。
  useLayoutEffect(() => {
    const el = resultsRef.current;
    if (!el) {
      return;
    }
    const tab = useTabStore.getState().tabs.find((item) => item.id === activeTabId);
    el.scrollTop = tab?.scrollTop ?? 0;
  }, [activeTabId]);

  const handleScroll = useCallback(() => {
    const el = resultsRef.current;
    if (el && activeTabId) {
      setScrollTop(activeTabId, el.scrollTop);
    }
  }, [activeTabId, setScrollTop]);

  const handleNew = useCallback(() => {
    openTab(`检索 ${tabs.length + 1}`);
  }, [openTab, tabs.length]);

  const handleSubmit = useCallback(() => {
    if (!activeTab || !kbId) {
      return;
    }
    void search(activeTab.id, activeTab.query, kbId, activeTab.mode, {
      topK: activeTab.topK,
      typeFilter: activeTab.typeFilter,
    });
  }, [activeTab, kbId, search]);

  const topKOptions = appSettings?.display.top_k_options?.length
    ? appSettings.display.top_k_options
    : [5, 10, 20];
  const defaultTopK = appSettings?.search.top_k ?? 10;

  return (
    <section className="page">
      <PageHeader title={t("search.title")} />
      <TabBar
        tabs={tabs}
        activeTabId={activeTabId}
        maxTabs={MAX_TABS}
        onActivate={activateTab}
        onClose={closeTab}
        onNew={handleNew}
      />
      {activeTab ? (
        <div className="search-panel">
          <form
            className="search-panel__form"
            onSubmit={(event) => {
              event.preventDefault();
              handleSubmit();
            }}
          >
            <input
              className="search-panel__input"
              value={activeTab.query}
              onChange={(event) => setQuery(activeTab.id, event.target.value)}
              placeholder={t("search.placeholder")}
              aria-label="查询串"
            />
            <button
              type="submit"
              className="search-panel__submit"
              disabled={!kbId || !activeTab.query.trim() || activeTab.status === "searching"}
            >
              {t("search.run")}
            </button>
          </form>
          <div className="mode-switch" role="radiogroup" aria-label="检索模式">
            {SEARCH_MODES.map((mode) => (
              <button
                key={mode.value}
                type="button"
                role="radio"
                aria-checked={activeTab.mode === mode.value}
                className={activeTab.mode === mode.value ? "mode-switch__item mode-switch__item--active" : "mode-switch__item"}
                onClick={() => setMode(activeTab.id, mode.value)}
              >
                {mode.label}
              </button>
            ))}
          </div>
          <div className="search-panel__filters">
            <label>
              类型筛选
              <select
                value={activeTab.typeFilter}
                onChange={(event) => setTypeFilter(activeTab.id, event.target.value as SearchTypeFilter)}
              >
                <option value="all">全部</option>
                <option value="text">文本（可解析文档）</option>
                <option value="image">图片</option>
              </select>
            </label>
            <label>
              返回条数
              <select
                value={String(activeTab.topK ?? defaultTopK)}
                onChange={(event) => setTopK(activeTab.id, Number(event.target.value))}
              >
                {[...new Set([...topKOptions, defaultTopK, activeTab.topK ?? defaultTopK])]
                  .sort((a, b) => a - b)
                  .map((value) => (
                    <option key={value} value={value}>{value}</option>
                  ))}
              </select>
            </label>
            {appSettings ? (
              <span className="muted">预览 {appSettings.display.preview_chars} 字符 · 读取设置后对新检索生效</span>
            ) : null}
          </div>
          <div className="search-panel__results" ref={resultsRef} onScroll={handleScroll}>
            <SearchPanelBody tab={activeTab} kbId={kbId} onRetry={handleSubmit} />
          </div>
        </div>
      ) : (
        <EmptyState title={t("search.empty")} hint="点“新建标签”开始（最多 5 个）。" />
      )}
    </section>
  );
}

/** 检索结果区：按 tab 状态渲染空态/检索中/错误/三模式结果。 */
function SearchPanelBody({
  tab,
  kbId,
  onRetry,
}: {
  tab: SearchTab;
  kbId: string | null;
  onRetry: () => void;
}) {
  if (!kbId) {
    return <p className="muted">{t("search.noKb")}</p>;
  }
  if (tab.status === "searching") {
    return <p className="muted">{t("search.searching")}</p>;
  }
  if (tab.status === "error") {
    return (
      <div className="kb-alert" role="alert">
        <span>{tab.error ? errorText(tab.error) : t("error.internal")}</span>
        {tab.error ? (
          <span style={{ opacity: 0.7, marginLeft: 8 }}>[{tab.error.code}]</span>
        ) : null}
        {tab.error?.retryable ? (
          <button type="button" className="kb-action" onClick={onRetry}>
            {t("common.retry")}
          </button>
        ) : null}
      </div>
    );
  }
  if (tab.status === "succeeded") {
    if (tab.mode === "summary" && tab.summary) {
      return <SummaryAnswer summary={tab.summary} />;
    }
    if (tab.mode === "test" && tab.prompt) {
      return <PromptPackageView prompt={tab.prompt} />;
    }
    const hits = tab.result?.hits ?? [];
    if (hits.length === 0) {
      return <EmptyState title={t("search.noHits")} />;
    }
    return (
      <ul className="hit-list">
        {hits.map((hit) => (
          <SearchHitCard key={hit.chunk_id} hit={hit} />
        ))}
      </ul>
    );
  }
  return null;
}
