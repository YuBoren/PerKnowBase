import type { FileKind } from "../tauri-api";

/** 可用 `fs_read_text` 内联预览的文本类格式（原始字节 UTF-8 可读）。 */
const TEXT_PREVIEWABLE: ReadonlySet<FileKind> = new Set([
  "text",
  "markdown",
  "html",
  "csv",
  "json",
  "notebook",
  "code",
]);

/** 判断文件类型能否用内置文本查看器预览；其余二进制格式（pdf/docx/xlsx/image/other）走系统应用打开。 */
export function isTextPreviewable(kind: FileKind): boolean {
  return TEXT_PREVIEWABLE.has(kind);
}
