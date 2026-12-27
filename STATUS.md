# STATUS — 项目进度与交接

> **用途**：新会话/新成员的第一站，回答“现在做到哪、下一步做什么、卡在哪”。只写**当前状态**，不写历史与理由。
> **状态**：`未开始` / `进行中` / `待审核` / `完成` / `阻塞`。
> **写法**：W6 起不再按角色拆分任务；W6 全部任务由 **A** 统一执行。完成项及时删除或更新为下一任务；记录留在 git、PR、`decisions.md`。

## 1. 当前状态

| 项 | 值 |
|---|---|
| 阶段 | **Phase-1 / W6：验收交付** |
| 契约版本 | `0.1.7` 已冻结（2026-12-25，历史完整快照；`SCHEMA_VERSION=3`）。W5-A/B/C/D 评估无契约字段/命令变更，未升 0.1.8；W6 如需变更先写 DEC |
| 分支 | `ybr`（开发分支；`master` 稳定） |
| 当前里程碑 | W6：最终安装/便携包、真实桌面验收、性能报告、导出包/格式矩阵/同步验收、验收脚本与演示、缺陷收敛；**全部由 A 执行** |
| 负责人 | **A（W6 全部内容；B/C/D 不再分配 W6 任务）** |
| 本地启动 | 普通模式用 `powershell -ExecutionPolicy Bypass -File scripts/run-desktop.ps1`；约定见 [`AGENTS.md`](AGENTS.md) §11，执行要点见 §6 |
| 更新日期 | 2026-12-27（W6 优化复测：P-05/P-06 达标，P-04 日常节奏 1.50× 边界；见验收报告） |

W5（质量收敛）初步交付已审计：A 完成便携包/资源自检/许可复核/可选模型 profile（DEC-61/62），C 完成同步取消/幂等恢复与大文件解析质量（DEC-60），B 完成检索热路径/并发/冷启动预热与快照导出导入优化（DEC-63/64），D 完成前端 mock E2E 22 用例与兼容自检/性能采集。W6 优化（2026-12-27，DEC-20261227-65）：图片塔延迟加载 + ORT arena 关闭 + 检索类型默认「文本」→ P-05 空闲 190.1MB、P-06 日常启动 4.68s 达标；W6 复测证据见 `docs/w6-acceptance-report.md`。

W5 收口确认：`DEC-20261226-63/64` 已复核为 Accepted（P-04 后端基准口径；真实端到端并发指标明确留给 W6 实测）。

**W5 收口审计（2026-12-26 晚）发现并已修复**：
- 旧 `dist/` 便携包由 W5-B 之前代码构建，已过时 → 用当前 HEAD release 重新打包并 `-Smoke` 通过：`dist/PerKnowBase-0.1.0-win-x64.zip`（685,885,716 B，SHA-256 `2bd8b073503cc9cc9734c1cb3c4e05c18370a953d22906b438079759ea2af5a7`），全新 app_data 解压自检 exit 0 / ok=true / probe_dim=768；最终发布前如再改代码须重打。
- E2E Chromium 版本与本机缓存不匹配（Playwright 1.65.2 需 chromium 1255，本机仅有 1243）→ 已安装匹配版本，`pnpm --dir apps/ui test:e2e` **22 passed**；CI 新增 `e2e-ui-mock` 作业并在 `.github/workflows/ci.yml` 统一触发分支 `[master, main]`。
- `bench/run-perf.ps1` 在 Windows PowerShell 5.1 下不可运行：`$profile` 管道展开为字符串导致 cargo 参数错误；且受限环境 `%TEMP%` 不可写 → 已修为显式字符串数组 `@cargoProfileArgs` 并使用 `.tmp/perf-temp`。修复后基准可真实执行。
- `LICENSES/THIRD-PARTY.md` 补 `@playwright/test` 实际版本 1.65.2；`apps/desktop/README.md` 清理“未接 history/llm_probe”的过时说明；`tests/e2e/README.md` 更新 CI E2E 作业；`docs/acceptance-traceability.md` 重写为 W5 收口证据矩阵并列出 W6 待补项。
- **重要未达标发现**：`bench/run-perf.ps1` 修复后实跑当前 HEAD，P-01 p95≈42.7–45.6ms 仍达标，但 **P-04 不同查询 5 并发 p95/single_p50 = 1.86×（30 docs/20 queries）与 2.03×（默认 60/40），超过 1.5× 预算**，与 B 参考的 1.12× 不一致；详见 `bench/README.md` 末尾“W6 前审计复测”。W6 必须复测并优化或如实记录未达标，不能以历史参考值验收。
- 非代码环境说明：本机是 Low IL 工作环境，`--self-check` 在 dev 布局 exit 2/ok=false 属预期（无随包 resources）；打包态 `-Smoke` 才要求 exit 0/ok=true。

