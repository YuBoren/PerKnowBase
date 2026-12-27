# AGENTS.md — 智能体入口

> **先读这里，再动手。** 本文件负责入口与执行约定；领域规则以被指向的文件为准。你的角色在 §3 确认。
> 项目：**PerKnowBase** — 本地优先、离线运行的个人语义知识库桌面应用（Tauri 2.x + Rust + React 19）。
> 当前阶段：**Phase-1 / W6：验收交付**。**W6 全部任务由 A 统一执行，不再按角色拆分**；当前看板与风险见 [`STATUS.md`](STATUS.md)。

---

## 1. 事实源与读取顺序

**冲突裁决顺序（唯一权威定义在本节）**：

```
立项报告草稿.md  >  contracts/  >  decisions.md  >  任务分工建议.md  >  模块 README
```

| 顺序 | 文件 | 读它的目的 | 何时必读 |
|---|---|---|---|
| 0 | [`STATUS.md`](STATUS.md) | 当前进度、下一步、阻塞 | 每次接手/交接 |
| 1 | [`立项报告草稿.md`](立项报告草稿.md) | 需求、验收（FR/F/P/C/DR/NFR）、技术选型 | 每次开工前 |
| 2 | [`contracts/README.md`](contracts/README.md) | 契约版本、变更流程、命名约定 | 每次开工前 |
| 3 | [`contracts/architecture-boundaries.md`](contracts/architecture-boundaries.md) | 分层、依赖矩阵、禁令、共享模块规则 | 写 Rust/TS 前 |
| 4 | [`decisions.md`](decisions.md) | 影响你模块的既有决策 | 每次开工前；改契约前 |
| 5 | [`任务分工建议.md`](任务分工建议.md) | 目录与验收项归属、进度 | 接任务前 |
| 6 | [`docs/project-structure.md`](docs/project-structure.md) | 文件放哪、crate 划分 | 新建文件前 |
| 7 | [`contracts/interface-contracts.md`](contracts/interface-contracts.md) / [`contracts/data-model.md`](contracts/data-model.md) | 接口、字段、表、枚举的精确定义 | 改接口/表时 |

两处规则矛盾时不要自行选边：在 `decisions.md` 写一条 `DEC`（`Proposed`），按流程推进。

### 1.1 契约版本：MAJOR / MINOR / PATCH 是什么

`contract_version` 是**契约**的版本号（不是软件版本），语义化三段 `MAJOR.MINOR.PATCH`：

| 段 | 含义 | 典型改动 | 处理 |
|---|---|---|---|
| **MAJOR** | 不兼容变更 | 删/重命名字段或命令、改类型/单位、改枚举取值、改表结构、改 payload 字段 | A + 所有受影响 owner **显式同意**，并写迁移方案 |
| **MINOR** | 向后兼容的新增 | 加可选字段（有默认值）、加命令/事件/枚举分支、加表或索引 | A + 受影响 owner 确认，48h 无异议可过 |
| **PATCH** | 不影响行为 | 文档澄清、示例、注释 | 任意 owner，A 知会即可 |

同一 MAJOR 内旧客户端必须可用：新增字段可选、消费者忽略未知字段；废弃字段至少保留一个 MINOR 周期。

### 1.2 `contracts/` 与 `crates/contracts` 是什么关系

同一份契约的**两种形态**，不是两份契约：

| | `contracts/`（目录） | `crates/contracts`（Rust crate） |
|---|---|---|
| 形态 | Markdown 规范 | Rust 代码：结构体、枚举、错误码、`CONTRACT_VERSION` |
| 读者 | 人（前端、Python、评审） | 编译器、所有 Rust crate、TS 生成器 |
| 内容 | 字段语义、约束、状态机、示例 | 类型的真实定义与序列化行为 |
| 谁维护 | A 主笔初稿，B/C/D 按模块审核 | A 主笔，随契约 PR 同步修改 |

