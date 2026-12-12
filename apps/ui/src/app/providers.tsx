import type { ReactNode } from "react";

import { useSyncEvents } from "../features/sync-status/use-sync-events";
import { useAppStore } from "../lib/store/app-store";

/**
 * 全局 provider：主题（`data-theme`）、语言（`lang`）与域级事件订阅。
 * 事件订阅集中在这里（同步/索引），页面不各自 `listen`。
 */
export function AppProviders({ children }: { children: ReactNode }) {
  const theme = useAppStore((s) => s.theme);
  const locale = useAppStore((s) => s.locale);
  useSyncEvents();

  return (
    <div data-theme={theme} lang={locale} className="app-root">
      {children}
    </div>
  );
}
