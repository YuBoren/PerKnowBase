import { useEffect } from "react";
import type { ReactNode } from "react";

import { useKbReopenAfterOp } from "../features/kb-events/use-kb-reopen-after-op";
import { useSyncEvents } from "../features/sync-status/use-sync-events";
import { toTheme, useAppStore } from "../lib/store/app-store";
import { commands } from "../lib/tauri-api";

/**
 * 全局 provider：主题（`data-theme`）、语言（`lang`）与域级事件订阅。
 * 事件订阅集中在这里（同步/索引），页面不各自 `listen`。
 */
export function AppProviders({ children }: { children: ReactNode }) {
  const theme = useAppStore((s) => s.theme);
  const locale = useAppStore((s) => s.locale);
  useSyncEvents();
  useKbReopenAfterOp();

  // 启动引导：拉取应用设置，应用 `ui.theme` / `ui.locale`（让外观跨重启生效）。
  useEffect(() => {
    let cancelled = false;
    void commands
      .settings_get_app()
      .then((settings) => {
        if (!cancelled) {
          useAppStore.getState().setTheme(toTheme(settings.ui.theme));
          useAppStore.getState().setLocale(settings.ui.locale);
        }
      })
      .catch(() => {
        // 启动期设置拉取失败保留默认外观，不阻断启动。
      });
    return () => {
      cancelled = true;
    };
  }, []);

  return (
    <div data-theme={theme} lang={locale} className="app-root">
      {children}
    </div>
  );
}