- 文档保持语言中立（Python/前端都要读），代码保持可编译（workspace 成员）；两者由“同 PR 修改 + 版本号四处一致 + CI 生成物 diff”保持一致。
- 改契约时两边都必须改：只改文档或只改代码都算契约违约。

---

## 2. 事实源地图

| 我想知道 | 去哪里 |
|---|---|
| 现在做到哪、下一步是什么 | `STATUS.md` |
| 我的角色与可改目录 | 本文 §3；`任务分工建议.md` §1 |
| 功能要不要做、验收怎么判定 | `立项报告草稿.md` |
| 字段名/类型/是否必填 | `contracts/data-model.md` §2 |
| 表、索引、状态流转 | `contracts/data-model.md` §4、§5 |
| 命令/事件/sidecar 报文 | `contracts/interface-contracts.md` §4–§6 |
| 我的 crate 能依赖谁、什么不能调 | `contracts/architecture-boundaries.md` §2、§3.2 |
| 共享模块/工程结构怎么改、通知谁 | 本文 §4.3、§4.4；`contracts/architecture-boundaries.md` §4 |
| 目录/验收项归谁 | `任务分工建议.md` §1、§3 |
| 某个 FR 的验收归谁、测在哪 | `docs/acceptance-traceability.md` |
| 为什么这么设计 | `decisions.md` |
| 文件/目录该放哪 | `docs/project-structure.md` |
| 契约版本现在是多少 | `contracts/README.md` 顶部、`contracts/CHANGELOG.md` |
| 新增依赖怎么登记 | `contracts/architecture-boundaries.md` §3.2 的 BAN-20；登记到 `LICENSES/`（清单格式见 `docs/project-structure.md` §7） |
| 运行/启动约定、本机已知限制 | 本文 §11；交接执行要点见 [`STATUS.md`](STATUS.md) §6 |

---

## 3. 你的角色与任务归属

**开工前先确认角色**：优先采用用户在任务里指定的身份（例如“你是 A”）；没有则看`STATUS.md` §1；都未指定时，按任务涉及的目录查 `任务分工建议.md` §1，取该目录的“所有者”；仍不确定就问用户，不要自选。

| 角色 | 负责方向 | 典型目录 |
|---|---|---|
| **A** | 平台与知识库生命周期 | `apps/desktop/src-tauri`、`crates/kb`、`crates/settings`、`crates/storage`、`contracts/` 主笔、CI、打包 |
| **B** | 检索与 AI 链路 | `crates/search`、`crates/index`、`crates/llm`、`crates/history` |
| **C** | 数据管线与同步 | `crates/pipeline`、`crates/sync`、`crates/fs`、`python/parsers`、`pages/knowledge-browser` |
| **D** | 前端基础设施与质量 | `apps/ui`（壳/组件/API client/搜索工作区/历史）、`tests/` |

规则：

- 只改自己 owner 的目录；需要改别人目录 → 提 PR 或写 `DEC`，不直接动手。
- 归属不清 → 按“谁产出这份数据/接口”判断（`contracts/architecture-boundaries.md` §5 数据所有权矩阵）；仍不清问 A。
- 每个 crate 的 `README.md` 写职责、契约指针、测试方式；**没有 README 视作未就绪**。
- **W6 例外（用户 2026-12-26 指定）**：W6 验收交付阶段的任务表不按角色拆分，全部内容由 A 负责执行（包括验收、打包、脚本、性能报告、演示与缺陷收敛）；历史模块归属仍用于理解代码来源。

**接到任务后按这 6 步走**（第 1–4 步只是读，不动手改任何文件）：

