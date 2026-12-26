# tests/e2e（端到端，owner：D）

> 目录规划见 [`docs/project-structure.md`](../../docs/project-structure.md) §5；CI 已在 `e2e-ui-mock` 作业运行前端 mock E2E（W6 起执行，Chromium 由 Playwright 安装）。真实 Tauri 窗口/安装包验收仍由 W6 手工与发布候选脚本覆盖。

## 1. 现状（W5-D1 完成）

- **前端 E2E**：用 `vite preview` 起 `apps/ui/dist`（不依赖 Tauri 运行时），Chromium 单浏览器。
- **mock 层**：`mocks/tauriMock.ts` + `mocks/fixtures.ts` 在页面脚本前注入 `window.__TAURI_INTERNALS__`
  与 `window.__TAURI_EVENT_PLUGIN_INTERNALS__`，让 `@tauri-apps/api` 的 `invoke`/`listen` 在纯浏览器下可用
  （BAN-08 允许的 mock 覆盖路径）。命令路由到状态化 handler（`kb_list`/`kb_create`/`kb_switch`/`kb_delete`
  有内存状态），事件走内存总线，测试经 `window.__PERKNOW_E2E__` 触发事件/断言调用。
- **兼容冒烟**：`compat-smoke.ps1`（复用 A 的 `--self-check`）+ `compat-checklist.md`（管理员/WebView2 手动项）。

## 2. 怎么跑

```powershell
pnpm --dir apps/ui exec playwright install chromium   # 首次：下载浏览器（约 150MB）
pnpm --dir apps/ui build                              # preview 依赖 dist
pnpm --dir apps/ui test:e2e                           # 前端 E2E（22 用例）
powershell -ExecutionPolicy Bypass -File tests/e2e/compat-smoke.ps1   # 兼容冒烟（含 cargo build）
```

产物（trace/截图/HTML 报告/性能/冒烟报告）写到 `tests/e2e/artifacts/`，已在 `.gitignore` 忽略。

## 3. 覆盖矩阵（→ `docs/acceptance-traceability.md`）

| spec | 覆盖 FR / 交互 |
|---|---|
| `specs/shell.spec.ts` | 壳导航、标签上限 5、关闭标签焦点回退 |
| `specs/kb-manage.spec.ts` | FR-01 建库、FR-09 导入导出、FR-11 打开切换/删除 |
| `specs/search.spec.ts` | FR-05 极简、FR-06 总结+引用跳转、FR-07 测试、FR-12 多标签 |
| `specs/history.spec.ts` | FR-13 历史列表/复现/删除/清空 |
| `specs/settings.spec.ts` | FR-15 通用/高级/LLM/设置导出 |
| `specs/knowledge-browser.spec.ts` | FR-02 多格式浏览、FR-04 图片/非文本保护弹层 |
| `specs/perf.spec.ts` | 页面加载/检索渲染/标签切换耗时采集 |

## 4. 边界

- E2E 只验证前端壳与交互；IPC/命令行为属于 `tests/integration`（Rust 侧 + 生成 client）。
- 不在 E2E 里手写 IPC 类型或直连 Tauri 内部（BAN-08）：需要真实命令时由集成测试或 mock 覆盖。
- 跨页导航必须点 NavLink（`page.goto` 会整页重载、重置 zustand 的 `kbId`），见 `specs/helpers.ts`。
- 兼容冒烟的“资源有/缺失”逐字段断言见 `compat-smoke.ps1`；ORT 缺失与打包态 `ok=true` 归 A 的
  `scripts/package-windows.ps1 -Smoke`。
