import { useCallback, useLayoutEffect, useRef } from "react";

import { EmptyState } from "../../components/EmptyState";
import { PageHeader } from "../../components/PageHeader";
import { SearchHitCard } from "../../components/SearchHitCard";
import { TabBar } from "../../components/TabBar";
import { useSearch } from "../../features/search/use-search";
import { MAX_TABS, useTabStore } from "../../features/tabs/tab-store";
import type { SearchTab } from "../../features/tabs/tab-store";
import { errorText } from "../../lib/errors";
import { useAppStore } from "../../lib/store/app-store";
import { t } from "../../locales/zh-CN";

/**
 * 检索工作区（owner：D）。
 *
 * 每个标签独立查询串、结果与滚动位置；检索由 `features/search` 的 hook 发起，页面不直接 `invoke`。
 * W1 只接极简（`search_minimal`）单标签；三模式切换与多标签并行检索随 W2 接入。
 */
export function SearchWorkspacePage() {
  const tabs = useTabStore((state) => state.tabs);
  const activeTabId = useTabStore((state) => state.activeTabId);
  const openTab = useTabStore((state) => state.openTab);
  const closeTab = useTabStore((state) => state.closeTab);
  const activateTab = useTabStore((state) => state.activateTab);
  const setQuery = useTabStore((state) => state.setQuery);
  const setScrollTop = useTabStore((state) => state.setScrollTop);
  const kbId = useAppStore((state) => state.kbId);
  const search = useSearch();

  const activeTab = tabs.find((tab) => tab.id === activeTabId);
  const resultsRef = useRef<HTMLDivElement>(null);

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
    void search(activeTab.id, activeTab.query, kbId);
  }, [activeTab, kbId, search]);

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

/** 检索结果区：按 tab 状态渲染空态/检索中/错误/结果列表。 */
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
  if (tab.status === "succeeded" && tab.result) {
    const hits = tab.result.hits;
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
