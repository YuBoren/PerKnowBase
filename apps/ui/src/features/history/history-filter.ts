import type { HistoryFilter, SearchMode } from "../../lib/tauri-api";

/** 筛选表单：`mode` 用 `"all"` 表示不筛选（对应后端 `mode: null`）。 */
export type HistoryFilterForm = {
  query: string;
  mode: "all" | SearchMode;
  from: string;
  to: string;
};

export const EMPTY_FILTER_FORM: HistoryFilterForm = {
  query: "",
  mode: "all",
  from: "",
  to: "",
};

/**
 * `<input type="datetime-local">` 值 → RFC 3339 UTC 毫秒（匹配 `from_rfc3339_ms` 的
 * `YYYY-MM-DDTHH:MM:SS.mmmZ` 形态）；空串或非法值返回 `null`。
 */
export function toRfc3339(local: string): string | null {
  const value = local.trim();
  if (!value) {
    return null;
  }
  const ms = Date.parse(value);
  if (Number.isNaN(ms)) {
    return null;
  }
  return new Date(ms).toISOString();
}

/** 表单 → 后端 `HistoryFilter`：空串→`null`、`"all"`→`null`、日期→RFC 3339。 */
export function buildHistoryFilter(form: HistoryFilterForm): HistoryFilter {
  return {
    query: form.query.trim() || null,
    mode: form.mode === "all" ? null : form.mode,
    from: toRfc3339(form.from),
    to: toRfc3339(form.to),
  };
}
