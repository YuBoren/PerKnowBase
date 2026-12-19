import { useCallback, useEffect, useState } from "react";

import { EmptyState } from "../../components/EmptyState";
import { PageHeader } from "../../components/PageHeader";
import { TextPreviewModal } from "../../components/TextPreviewModal";
import { toAppError } from "../../lib/errors";
import { useAppStore } from "../../lib/store/app-store";
import { commands } from "../../lib/tauri-api";
import type { AppError, FileNode, TextPreview } from "../../lib/tauri-api";
import { waitForSyncIdle } from "../../features/sync/wait-for-sync";
import { t } from "../../locales/zh-CN";

/** 知识依据浏览页：目录树（fs_list_children）+ 内置文件预览 + 手动对账（sync_trigger）。 */
export function KnowledgeBrowserPage() {
  const kbId = useAppStore((state) => state.kbId);
  const [items, setItems] = useState<FileNode[]>([]);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const loadRoot = useCallback(
    async (announce = false) => {
      if (!kbId) {
        setItems([]);
        return;
      }
      setLoading(true);
      try {
        const page = await commands.fs_list_children({
          kb_id: kbId,
          rel_dir: "",
          offset: 0,
          limit: 200,
        });
        setItems(page.items);
        setError(null);
        if (announce) {
          setNotice(`目录已刷新：根目录 ${page.total} 项（${new Date().toLocaleTimeString()}）`);
        }
      } catch (failure) {
        setError(toAppError(failure));
      } finally {
        setLoading(false);
      }
    },
    [kbId],
  );

  useEffect(() => {
    void loadRoot();
  }, [loadRoot]);

  async function manualRefresh() {
    if (!kbId) {
      return;
    }
    setBusy(true);
    setError(null);
    setNotice("目录对账已开始：正在扫描文件变化并更新索引…");
    try {
      await commands.sync_trigger({ kb_id: kbId, scope: { kind: "all" } });
      const status = await waitForSyncIdle(kbId);
      await loadRoot();
      setNotice(
        status.last_error
          ? `目录对账结束（有错误：${status.last_error}）。`
          : `目录对账完成（${new Date().toLocaleTimeString()}）。`,
      );
    } catch (failure) {
      setError(toAppError(failure));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="page">
      <PageHeader
        title={t("browser.title")}
        actions={
          <>
            <button
              type="button"
              className="kb-action"
              onClick={() => {
                setNotice(null);
                void loadRoot(true);
              }}
              disabled={busy || !kbId}
            >
              刷新
            </button>
            <button
              type="button"
              className="kb-action"
              onClick={() => void manualRefresh()}
              disabled={busy || !kbId}
            >
              手动更新
            </button>
          </>
        }
      />
      {error ? (
        <p className="kb-alert" role="alert">
          [{error.code}] {error.message}
        </p>
      ) : null}
      {notice ? (
        <p className="kb-notice" role="status">
          {notice}
        </p>
      ) : null}
      {!kbId ? (
        <EmptyState title="尚未打开知识库" hint="请先在“知识库”页打开一个知识库。" />
      ) : loading ? (
        <p className="muted">加载目录中…</p>
      ) : items.length === 0 ? (
        <EmptyState title="目录为空" hint="可在“知识库”页建库或点击“手动更新”扫描已有文件。" />
      ) : (
        <ul className="kb-tree">
          {items.map((node) => (
            <TreeItem key={node.file_id} kbId={kbId} node={node} depth={0} />
          ))}
        </ul>
      )}
    </section>
  );
}

function TreeItem({ kbId, node, depth }: { kbId: string; node: FileNode; depth: number }) {
  const [expanded, setExpanded] = useState(false);
  const [children, setChildren] = useState<FileNode[] | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [preview, setPreview] = useState<TextPreview | null>(null);

  async function toggle() {
    if (!node.is_dir) {
      return;
    }
    setError(null);
    if (expanded) {
      setExpanded(false);
      return;
    }
    setExpanded(true);
    if (children !== null) {
      return;
    }
    setLoading(true);
    try {
      const page = await commands.fs_list_children({
        kb_id: kbId,
        rel_dir: node.rel_path,
        offset: 0,
        limit: 200,
      });
      setChildren(page.items);
    } catch (failure) {
      setError(toAppError(failure).message);
    } finally {
      setLoading(false);
    }
  }

  async function openFile() {
    if (node.is_dir) {
      await toggle();
      return;
    }
    setError(null);
    try {
      const result = await commands.fs_read_text({
        kb_id: kbId,
        rel_path: node.rel_path,
        max_bytes: 512 * 1024,
      });
      setPreview(result);
    } catch (failure) {
      setError(toAppError(failure).message);
    }
  }

  return (
    <li>
      <div className="kb-tree__row" style={{ paddingLeft: depth * 18 }}>
        <button
          type="button"
          className="kb-tree__toggle"
          onClick={() => void toggle()}
          aria-label={node.is_dir ? (expanded ? "折叠目录" : "展开目录") : "文件"}
          disabled={!node.is_dir}
        >
          {node.is_dir ? (expanded ? "▾" : "▸") : "📄"}
        </button>
        <button type="button" className="kb-tree__name" onClick={() => void openFile()}>
          {node.name}
        </button>
        {node.is_dir ? (
          <span className="kb-tree__meta">目录</span>
        ) : (
          <span className="kb-tree__meta">
            {node.size} B · {node.index_status}
          </span>
        )}
        {loading ? <span className="kb-tree__meta">加载中…</span> : null}
        {error ? <span className="kb-tree__error">{error}</span> : null}
      </div>
      {expanded && children ? (
        <ul className="kb-tree kb-tree--nested">
          {children.map((child) => (
            <TreeItem key={child.file_id} kbId={kbId} node={child} depth={depth + 1} />
          ))}
        </ul>
      ) : null}
      {preview ? (
        <TextPreviewModal
          relPath={node.rel_path}
          preview={preview}
          onClose={() => setPreview(null)}
        />
      ) : null}
    </li>
  );
}
