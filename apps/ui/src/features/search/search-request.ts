import { uuidv7 } from "../../lib/id/uuid";
import type { SearchRequest } from "../../lib/tauri-api";

export const DEFAULT_TOP_K = 10;
export const DEFAULT_PREVIEW_CHARS = 240;
export const DEFAULT_BM25_WEIGHT = 0.5;
export const DEFAULT_VECTOR_WEIGHT = 0.5;
export const DEFAULT_RRF_K = 60;

/**
 * 组装极简检索请求（`search_minimal`）。
 *
 * 通道用混合检索 `hybrid{bm25:0.5, vector:0.5, rrf_k:60}`（契约 §7.3 / `data-model.md` §2.7）：
 * 后端两路各取 top50 → 加权 RRF 融合；向量通道不可用时由后端按契约降级为单路并在结果里标记。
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
    hybrid: {
      kind: "hybrid",
      weights: { bm25: DEFAULT_BM25_WEIGHT, vector: DEFAULT_VECTOR_WEIGHT },
      rrf_k: DEFAULT_RRF_K,
    },
    filters: null,
    scope: "local",
    tab_id: args.tabId,
    options: { include_preview: true, preview_chars: DEFAULT_PREVIEW_CHARS },
  };
}
