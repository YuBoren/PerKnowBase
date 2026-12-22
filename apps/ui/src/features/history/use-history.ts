import { useCallback, useEffect, useState } from "react";

import { toAppError } from "../../lib/errors";
import { commands } from "../../lib/tauri-api";
import type { AppError, HistoryFilter, HistoryRecord } from "../../lib/tauri-api";
import { buildHistoryFilter } from "./history-filter";
import type { HistoryFilterForm } from "./history-filter";

/** 每页条数（契约 `limit <= 200`）。 */
const PAGE_SIZE = 50;

/**
 * 检索历史读写（W4-D1，FR-13）：封装 `history_list/delete/clear` 的分页与筛选。
 * 页面不直接 `invoke`（docs/project-structure.md §4.2 规则 1）。
 */
export function useHistory(kbId: string | null) {
  const [records, setRecords] = useState<HistoryRecord[]>([]);
  const [total, setTotal] = useState(0);
  const [hasMore, setHasMore] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const [appliedFilter, setAppliedFilter] = useState<HistoryFilter>({
    query: null,
    mode: null,
    from: null,
    to: null,
  });

  const load = useCallback(
    async (filter: HistoryFilter, offset: number, append: boolean) => {
      if (!kbId) {
        return;
      }
      setLoading(true);
      setError(null);
      try {
        const page = await commands.history_list({ kb_id: kbId, filter, offset, limit: PAGE_SIZE });
        setRecords((prev) => (append ? [...prev, ...page.items] : page.items));
        setTotal(page.total);
        setHasMore(page.has_more);
      } catch (failure) {
        setError(toAppError(failure));
      } finally {
        setLoading(false);
      }
    },
    [kbId],
  );

  /** 应用筛选并回到第一页。 */
  const applyFilter = useCallback(
    async (form: HistoryFilterForm) => {
      const filter = buildHistoryFilter(form);
      setAppliedFilter(filter);
      await load(filter, 0, false);
    },
    [load],
  );

  /** 追加下一页（offset = 当前已加载条数）。 */
  const loadMore = useCallback(async () => {
    await load(appliedFilter, records.length, true);
  }, [load, appliedFilter, records.length]);

  /** 删除若干条后回到第一页刷新。 */
  const remove = useCallback(
    async (ids: string[]) => {
      if (!kbId) {
        return;
      }
      setError(null);
      try {
        await commands.history_delete({ kb_id: kbId, ids });
        await load(appliedFilter, 0, false);
      } catch (failure) {
        setError(toAppError(failure));
      }
    },
    [kbId, load, appliedFilter],
  );

  /** 清空全部历史后回到第一页刷新。 */
  const clearAll = useCallback(async () => {
    if (!kbId) {
      return;
    }
    setError(null);
    try {
      await commands.history_clear({ kb_id: kbId });
      await load(appliedFilter, 0, false);
    } catch (failure) {
      setError(toAppError(failure));
    }
  }, [kbId, load, appliedFilter]);

  useEffect(() => {
    if (kbId) {
      void load({ query: null, mode: null, from: null, to: null }, 0, false);
    } else {
      setRecords([]);
      setTotal(0);
      setHasMore(false);
      setError(null);
    }
  }, [kbId, load]);

  return { records, total, hasMore, loading, error, applyFilter, loadMore, remove, clearAll };
}