| 步 | 读 / 做 | 要弄清的问题 |
|---|---|---|
| 1 | `STATUS.md` §1、§3、§5 | 现在做到哪一步；这个任务是否已在看板；有没有前置任务、依赖或阻塞 |
| 2 | 立项报告对应 FR/NFR 与验收条目（F/P/C 等编号） | **要做什么**、做到什么程度算完成、哪些明确不做 |
| 3 | `decisions.md` §3 索引及相关条目 | **已经做过什么决定**、我的做法是否与既有决策冲突 |
| 4 | 相关契约章节（接口 / 数据模型）+ `contracts/architecture-boundaries.md` §2、§3 | **必须遵守什么约定**：字段、命令、表怎么定义；能调谁、绝对不能调谁 |
| 5 | 开工 | 只改自己 owner 的目录；需要改别人 → 先提 PR 或写 DEC |
| 6 | 收尾 | 按 §8 验证 → 按 §7 提交/开 PR → 更新 `STATUS.md` |


---

## 4. 契约、共享模块、决策

### 4.1 何时必须写 DEC

改多方消费的字段/命令/事件/表；与立项报告字面不一致的解释；新增依赖；豁免禁令；改共享模块或工程结构语义。纯内部实现与错别字不必写。

流程：复制 `decisions.md` 模板 → 追加到详情区顶部 → 更新索引 → 提 `[dec]` PR；状态 `Accepted` 后才能合并契约/代码。

### 4.2 改契约的唯一路径

```
1. decisions.md 写 DEC（Proposed）(具体参考 §4.1)
2. 改 contracts/*.md + contracts/CHANGELOG.md（版本按 §1.1）
3. 改 crates/contracts 的 Rust 类型
4. 生成 TS 类型与命令 client（ts-rs / tauri-specta）
5. 改各调用方实现（Rust 侧 trait 实现、前端 hooks）
6. 补 tests/integration 用例
```
这里的“**生成 TS**”指：用 `ts-rs` / `tauri-specta` 从 `crates/contracts` 的 Rust 类型自动生成 `apps/ui/src/lib/tauri-api/` 下的 TS 类型与命令 client。**禁止手写或手改生成物**，生成后 diff 必须为空。


禁止先改代码再补契约；禁止只改 `crates/contracts` 不改 `contracts/*.md`。提交与评审按 §7。紧急变更标 `emergency`。

### 4.3 共享模块清单
`contracts/**`、`crates/contracts`、`crates/core`、`crates/storage/migrations`、`apps/ui/src/lib/tauri-api`（生成物）、`apps/ui/src/components`、`tests/integration`、`scripts/**`、CI、根 `Cargo.toml`/`package.json`、`AGENTS.md`/`decisions.md`/`STATUS.md`。

### 4.4 工程结构变更
新增根目录文件、计划外目录或模块
流程：必须同一 PR 更新 [`docs/project-structure.md`](docs/project-structure.md)（目录树 + 归属 + 建仓顺序），否则视为未完成；新增目录若影响他人，另写 DEC。

---

## 5. 禁令与不要做

**完整禁令**（BAN-01 ~ BAN-22）见 [`contracts/architecture-boundaries.md`](contracts/architecture-boundaries.md) §3.2；以下只列最易踩的：

| 不要做 | 应该做 |
|---|---|
| 前端直读 DB/文件/Qdrant/LLM | 走命令（`contracts/interface-contracts.md` §4） |
| 非 `storage` 的 crate 连 SQLite、拼 SQL | 扩展 `MetadataRepo` |
| 非 `index` 的 crate 用 `qdrant_client`/`tantivy` | 调 `IndexService` |
| crate 里 `use tauri` 或直接 emit 事件 | `EventSink::emit` |
| shell 写解析/分块/prompt/重试 | shell 只做 DTO + 错误映射 |
| BM25/向量语料取原文 | 必须取 `chunk.content` |
| 前端手写 IPC 类型 | 用 `lib/tauri-api` 生成物 |
| sidecar 写 DB/连 Qdrant/改 `files/` | 只返回 `ParsedDocument` |
| 无界并发 | 有界队列（2/2/1） |
| 日志/事件带正文、密钥、绝对路径 | 只记 id/长度/哈希 |
| 改已合入的 migration | 新增 migration |
| 未经 DEC 加依赖 | DEC + 登记 `LICENSES/` |

