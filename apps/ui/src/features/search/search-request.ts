import { uuidv7 } from "../../lib/id/uuid";
import type { SearchMode, SearchRequest } from "../../lib/tauri-api";

export const DEFAULT_TOP_K = 10;
export const DEFAULT_PREVIEW_CHARS = 240;

/**
 * 组装检索请求（`search_minimal` / `search_summary` / `search_test` 三命令共用）。
 *
 * 命令与 `mode` 必须一致（`contracts/interface-contracts.md` §4）：极简 → `minimal`、
 * 总结 → `summary`、测试 → `test`。W2 默认走混合检索（BM25+向量+RRF）；Qdrant/嵌入
 * 不可用时由后端降级为 BM25-only 并在 `SearchResult.retrieval.degraded` / `warnings` 说明。
 */
export function buildSearchRequest(args: {
  kbId: string;
  query: string;
  tabId: string | null;
  mode: SearchMode;
}): SearchRequest {
  return {
    request_id: uuidv7(),
    kb_id: args.kbId,
    query: args.query,
    mode: args.mode,
    top_k: DEFAULT_TOP_K,
    hybrid: { kind: "hybrid", weights: { bm25: 0.5, vector: 0.5 }, rrf_k: 60 },
    filters: null,
    scope: "local",
    tab_id: args.tabId,
    options: { include_preview: true, preview_chars: DEFAULT_PREVIEW_CHARS },
  };
}
