import { uuidv7 } from "../../lib/id/uuid";
import type { AppSettings, ChunkType, FileKind, HybridSpec, SearchFilters, SearchMode, SearchRequest } from "../../lib/tauri-api";

export const DEFAULT_TOP_K = 10;
export const DEFAULT_PREVIEW_CHARS = 240;

/** 粗粒度检索类型筛选：文本（可解析为文本块的所有格式）/ 图片。 */
export type SearchTypeFilter = "all" | "text" | "image";

/** 所有可解析为文本类内容的 FileKind；`other` 不可解析，不算文本。 */
export const TEXT_FILE_TYPES: FileKind[] = [
  "text",
  "markdown",
  "pdf",
  "docx",
  "html",
  "csv",
  "xlsx",
  "json",
  "notebook",
  "code",
];

/** 由应用设置得到默认检索通道；无设置时用契约默认 hybrid{0.5,0.5,k=60}。 */
export function defaultHybridFromSettings(settings: AppSettings | null | undefined): HybridSpec {
  if (settings?.search.default_hybrid) {
    return settings.search.default_hybrid;
  }
  return {
    kind: "hybrid",
    weights: { bm25: 0.5, vector: 0.5 },
    rrf_k: settings?.search.rrf_k ?? 60,
  };
}

/** 文本类检索允许的块类型：排除从 PDF/DOCX 抽取的 IMAGE 块（assets/*.png 等）。 */
export const TEXT_CHUNK_TYPES: ChunkType[] = ["text", "heading", "table", "code"];

export function buildSearchFilters(typeFilter: SearchTypeFilter = "all"): SearchFilters | null {
  if (typeFilter === "all") {
    return null;
  }
  if (typeFilter === "image") {
    // W6：图片 = 所有 image 块（独立图片文件 + PDF/DOCX 抽取出的图，后者父文件是 pdf/docx）；
    // 不再限制 file_types=image，否则只能搜到独立图片文件。
    return { file_types: [], rel_path_prefix: null, chunk_types: ["image"], mtime_after: null };
  }
  return {
    file_types: [...TEXT_FILE_TYPES],
    rel_path_prefix: null,
    // W6 修复：PDF/DOCX 抽取图的父文件仍是 pdf/docx，仅按 file_types 过滤会让图片块混入文本检索；
    // 这里同时限定非图片块类型（后端据此跳过 CLIP 图片通道，不再返回无关的 assets/*.png 命中）。
    chunk_types: [...TEXT_CHUNK_TYPES],
    mtime_after: null,
  };
}

/**
 * 组装检索请求（`search_minimal` / `search_summary` / `search_test` 三命令共用）。
 *
 * 默认返回条数、预览字符上限、混合权重、RRF 常数均来自 `AppSettings`；调用方可用
 * `topK` 覆盖本次返回条数。`typeFilter` 对所有模式生效：图片→`file_types=[image]`，
 * 文本→全部可解析文本格式（排除 image/other）。
 */
export function buildSearchRequest(args: {
  kbId: string;
  query: string;
  tabId: string | null;
  mode: SearchMode;
  settings?: AppSettings | null;
  topK?: number | null;
  typeFilter?: SearchTypeFilter;
}): SearchRequest {
  const settings = args.settings ?? null;
  const topK = args.topK ?? settings?.search.top_k ?? DEFAULT_TOP_K;
  const previewChars = settings?.display.preview_chars ?? DEFAULT_PREVIEW_CHARS;
  const hybrid = defaultHybridFromSettings(settings);
  return {
    request_id: uuidv7(),
    kb_id: args.kbId,
    query: args.query,
    mode: args.mode,
    top_k: topK,
    hybrid,
    filters: buildSearchFilters(args.typeFilter ?? "all"),
    scope: "local",
    tab_id: args.tabId,
    options: { include_preview: true, preview_chars: previewChars },
  };
}
