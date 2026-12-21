import { useCallback } from "react";

import { toAppError } from "../../lib/errors";
import { commands } from "../../lib/tauri-api";
import type { SearchMode } from "../../lib/tauri-api";
import { useTabStore } from "../tabs/tab-store";
import { buildSearchRequest } from "./search-request";

/**
 * 三模式检索执行器：按 `mode` 分发到 `search_minimal` / `search_summary` / `search_test`，
 * 结果回写当前 tab 的对应字段（极简→result、总结→summary、测试→prompt）。
 * 页面不直接 `invoke`（docs/project-structure.md §4.2 规则 1）。
 */
export function useSearch() {
  const beginSearch = useTabStore((state) => state.beginSearch);
  const finishSearch = useTabStore((state) => state.finishSearch);
  const finishSummary = useTabStore((state) => state.finishSummary);
  const finishPrompt = useTabStore((state) => state.finishPrompt);
  const failSearch = useTabStore((state) => state.failSearch);

  return useCallback(
    async (tabId: string, query: string, kbId: string, mode: SearchMode) => {
      const trimmed = query.trim();
      if (!trimmed) {
        return;
      }
      beginSearch(tabId);
      const request = buildSearchRequest({ kbId, query: trimmed, tabId, mode });
      try {
        if (mode === "summary") {
          const result = await commands.search_summary(request);
          finishSummary(tabId, result);
        } else if (mode === "test") {
          const result = await commands.search_test(request);
          finishPrompt(tabId, result);
        } else {
          const result = await commands.search_minimal(request);
          finishSearch(tabId, result);
        }
      } catch (error) {
        failSearch(tabId, toAppError(error));
      }
    },
    [beginSearch, finishSearch, finishSummary, finishPrompt, failSearch],
  );
}
