import { useEffect, useRef, useState } from "react";

import { useAppStore } from "../lib/store/app-store";
import { commands } from "../lib/tauri-api";
import type { SourceLocation, TextPreview } from "../lib/tauri-api";
import { formatSourceLocation } from "../lib/format/format";

type Props = {
  relPath: string;
  preview: TextPreview;
  location?: SourceLocation | null;
  onClose: () => void;
};

/** 内置文本查看器：按命中 SourceLocation 高亮并滚动到对应行；不依赖系统默认应用。 */
export function TextPreviewModal({ relPath, preview, location, onClose }: Props) {
  const kbId = useAppStore((state) => state.kbId);
  const [externalError, setExternalError] = useState<string | null>(null);
  const targetRef = useRef<HTMLDivElement>(null);
  const lines = preview.content.split(/\r?\n/);
  const range =
    location?.kind === "text"
      ? { start: location.line_start, end: location.line_end }
      : null;

  useEffect(() => {
    targetRef.current?.scrollIntoView({ block: "center" });
  }, [relPath, preview.content, range?.start]);

  async function openExternal() {
    if (!kbId) {
      setExternalError("请先打开知识库。");
      return;
    }
    setExternalError(null);
    try {
      await commands.fs_open({ kb_id: kbId, rel_path: relPath, at: location ?? undefined });
    } catch (error) {
      setExternalError(`系统应用打开失败：${String((error as { message?: string })?.message ?? error)}`);
    }
  }

  return (
    <div className="preview-modal" role="dialog" aria-modal="true" aria-label={`文件预览 ${relPath}`}>
      <div className="preview-modal__panel">
        <header className="preview-modal__header">
          <div>
            <strong className="preview-modal__path">{relPath}</strong>
            {location ? (
              <span className="preview-modal__loc">{formatSourceLocation(location)}</span>
            ) : null}
          </div>
          <div className="preview-modal__actions">
            <button type="button" className="kb-action" onClick={() => void openExternal()}>
              用系统应用打开
            </button>
            <button type="button" className="kb-action" onClick={onClose}>
              关闭
            </button>
          </div>
        </header>
        {externalError ? <p className="kb-alert">{externalError}</p> : null}
        {!range ? (
          <p className="muted">该命中不是文本行定位，已显示文件开头；可查看下方内容或使用系统应用打开。</p>
        ) : null}
        {preview.truncated ? (
          <p className="muted">
            文件较大（{preview.size.toString()} 字节），仅显示前 {preview.content.length} 个字符；请用系统应用打开完整文件。
          </p>
        ) : null}
        <div className="preview-modal__body">
          {lines.map((line, index) => {
            const lineNo = index + 1;
            const isHit = range !== null && lineNo >= range.start && lineNo <= range.end;
            return (
              <div
                key={lineNo}
                ref={range && isHit && lineNo === range.start ? targetRef : undefined}
                className={isHit ? "preview-modal__line preview-modal__line--hit" : "preview-modal__line"}
              >
                <span className="preview-modal__no">{lineNo}</span>
                <span className="preview-modal__text">{line || " "}</span>
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}
