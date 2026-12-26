import { describe, expect, it } from "vitest";

import { formatBytes, formatDuration, formatSourceLocation, formatTimestamp } from "./format";

describe("formatDuration", () => {
  it("renders sub-second durations in ms", () => {
    expect(formatDuration(850)).toBe("850ms");
  });

  it("renders seconds with one decimal", () => {
    expect(formatDuration(1234)).toBe("1.2s");
  });

  it("renders minutes and seconds", () => {
    expect(formatDuration(185_000)).toBe("3m 5s");
  });

  it("returns a dash for invalid input", () => {
    expect(formatDuration(-1)).toBe("—");
    expect(formatDuration(Number.NaN)).toBe("—");
  });
});

describe("formatBytes", () => {
  it("keeps bytes as integers", () => {
    expect(formatBytes(512)).toBe("512 B");
  });

  it("uses one decimal above 1 KiB", () => {
    expect(formatBytes(1536)).toBe("1.5 KB");
  });
});

describe("formatTimestamp", () => {
  it("returns the input for an invalid timestamp", () => {
    expect(formatTimestamp("not-a-date")).toBe("not-a-date");
  });
});

describe("formatSourceLocation", () => {
  it("renders text line ranges", () => {
    expect(
      formatSourceLocation({ kind: "text", line_start: 42, line_end: 48, col_start: 0, col_end: 0 }),
    ).toBe("L42–48");
    expect(
      formatSourceLocation({ kind: "text", line_start: 7, line_end: 7, col_start: 0, col_end: 0 }),
    ).toBe("L7");
  });

  it("renders a pdf page", () => {
    expect(formatSourceLocation({ kind: "pdf", page: 3, bbox: null })).toBe("P3");
  });

  it("renders legacy docx text locations as page-level fallback", () => {
    expect(
      formatSourceLocation(
        { kind: "text", line_start: 33, line_end: 33, col_start: 0, col_end: 0 },
        "docx",
      ),
    ).toBe("P1");
    expect(formatSourceLocation({ kind: "pdf", page: 2, bbox: null }, "docx")).toBe("P2");
  });

  it("renders an image file", () => {
    expect(formatSourceLocation({ kind: "image", file: "notes/a.png" })).toBe("notes/a.png");
  });

  it("renders a table sheet without row", () => {
    expect(formatSourceLocation({ kind: "table", sheet: "Sheet1", row: null, col: null })).toBe("Sheet1");
  });

  it("renders a notebook cell", () => {
    expect(formatSourceLocation({ kind: "notebook", cell: 5, cell_kind: "code" })).toBe("code #5");
  });
});
