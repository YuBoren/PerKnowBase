import type { Page } from "@playwright/test";

import type { MockFixtures } from "./fixtures";

/**
 * Tauri IPC mock（owner：D，BAN-08 允许的 mock 覆盖路径）。
 *
 * 在页面脚本加载前注入 `window.__TAURI_INTERNALS__` 与
 * `window.__TAURI_EVENT_PLUGIN_INTERNALS__`，让 `@tauri-apps/api` 的 `invoke` / `listen`
 * 在纯浏览器（vite preview）下可用。命令路由到状态化 handler（kb_list/kb_create 等
 * 有内存状态），事件走内存总线，测试可经 `window.__PERKNOW_E2E__` 触发事件与断言调用。
 *
 * 注入方式：`page.addInitScript(tauriMockInit, fixtures)` —— Playwright 会序列化函数与
 * 数据，因此本函数必须自包含（不引用模块作用域），fixtures 必须是 JSON 可序列化的纯数据。
 */
function tauriMockInit(data: MockFixtures) {
  // 命令调用记录（供断言）。
  const invokeCalls: Array<{ cmd: string; args: unknown }> = [];

  // 事件回调注册表（transformCallback 注册，按 id 存取）。
  const callbacks = new Map<number, { fn: (payload: unknown) => void }>();
  let callbackSeq = 0;
  // 事件监听表：event -> Map<eventId, callbackId>。
  const listeners = new Map<string, Map<number, number>>();
  let eventSeq = 0;

  // 有状态命令需要的可变状态。
  const state: { kbs: Array<Record<string, unknown>> } = {
    kbs: [data.kbSummaryTemplate],
  };

  function makeId(prefix: string): string {
    return `${prefix}-${Date.now().toString(36)}-${Math.floor(Math.random() * 1e6).toString(36)}`;
  }

  function dispatch(event: string, payload: unknown): void {
    const map = listeners.get(event);
    if (!map) {
      return;
    }
    for (const [eventId, callbackId] of map.entries()) {
      const cb = callbacks.get(callbackId);
      if (cb) {
        cb.fn({ event, id: eventId, payload });
      }
    }
  }

  const handlers: Record<string, (args: Record<string, unknown>) => unknown> = {
    app_info: () => data.appInfo,
    settings_get_app: () => data.appSettings,
    settings_get_kb: () => data.kbSettings,
    settings_update_app: () => data.appSettings,
    settings_update_kb: () => data.updateKbSettingsResult,
    settings_export: () => ({ json: data.settingsExportJson }),
    settings_import: () => data.appSettings,
    settings_set_llm_secret: () => undefined,
    llm_probe: () => data.llmProbeResult,

    kb_list: () => state.kbs,
    kb_create: (args) => {
      const payload = (args?.payload ?? {}) as { name?: string; source_dir?: string };
      const kbId = makeId("kb");
      const summary = {
        ...data.kbSummaryTemplate,
        kb_id: kbId,
        name: payload.name ?? "未命名",
        root_dir: `${data.storageRoot}/${kbId}`,
        status: "ready",
      };
      state.kbs = [summary, ...state.kbs.filter((k) => k.kb_id !== kbId)];
      return { op_id: makeId("op"), kb_id: kbId, kind: "kb_create", started_at: new Date().toISOString() };
    },
    kb_switch: (args) => {
      const kbId = (args?.payload as { kb_id?: string })?.kb_id ?? "unknown";
      const summary = state.kbs.find((k) => k.kb_id === kbId);
      return {
        ...data.knowledgeBase,
        kb_id: kbId,
        name: summary?.name ?? data.knowledgeBase.name,
      };
    },
    kb_delete: (args) => {
      const kbId = (args?.payload as { kb_id?: string })?.kb_id ?? "unknown";
      state.kbs = state.kbs.filter((k) => k.kb_id !== kbId);
      return { op_id: makeId("op"), kb_id: kbId, kind: "kb_delete", started_at: new Date().toISOString() };
    },
    kb_export: (args) => ({
      op_id: makeId("op"),
      kb_id: (args?.payload as { kb_id?: string })?.kb_id ?? "unknown",
      kind: "kb_export",
      started_at: new Date().toISOString(),
    }),
    kb_import: (args) => ({
      op_id: makeId("op"),
      kb_id: makeId("kb"),
      kind: "kb_import",
      started_at: new Date().toISOString(),
    }),
    kb_rebuild: (args) => ({
      op_id: makeId("op"),
      kb_id: (args?.payload as { kb_id?: string })?.kb_id ?? "unknown",
      kind: "kb_rebuild",
      started_at: new Date().toISOString(),
    }),
    kb_cancel_op: () => undefined,

    search_minimal: () => data.searchMinimal,
    search_summary: () => data.searchSummary,
    search_test: () => data.searchPrompt,
    search_cancel: () => undefined,

    history_list: () => data.historyPage,
    history_get: () => data.historyRecord,
    history_delete: () => ({ deleted: 1 }),
    history_clear: () => ({ deleted: (data.historyPage as { total: number }).total }),

    fs_list_children: () => data.childPage,
    fs_add_files: () => ({ added: 1, skipped: 0, failed: [] }),
    fs_add_folder: () => ({ added: 1, skipped: 0, failed: [] }),
    fs_remove: () => ({ removed: 1, failed: [] }),
    fs_move: () => ({ moved: 1, failed: [] }),
    fs_open: () => undefined,
    fs_reveal: () => undefined,
    fs_refresh: (args) => ({
      op_id: makeId("op"),
      kb_id: (args?.payload as { kb_id?: string })?.kb_id ?? "unknown",
      kind: "fs_refresh",
      started_at: new Date().toISOString(),
    }),
    fs_read_text: () => data.textPreview,

    sync_trigger: () => data.syncTask,
    sync_status: () => data.syncStatus,
    sync_set_interval: () => undefined,
  };

  (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {
    transformCallback: (callback: (payload: unknown) => void) => {
      callbackSeq += 1;
      callbacks.set(callbackSeq, { fn: callback });
      return callbackSeq;
    },
    unregisterCallback: (id: number) => {
      callbacks.delete(id);
    },
    convertFileSrc: (filePath: string) => filePath,
    invoke: async (cmd: string, args: Record<string, unknown> = {}) => {
      invokeCalls.push({ cmd, args });

      if (cmd === "plugin:event|listen") {
        const event = (args as { event: string }).event;
        const handler = (args as { handler: number }).handler;
        eventSeq += 1;
        if (!listeners.has(event)) {
          listeners.set(event, new Map());
        }
        listeners.get(event)!.set(eventSeq, handler);
        return eventSeq;
      }
      if (cmd === "plugin:event|unlisten") {
        const { event, eventId } = args as { event: string; eventId: number };
        listeners.get(event)?.delete(eventId);
        return undefined;
      }
      if (cmd === "plugin:event|emit") {
        const { event, payload } = args as { event: string; payload: unknown };
        dispatch(event, payload);
        return undefined;
      }

      const handler = handlers[cmd];
      if (!handler) {
        throw new Error(`[e2e-mock] 未 mock 的命令: ${cmd}`);
      }
      return handler(args);
    },
  };

  (window as unknown as Record<string, unknown>).__TAURI_EVENT_PLUGIN_INTERNALS__ = {
    unregisterListener: () => undefined,
  };

  (window as unknown as Record<string, unknown>).__PERKNOW_E2E__ = {
    emit: (event: string, payload: unknown) => dispatch(event, payload),
    __invokeCalls: invokeCalls,
    __reset: () => {
      invokeCalls.length = 0;
    },
  };
}

/** 安装 mock（须在任何 `page.goto` 之前调用）。 */
export async function installTauriMock(page: Page, fixtures: MockFixtures): Promise<void> {
  await page.addInitScript(tauriMockInit, fixtures);
}

/** 读取已调用的命令（可选按命令名过滤）。 */
export async function getInvokeCalls(page: Page, cmd?: string): Promise<Array<{ cmd: string; args: unknown }>> {
  return page.evaluate((filter) => {
    const calls = (window as unknown as { __PERKNOW_E2E__?: { __invokeCalls?: Array<{ cmd: string; args: unknown }> } })
      .__PERKNOW_E2E__?.__invokeCalls ?? [];
    return filter ? calls.filter((c) => c.cmd === filter) : calls;
  }, cmd);
}

/** 触发一个后端事件（模拟 Tauri 事件，供测试驱动进度/状态）。 */
export async function emitEvent(page: Page, event: string, payload: unknown): Promise<void> {
  await page.evaluate(
    ([name, data]) => {
      (window as unknown as { __PERKNOW_E2E__?: { emit: (e: string, p: unknown) => void } }).__PERKNOW_E2E__?.emit(
        name,
        data,
      );
    },
    [event, payload] as const,
  );
}
