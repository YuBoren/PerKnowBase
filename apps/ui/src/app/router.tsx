import { createHashRouter, Navigate } from "react-router-dom";

import { AppLayout } from "./layout/AppLayout";
import { HistoryPage } from "../pages/history/HistoryPage";
import { KbManagePage } from "../pages/kb-manage/KbManagePage";
import { KnowledgeBrowserPage } from "../pages/knowledge-browser/KnowledgeBrowserPage";
import { SearchWorkspacePage } from "../pages/search-workspace/SearchWorkspacePage";
import { SettingsPage } from "../pages/settings/SettingsPage";

/**
 * 路由表（docs/project-structure.md §4.2）。
 *
 * 用 hash 路由：Tauri 生产态从 `file://` 加载 dist，history 路由需要服务端回退，
 * hash 路由不依赖任何服务端。
 */
export const router = createHashRouter([
  {
    path: "/",
    element: <AppLayout />,
    children: [
      { index: true, element: <Navigate to="/kb-manage" replace /> },
      { path: "kb-manage", element: <KbManagePage /> },
      { path: "browser", element: <KnowledgeBrowserPage /> },
      { path: "search", element: <SearchWorkspacePage /> },
      { path: "history", element: <HistoryPage /> },
      { path: "settings", element: <SettingsPage /> },
      { path: "*", element: <Navigate to="/kb-manage" replace /> },
    ],
  },
]);
