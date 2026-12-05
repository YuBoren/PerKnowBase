# tests/e2e（端到端，owner：D）

> 目录规划见 [`docs/project-structure.md`](../../docs/project-structure.md) §5；CI 作业暂无 e2e（Phase-1 起）。

## 1. 现状（Phase-0，PD-04）

- `playwright.config.ts`：用 `vite preview` 起 `apps/ui/dist`（不依赖 Tauri 运行时），Chromium 单浏览器。
- `specs/shell.spec.ts`：壳冒烟——导航可见、检索标签上限 5、关闭标签后焦点回退。
- 产物（trace/截图/HTML 报告）写到 `artifacts/`，已在 `.gitignore` 中忽略。

## 2. 怎么跑

```powershell
pnpm --dir apps/ui install                  # 已在根 pnpm workspace 内，一次即可
pnpm --dir apps/ui exec playwright install chromium   # 首次：下载浏览器（约 150 MB）
pnpm --dir apps/ui build                    # preview 需要 dist
pnpm --dir apps/ui test:e2e
```

## 3. 边界

- E2E 只验证前端壳与交互；IPC/命令行为属于 `tests/integration`（Rust 侧 + 生成 client）。
- 不在 E2E 里手写 IPC 类型或直连 Tauri 内部（BAN-08）：需要真实命令时由集成测试或 mock 覆盖。
- 新增场景必须同步 `docs/acceptance-traceability.md` 的 FR 映射。
