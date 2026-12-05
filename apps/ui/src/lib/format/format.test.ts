import { describe, expect, it } from "vitest";

import { formatBytes, formatDuration, formatTimestamp } from "./format";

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