**另外不要做**：

- 改 `立项报告草稿.md` 的需求/验收（文档 owner 才可；发现问题写 DEC 反馈）。
- 新建平行事实源（`RULES.md`、`ARCH.md` 之类）；扩展现有文件并走共享模块流程。
- 在 Phase-0 写业务实现。
- 提交大样例、密钥、`.env`、本地绝对路径。
- 在文档里保留修订痕迹/变更摘要（只留最新结果，差异写 `decisions.md`）。

例外须写 DEC（禁令编号、原因、移除计划、截止周），A + 受影响 owner 批准。

---

## 6. 常用任务路由

| 任务 | 落点 | 同步 |
|---|---|---|
| 新增解析格式 | `python/parsers` + `crates/pipeline` | `contracts/data-model.md` §5.2 格式矩阵、DEC |
| 改分块/嵌入 | `crates/pipeline` | `KbSettings`、是否需重建（DEC-20261026-05） |
| 改检索/RRF | `crates/search` | `SearchResult.retrieval`、基准脚本 |
| 加设置项 | `crates/settings` + `pages/settings` | `AppSettings`/`KbSettings`、生成类型 |
| 加表/列 | `crates/storage/migrations`（新脚本） | `contracts/data-model.md` §4、`MetadataRepo`、DEC |
| 加命令/事件 | `apps/desktop/.../commands`、`EventSink` 调用点 | `contracts/interface-contracts.md` §4/§5、`crates/contracts`、生成 client |
| 改跳转 | `features/search` + `fs_open` | `SourceLocation` 语义 |
| 改融合/导入导出 | `crates/kb` | `ExportManifest`、DEC |
| 改 CI/脚本 | `scripts/`、`.github/workflows` | DEC、本文 §7 |

---

## 7. 分支、提交与 PR

**分支模型（多人协作用分支，不用 worktree）**：每人本地 clone 一个仓库、开自己的分支即可，开发机之间天然隔离。
`worktree` 只在**同一个人同时用多个 Agent 并行改多个功能**时使用（避免同一工作区互相覆盖）。

- `main` 受保护；工作分支可用你的名字（如 `dev`），或 `feat/<名字>-<主题>`、`fix/…`、`contract/…`、`dec/…`。
- 提交：Conventional Commits + trailer `Agent-Task:`、`Agent-Decision:`。
- 一条 commit 一件事；契约变更不混入功能 PR；大改拆 Stacked PR。

**什么是 PR**：把分支推到 GitHub 远端（本仓库 `origin` = `github.com:YuBoren/PerKnowBase.git`），在网页发起的 Pull Request（合并请求）。它是“异步评审 + 合并”的载体，也是通知与留痕的地方。

```bash
git switch -c dev                      # 1. 开分支（dev 可换成你的名字）
# ... 改代码/文档 ...
git add -A && git commit               # 2. 提交（带 trailer）
git push -u origin dev                 # 3. 推到远端
# 4. GitHub 网页点 “Compare & pull request”，填模板，指派 reviewer
# 5. CI 绿 + 至少 1 个 approve（契约/共享模块见 §4.3）→ Squash merge → 删分支
```

PR 描述必填：`Affects:`（受影响模块）、`DEC:`（决策编号或 `none` + 理由）、`Contract-Version:`、`How tested:`、`Notify:`（受影响 owner）。

无远端时的替代（需 DEC 记录）：`git format-patch` 或 `git bundle` 发给 owner，由对方 review 后合入；等价流程，只是没有网页评审界面。

---

## 8. 验证命令（Phase-0 建，Phase-1 生效）

