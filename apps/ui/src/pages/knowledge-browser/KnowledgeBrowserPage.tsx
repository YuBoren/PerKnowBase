import { open } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useState } from "react";
import type { DragEvent as ReactDragEvent } from "react";

import { EmptyState } from "../../components/EmptyState";
import { PageHeader } from "../../components/PageHeader";
import { TextPreviewModal } from "../../components/TextPreviewModal";
import { UnsupportedPreviewModal } from "../../components/UnsupportedPreviewModal";
import { toAppError } from "../../lib/errors";
import { isTextPreviewable } from "../../lib/format/file-kind";
import { useAppStore } from "../../lib/store/app-store";
import { commands } from "../../lib/tauri-api";
import type { AppError, FileNode, TextPreview } from "../../lib/tauri-api";
import { waitForSyncIdle } from "../../features/sync/wait-for-sync";
import { t } from "../../locales/zh-CN";

const DRAG_MIME = "application/x-perknow-node";

/** 相对路径的父目录；根目录返回空串。 */
function parentOf(relPath: string): string {
  const index = relPath.lastIndexOf("/");
  return index < 0 ? "" : relPath.slice(0, index);
}

/** 知识依据浏览页：目录树、图标操作、拖拽移动、内置预览与手动刷新。 */
export function KnowledgeBrowserPage() {
  const kbId = useAppStore((state) => state.kbId);
  const [items, setItems] = useState<FileNode[]>([]);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [revision, setRevision] = useState(0);
  const [dragActive, setDragActive] = useState(false);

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
        setRevision((value) => value + 1);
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

  /** 统一“刷新”：对账全库（手动同步 + 重建受影响索引）并刷新目录树。 */
  const refreshAll = useCallback(async () => {
    if (!kbId) {
      return;
    }
    setBusy(true);
    setError(null);
    setNotice("正在刷新：扫描文件变化并更新索引…");
    try {
      try {
        await commands.sync_trigger({ kb_id: kbId, scope: { kind: "all" } });
      } catch (failure) {
        // W6：打开库的自动对账（watch 同步）可能仍在跑 → 复用它：等待完成再刷新，不当作错误。
        if (toAppError(failure).code !== "SYNC_IN_PROGRESS") {
          throw failure;
        }
        setNotice("已有同步任务在运行，正在等待它完成…");
      }
      const final = await waitForSyncIdle(kbId);
      await loadRoot();
      setNotice(
        final.last_error
          ? `刷新结束（有错误：${final.last_error}）。`
          : `刷新完成（${new Date().toLocaleTimeString()}）：文件变化已同步，未变化的文件已跳过。`,
      );
      setRevision((value) => value + 1);
    } catch (failure) {
      setError(toAppError(failure));
      setNotice(null);
    } finally {
      setBusy(false);
    }
  }, [kbId, loadRoot]);

  async function revealKbRoot() {
    if (!kbId) {
      return;
    }
    setError(null);
    try {
      await commands.fs_reveal({ kb_id: kbId, rel_paths: [""] });
      setNotice("已在资源管理器中打开知识库文件位置。");
    } catch (failure) {
      setError(toAppError(failure));
    }
  }

  const importFiles = useCallback(
    async (targetRelDir: string) => {
      if (!kbId) {
        return;
      }
      try {
        const selected = await open({
          multiple: true,
          directory: false,
          title: "选择要导入的文件",
        });
        const paths = Array.isArray(selected) ? selected : selected ? [selected] : [];
        if (paths.length === 0) {
          return;
        }
        setBusy(true);
        setError(null);
        setNotice(`正在导入 ${paths.length} 个文件到 ${targetRelDir || "根目录"}…`);
        const result = await commands.fs_add_files({
          kb_id: kbId,
          target_rel_dir: targetRelDir,
          source_paths: paths,
        });
        await waitForSyncIdle(kbId);
        await loadRoot();
        setNotice(
          `导入完成：新增 ${result.added}，跳过同内容 ${result.skipped}，失败 ${result.failed.length}。` +
            (result.failed[0] ? ` 原因：${result.failed[0].message}` : ""),
        );
      } catch (failure) {
        setError(toAppError(failure));
        setNotice(null);
      } finally {
        setBusy(false);
      }
    },
    [kbId, loadRoot],
  );

  const importFolder = useCallback(
    async (targetRelDir: string) => {
      if (!kbId) {
        return;
      }
      try {
        const selected = await open({
          multiple: false,
          directory: true,
          title: "选择要导入的文件夹",
        });
        if (typeof selected !== "string" || !selected) {
          return;
        }
        setBusy(true);
        setError(null);
        setNotice(`正在导入文件夹到 ${targetRelDir || "根目录"}…`);
        const result = await commands.fs_add_folder({
          kb_id: kbId,
          target_rel_dir: targetRelDir,
          source_path: selected,
        });
        await waitForSyncIdle(kbId);
        await loadRoot();
        setNotice(
          `导入完成：新增 ${result.added}，跳过同内容 ${result.skipped}，失败 ${result.failed.length}。` +
            (result.failed[0] ? ` 原因：${result.failed[0].message}` : ""),
        );
      } catch (failure) {
        setError(toAppError(failure));
        setNotice(null);
      } finally {
        setBusy(false);
      }
    },
    [kbId, loadRoot],
  );

  const removeEntry = useCallback(
    async (relPath: string, label: string, isDir: boolean) => {
      if (!kbId) {
        return;
      }
      if (!window.confirm(`删除${isDir ? "文件夹" : "文件"}「${label}」？库内副本与索引会一并移除。`)) {
        return;
      }
      setBusy(true);
      setError(null);
      try {
        const result = await commands.fs_remove({ kb_id: kbId, rel_paths: [relPath] });
        if (result.removed === 0) {
          setError(toAppError(result.failed[0]?.message ?? "删除失败"));
          return;
        }
        await waitForSyncIdle(kbId);
        await loadRoot();
        setNotice(`已删除：${label}。`);
      } catch (failure) {
        setError(toAppError(failure));
      } finally {
        setBusy(false);
      }
    },
    [kbId, loadRoot],
  );

  const revealEntry = useCallback(
    async (relPath: string) => {
      if (!kbId) {
        return;
      }
      try {
        await commands.fs_reveal({ kb_id: kbId, rel_paths: [relPath] });
        setNotice(`已在资源管理器中定位：${relPath}`);
      } catch (failure) {
        setError(toAppError(failure));
      }
    },
    [kbId],
  );

  const refreshFolder = useCallback(
    async (relDir: string, label: string) => {
      if (!kbId) {
        return;
      }
      setBusy(true);
      setError(null);
      setNotice(`正在刷新文件夹「${label}」内的所有文件…`);
      try {
        await commands.fs_refresh({ kb_id: kbId, rel_dir: relDir });
        const status = await waitForSyncIdle(kbId);
        await loadRoot();
        setNotice(
          status.last_error
            ? `文件夹「${label}」刷新结束（有错误：${status.last_error}）。`
            : `文件夹「${label}」刷新完成（${new Date().toLocaleTimeString()}）。`,
        );
      } catch (failure) {
        setError(toAppError(failure));
        setNotice(null);
      } finally {
        setBusy(false);
      }
    },
    [kbId, loadRoot],
  );

  const moveEntry = useCallback(
    async (from: string, toParent: string) => {
      if (!kbId) {
        return;
      }
      if (parentOf(from) === toParent) {
        setNotice(`「${from}」已在目标目录中，无需移动。`);
        return;
      }
      setError(null);
      try {
        const result = await commands.fs_move({
          kb_id: kbId,
          ops: [{ from, to_parent: toParent }],
        });
        if (result.moved === 0) {
          setError(toAppError(result.failed[0]?.message ?? "移动失败"));
          return;
        }
        await waitForSyncIdle(kbId);
        await loadRoot();
        setNotice(`已移动到 ${toParent || "根目录"}：${from}`);
      } catch (failure) {
        setError(toAppError(failure));
      }
    },
    [kbId, loadRoot],
  );

  // 拖到目录树之外（页面空白/边缘）也移动到根目录。
  useEffect(() => {
    if (!dragActive || !kbId) {
      return;
    }
    const handleOver = (event: globalThis.DragEvent) => {
      if (event.dataTransfer?.types.includes(DRAG_MIME)) {
        event.preventDefault();
        event.dataTransfer.dropEffect = "move";
      }
    };
    const handleDrop = (event: globalThis.DragEvent) => {
      if (event.defaultPrevented) {
        return;
      }
      const from = event.dataTransfer?.getData(DRAG_MIME);
      if (!from) {
        return;
      }
      event.preventDefault();
      setDragActive(false);
      void moveEntry(from, "");
    };
    window.addEventListener("dragover", handleOver);
    window.addEventListener("drop", handleDrop);
    return () => {
      window.removeEventListener("dragover", handleOver);
      window.removeEventListener("drop", handleDrop);
    };
  }, [dragActive, kbId, moveEntry]);

  return (
    <section
      className="page"
      onDragOver={(event) => {
        if (event.dataTransfer.types.includes(DRAG_MIME)) {
          event.preventDefault();
          event.dataTransfer.dropEffect = "move";
        }
      }}
      onDrop={(event) => {
        event.preventDefault();
        event.stopPropagation();
        setDragActive(false);
        const from = event.dataTransfer.getData(DRAG_MIME);
        if (from) {
          void moveEntry(from, "");
        }
      }}
    >
      <PageHeader
        title={t("browser.title")}
        actions={
          <>
            <button type="button" className="kb-action" onClick={() => void revealKbRoot()} disabled={!kbId}>
              打开知识库位置
            </button>
            <button type="button" className="kb-action" onClick={() => void importFiles("")} disabled={busy || !kbId}>
              导入文件
            </button>
            <button type="button" className="kb-action" onClick={() => void importFolder("")} disabled={busy || !kbId}>
              导入文件夹
            </button>
            <button type="button" className="kb-action" onClick={() => void refreshAll()} disabled={busy || !kbId}>
              刷新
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
        <EmptyState title="目录为空" hint="点击顶部“导入文件/导入文件夹”，或到“知识库”页刷新。" />
      ) : (
        <div className="kb-tree">
          <ul className="kb-tree">
            {items.map((node) => (
              <TreeItem
                key={`${node.file_id}-${revision}`}
                kbId={kbId}
                node={node}
                depth={0}
                onChanged={() => void loadRoot()}
                onImportFiles={importFiles}
                onImportFolder={importFolder}
                onRemove={removeEntry}
                onReveal={revealEntry}
                onRefreshFolder={refreshFolder}
                onMove={moveEntry}
                onDragStateChange={setDragActive}
              />
            ))}
          </ul>
          <p className="muted kb-tree__hint">
            提示：拖到文件夹 → 移入该文件夹；拖到文件 → 移到该文件的同级目录；拖到目录树外空白处 → 移到根目录。
          </p>
        </div>
      )}
    </section>
  );
}

