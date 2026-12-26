import type { FileKind, SourceLocation } from "../tauri-api";

/** 展示层格式化（BAN-22：后端只给原始值）。 */

/** 毫秒 → `1.2s` / `850ms` / `3m 5s`。 */
export function formatDuration(ms: number): string {
  if (!Number.isFinite(ms) || ms < 0) {
    return "—";
  }
  if (ms < 1000) {
    return `${Math.round(ms)}ms`;
  }
  if (ms < 60_000) {
    return `${(ms / 1000).toFixed(1)}s`;
  }
  const minutes = Math.floor(ms / 60_000);
  const seconds = Math.round((ms % 60_000) / 1000);
  return `${minutes}m ${seconds}s`;
}

/** 字节 → `1.5 KB` 等（1024 进制，界面统一）。 */
export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) {
    return "—";
  }
  const units = ["B", "KB", "MB", "GB", "TB"] as const;
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return unit === 0 ? `${value} ${units[unit]}` : `${value.toFixed(1)} ${units[unit]}`;
}

/** RFC 3339 → 本地日期时间（`2026-12-05 13:00`）；非法值原样返回。 */
export function formatTimestamp(value: string): string {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) {
    return value;
  }
  const pad = (n: number) => String(n).padStart(2, "0");
  return (
    `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ` +
    `${pad(date.getHours())}:${pad(date.getMinutes())}`
  );
}

/**
 * 把跳转定位渲染成人读的短标签（如 `L42–48`、`P7`、`Sheet1`、`cell 5`）。
 * 旧版 DOCX 记录可能是逻辑行号（`text`）；页级定位上线后统一按近似页 `P1` 兼容显示，
 * 等待迁移后的后台重解析替换为真实近似页。
 */
export function formatSourceLocation(loc: SourceLocation, fileType?: FileKind): string {
  if (fileType === "docx" && loc.kind === "text") {
    return "P1";
  }
  switch (loc.kind) {
    case "text":
      return loc.line_start === loc.line_end ? `L${loc.line_start}` : `L${loc.line_start}–${loc.line_end}`;
    case "pdf":
      return `P${loc.page}`;
    case "image":
      return loc.file;
    case "table":
      return loc.row == null ? loc.sheet : `${loc.sheet} R${loc.row}`;
    case "notebook":
      return `${loc.cell_kind} #${loc.cell}`;
    default: {
      const exhaustive: never = loc;
      return exhaustive;
    }
  }
}
