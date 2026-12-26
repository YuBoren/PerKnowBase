# W5-D2 兼容冒烟·手动清单（owner：D）

> 可自动化的“资源有/缺失”边界已由 [`compat-smoke.ps1`](compat-smoke.ps1) 覆盖。
> 本清单记录需**肉眼确认**或**UAC 提权**的项。执行前先构建并部署：
> `powershell -ExecutionPolicy Bypass -File tests/e2e/compat-smoke.ps1`（或 `-SkipBuild` 复用现有 exe）。

## A. 普通完整性（中等 IL）

| # | 检查项 | 步骤 | 预期 |
|---|---|---|---|
| A1 | WebView2 正常渲染 | `powershell -ExecutionPolicy Bypass -File scripts/run-desktop.ps1` | 窗口出现、左侧导航/知识库列表正常，无白屏 |
| A2 | 首次检索冷启动 | 打开知识库 → 首次检索 | 首次可能较慢（模型预热 + 旧库向量重建），随后明显变快 |
| A3 | 模型/ORT/Qdrant 齐全时混合检索 | 检索含图片/文本 | 命中带 `score`，非 BM25-only 降级 |
| A4 | Qdrant 缺失时降级 | 临时移走 `<app_data>/qdrant/bin/qdrant.exe` → 检索 | 自动 BM25-only，UI 不崩溃（预期降级） |
| A5 | 断网可用（C-04，除 LLM） | 断开网络 → 建库/检索/浏览 | 本地检索/同步可用；仅总结模式降级为拼接上下文 |

## B. 管理员完整性（高 IL，需 UAC 提权）

> 以下命令请**右键“以管理员身份运行”** PowerShell 后执行，结果回填。

| # | 检查项 | 命令 / 步骤 | 预期 | 结果 |
|---|---|---|---|---|
| B1 | 管理员下 `--self-check` | `$env:PERKNOW_APP_DATA="<repo>\.tmp\appdata"; & "$env:LOCALAPPDATA\PerKnowBase\PerKnowBase.exe" --self-check --self-check-out self-check-admin.json` | 退出码 0/2 与普通模式一致，逐字段报告正常 | ☐ |
| B2 | 管理员下 UI 渲染 | 管理员运行 `run-desktop.ps1`（或直接跑 exe） | 窗口正常，无 UIPI 拦截报错 | ☐ |
| B3 | 管理员下系统应用打开 | 点击非文本命中 → “用系统应用打开” | `ShellExecuteW` 不返回 `ACCESS_DENIED`，默认程序弹出 | ☐ |
| B4 | 管理员下拖拽移动 | 浏览页拖文件到目录 | HTML5 拖放不因 UIPI 失效（DEC-20261219-46 修复项） | ☐ |

## C. 前端交互性能（参考值，非硬性闸门）

由 Playwright E2E 实测（每用例耗时见 `pnpm --dir apps/ui test:e2e` 输出）与 [`perf.spec.ts`](specs/perf.spec.ts) 报告；真实桌面端以 A2/B2 手感为准。关键交互：页面加载、标签切换、三模式检索渲染、引用跳转文本预览。

## 结果汇总

| 项 | 结果 | 备注 |
|---|---|---|
| A（普通完整性） | ☐ | |
| B（管理员完整性） | ☐ | 需提权执行 |
| C（性能） | ☐ | 见 `artifacts/perf-report.json` |

> 2026-12-26 W5 收口审计：`compat-smoke.ps1` 自动部分已通过（`artifacts/compat-report.json` failures=[]；dev 下 self-check exit 2 是未带随包 resources 的预期）；`perf.spec.ts` 仅采集**纯前端 mock** 交互耗时（本次 396/305/166ms），不能作为 P-04/P-06 真实后端指标。A1–A5、B1–B4 仍需 W6-A2/A6 在真实桌面（尤其管理员提权）逐项人工确认并回填，本表未勾选不代表通过。
