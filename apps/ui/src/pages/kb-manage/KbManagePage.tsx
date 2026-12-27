import type { FormEvent } from "react";
import { useCallback, useEffect, useRef, useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";

import { EmptyState } from "../../components/EmptyState";
import { PageHeader } from "../../components/PageHeader";
import { commands } from "../../lib/tauri-api";
import type { AppError, KbOpDoneEvent, KbOpProgressEvent, KbSummary } from "../../lib/tauri-api";
import { errorText, toAppError } from "../../lib/errors";
import { useKbOpDone } from "../../features/kb-events/use-kb-op-done";
import { useKbOpProgress } from "../../features/kb-events/use-kb-op-progress";
import { waitForSyncIdle } from "../../features/sync/wait-for-sync";
import { useAppStore } from "../../lib/store/app-store";
import { t } from "../../locales/zh-CN";

/**
 * 知识库管理页（owner：A）。
 *
 * W1：列表 / 从目录建库 / 打开切换 / 删除。命令全部经 `lib/tauri-api`（BAN-08）。
 * 建库是后台长任务（契约 §3.1）：`kb_create` 立即返回句柄，注册表行在复制完成后才出现；
 * 这里用短轮询兜底，等 D 的事件 hook（`features/` 下的订阅点）就绪后改为 `kb://op-done` 驱动。
 * 页面文案暂内置（W1 页面私有）；迁到 `locales/zh-CN.ts` 由 D 统一。
 */
const TEXT = {
  refresh: "刷新",
  manualSync: "手动更新",
  namePlaceholder: "知识库名称",
  sourcePlaceholder: "源目录绝对路径（会完整复制，不修改源文件）",
  create: "从目录建库",
  createBusy: "建库中…",
  exportAction: "导出",
  importAction: "导入知识库（ZIP）",
  mergeAction: "融合知识库",
  loading: "加载中…",
  emptyTitle: "还没有知识库",
  emptyHint: "填名称与源目录后点“从目录建库”。",
  open: "打开/切换",
  remove: "删除",
  current: "当前",
  needsInput: "请填写名称与源目录。",
  refreshNote: "复制完成后列表会自动刷新。",
  deleteConfirm: "删除知识库「{name}」？副本目录会被移除，此操作不可撤销。",
} as const;

const OP_LABEL: Record<string, string> = {
  kb_create: "建库",
  kb_import: "导入",
  kb_export: "导出",
  kb_delete: "删除",
};

const STATUS_LABEL: Record<string, string> = {
  creating: "创建中",
  ready: "可用",
  busy: "忙碌",
  missing: "目录缺失",
  corrupted: "已损坏",
};

/** 每 500ms 拉一次列表，直到条件满足或 10s 超时（W1 的临时轮询）。 */
async function pollList(predicate: (items: KbSummary[]) => boolean): Promise<KbSummary[]> {
  let items: KbSummary[] = [];
  for (let attempt = 0; attempt < 20; attempt += 1) {
    await new Promise<void>((resolve) => window.setTimeout(resolve, 500));
    items = await commands.kb_list();
    if (predicate(items)) {
      break;
    }
  }
  return items;
}

export function KbManagePage() {
  const [items, setItems] = useState<KbSummary[]>([]);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  // W6 修复：建库按钮的禁用必须持续到 `kb://op-done`（而不是 list 轮询 10s 超时后自动解除）。
  // creatingOpId 非空期间表单与列表操作保持锁定；另用 ref 防止状态更新前的双击重复提交。
  const [creatingOpId, setCreatingOpId] = useState<string | null>(null);
  const submitLockRef = useRef(false);
  const doneCreateOps = useRef<Set<string>>(new Set());
  const locked = busy || creatingOpId !== null;
  // W6 验收补：导入/导出/融合入口（kb_export / kb_import / kb_merge 之前只有后端命令没有 UI）。
  const [mergeSource, setMergeSource] = useState("");
  const [mergeTarget, setMergeTarget] = useState("");
  const [mergeDir, setMergeDir] = useState("merged");
  const [mergeMode, setMergeMode] = useState<"copy" | "move">("copy");
  const [mergeConflict, setMergeConflict] = useState<"skip" | "overwrite" | "rename">("rename");
  const [error, setError] = useState<AppError | null>(null);
  const [retry, setRetry] = useState<(() => void) | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [progress, setProgress] = useState<KbOpProgressEvent | null>(null);
  const [name, setName] = useState("");
  const [sourceDir, setSourceDir] = useState("");
  const currentKbId = useAppStore((state) => state.kbId);
  const setKbId = useAppStore((state) => state.setKbId);

  const refresh = useCallback(async (announce = false) => {
    try {
      const list = await commands.kb_list();
      setItems(list);
      setError(null);
      setRetry(null);
      if (announce) {
        setNotice(`列表已刷新：共 ${list.length} 个知识库（${new Date().toLocaleTimeString()}）`);
      }
    } catch (failure) {
      setError(failure as AppError);
      setRetry(() => () => void refresh());
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const handleProgress = useCallback((event: KbOpProgressEvent) => {
    setProgress(event);
  }, []);
  useKbOpProgress(handleProgress);

  const handleOpDone = useCallback(
    (event: KbOpDoneEvent) => {
      setProgress(null);
      if (event.kind === "kb_create") {
        // 建库终态（成功/部分失败/失败/取消）都会到这里：解除表单锁定。
        doneCreateOps.current.add(event.op_id);
        setCreatingOpId(null);
      }
      if (event.status === "failed") {
        setError(event.error);
        setNotice(null);
        return;
      }
      if (event.status === "partial_failed") {
        setNotice("建库完成，但部分文件解析/索引失败；列表已刷新，可稍后重试该目录。");
        void refresh();
        return;
      }
      if (event.status === "succeeded") {
        if (event.kind === "kb_export") {
          setNotice("导出完成：ZIP 已写入所选路径（含副本、元数据、索引快照与 manifest）。");
        } else if (event.kind === "kb_import") {
          setNotice("导入完成：新知识库已出现在列表。");
        } else if (event.kind === "kb_merge") {
          setNotice("融合完成：目标库已更新，列表已刷新。");
        }
        void refresh();
      }
    },
    [refresh],
  );
  useKbOpDone(handleOpDone);

  const runCreate = useCallback(async (kbName: string, kbSource: string) => {
    if (submitLockRef.current) {
      return;
    }
    submitLockRef.current = true;
    setBusy(true);
    setError(null);
    setNotice(null);
    setRetry(null);
    try {
      const handle = await commands.kb_create({
        name: kbName,
        source_dir: kbSource,
        options: null,
      });
      setName("");
      setSourceDir("");
      setNotice(`建库已开始（${handle.op_id}）。${TEXT.refreshNote}`);
      setCreatingOpId(handle.op_id);
      // op-done 可能先于本次状态更新到达：用已完成集合避免永远锁定。
      if (doneCreateOps.current.has(handle.op_id)) {
        setCreatingOpId(null);
      }
      setItems(await pollList((list) => list.some((item) => item.kb_id === handle.kb_id)));
    } catch (failure) {
      setError(failure as AppError);
      setRetry(() => () => void runCreate(kbName, kbSource));
    } finally {
      submitLockRef.current = false;
      setBusy(false);
    }
  }, []);

  async function handleCreate(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (locked) {
      return;
    }
    const trimmedName = name.trim();
    const trimmedSource = sourceDir.trim();
    if (!trimmedName || !trimmedSource) {
      setNotice(TEXT.needsInput);
      return;
    }
    await runCreate(trimmedName, trimmedSource);
  }

  const runOpen = useCallback(
    async (item: KbSummary) => {
      setBusy(true);
      setError(null);
      setNotice(null);
      setRetry(null);
      try {
        const kb = await commands.kb_switch({ kb_id: item.kb_id });
        setKbId(kb.kb_id);
        setNotice(`已打开：${kb.name}`);
        await refresh();
      } catch (failure) {
        setError(failure as AppError);
        setRetry(() => () => void runOpen(item));
      } finally {
        setBusy(false);
      }
    },
    [refresh, setKbId],
  );

  async function handleOpen(item: KbSummary) {
    await runOpen(item);
  }

  const runDelete = useCallback(
    async (item: KbSummary) => {
      setBusy(true);
      setError(null);
      setNotice(null);
      setRetry(null);
      try {
        await commands.kb_delete({ kb_id: item.kb_id });
        if (currentKbId === item.kb_id) {
          setKbId(null);
        }
        setNotice(`删除已开始：${item.name}`);
        setItems(await pollList((list) => !list.some((entry) => entry.kb_id === item.kb_id)));
      } catch (failure) {
        setError(failure as AppError);
        setRetry(() => () => void runDelete(item));
      } finally {
        setBusy(false);
      }
    },
    [currentKbId, setKbId],
  );

  async function handleDelete(item: KbSummary) {
    if (!window.confirm(TEXT.deleteConfirm.replace("{name}", item.name))) {
      return;
    }
    await runDelete(item);
  }

  async function chooseSourceDir() {
    try {
      const selected = await open({ directory: true, multiple: false, title: "选择知识库源目录" });
      if (typeof selected === "string" && selected) {
        setSourceDir(selected);
      }
    } catch {
      // 取消或对话框不可用时保留当前输入。
    }
  }

  const runManualSync = useCallback(async () => {
    if (!currentKbId) {
      setNotice("请先打开一个知识库，再执行手动更新。");
      return;
    }
    setBusy(true);
    setError(null);
    setRetry(null);
    setNotice("刷新中：正在同步当前知识库的文件变化并更新索引…");
    try {
      let taskId: string | null = null;
      try {
        const task = await commands.sync_trigger({ kb_id: currentKbId, scope: { kind: "all" } });
        taskId = task.task_id;
      } catch (failure) {
        // W6：已有同步任务（如打开库的自动对账）在跑 → 等它完成再刷新，不当作错误。
        if (toAppError(failure).code !== "SYNC_IN_PROGRESS") {
          throw failure;
        }
        setNotice("已有同步任务在运行，等待它完成…");
      }
      const status = await waitForSyncIdle(currentKbId);
      await refresh();
      if (status.last_error) {
        setNotice(`刷新结束（有错误：${status.last_error}）。${taskId ? `任务 ${taskId}` : ""}`);
        setRetry(() => () => void runManualSync());
      } else {
        setNotice(`刷新完成（${new Date().toLocaleTimeString()}）：列表与索引已更新，未变化的文件已跳过。`);
      }
    } catch (failure) {
      setError(failure as AppError);
      setRetry(() => () => void runManualSync());
    } finally {
      setBusy(false);
    }
  }, [currentKbId, refresh]);


  /** W6 验收补：导出当前/指定知识库为 ZIP（kb_export 导出“当前打开”的库，非当前库先切换）。 */
  async function handleExport(item: KbSummary) {
    if (locked) {
      return;
    }
    let picked: string | null = null;
    try {
      const chosen = await save({
        title: "导出知识库为 ZIP",
        defaultPath: `${item.name || "PerKnowBase"}.zip`,
        filters: [{ name: "ZIP 压缩包", extensions: ["zip"] }],
      });
      picked = typeof chosen === "string" ? chosen : null;
    } catch (failure) {
      // W6：之前 capabilities 缺 dialog:allow-save，save 抛错未捕获 → 点“导出”毫无反应。
      setError(toAppError(failure));
      return;
    }
    if (!picked) {
      return;
    }
    setBusy(true);
    setError(null);
    setNotice(null);
    setRetry(null);
    try {
      if (item.kb_id !== currentKbId) {
        await commands.kb_switch({ kb_id: item.kb_id });
        setKbId(item.kb_id);
      }
      const handle = await commands.kb_export({
        zip_path: picked,
        include_cache: false,
        include_index: true,
      });
      setNotice(`导出已开始（${item.name}）→ ${picked}。完成前请稍候（${handle.op_id}）。`);
    } catch (failure) {
      setError(failure as AppError);
    } finally {
      setBusy(false);
    }
  }

  /** W6 验收补：选择导出的 ZIP，导入为新知识库。 */
  async function handleImport() {
    if (locked) {
      return;
    }
    let picked: string | null = null;
    try {
      const chosen = await open({
        multiple: false,
        directory: false,
        title: "选择要导入的知识库 ZIP",
        filters: [{ name: "ZIP 压缩包", extensions: ["zip"] }],
      });
      picked = typeof chosen === "string" ? chosen : null;
    } catch (failure) {
      setError(toAppError(failure));
      return;
    }
    if (!picked) {
      return;
    }
    setBusy(true);
    setError(null);
    setNotice(null);
    setRetry(null);
    try {
      const handle = await commands.kb_import({
        zip_path: picked,
        target_name: null,
        target_storage_root: null,
      });
      setNotice(`导入已开始（${handle.op_id}）。完成后列表会自动刷新。`);
    } catch (failure) {
      setError(failure as AppError);
    } finally {
      setBusy(false);
    }
  }

  /** W6 验收补：把源库内容融合到目标库的指定目录（copy/move + 冲突策略）。 */
  async function handleMerge() {
    if (locked) {
      return;
    }
    if (!mergeSource || !mergeTarget) {
      setNotice("请选择源知识库与目标知识库。");
      return;
    }
    if (mergeSource === mergeTarget) {
      setNotice("源知识库与目标知识库不能是同一个。");
      return;
    }
    if (mergeMode === "move" && !window.confirm("移动模式融合成功后会自动删除源知识库，确定继续？")) {
      return;
    }
    setBusy(true);
    setError(null);
    setNotice(null);
    setRetry(null);
    try {
      const handle = await commands.kb_merge({
        source_kb_id: mergeSource,
        target_kb_id: mergeTarget,
        target_rel_dir: mergeDir.trim(),
        mode: mergeMode,
        conflict: mergeConflict,
      });
      const sourceName = items.find((entry) => entry.kb_id === mergeSource)?.name ?? mergeSource;
      const targetName = items.find((entry) => entry.kb_id === mergeTarget)?.name ?? mergeTarget;
      setNotice(
        `融合已开始：${sourceName} → ${targetName}${mergeDir.trim() ? `/${mergeDir.trim()}` : "（根目录）"}（${mergeMode}，冲突：${mergeConflict}；${handle.op_id}）。`,
      );
    } catch (failure) {
      setError(failure as AppError);
    } finally {
      setBusy(false);
    }
  }

  const handleRefresh = useCallback(() => {
    if (currentKbId) {
      void runManualSync();
    } else {
      void refresh(true);
    }
  }, [currentKbId, refresh, runManualSync]);

  return (
    <section className="page">
      <PageHeader
        title={t("kbManage.title")}
        actions={
          <button
            type="button"
            className="kb-action"
            onClick={handleRefresh}
            disabled={locked}
            title={currentKbId ? "刷新列表并同步当前知识库的文件变化" : "刷新知识库列表"}
          >
            {TEXT.refresh}
          </button>
        }
      />

      {error ? (
        <div className="kb-alert" role="alert">
          <span>{errorText(error)}</span>
          <span style={{ opacity: 0.7, marginLeft: 8 }}>[{error.code}]</span>
          {error.retryable && retry ? (
            <button type="button" className="kb-action" onClick={retry} disabled={locked}>
              {t("common.retry")}
            </button>
          ) : null}
        </div>
      ) : null}
      {progress ? (
        <p className="kb-notice" role="status">
          {OP_LABEL[progress.kind] ?? progress.kind} · {progress.phase}
          {progress.total > 0 ? ` ${progress.done}/${progress.total}` : ""}
        </p>
      ) : null}
      {notice ? (
        <p className="kb-notice" role="status">
          {notice}
        </p>
      ) : null}

      <form className="kb-form" onSubmit={(event) => void handleCreate(event)}>
        <input
          className="kb-form__input"
          value={name}
          onChange={(event) => setName(event.target.value)}
          placeholder={TEXT.namePlaceholder}
          aria-label={TEXT.namePlaceholder}
          disabled={locked}
        />
        <input
          className="kb-form__input kb-form__input--wide"
          value={sourceDir}
          onChange={(event) => setSourceDir(event.target.value)}
          placeholder="选择或输入源目录（会完整复制，不修改源文件）"
          aria-label={TEXT.sourcePlaceholder}
          disabled={locked}
        />
        <button type="button" className="kb-action" onClick={() => void chooseSourceDir()} disabled={locked}>
          选择目录
        </button>
        <button type="submit" className="kb-form__submit" disabled={locked}>
          {creatingOpId ? TEXT.createBusy : TEXT.create}
        </button>
      </form>

      <section className="kb-transfer" aria-label="导入、导出与融合" style={{ margin: "12px 0" }}>
        <div className="kb-transfer__row" style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap", marginBottom: 8 }}>
          <button type="button" className="kb-action" onClick={() => void handleImport()} disabled={locked}>
            {TEXT.importAction}
          </button>
          <span className="muted">从导出的 ZIP 包恢复为新知识库（含副本、元数据与索引快照）</span>
        </div>
        <div className="kb-transfer__row" style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
          <label>
            源库
            <select value={mergeSource} onChange={(event) => setMergeSource(event.target.value)} disabled={locked} aria-label="融合源知识库">
              <option value="">请选择</option>
              {items.filter((entry) => entry.status !== "missing").map((entry) => (
                <option key={entry.kb_id} value={entry.kb_id}>{entry.name}</option>
              ))}
            </select>
          </label>
          <label>
            目标库
            <select value={mergeTarget} onChange={(event) => setMergeTarget(event.target.value)} disabled={locked} aria-label="融合目标知识库">
              <option value="">请选择</option>
              {items.filter((entry) => entry.status !== "missing").map((entry) => (
                <option key={entry.kb_id} value={entry.kb_id}>{entry.name}</option>
              ))}
            </select>
          </label>
          <label>
            目标目录
            <input
              className="kb-form__input"
              value={mergeDir}
              onChange={(event) => setMergeDir(event.target.value)}
              placeholder="merged（目标库内相对目录）"
              aria-label="融合目标目录"
              disabled={locked}
            />
          </label>
          <label>
            模式
            <select value={mergeMode} onChange={(event) => setMergeMode(event.target.value as "copy" | "move")} disabled={locked} aria-label="融合模式">
              <option value="copy">复制</option>
              <option value="move">移动（完成后删除源库）</option>
            </select>
          </label>
          <label>
            冲突
            <select value={mergeConflict} onChange={(event) => setMergeConflict(event.target.value as "skip" | "overwrite" | "rename")} disabled={locked} aria-label="融合冲突策略">
              <option value="rename">重命名</option>
              <option value="skip">跳过</option>
              <option value="overwrite">覆盖</option>
            </select>
          </label>
          <button type="button" className="kb-action" onClick={() => void handleMerge()} disabled={locked || items.length < 2}>
            {TEXT.mergeAction}
          </button>
        </div>
      </section>

      {loading ? (
        <p className="muted">{TEXT.loading}</p>
      ) : items.length === 0 ? (
        <EmptyState title={TEXT.emptyTitle} hint={TEXT.emptyHint} />
      ) : (
        <ul className="kb-list">
          {items.map((item) => (
            <li key={item.kb_id} className="kb-item">
              <div className="kb-item__main">
                <p className="kb-item__title">
                  <strong>{item.name}</strong>
                  <span className="kb-item__status">{STATUS_LABEL[item.status] ?? item.status}</span>
                  {item.kb_id === currentKbId ? (
                    <span className="kb-item__current">{TEXT.current}</span>
                  ) : null}
                </p>
                <p className="kb-item__meta">{item.root_dir}</p>
                <p className="kb-item__meta">
                  文件 {item.stats.files} · 块 {item.stats.chunks} · 向量 {item.stats.vectors} · 应用{" "}
                  {item.app_version}（schema {item.schema_version}）
                </p>
              </div>
              <div className="kb-item__actions">
                <button
                  type="button"
                  className="kb-action"
                  onClick={() => void handleExport(item)}
                  disabled={busy || item.status === "missing"}
                  title="导出为 ZIP（含副本、元数据、索引快照、manifest）"
                >
                  {TEXT.exportAction}
                </button>
                <button
                  type="button"
                  className="kb-action"
                  onClick={() => void handleOpen(item)}
                  disabled={busy || item.status === "missing"}
                >
                  {TEXT.open}
                </button>
                <button
                  type="button"
                  className="kb-action kb-action--danger"
                  onClick={() => void handleDelete(item)}
                  disabled={locked}
                >
                  {TEXT.remove}
                </button>
              </div>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
