import { uuidv7 } from "../../lib/id/uuid";
import type { SearchRequest } from "../../lib/tauri-api";

export const DEFAULT_TOP_K = 10;
export const DEFAULT_PREVIEW_CHARS = 240;

/**
 * 组装 W1 极简检索请求（`search_minimal`）。
 *
 * 通道用 `bm25_only`：W1 只打通 BM25 极简检索；混合检索（`hybrid{0.5,0.5,60}`）随 W2 接入。
 * `preview_chars` 取契约默认 240（`contracts/data-model.md` §2.7/§2.14）。
 */
export function buildMinimalSearchRequest(args: {
  kbId: string;
  query: string;
  tabId: string | null;
}): SearchRequest {
  return {
    request_id: uuidv7(),
    kb_id: args.kbId,
    query: args.query,
    mode: "minimal",
    top_k: DEFAULT_TOP_K,
    hybrid: { kind: "bm25_only" },
    filters: null,
    scope: "local",
    tab_id: args.tabId,
    options: { include_preview: true, preview_chars: DEFAULT_PREVIEW_CHARS },
  };
}
