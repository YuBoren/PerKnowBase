import { NavLink, Outlet } from "react-router-dom";

import { StatusBar } from "./StatusBar";
import { t } from "../../locales/zh-CN";

const NAV_ITEMS = [
  { to: "/kb-manage", label: t("nav.kbManage") },
  { to: "/browser", label: t("nav.browser") },
  { to: "/search", label: t("nav.search") },
  { to: "/history", label: t("nav.history") },
  { to: "/settings", label: t("nav.settings") },
] as const;

/** 壳：左侧导航 + 内容区 + 底部状态栏。 */
export function AppLayout() {
  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="brand">PerKnowBase</div>
        <nav>
          {NAV_ITEMS.map((item) => (
            <NavLink
              key={item.to}
              to={item.to}
              className={({ isActive }) => (isActive ? "nav-item nav-item--active" : "nav-item")}
            >
              {item.label}
            </NavLink>
          ))}
        </nav>
      </aside>
      <main className="content">
        <Outlet />
      </main>
      <StatusBar />
    </div>
  );
}
