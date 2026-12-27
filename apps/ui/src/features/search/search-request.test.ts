import { describe, expect, it } from "vitest";

import { buildSearchRequest, DEFAULT_PREVIEW_CHARS, DEFAULT_TOP_K } from "./search-request";
import type { AppSettings } from "../../lib/tauri-api";

describe("buildSearchRequest", () => {
  it("builds a minimal hybrid request with fixed defaults", () => {
    const request = buildSearchRequest({ kbId: "kb-1", query: "折射率", tabId: "tab-1", mode: "minimal" });
    expect(request.kb_id).toBe("kb-1");
    expect(request.query).toBe("折射率");
    expect(request.mode).toBe("minimal");
    expect(request.scope).toBe("local");
    expect(request.top_k).toBe(DEFAULT_TOP_K);
    expect(request.hybrid).toEqual({
      kind: "hybrid",
      weights: { bm25: 0.5, vector: 0.5 },
      rrf_k: 60,
    });
    expect(request.filters).toBeNull();
    expect(request.tab_id).toBe("tab-1");
    expect(request.options).toEqual({ include_preview: true, preview_chars: DEFAULT_PREVIEW_CHARS });
  });

  it("passes the requested mode through", () => {
    expect(buildSearchRequest({ kbId: "kb-1", query: "q", tabId: null, mode: "summary" }).mode).toBe("summary");
    expect(buildSearchRequest({ kbId: "kb-1", query: "q", tabId: null, mode: "test" }).mode).toBe("test");
  });

  it("generates a UUIDv7 request id", () => {
    const request = buildSearchRequest({ kbId: "kb-1", query: "q", tabId: null, mode: "minimal" });
    expect(request.request_id).toMatch(
      /^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/,
    );
  });

  it("passes a null tab_id through", () => {
    const request = buildSearchRequest({ kbId: "kb-1", query: "q", tabId: null, mode: "minimal" });
    expect(request.tab_id).toBeNull();
  });

  it("uses app settings for top_k, preview_chars, hybrid weights and rrf", () => {
    const settings = {
      search: {
        default_hybrid: { kind: "hybrid", weights: { bm25: 0.7, vector: 0.3 }, rrf_k: 80 },
        top_k: 20,
        rrf_k: 80,
      },
      display: { top_k_options: [5, 10, 20], preview_chars: 600 },
    } as unknown as AppSettings;
    const request = buildSearchRequest({ kbId: "kb-1", query: "q", tabId: null, mode: "minimal", settings });
    expect(request.top_k).toBe(20);
    expect(request.options.preview_chars).toBe(600);
    expect(request.hybrid).toEqual({
      kind: "hybrid",
      weights: { bm25: 0.7, vector: 0.3 },
      rrf_k: 80,
    });
    expect(buildSearchRequest({ kbId: "kb-1", query: "q", tabId: null, mode: "summary", settings, topK: 5 }).top_k).toBe(5);
  });

  it("applies coarse text/image filters to every mode", () => {
    const image = buildSearchRequest({ kbId: "kb-1", query: "图", tabId: null, mode: "summary", typeFilter: "image" });
    expect(image.filters?.file_types).toEqual(["image"]);
    const text = buildSearchRequest({ kbId: "kb-1", query: "文", tabId: null, mode: "test", typeFilter: "text" });
    expect(text.filters?.file_types).toEqual(
      expect.arrayContaining(["text", "markdown", "pdf", "docx", "html", "csv", "xlsx", "json", "notebook", "code"]),
    );
    expect(text.filters?.file_types).not.toContain("image");
    expect(text.filters?.file_types).not.toContain("other");
    // W6 修复：文本类检索同时限定非图片块，避免 PDF/DOCX 抽取图（assets/*.png）混入。
    expect(text.filters?.chunk_types).toEqual(["text", "heading", "table", "code"]);
    expect(text.filters?.chunk_types).not.toContain("image");
    expect(image.filters?.chunk_types).toEqual([]);
  });
});
