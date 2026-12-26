/**
 * E2E mock 数据（owner：D）。
 *
 * 数据形状对齐 `apps/ui/src/lib/tauri-api/types/` 的 ts-rs 生成类型。
 * 注意：ts-rs 把 Rust 的 u64/i64 标成 `bigint`，但 Tauri `invoke` 返回的 JSON 实际是
 * JS number（serde 序列化 u64 为 JSON 数字），前端运行时按 number 处理（如
 * `Number(summary.elapsed_ms)`），因此这里统一用 number，不写 `BigInt` 字面量。
 */

export const KB_ID = "kb-demo-0001";
export const KB_NAME = "示例知识库";
export const STORAGE_ROOT = "C:/data/perknowbase";

const ISO = "2026-12-26T10:00:00Z";

/** `app_info` 返回；契约版本必须与 `apps/ui/src/lib/tauri-api/version.ts` 一致。 */
export const appInfo = {
  version: "0.1.0",
  contract_version: "0.1.7",
  schema_version: 3,
  platform: "windows",
  parser_protocol_version: "1.0",
};

/** `settings_get_app` / `settings_update_app` 返回的应用级设置。 */
export const appSettings = {
  storage: {
    storage_root: STORAGE_ROOT,
    history_limit: { max_items: 500, max_bytes: 50 * 1024 * 1024 },
  },
  watch: { interval_secs: 60, active_sync: true },
  search: {
    default_hybrid: { kind: "hybrid", weights: { bm25: 0.5, vector: 0.5 }, rrf_k: 60 },
    top_k: 10,
    rrf_k: 60,
  },
  display: { top_k_options: [5, 10, 20], preview_chars: 240 },
  llm: {
    enabled: false,
    provider: "openai_compat",
    base_url: "",
    model: "",
    timeout_ms: 60000,
    max_tokens: null,
    has_key: false,
  },
  ui: { max_tabs: 5, locale: "zh-CN", theme: "system" },
};

/** `settings_get_kb` 返回的库级设置。 */
export const kbSettings = {
  chunk: { strategy: "recursive", max_chars: 800, overlap_chars: 120, code_aware: true },
  embedding: { model_id: "distiluse-base-multilingual-cased-v2-int8", dim: 768, batch_size: 32, image_enabled: true },
  parse: { mineru_mode: "flash", cache_enabled: true, keep_cache_on_export: false },
  search: { overrides: { default_hybrid: null, rrf_k: null } },
  created_from: { app_version: "0.1.0", contract_version: "0.1.7" },
};

/** `kb_list` 行模板（`kb_create` 时复用并覆盖 id/name/root_dir）。 */
export const kbSummaryTemplate = {
  kb_id: KB_ID,
  name: KB_NAME,
  root_dir: `${STORAGE_ROOT}/${KB_ID}`,
  status: "ready",
  last_opened_at: ISO,
  stats: { files: 42, chunks: 1024, vectors: 768, fail_count: 0, size_bytes: 12 * 1024 * 1024 },
  app_version: "0.1.0",
  schema_version: 3,
  in_flight_op: null,
};

/** `kb_switch` / `kb_open` 返回的完整知识库。 */
export const knowledgeBase = {
  kb_id: KB_ID,
  name: KB_NAME,
  root_dir: `${STORAGE_ROOT}/${KB_ID}`,
  files_root: `${STORAGE_ROOT}/${KB_ID}/files`,
  status: "ready",
  created_at: ISO,
  updated_at: ISO,
  schema_version: 3,
  contract_version: "0.1.7",
  app_version: "0.1.0",
  index_version: 2,
  settings_snapshot: kbSettings,
  stats: { files: 42, chunks: 1024, vectors: 768, fail_count: 0, size_bytes: 12 * 1024 * 1024 },
};

const textLocation = { kind: "text", line_start: 2, line_end: 5, col_start: 0, col_end: 0 } as const;
const imageLocation = { kind: "image", file: "pics/diagram.png" } as const;
const pdfLocation = { kind: "pdf", page: 1, bbox: null } as const;

