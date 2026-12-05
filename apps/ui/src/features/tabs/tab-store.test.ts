import { beforeEach, describe, expect, it } from "vitest";

import { MAX_TABS, resetTabStoreForTest, useTabStore } from "./tab-store";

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
});
