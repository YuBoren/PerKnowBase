import { describe, expect, it } from "vitest";

import { buildMinimalSearchRequest, DEFAULT_PREVIEW_CHARS, DEFAULT_TOP_K } from "./search-request";

describe("buildMinimalSearchRequest", () => {
  it("builds a minimal hybrid request with fixed defaults", () => {
    const request = buildMinimalSearchRequest({ kbId: "kb-1", query: "折射率", tabId: "tab-1" });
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

  it("generates a UUIDv7 request id", () => {
    const request = buildMinimalSearchRequest({ kbId: "kb-1", query: "q", tabId: null });
    expect(request.request_id).toMatch(
      /^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/,
    );
  });

  it("passes a null tab_id through", () => {
    const request = buildMinimalSearchRequest({ kbId: "kb-1", query: "q", tabId: null });
    expect(request.tab_id).toBeNull();
  });
});
