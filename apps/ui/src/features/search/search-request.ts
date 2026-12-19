import { uuidv7 } from "../../lib/id/uuid";
import type { SearchRequest } from "../../lib/tauri-api";

export const DEFAULT_TOP_K = 10;
export const DEFAULT_PREVIEW_CHARS = 240;

/**
 * 组装极简检索请求（`search_minimal`）。
 *
 * W2 默认走混合检索（BM25+向量+RRF）；Qdrant/嵌入不可用时由后端降级为 BM25-only
 * 并在 `SearchResult.retrieval.degraded` / `warnings` 中说明。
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
    hybrid: { kind: "hybrid", weights: { bm25: 0.5, vector: 0.5 }, rrf_k: 60 },
    filters: null,
    scope: "local",
    tab_id: args.tabId,
    options: { include_preview: true, preview_chars: DEFAULT_PREVIEW_CHARS },
  };
}
