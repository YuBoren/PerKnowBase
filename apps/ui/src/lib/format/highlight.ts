/**
 * 预览高亮：把后端给的 `highlight_ranges`（相对 `preview` 的 **UTF-8 字节**半开区间，
 * 见 `contracts/data-model.md` §2.7）切成可渲染的文本片段。
 *
 * JS 字符串按 UTF-16 码元索引，中文等字符在 UTF-8 占 3 字节、UTF-16 占 1 码元，
 * 直接用字节偏移 `slice` 会错位甚至切出半个字符，所以这里先做字节→码元换算。
 */

export type HighlightSegment = {
  text: string;
  highlighted: boolean;
};

/** 每个码点的字节区间与 UTF-16 区间，用于字节→码元的二分换算。 */
type CharBoundary = { byte: number; utf16: number };

function buildBoundaries(preview: string): CharBoundary[] {
  const boundaries: CharBoundary[] = [{ byte: 0, utf16: 0 }];
  let byte = 0;
  let utf16 = 0;
  for (const ch of preview) {
    const codePoint = ch.codePointAt(0) ?? 0;
    byte += codePoint <= 0x7f ? 1 : codePoint <= 0x7ff ? 2 : codePoint <= 0xffff ? 3 : 4;
    utf16 += ch.length;
    boundaries.push({ byte, utf16 });
  }
  return boundaries;
}

function byteToUtf16(boundaries: CharBoundary[], byteIndex: number): number {
  let lo = 0;
  let hi = boundaries.length - 1;
  let answer = 0;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (boundaries[mid].byte <= byteIndex) {
      answer = boundaries[mid].utf16;
      lo = mid + 1;
    } else {
      hi = mid - 1;
    }
  }
  return answer;
}

/** 排序、合并重叠、裁剪到 `totalBytes` 内，去掉空区间。 */
function mergeRanges(
  ranges: ReadonlyArray<readonly [number, number]>,
  totalBytes: number,
): Array<[number, number]> {
  const sorted = ranges
    .map(([start, end]) => [Math.max(0, start), Math.min(end, totalBytes)] as const)
    .filter(([start, end]) => start < end)
    .sort((a, b) => a[0] - b[0] || a[1] - b[1]);

  const merged: Array<[number, number]> = [];
  for (const [start, end] of sorted) {
    const last = merged[merged.length - 1];
    if (last && start <= last[1]) {
      last[1] = Math.max(last[1], end);
    } else {
      merged.push([start, end]);
    }
  }
  return merged;
}

/** 把 `preview` 按高亮区间切成片段；无区间或区间越界时整体返回为未高亮。 */
export function highlightSegments(
  preview: string,
  ranges: ReadonlyArray<readonly [number, number]>,
): HighlightSegment[] {
  if (!preview) {
    return [];
  }
  const boundaries = buildBoundaries(preview);
  const totalBytes = boundaries[boundaries.length - 1].byte;
  const merged = mergeRanges(ranges, totalBytes);
  if (merged.length === 0) {
    return [{ text: preview, highlighted: false }];
  }

  const segments: HighlightSegment[] = [];
  let cursor = 0;
  for (const [startByte, endByte] of merged) {
    const start = byteToUtf16(boundaries, startByte);
    const end = byteToUtf16(boundaries, endByte);
    if (start > cursor) {
      segments.push({ text: preview.slice(cursor, start), highlighted: false });
    }
    segments.push({ text: preview.slice(start, end), highlighted: true });
    cursor = end;
  }
  if (cursor < preview.length) {
    segments.push({ text: preview.slice(cursor), highlighted: false });
  }
  return segments;
}
