import type { ReactNode } from "react";

import { useAppStore } from "../lib/store/app-store";

/**
 * 全局 provider：目前只有主题（`data-theme`）与语言（`lang`）。
 * 事件订阅、通知等域级 provider 随 PD-03/Phase-1 接入，页面不各自 listen。
 */
export function AppProviders({ children }: { children: ReactNode }) {
  const theme = useAppStore((s) => s.theme);
  const locale = useAppStore((s) => s.locale);

  return (
    <div data-theme={theme} lang={locale} className="app-root">
      {children}
    </div>
  );
}
