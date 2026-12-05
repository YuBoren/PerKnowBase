import { t } from "../locales/zh-CN";
import type { SearchTab } from "../features/tabs/tab-store";

type TabBarProps = {
  tabs: SearchTab[];
  activeTabId: string | null;
  maxTabs: number;
  onActivate: (id: string) => void;
  onClose: (id: string) => void;
  onNew: () => void;
};

/** 检索工作区标签条（≤ `maxTabs`，超限时禁用“新建”）。 */
export function TabBar({
  tabs,
  activeTabId,
  maxTabs,
  onActivate,
  onClose,
  onNew,
}: TabBarProps) {
  return (
    <div className="tab-bar" role="tablist" aria-label={t("search.tabs")}>
      {tabs.map((tab) => (
        <div
          key={tab.id}
          role="tab"
          aria-selected={tab.id === activeTabId}
          className={tab.id === activeTabId ? "tab tab--active" : "tab"}
          onClick={() => onActivate(tab.id)}
        >
          <span className="tab__title">{tab.title}</span>
          <button
            type="button"
            className="tab__close"
            aria-label={t("search.closeTab")}
            onClick={(event) => {
              event.stopPropagation();
              onClose(tab.id);
            }}
          >
            ×
          </button>
        </div>
      ))}
      <button
        type="button"
        className="tab-bar__new"
        onClick={onNew}
        disabled={tabs.length >= maxTabs}
        title={tabs.length >= maxTabs ? `最多 ${maxTabs} 个标签` : undefined}
      >
        + {t("search.newTab")}
      </button>
    </div>
  );
}
