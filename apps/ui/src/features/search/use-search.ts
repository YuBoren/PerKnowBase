import { useCallback } from "react";

import { toAppError } from "../../lib/errors";
import { commands } from "../../lib/tauri-api";
import { useTabStore } from "../tabs/tab-store";
import { buildMinimalSearchRequest } from "./search-request";

/**
 * 极简检索执行器：查询 → 组装 `SearchRequest` → `search_minimal` → 回写当前 tab 状态。
 * 页面不直接 `invoke`（docs/project-structure.md §4.2 规则 1）。
 */
export function useSearch() {
  const beginSearch = useTabStore((state) => state.beginSearch);
  const finishSearch = useTabStore((state) => state.finishSearch);
  const failSearch = useTabStore((state) => state.failSearch);

  return useCallback(
    async (tabId: string, query: string, kbId: string) => {
      const trimmed = query.trim();
      if (!trimmed) {
        return;
      }
      beginSearch(tabId);
      try {
        const result = await commands.search_minimal(
          buildMinimalSearchRequest({ kbId, query: trimmed, tabId }),
        );
        finishSearch(tabId, result);
      } catch (error) {
        failSearch(tabId, toAppError(error));
      }
    },
    [beginSearch, finishSearch, failSearch],
  );
}
