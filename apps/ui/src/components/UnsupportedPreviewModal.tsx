import { useState } from "react";

import { waitForSyncIdle } from "../features/sync/wait-for-sync";
import { toAppError } from "../lib/errors";
import { useAppStore } from "../lib/store/app-store";
import { commands } from "../lib/tauri-api";
import type { SourceLocation } from "../lib/tauri-api";

type Props = {
  relPath: string;
  kind: string;
  location?: SourceLocation | null;
  onForce: () => void | Promise<void>;
  onClose: () => void;
  onChanged?: () => void;
};

/**
 * 非文本文件（图片/PDF/DOCX/XLSX/other）的保护页面：默认不读取正文；
 * 保留与文本预览一致的库内操作（系统应用打开/定位/手动更新/删除），并允许显式“强制显示”。
 */
export function UnsupportedPreviewModal({ relPath, kind, location, onForce, onClose, onChanged }: Props) {
  const kbId = useAppStore((state) => state.kbId);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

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

  async function forceShow() {
    setError(null);
    setNotice(null);
    try {
      await onForce();
    } catch (failure) {
      setError(`强制显示失败：${toAppError(failure).message}`);
    }
  }

  return (
    <div className="preview-modal" role="dialog" aria-modal="true" aria-label={`文件操作 ${relPath}`}>
      <div className="preview-modal__panel">
        <header className="preview-modal__header">
          <strong className="preview-modal__path">{relPath}</strong>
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
            <button
              type="button"
              className="kb-action kb-action--danger"
              onClick={() => void removeFile()}
              disabled={busy || !kbId}
            >
              删除
            </button>
            <button type="button" className="kb-action" onClick={() => void forceShow()} disabled={busy}>
              强制显示
            </button>
            <button type="button" className="kb-action" onClick={onClose} disabled={busy}>
              关闭
            </button>
          </div>
        </header>
        {error ? <p className="kb-alert">{error}</p> : null}
        {notice ? <p className="kb-notice">{notice}</p> : null}
        <p className="muted">
          该文件类型（{kind}）不是可直接文本预览的格式，默认不读取正文以避免显示乱码或二进制内容。
          可在上方用系统应用打开、定位、手动更新或删除；“强制显示”会尝试读取文本（可能显示乱码）。
        </p>
      </div>
    </div>
  );
}
