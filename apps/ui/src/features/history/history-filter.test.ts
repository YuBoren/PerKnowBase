import { describe, expect, it } from "vitest";

import { buildHistoryFilter, EMPTY_FILTER_FORM, toRfc3339 } from "./history-filter";

describe("buildHistoryFilter", () => {
  it("maps the empty form to an all-null filter", () => {
    expect(buildHistoryFilter(EMPTY_FILTER_FORM)).toEqual({
      query: null,
      mode: null,
      from: null,
      to: null,
    });
  });

  it("trims the query and keeps the selected mode", () => {
    expect(
      buildHistoryFilter({ ...EMPTY_FILTER_FORM, query: "  硅 ", mode: "summary" }),
    ).toEqual({ query: "硅", mode: "summary", from: null, to: null });
  });

  it("maps mode 'all' to null", () => {
    expect(buildHistoryFilter({ ...EMPTY_FILTER_FORM, mode: "all" }).mode).toBeNull();
  });

  it("converts datetime-local values to RFC 3339 UTC millis", () => {
    const filter = buildHistoryFilter({
      ...EMPTY_FILTER_FORM,
      from: "2026-12-22T13:00",
      to: "2026-12-22T14:30",
    });
    expect(filter.from).toMatch(/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}Z$/);
    expect(filter.to).toMatch(/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}Z$/);
  });
});

describe("toRfc3339", () => {
  it("returns null for empty or whitespace-only input", () => {
    expect(toRfc3339("")).toBeNull();
    expect(toRfc3339("   ")).toBeNull();
  });

  it("returns null for a non-parseable value", () => {
    expect(toRfc3339("not-a-date")).toBeNull();
  });

  it("returns an ISO string for a valid local datetime", () => {
    expect(toRfc3339("2026-12-22T13:00")).toBe(new Date("2026-12-22T13:00").toISOString());
  });
});