/** `search_minimal` 返回的极简检索结果（含一条文本 + 一条图片命中）。 */
export const searchMinimal = {
  request_id: "req-0001",
  kb_id: KB_ID,
  mode: "minimal",
  query: "折射率",
  hits: [
    {
      chunk_id: "chunk-text-1",
      file_id: "file-text-1",
      rel_path: "notes/optics.md",
      file_type: "markdown",
      source_location: textLocation,
      preview: "硅的折射率约为 3.4，可用于红外光学。",
      preview_truncated: false,
      highlight_ranges: [[0, 3]],
      score: 0.932,
      rank: 0,
      retriever_scores: { bm25: 0.88, vector: 0.91 },
      chunk_type: "text",
    },
    {
      chunk_id: "chunk-img-1",
      file_id: "file-img-1",
      rel_path: "pics/diagram.png",
      file_type: "image",
      source_location: imageLocation,
      preview: "",
      preview_truncated: false,
      highlight_ranges: [],
      score: 0.821,
      rank: 1,
      retriever_scores: { bm25: null, vector: 0.82 },
      chunk_type: "image",
    },
  ],
  elapsed_ms: 42,
  index_version: 2,
  retrieval: { bm25_candidates: 128, vector_candidates: 64, fused: 12, degraded: false },
  warnings: [],
};

/** `search_summary` 返回的总结模式结果（含一条可跳转的引用）。 */
export const searchSummary = {
  request_id: "req-0002",
  answer: "硅的折射率约为 [1] 3.4，这一特性使其广泛用于红外光学元件。",
  citations: [
    {
      ref_no: 1,
      chunk_id: "chunk-text-1",
      file_id: "file-text-1",
      rel_path: "notes/optics.md",
      source_location: textLocation,
      quote: "硅的折射率约为 3.4",
    },
  ],
  degraded: false,
  degrade_reason: null,
  usage: { prompt_tokens: 120, completion_tokens: 30, total_tokens: 150 },
  elapsed_ms: 812,
  model: "deepseek-chat",
  warnings: [],
};

/** `search_test` 返回的提示词包。 */
export const searchPrompt = {
  query: "折射率",
  mode: "test",
  context_blocks: [
    { ref_no: 1, rel_path: "notes/optics.md", source_location: textLocation, text: "硅的折射率约为 3.4。" },
  ],
  instructions: "根据上下文回答，引用用 [n] 标注。",
  rendered_prompt: "系统：根据上下文回答，引用用 [n] 标注。\n\n[1] notes/optics.md\n硅的折射率约为 3.4。\n\n问题：折射率",
  hit_refs: ["chunk-text-1"],
  token_estimate: 128,
  truncated: false,
};

const historyHitTemplate = {
  chunk_id: "chunk-text-1",
  file_id: "file-text-1",
  rel_path: "notes/optics.md",
  file_type: "markdown",
  source_location: textLocation,
  preview: "硅的折射率约为 3.4，可用于红外光学。",
  score: 0.932,
  rank: 1,
  alive: true,
};

const historyRecordSummary = {
  history_id: "hist-0001",
  kb_id: KB_ID,
  query: "折射率",
  mode: "summary",
  hybrid: { kind: "hybrid", weights: { bm25: 0.5, vector: 0.5 }, rrf_k: 60 },
  top_k: 10,
  result_summary: "硅的折射率约为 3.4。",
  hit_count: 1,
  degraded: false,
  hits: [historyHitTemplate],
  created_at: ISO,
  summary: searchSummary,
  prompt: null,
};

const historyRecordMinimal = {
  history_id: "hist-0002",
  kb_id: KB_ID,
  query: "光学",
  mode: "minimal",
  hybrid: { kind: "hybrid", weights: { bm25: 0.5, vector: 0.5 }, rrf_k: 60 },
  top_k: 5,
  result_summary: "匹配到光学相关笔记。",
  hit_count: 2,
  degraded: false,
  hits: [historyHitTemplate],
  created_at: "2026-12-25T09:00:00Z",
  summary: null,
  prompt: null,
};

/** `history_list` 返回的整页。 */
export const historyPage = {
  items: [historyRecordSummary, historyRecordMinimal],
  total: 2,
  has_more: false,
};

/** `history_get` 返回的完整快照（含 summary）。 */
export const historyRecord = historyRecordSummary;

