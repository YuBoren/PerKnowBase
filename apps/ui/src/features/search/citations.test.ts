import { describe, expect, it } from "vitest";

import { parseAnswerSegments } from "./citations";

describe("parseAnswerSegments", () => {
  it("returns a single text segment when there are no citations", () => {
    expect(parseAnswerSegments("没有引用的回答")).toEqual([{ kind: "text", text: "没有引用的回答" }]);
  });

  it("splits leading, middle and trailing text around citations", () => {
    const segments = parseAnswerSegments("先 [1] 后 [2]。");
    expect(segments).toEqual([
      { kind: "text", text: "先 " },
      { kind: "citation", refNo: 1 },
      { kind: "text", text: " 后 " },
      { kind: "citation", refNo: 2 },
      { kind: "text", text: "。" },
    ]);
  });

  it("handles multi-digit citation numbers", () => {
    const segments = parseAnswerSegments("[12] 内容");
    expect(segments).toEqual([{ kind: "citation", refNo: 12 }, { kind: "text", text: " 内容" }]);
  });

  it("keeps bracket-like text that is not a citation intact", () => {
    expect(parseAnswerSegments("[1] 与 [abc]")).toEqual([
      { kind: "citation", refNo: 1 },
      { kind: "text", text: " 与 [abc]" },
    ]);
  });

  it("returns empty for an empty answer", () => {
    expect(parseAnswerSegments("")).toEqual([]);
  });
});