```bash
cargo fmt --check && cargo clippy --workspace -- -D warnings && cargo test --workspace
pnpm --dir apps/ui typecheck && pnpm --dir apps/ui lint && pnpm --dir apps/ui test
pwsh scripts/validate-contracts.ps1 && pwsh scripts/check-deps.ps1
pwsh scripts/check-boundaries.ps1 && pwsh scripts/check-migrations.ps1
pwsh scripts/gen-types.ps1 && git diff --exit-code apps/ui/src/lib/tauri-api
```

脚本不可用先修脚本，不得跳过检查。

---

## 9. 异步协作纪律

1. 决策不进聊天：结论回填 `decisions.md`，否则视为不存在。
2. 通知要留痕：DEC 的 `通知` 字段 + PR 的 `Notify:`，缺一即视为未通知。
3. 接手他人工作：先读 `STATUS.md` + 模块 README + 相关 DEC + CHANGELOG，再读代码。
4. 不假设对方的 Agent 知道你的对话；把结论写进仓库文件。
5. 每次任务结束前更新 `STATUS.md`（状态、下一步、阻塞），让新会话能直接续做；任务细节留在 PR 与 DEC。

---

## 10. 目录速查

```
STATUS.md              当前进度、下一步、阻塞（新会话先看）
立项报告草稿.md        需求与验收（最高事实源）
contracts/             接口 / 数据模型 / 边界与禁令 / CHANGELOG / schemas
decisions.md           异步决策日志（开工先看索引）
任务分工建议.md         所有权、验收归属、进度
docs/project-structure.md        目录规划与建仓顺序
docs/acceptance-traceability.md  FR→验收→责任人→测试 追溯
crates/                contracts core storage pipeline index llm kb settings fs sync search history
apps/desktop, apps/ui  Tauri 壳（A）/ React 前端（D 主）
python/parsers         MinerU sidecar（C）
tests/integration, tests/e2e     集成 / 端到端
scripts/, LICENSES/    校验生成（A/D）/ 第三方许可（A）
```

## 11. 运行约定与已知限制

本节是日常执行约定；真正阻塞开发/验证的事项只记 [`STATUS.md`](STATUS.md) §5，当前阶段计划工作项记 STATUS §3。背景决策见 `decisions.md`。

