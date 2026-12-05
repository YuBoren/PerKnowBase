import { useCallback } from "react";

import { EmptyState } from "../../components/EmptyState";
import { PageHeader } from "../../components/PageHeader";
import { TabBar } from "../../components/TabBar";
import { MAX_TABS, useTabStore } from "../../features/tabs/tab-store";
import { t } from "../../locales/zh-CN";

/**
 * 检索工作区（owner：D）。
 *
 * 每个标签独立查询串与（Phase-1）结果；检索调用将在 PD-03 的生成 client 落地后
 * 由 `features/search` 的 hook 发起，页面不直接 `invoke`。
 */
export function SearchWorkspacePage() {
  const tabs = useTabStore((s) => s.tabs);
  const activeTabId = useTabStore((s) => s.activeTabId);
  const openTab = useTabStore((s) => s.openTab);
  const closeTab = useTabStore((s) => s.closeTab);
  const activateTab = useTabStore((s) => s.activateTab);
  const setQuery = useTabStore((s) => s.setQuery);

  const activeTab = tabs.find((tab) => tab.id === activeTabId);

  const handleNew = useCallback(() => {
    const id = openTab(`检索 ${tabs.length + 1}`);
    if (!id) {
      // 超限时不弹窗：按钮已禁用，这里只是兜底。
      return;
    }
  }, [openTab, tabs.length]);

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
          <input
            className="search-panel__input"
            value={activeTab.query}
            onChange={(event) => setQuery(activeTab.id, event.target.value)}
            placeholder="输入查询（三模式在 Phase-1 接入）"
            aria-label="查询串"
          />
          <p className="muted">{t("common.placeholder")}</p>
        </div>
      ) : (
        <EmptyState title={t("search.empty")} hint="点“新建标签”开始（最多 5 个）。" />
      )}
    </section>
  );
}