/** `fs_list_children` 返回的根目录节点（文本 + 图片 + PDF + 目录）。 */
export const childPage = {
  items: [
    {
      file_id: "file-text-1",
      kb_id: KB_ID,
      parent_id: null,
      rel_path: "notes/optics.md",
      name: "optics.md",
      kind: "markdown",
      is_dir: false,
      ext: "md",
      size: 2048,
      mtime: ISO,
      content_hash: "abc123",
      parse_status: "parsed",
      index_status: "indexed",
      error: null,
      metadata: null,
      created_at: ISO,
      updated_at: ISO,
    },
    {
      file_id: "file-img-1",
      kb_id: KB_ID,
      parent_id: null,
      rel_path: "pics/diagram.png",
      name: "diagram.png",
      kind: "image",
      is_dir: false,
      ext: "png",
      size: 102400,
      mtime: ISO,
      content_hash: "def456",
      parse_status: "parsed",
      index_status: "indexed",
      error: null,
      metadata: null,
      created_at: ISO,
      updated_at: ISO,
    },
    {
      file_id: "file-pdf-1",
      kb_id: KB_ID,
      parent_id: null,
      rel_path: "docs/report.pdf",
      name: "report.pdf",
      kind: "pdf",
      is_dir: false,
      ext: "pdf",
      size: 409600,
      mtime: ISO,
      content_hash: "789abc",
      parse_status: "parsed",
      index_status: "indexed",
      error: null,
      metadata: null,
      created_at: ISO,
      updated_at: ISO,
    },
    {
      file_id: "dir-notes",
      kb_id: KB_ID,
      parent_id: null,
      rel_path: "notes",
      name: "notes",
      kind: "other",
      is_dir: true,
      ext: null,
      size: 0,
      mtime: ISO,
      content_hash: null,
      parse_status: "skipped",
      index_status: "pending",
      error: null,
      metadata: null,
      created_at: ISO,
      updated_at: ISO,
    },
  ],
  total: 4,
  has_more: false,
};

/** `fs_read_text` 返回的文本预览。 */
export const textPreview = {
  content: "硅的折射率约为 3.4，可用于红外光学元件。\n\n相关阅读：半导体材料的折射率。",
  size: 96,
  truncated: false,
};

/** `sync_status` 返回：无运行中任务、无待处理事件，`waitForSyncIdle` 可立即收敛。 */
export const syncStatus = {
  running_task_id: null,
  pending_events: 0,
  watched: true,
  interval_secs: 60,
  last_success_at: ISO,
  last_error: null,
};

/** `sync_trigger` 返回。 */
export const syncTask = {
  task_id: "sync-task-0001",
  kb_id: KB_ID,
  status: "succeeded",
  scope: { kind: "all" },
  total: 0,
  done: 0,
  failed: 0,
  errors: [],
  created_at: ISO,
  started_at: ISO,
  finished_at: ISO,
  trigger: "manual",
};

/** `llm_probe` 返回。 */
export const llmProbeResult = { ok: true, model: "deepseek-chat", latency_ms: 380, error: null };

/** `settings_export` 返回。 */
export const settingsExportJson = JSON.stringify(appSettings);

/** `settings_update_kb` 返回。 */
export const updateKbSettingsResult = { settings: kbSettings, requires_rebuild: false };

export interface MockFixtures {
  appInfo: unknown;
  appSettings: unknown;
  kbSettings: unknown;
  kbSummaryTemplate: unknown;
  knowledgeBase: unknown;
  searchMinimal: unknown;
  searchSummary: unknown;
  searchPrompt: unknown;
  historyPage: unknown;
  historyRecord: unknown;
  childPage: unknown;
  textPreview: unknown;
  syncStatus: unknown;
  syncTask: unknown;
  llmProbeResult: unknown;
  settingsExportJson: string;
  updateKbSettingsResult: unknown;
  storageRoot: string;
}

/** 汇总全部 fixture（传入 mock 运行时的 `data` 参数）。 */
export function buildFixtures(): MockFixtures {
  return {
    appInfo,
    appSettings,
    kbSettings,
    kbSummaryTemplate,
    knowledgeBase,
    searchMinimal,
    searchSummary,
    searchPrompt,
    historyPage,
    historyRecord,
    childPage,
    textPreview,
    syncStatus,
    syncTask,
    llmProbeResult,
    settingsExportJson,
    updateKbSettingsResult,
    storageRoot: STORAGE_ROOT,
  };
}