| 项 | 约定 |
|---|---|
| 本地启动 | 普通模式用 `powershell -ExecutionPolicy Bypass -File scripts/run-desktop.ps1`。脚本先 build UI/桌面，再把 exe 复制到 `%LOCALAPPDATA%\PerKnowBase\PerKnowBase.exe` 并以 Medium 完整性启动；默认 `PERKNOW_APP_DATA=<repo>/.tmp/appdata`（已显式设置则沿用）。仓库目录若带 `Low Mandatory Level`，直接 `cargo run` 是 Low IL：AppData 不可写回退 `.tmp/appdata`，`ShellExecuteW` 返回 `ACCESS_DENIED`，仅管理员可用；**不要用 `cargo run` 做普通模式验收**（DEC-20261219-46）。 |
| 前端加载 | `tauri.conf.json` 只配置 `frontendDist=apps/ui/dist`（无 `devUrl`），不连 `localhost:1420`；改前端后先 `pnpm --dir apps/ui build`（`run-desktop.ps1` 每次都会 build）。 |
| Qdrant | 可选：仅当 `<app_data>/qdrant/bin/qdrant(.exe)` 存在时启用手写 HTTP REST 向量通道，否则自动降级 BM25-only；二进制不进仓库，安装/打包归 W5。 |
| ONNX Runtime | 运行库（1.17.3）由 `ORT_DYLIB_PATH` / `PERKNOW_ORT_DYLIB` 提供（或放在 exe 同目录；`scripts/run-desktop.ps1` 自动探测 `%LOCALAPPDATA%\PerKnowBase\onnxruntime.dll` 与仓库 `.tmp\ort-win` 缓存）；缺失/模型缺失时桌面端**启动失败并报错（不回退 Hashing）**（DEC-20261219-48）。CI 的 `onnx` 作业下载并缓存 ORT 实跑占位推理；GitHub 分支保护 `onnx` required check 已由仓库管理员确认（2026-12-21，DEC-20261211-34 / DEC-20261213-38）。 |
| 语义/图片嵌入模型 | 文本默认 `distiluse-base-multilingual-cased-v2-int8`（768 维，Apache-2.0，135 MB）；图片/跨语种默认 `multilingual-clip-vit-b32-int8`（文本塔 + CLIP ViT-B/32，512 维，约 602 MB）；模型**不入库**：首次运行前执行 `scripts/fetch-embedding-model.ps1` 下载到 `<app_data>/models/{distiluse-base-multilingual-cased-v2,multilingual-clip-vit-b32}/`（可用 `PKE_EMBED_MODEL_DIR` / `PKE_IMAGE_MODEL_DIR` 指定）；任一模型缺失桌面端启动失败（不降级纯文本/占位）；旧库/旧 collection 首次检索自动重建向量索引（`rebuild_vectors`，含 `image` 命名向量）；**W6：CLIP 图片塔延迟加载**（启动只校验文件存在，首次图片向量化/以文搜图才建会话，约 2.3s 一次性；`prewarm` 只预热文本+Qdrant）；**检索类型默认「文本」**（文本筛选只含非图片块，后端同时跳过图片向量通道，不触发图片塔；切「全部」/「图片」才用图片）；ORT CPU arena 关闭；详见 DEC-20261219-48 / DEC-20261221-53 / DEC-20261227-65。 |
| 导出范围 | `kb_export`（默认 `include_index=true`）含 `kb.sqlite3`、`files/**`、可选 cache 与索引快照 `kb/index/**`（`manifest.index.tantivy=true`）；快照失败时降级为不含索引并带 `index_warning`。导入优先 `restore` 快照，失败/无快照则标 `stale` 并整库重建；Qdrant 快照体积/耗时与磁盘峰值在 W5 性能验收验证（DEC-20261221-52/54）。 |
| 自动监听 | 打开知识库（或切换）后 `notify` watcher 始终运行并即时响应外部资源管理器的新增/修改/删除/改名（约 500ms 去抖）；同时 best-effort 立即触发一次全量增量对账拾取离线变化。`watch.active_sync` 为兼容字段、固定 `true`，设置页不再提供开关；应用内 `fs_*` 写操作始终主动入队。`watch.interval_secs` 只是 watcher 漏事件/离线等场景的周期兜底对账间隔，不是正常同步的等待周期（改它不会让常规 Explorer 操作变慢或变快）（DEC-20261221-51 + DEC-20261225-58 + DEC-20261226-59）。 |
| 历史复现与设置 | 历史“复现”在历史页加载 `history_get` 的完整快照：总结模式显示当时完整 `summary` 回答（含引用/降级），测试模式显示完整 `prompt` 提示词包；不重新检索、不新建检索标签。`history_list` 轻量返回 `summary/prompt=null`。旧记录或旧版本快照无完整字段时回退 `result_summary`/`hits` 并提示；`alive=false` 仅禁跳转，摘要仍按当时内容展示。历史/检索命中点击统一：文本走内置预览，非文本先进入保护/操作弹层（系统应用打开/定位/手动更新/删除/强制显示）。设置页暴露存储地址/历史上限/混合权重/RRF/`top_k_options`/预览字符/返回条数，检索请求实时读取这些默认值；设置导入后自动重载表单。Embedding 当前固定 distiluse + CLIP，设置页只读展示；分块策略可改但需 `kb_rebuild`（DEC-20261225-58/59）。 |
| 文件预览与格式定位 | 知识依据浏览页、检索命中卡、历史命中点击统一：image/pdf/docx/xlsx/other 默认进入保护/操作弹层（用系统应用打开/打开所在位置/手动更新/删除/强制显示/关闭），不直接读文本也不默认系统直开；仅“强制显示”才读取文本。PDF 为真实页级定位；DOCX 按显式分页符/lastRenderedPageBreak 近似 `SourceLocation.pdf(page)`。旧 DOCX 由 `native-2` 缓存版本 + migration 0003 标记 `parse_status=pending,index_status=stale` + 打开库即时对账重解析修复；解析前 UI 对 docx 旧 `text` 定位兜底显示 `P1`（DEC-20261225-58/59）。 |
| 首次检索较慢 | 首次打开旧库/升级后首次检索可能触发向量索引自动重建（旧 collection 缺 `image` 命名向量或模型维度变化，逐块重嵌入）、CLIP/ORT 模型首次加载预热、Qdrant collection/索引加载、OS 磁盘缓存冷启动，并可能与打开时的初始同步/旧 DOCX 重解析叠加；后续检索复用热模型/索引/缓存而明显更快（DEC-20261226-59；W5 性能项）。 |
| 检索性能与并发（W5-B） | 极简检索走 `build_minimal_search_service`（不解析 LLM/密钥）；collection 校验进程内缓存（`recreate_collection`/`restore` 失效）；无图片块跳过 CLIP 文本塔；候选块 `chunk_get_many` 批量读；查询嵌入 64 槽缓存 + 8ms/目标 5 动态合批（`OnnxEmbedder`；查询塔 8 线程、关 memory pattern/自旋、同批相同查询去重）；桌面历史后台单线程 FIFO 写入（独立 SQLite 连接、`synchronous=NORMAL`，检索不再等 fsync；历史页可能极短延迟看到最新记录）；启动后后台 `Services::prewarm()` 只预热文本模型/Qdrant（W6：不再预热图片塔；ORT CPU arena 关闭）。**W6 优化后复测（2026-12-27，DEC-20261227-65）：P-01 p95 52.65ms/p50 33.93ms ✓；P-02 ≈247 文件/分 ✓；P-04 日常节奏（`human_cadence_1s`，≥1s 间隔）1.50×（边界），严格同时并发 p95/single_p50 2.18×（同查询 1.03×、p95/p95 1.41×）按用户口径不作阻塞；P-05 空闲 190.1MB ✓；P-06 日常启动 4677.4ms ✓（首启 7501.4ms 仅参考）**；检索召回（W6，DEC-20261227-66）：BM25 改为 jieba 逐词析取（TermQuery Should）+ 查询标点清洗 + `rel_path` 文件名子串命中（CJK 词 boost 3.0）；sidecar 解析 `request_timeout` 60→300s（548 页 PDF 抽取图解析 ~113s）；建库全局串行（`KB_BUSY`）且 UI 锁到 `kb://op-done`；W6 三轮（DEC-20261227-68）：`kb_rebuild`/`kb_merge` 后 UI 全局 hook 自动 `kb_switch` 重开当前库（修复 KB_NOT_FOUND）；`index://status` 由 settings（待重建→Stale）与 rebuild worker（Indexing→Idle/Stale）发送；高级配置页内待重建提示 + 注释；Embedding 仅环境变量+重启 profile（无运行期热切换）；导出对话框需 `dialog:allow-save`；详见 `bench/README.md`、`docs/w6-acceptance-report.md`。 |
| 快照与导出导入磁盘（W5-B2） | collection 单段收敛（新建设 `default_segment_number=1` + WAL 4MiB；旧库 `ensure_collection`/快照前自动 PATCH 并等合并）：新库 `qdrant.snapshot` 约 107 MiB（旧库约 163 MiB，残余为 2 命名向量 + payload 各 32MiB 页文件；契约 §6/格式不变），Tantivy 约 0.14 MiB；zip 约 1.0 MiB、`.export-tmp` 峰值约 108 MiB、导入约 1.6s。快照下载边写盘边算 SHA-256；导出/导入结束清理 `.export-tmp`/`.import-tmp` 空目录（DEC-20261226-63/64）。 |
| 便携包与内嵌 Python（W6，DEC-20261227-69） | 便携包 `resources/python/` 内嵌 Python 3.12.1 运行时 + 解析依赖 + perknow_parsers（`scripts/prepare-python-runtime.ps1` 生成；`services.rs::sidecar_config` 优先随包 Python，开发态仍用仓库 `python/parsers/src`；可用 `PERKNOW_PARSERS_PYTHONPATH` 覆盖）；便携包 README 模板 `docs/portable-readme.txt`（`<app_data>`=`%APPDATA%\com.perknowbase.desktop`，不是 `%LOCALAPPDATA%`；模型文件/ONNX 输入输出/维度；SmartScreen 未签名处理：zip 先 `Unblock-File` 或“更多信息→仍要运行”+ SHA-256 校验）。新 zip **704,642,711 B，sha `873e805d…6493`**；包内含 `启动 PerKnowBase.cmd`：解压目录带 Low Mandatory Level 时复制 exe+onnxruntime.dll 到 `%LOCALAPPDATA%\PerKnowBase`（普通完整性）并以 `PERKNOW_RESOURCES_DIR=<解压目录>\resources` 启动（修复双击无反应/仅管理员能启动，DEC-20261227-70）；README 情况 A（SmartScreen）与情况 B（Low IL）区分。W6 再修（DEC-20261227-71）：sidecar spawn 加 Windows CREATE_NO_WINDOW（不再弹 python.exe 黑窗；关窗会杀 sidecar 导致建库解析全败/0 块）；KB create worker 发 index://status（Indexing 进度 → Idle/Stale）；新 zip 704649184 B，sha `bde86416…15a2`（DEC-20261227-72）：随包 Python 先复制到 `<app_data>/python-runtime`（普通完整性）再启动 sidecar——Low 标签 python.exe 以低完整性运行会因不能写 AppData 解析缓存而报 `sidecar 内部异常`（建库全部 failed）；source stamp 未变不重拷。W6 再修（DEC-20261227-73）：融合/重建期间 `sync_trigger` → `KB_BUSY`；`kb_merge`/`kb_rebuild` 前确保无同步在跑并停 watcher；（UI 刷新遇 `SYNC_IN_PROGRESS` 改为等待既有同步）。新 zip 704656354 B，sha `c3704c24…52e2`。 |
| 新依赖与边界 | W3/W4 的 `reqwest`、`notify`、`keyring`/加密库等新依赖一律先 DEC → 登记 `LICENSES/THIRD-PARTY.md` → 再改 `Cargo.toml`/`package.json`（BAN-20）；MinerU 保持独立进程 + JSON-RPC，AGPL 边界不变。 |
| E2E 与本机测试 | W5-D 已安装 Playwright 1.65.2 对应 Chromium 1255，本机 `pnpm --dir apps/ui test:e2e` **23 passed**（W6 增默认类型文本用例）（纯前端 vite preview + mock Tauri IPC，非真实 Tauri 窗口）；CI 已新增 `e2e-ui-mock` 作业，待远端确认及管理员决定是否纳入 required checks。真实 Tauri 窗口/安装包/管理员 UAC/断网等验收归 W6-A2/A6（`tests/e2e/compat-checklist.md` 尚未回填）。sidecar round-trip 长路径失败已修复（DEC-20261221-57）；`multiformat_fixtures` 需本机 Python 依赖已安装。`bench/run-perf.ps1` 已修复 PS 5.1 参数与临时目录问题；W6 P-04 结论见上（日常节奏 1.50× 边界；严格同时并发 2.18× 未达 1.5×，按用户口径不作阻塞）。 |

本文属共享模块，改动走 PR + `[shared]` 并在 `decisions.md` 留痕（见 DEC-20261030-23）；保持简短，规则正文留在被指文件。
