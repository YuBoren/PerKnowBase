import type { ReactNode } from "react";

/** 页面标题区：标题 + 可选操作。页面私有组件不得复制此结构。 */
export function PageHeader({ title, actions }: { title: string; actions?: ReactNode }) {
  return (
    <header className="page-header">
      <h1>{title}</h1>
      {actions ? <div className="page-header__actions">{actions}</div> : null}
    </header>
  );
}