## 2. Phase-1 里程碑

| 周 | 目标 | 出口判据 |
|---|---|---|
| W1 | 文本 MVP（已完成） | 建库（txt/md/ipynb）、BM25 检索、UI 极简检索 |
| W2 | 极简模式闭环（已完成） | 混合检索（BM25+向量+RRF）、手动增量同步、多标签与行号跳转 |
| W3 | 总结/测试 + 自动同步（已完成） | LLM 总结带引用跳转；测试模式输出提示词；监听触发四类变更 |
| W4 | 多格式 + 图片（已完成） | PDF/docx/html/xlsx/csv/图片可解析检索；历史 UI；设置导入导出；索引快照 |
| W5 | 质量收敛（已完成审计；遗留项转入 W6） | 便携包/自检、E2E 22、检索与快照优化、同步取消/大文件质量；P-04 真实端到端口径待 W6 |
| **W6** | **验收交付（当前）** | 发布候选包、真实桌面/兼容验收、完整性能报告、导出包与格式/同步验收、演示与缺陷收敛 |

## 3. W6 任务看板（A 统一负责全部，不再分角色）

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W6-A1 | 发布候选便携包与最终分发校验 | 完成 | 便携包完善后重打（2026-12-27 晚，DEC-69）：`dist/PerKnowBase-0.1.0-win-x64.zip` **704,641,727 B，SHA-256 `36ea30ac…8949`**（exe 29,547,008 B）；新增 `resources/python/` 内嵌 Python 3.12 运行时（解析依赖 + perknow_parsers，免装 Python）；`docs/portable-readme.txt` 用户向 README（app_data 路径、模型格式、SmartScreen、环境变量）；`-Smoke` exit 0 / ok=true；manifest `python_runtime: true` |
| W6-A2 | 真实桌面验收与缺陷收敛 | 进行中 | 三轮修复（DEC-68）：rebuild/merge 后自动 kb_switch 重开当前库（修复 KB_NOT_FOUND）；index://status 事件（settings 待重建 Stale；rebuild Indexing→Idle/Stale）使状态栏生效；高级配置页内“待重建”提示 + 策略/字段注释；Embedding 更换说明按钮（热切换未实现，需重启+env）；capability 增 dialog:allow-save 并捕获导出对话框错误。E2E 24 / UI 65 / kb 13 / settings 6 通过 |
| W6-A3 | 性能验收报告与未达标项收口 | 完成 | 优化后（DEC-20261227-65：图片塔延迟加载+ORT arena 关闭+默认类型文本）：**P-05 空闲 190.1MB ✓（≤500MB）**；**P-06 日常启动 4677.4ms ✓（≤5s；首启 7501.4ms 仅参考）**；P-01 p95 52.65ms ✓；P-02 ≈247 文件/分 ✓；P-03 既有 2.36s ✓；P-04 日常节奏 1.50×（边界）/严格同时并发 p95/p50 2.18×（按用户口径不作阻塞）。`bench/measure-window.ps1` 双启动口径；\`bench/artifacts/window-perf.json\` 已更新；报告已更新 |
| W6-A4 | 导出包、格式矩阵与同步验收 | 完成 | 优化后 bench 实测：快照 107.06MiB/1510ms、导出 zip 1.92MiB/1056ms/峰值 109.25MiB、导入 2256ms（restore 1739ms）；测试数据 native 解析 22/22 成功/861 块/0 警告；sync_service 17 passed；格式矩阵=12 fixtures+112 Python 测试+22 测试数据实测；缺：真实 UI 导出包人工走查 |
| W6-A5 | 验收脚本、演示与验收报告 | 完成 | `docs/w6-acceptance-report.md` 已更新（优化前后对比、P-04/P-05/P-06 结论、手动清单）；`bench/measure-window.ps1`（首启/日常启动双口径）+ `bench/artifacts/window-perf.json`；traceability/bench README/project-structure 已更新；DEC-20261227-65 |
| W6-A6 | 兼容、离线与故障恢复专项 | 进行中 | 已做：本地 LLM `localhost:8080/v1` 探活 200；Windows 11 便携包日常启动实测；既有兼容自检/rollback/幂等测试证据；未做：管理员 UAC B1–B4、真实 UI、物理断网、Win10/Ubuntu 桌面/Fedora 实机、断电 RTO/RPO 演练 → 均列在报告 §6 手动清单 |
| W6-A7 | CI/仓库收尾与发布说明 | 进行中 | 新增 `e2e-ui-mock` CI 作业随远端跑通；`ybr` 提交/推送、必要 PR、最终 tag/发布说明；与管理员确认是否将 `e2e-ui-mock` 纳入 required checks；确认 `push` master/main 触发；清理工作树与本地交付物清单 |

> W6 不按角色出任务表；B/C/D 只作为历史交付说明出现，不再列 W6 任务。

## 4. 后续里程碑

W6 验收交付后进入发布与二期迭代；二期需求/分工另行规划，不再沿用 W6 角色拆分。

## 5. 阻塞与待决

> 已实现或已形成约定的运行事项统一见 [`AGENTS.md`](AGENTS.md) §11，执行要点摘要见 §6。

当前无硬阻塞（代码/构建/测试/打包可在本机执行）。W6 待关闭风险与需外部/人工配合项：
- **P-04 未稳定达标**：当前审计复测不同查询 5 并发 p95/single_p50 = 1.86×–2.03×（预算 ≤1.5×）；可能受后台负载/频率影响，但需在尽量空闲环境复测并定位，W6-A3。
- **管理员 UAC 项 B1–B4 未回填**：需交互式提权，W6-A2/A6；真实桌面的系统应用打开/定位、离线与跨平台实机也尚缺最终记录。
- **真实 LLM 验收**：mock/失败路径已测；真实 DeepSeek 密钥需配置后做最终 probe/总结验收（W6-A2）。
- **CI 新 `e2e-ui-mock`**：本地 E2E 22 通过；远端 Actions 结果与分支保护纳入待确认（W6-A7）。
- 历史/设置/同步等 W5 功能已通过对应 Rust/Python/UI/E2E 测试；W5-A3 的模型切换仍是受限 profile（见 §6 已知限制）。

## 6. 交接约定

**接手执行要点**（完整约定见 [`AGENTS.md`](AGENTS.md) §11；W6 全部由 A 负责）：

- 普通模式启动：`powershell -NoProfile -ExecutionPolicy Bypass -File scripts/run-desktop.ps1`；不要直接 `cargo run`（Low IL 导致 AppData/ShellExecuteW 受限）。本脚本每次构建 UI + debug exe。
- 启动资源：文本模型 `.tmp/appdata/models/distiluse-base-multilingual-cased-v2/`、图片模型 `.tmp/appdata/models/multilingual-clip-vit-b32/`、ORT 1.17.3 由脚本自动探测、Qdrant `.tmp/appdata/qdrant/bin/qdrant.exe`；任一缺失桌面端启动失败（不降级占位）。旧库/旧 collection 首次检索自动 `rebuild_vectors`（可能较慢；模型/Qdrant 预热与异步历史写入见 AGENTS §11）。
- 便携包：`powershell -NoProfile -ExecutionPolicy Bypass -File scripts/package-windows.ps1 -Smoke`（完整包；`-SkipBuild` 复用 release exe；`-NoModels` 瘦包）。当前候选已重建并冒烟通过：685,885,716 B，sha256 `2bd8b073503cc9cc9734c1cb3c4e05c18370a953d22906b438079759ea2af5a7`；`resources/manifest.json` 含 8 个文件 size+sha256。最终交付前重打并更新 hash。
- E2E：`pnpm --dir apps/ui exec playwright install chromium`（本机已装 1.65.2 对应 Chromium 1255），`pnpm --dir apps/ui test:e2e` **22 passed**（纯前端 mock IPC，vite preview + Chromium；不等于真实 Tauri 窗口验收）；CI 新增 `e2e-ui-mock`（`.github/workflows/ci.yml`）。
- 兼容自检：`powershell -NoProfile -ExecutionPolicy Bypass -File tests/e2e/compat-smoke.ps1 [-SkipBuild]` 本机通过（dev 下 `--self-check` exit 2/ok=false 是预期，仅断言逐资源字段；打包态 `-Smoke` 要求 exit 0/ok=true）；结果写 `tests/e2e/artifacts/`，管理员/肉眼项见 `tests/e2e/compat-checklist.md`（尚未回填）。
- 性能基准：`bench/run-perf.ps1`（需 `ORT_DYLIB_PATH`、`PKE_EMBED_MODEL_DIR`、`PKE_IMAGE_MODEL_DIR`、`PKE_QDRANT_BIN`；`-Debug` 可选；`PKE_PERF_SKIP_EXPORT=1` 跳过导出段）。已修复 PowerShell 参数展开与临时目录问题；本机 2026-12-26 晚审计结果见 `bench/README.md` 末尾：P-01 通过、B2 快照体积 107.06 MiB 复现、**P-04 1.86×/2.03× 未达标待收口**。
- 功能运行约定（继承 W4/W5）：自动同步常开（`active_sync` 兼容字段固定 true）；外部变化由 `notify` watcher 约 500ms 去抖即时同步，`interval_secs` 仅周期兜底；打开/切换库立即增量对账；历史“复现”用 `history_get` 完整 `summary`/`prompt` 快照，`history_list` 轻量且后台写线程可能极短延迟；历史/检索/浏览命中统一：文本内置预览、非文本保护/操作弹层（系统应用打开/定位/手动更新/删除/强制显示/关闭）；旧 DOCX 由 `native-2` + migration 0003 重解析，旧记录兜底 `P1`；旧历史记录无完整快照时回退摘要并提示。
- LLM：设置页启用后使用 `AppSettings.llm` + 系统凭据库（`settings_set_llm_secret`）；无配置/失败按契约降级拼接上下文。模型 profile：`PKE_EMBED_MODEL_ID`/`PKE_EMBED_DIM`/`PKE_IMAGE_MODEL_ID` 仅声明身份与文本维度并做输出维校验；设置页仍只读、图片塔维度固定 512（W5-A3 限制，W6 如需完整多模型选择须另行评估）。
- 契约/迁移/依赖：当前 `contract_version=0.1.7`，`SCHEMA_VERSION=3`；新字段/命令/表变更必须走 DEC + 契约 + 生成物；W3–W5 新依赖均已登记 `LICENSES/THIRD-PARTY.md`（含 @playwright/test 1.65.2）；W5 仅调整 tokio `rt-multi-thread` 特性，无新增 crate。
- 新会话阅读顺序：`AGENTS.md` §1 → 本文件 → `decisions.md` §3 索引（最新 DEC-59/60/61/62/63/64）→ `bench/README.md`、`tests/e2e/README.md`、`docs/acceptance-traceability.md` → 相关契约/代码。

**更新规则**：

1. 阶段收尾时把本阶段完成项汇总后删除，替换为下一阶段任务；W6 不再按角色拆分，全部由 A 负责。
2. 每条任务一行，写“做什么 + 完成判据”，不转载契约或评审编号。
3. 影响他人的取舍写 `decisions.md`，本文件只留一句“见 DEC-xxx”。
4. 阻塞写清“缺什么、谁解、下一步”；新增根文件/目录同步更新 `docs/project-structure.md`（`AGENTS.md` §4.3）。