type TreeActions = {
  onChanged: () => void;
  onImportFiles: (target: string) => void;
  onImportFolder: (target: string) => void;
  onRemove: (relPath: string, label: string, isDir: boolean) => void;
  onReveal: (relPath: string) => void;
  onRefreshFolder: (relDir: string, label: string) => void;
  onMove: (from: string, toParent: string) => void;
  onDragStateChange: (active: boolean) => void;
};

function TreeItem({
  kbId,
  node,
  depth,
  ...actions
}: { kbId: string; node: FileNode; depth: number } & TreeActions) {
  const [expanded, setExpanded] = useState(false);
  const [children, setChildren] = useState<FileNode[] | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [preview, setPreview] = useState<TextPreview | null>(null);
  const [unsupported, setUnsupported] = useState(false);
  const [dropActive, setDropActive] = useState(false);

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
    if (!isTextPreviewable(node.kind)) {
      setUnsupported(true);
      return;
    }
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

  async function forcePreview() {
    setUnsupported(false);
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

  function onDragStart(event: ReactDragEvent) {
    event.dataTransfer.setData(DRAG_MIME, node.rel_path);
    event.dataTransfer.effectAllowed = "move";
    actions.onDragStateChange(true);
  }

  function onDragEnd() {
    setDropActive(false);
    actions.onDragStateChange(false);
  }

  function onDrop(event: ReactDragEvent) {
    event.preventDefault();
    event.stopPropagation();
    setDropActive(false);
    actions.onDragStateChange(false);
    const from = event.dataTransfer.getData(DRAG_MIME);
    if (!from || from === node.rel_path) {
      return;
    }
    // 拖到文件夹 → 移入该文件夹；拖到文件 → 移到该文件的同级目录（其父目录）。
    const targetParent = node.is_dir ? node.rel_path : parentOf(node.rel_path);
    actions.onMove(from, targetParent);
  }

  return (
    <li>
      <div
        className={dropActive ? "kb-tree__row kb-tree__row--drop" : "kb-tree__row"}
        style={{ paddingLeft: depth * 18 }}
        draggable
        onDragStart={onDragStart}
        onDragEnd={onDragEnd}
        onDragOver={(event) => {
          if (event.dataTransfer.types.includes(DRAG_MIME)) {
            event.preventDefault();
            event.dataTransfer.dropEffect = "move";
            setDropActive(true);
          }
        }}
        onDragLeave={() => setDropActive(false)}
        onDrop={onDrop}
      >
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
          <>
            <span className="kb-tree__meta">目录</span>
            <span className="kb-tree__actions">
              <button
                type="button"
                className="kb-tree__icon"
                title="导入文件到该文件夹"
                aria-label="导入文件到该文件夹"
                disabled={loading}
                onClick={() => actions.onImportFiles(node.rel_path)}
              >
                ＋📄
              </button>
              <button
                type="button"
                className="kb-tree__icon"
                title="导入文件夹到该文件夹"
                aria-label="导入文件夹到该文件夹"
                disabled={loading}
                onClick={() => actions.onImportFolder(node.rel_path)}
              >
                ＋📁
              </button>
              <button
                type="button"
                className="kb-tree__icon"
                title="删除文件夹"
                aria-label="删除文件夹"
                onClick={() => actions.onRemove(node.rel_path, node.name, true)}
              >
                🗑
              </button>
              <button
                type="button"
                className="kb-tree__icon"
                title="打开文件夹所在位置"
                aria-label="打开文件夹所在位置"
                onClick={() => actions.onReveal(node.rel_path)}
              >
                📂
              </button>
              <button
                type="button"
                className="kb-tree__icon"
                title="刷新该文件夹内的所有文件"
                aria-label="刷新该文件夹内的所有文件"
                disabled={loading}
                onClick={() => actions.onRefreshFolder(node.rel_path, node.name)}
              >
                ⟳
              </button>
            </span>
          </>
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
            <TreeItem key={child.file_id} kbId={kbId} node={child} depth={depth + 1} {...actions} />
          ))}
        </ul>
      ) : null}
      {preview ? (
        <TextPreviewModal
          relPath={node.rel_path}
          preview={preview}
          onClose={() => setPreview(null)}
          onChanged={actions.onChanged}
        />
      ) : null}
      {unsupported ? (
        <UnsupportedPreviewModal
          relPath={node.rel_path}
          kind={node.kind}
          onForce={() => void forcePreview()}
          onClose={() => setUnsupported(false)}
          onChanged={actions.onChanged}
        />
      ) : null}
    </li>
  );
}
