import { describe, expect, it } from "vitest";

import { highlightSegments } from "./highlight";

describe("highlightSegments", () => {
  it("returns the whole preview unhighlighted when there are no ranges", () => {
    expect(highlightSegments("hello", [])).toEqual([{ text: "hello", highlighted: false }]);
  });

  it("returns nothing for an empty preview", () => {
    expect(highlightSegments("", [[0, 1]])).toEqual([]);
  });

  it("splits ASCII text on byte ranges", () => {
    const segments = highlightSegments("the quick brown fox", [[4, 9]]);
    expect(segments).toEqual([
      { text: "the ", highlighted: false },
      { text: "quick", highlighted: true },
      { text: " brown fox", highlighted: false },
    ]);
  });

  it("maps UTF-8 byte offsets to UTF-16 indices for CJK text", () => {
    // “硅的折射率” 每个汉字 UTF-8 占 3 字节；“的” 位于字节 [3, 6)。
    const segments = highlightSegments("硅的折射率", [[3, 6]]);
    expect(segments).toEqual([
      { text: "硅", highlighted: false },
      { text: "的", highlighted: true },
      { text: "折射率", highlighted: false },
    ]);
  });

  it("merges overlapping ranges and sorts them", () => {
    const segments = highlightSegments("abcdefgh", [
      [4, 6],
      [0, 2],
      [1, 3],
    ]);
    expect(segments).toEqual([
      { text: "abc", highlighted: true },
      { text: "d", highlighted: false },
      { text: "ef", highlighted: true },
      { text: "gh", highlighted: false },
    ]);
  });

  it("clamps out-of-bounds ranges", () => {
    const segments = highlightSegments("abcd", [[2, 99]]);
    expect(segments).toEqual([
      { text: "ab", highlighted: false },
      { text: "cd", highlighted: true },
    ]);
  });
});
