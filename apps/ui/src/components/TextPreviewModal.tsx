import { useEffect, useRef, useState } from "react";

import { waitForSyncIdle } from "../features/sync/wait-for-sync";
import { toAppError } from "../lib/errors";
import { useAppStore } from "../lib/store/app-store";
import { commands } from "../lib/tauri-api";
import type { SourceLocation, TextPreview } from "../lib/tauri-api";
import { formatSourceLocation } from "../lib/format/format";

type Props = {
  relPath: string;
  preview: TextPreview;
  location?: SourceLocation | null;
  onClose: () => void;
  onChanged?: () => void;
};

/** 内置文本查看器：按命中 SourceLocation 高亮并滚动到对应行；不依赖系统默认应用。 */
export function TextPreviewModal({ relPath, preview, location, onClose, onChanged }: Props) {
  const kbId = useAppStore((state) => state.kbId);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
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
      setError("请先打开知识库。");
      return;
    }
    setError(null);
    try {
      await commands.fs_open({ kb_id: kbId, rel_path: relPath, at: location ?? undefined });
      setNotice("已提交给系统默认应用；若未弹出请检查默认关联程序。");
    } catch (failure) {
      setError(`系统应用打开失败：${toAppError(failure).message}`);
    }
  }

  async function reveal() {
    if (!kbId) {
      return;
    }
    setError(null);
    try {
      await commands.fs_reveal({ kb_id: kbId, rel_paths: [relPath] });
      setNotice("已在资源管理器中定位该文件。");
    } catch (failure) {
      setError(`打开所在位置失败：${toAppError(failure).message}`);
    }
  }

  async function updateFile() {
    if (!kbId) {
      return;
    }
    setBusy(true);
    setError(null);
    setNotice("正在更新该文件…");
    try {
      await commands.sync_trigger({
        kb_id: kbId,
        scope: { kind: "paths", rel_paths: [relPath] },
      });
      const status = await waitForSyncIdle(kbId);
      setNotice(status.last_error ? `更新结束（有错误：${status.last_error}）` : "该文件已手动更新。");
      onChanged?.();
    } catch (failure) {
      setError(`手动更新失败：${toAppError(failure).message}`);
      setNotice(null);
    } finally {
      setBusy(false);
    }
  }

  async function removeFile() {
    if (!kbId) {
      return;
    }
    if (!window.confirm(`删除库内文件「${relPath}」？磁盘副本与索引将一并移除。`)) {
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const result = await commands.fs_remove({ kb_id: kbId, rel_paths: [relPath] });
      if (result.removed === 0) {
        setError(result.failed[0]?.message ?? "删除失败。");
        return;
      }
      await waitForSyncIdle(kbId);
      onChanged?.();
      onClose();
    } catch (failure) {
      setError(`删除失败：${toAppError(failure).message}`);
    } finally {
      setBusy(false);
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
            <button type="button" className="kb-action" onClick={() => void openExternal()} disabled={busy}>
              用系统应用打开
            </button>
            <button type="button" className="kb-action" onClick={() => void reveal()} disabled={busy}>
              打开所在位置
            </button>
            <button type="button" className="kb-action" onClick={() => void updateFile()} disabled={busy || !kbId}>
              手动更新
            </button>
            <button type="button" className="kb-action kb-action--danger" onClick={() => void removeFile()} disabled={busy || !kbId}>
              删除
            </button>
            <button type="button" className="kb-action" onClick={onClose} disabled={busy}>
              关闭
            </button>
          </div>
        </header>
        {error ? <p className="kb-alert">{error}</p> : null}
        {notice ? <p className="kb-notice">{notice}</p> : null}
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
