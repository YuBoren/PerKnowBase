/**
 * 总结正文里的 `[n]` 引用切分（纯函数）。
 *
 * `SummaryResponse.answer` 是带 `[n]` 标记的文本；这里把它切成「文本」与「引用号」片段，
 * 供渲染层把 `[n]` 变成可点击的引用按钮。多位数（如 `[12]`）与相邻文本都能正确处理。
 */

export type AnswerSegment =
  | { kind: "text"; text: string }
  | { kind: "citation"; refNo: number };

/** 把 `answer` 按 `[数字]` 切成片段；无匹配时整体作为一个文本片段。 */
export function parseAnswerSegments(answer: string): AnswerSegment[] {
  const segments: AnswerSegment[] = [];
  const pattern = /\[(\d+)\]/g;
  let cursor = 0;
  let match: RegExpExecArray | null;
  while ((match = pattern.exec(answer)) !== null) {
    const start = match.index;
    if (start > cursor) {
      segments.push({ kind: "text", text: answer.slice(cursor, start) });
    }
    segments.push({ kind: "citation", refNo: Number(match[1]) });
    cursor = start + match[0].length;
  }
  if (cursor < answer.length) {
    segments.push({ kind: "text", text: answer.slice(cursor) });
  }
  return segments;
}
