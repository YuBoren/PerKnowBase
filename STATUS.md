# STATUS — 项目进度与交接

> **用途**：新会话/新成员的第一站，回答“现在做到哪、下一步做什么、卡在哪”。只写**当前状态**，不写历史与理由（理由在 [`decisions.md`](decisions.md)）。
> **更新**：每个任务结束前由执行者花 2 分钟更新；只改状态、链接、下一步。
> **状态**：`未开始` / `进行中` / `待审核` / `完成` / `阻塞`。

## 1. 当前状态

| 项 | 值 |
|---|---|
| 阶段 | Phase-0：契约冻结 + 工程骨架（不写业务实现） |
| 契约版本 | `0.1.0`（**B/C/D 已签**；A 待把 DEC 转 `Accepted` 并在 CHANGELOG 标“已冻结”） |
| 分支 | ybr(开发分支，master为稳定分支) |
| 下一里程碑 | A 收尾冻结（DEC → `Accepted`、CHANGELOG）→ B/C 骨架并行；D 的 PD-01~04 已交付 |
| 更新日期 | 2026-12-05 |

## 2. 契约完成度

| 项 | 位置 | 状态 | 负责 | 备注 |
|---|---|---|---|---|
| 契约总览/命名/版本 | `contracts/README.md` | 完成 | A | 新增 §6 schema 使用说明 |
| 接口契约（trait/命令/事件/错误码） | `contracts/interface-contracts.md` | 完成 | A | 39 命令、7 事件、30 错误码、sidecar v1.0 |
| 数据模型（对象/枚举/表/索引/导出） | `contracts/data-model.md` | 完成 | A | 库级 12 表 + 应用级 3 表 |
| Qdrant 进程契约 | `data-model.md` §3.1.1 | **待审核** | A 起草（PX-01），B 审核 | 启动/端口回退/单实例/健康/重启/关闭/目录迁移/版本升级；DEC-20261031-25 |
| 架构边界与禁令 | `contracts/architecture-boundaries.md` | 完成 | A | 22 条禁令、依赖矩阵 |
| 变更记录 | `contracts/CHANGELOG.md` | 完成 | A | 0.1.0 + 预冻结补齐条目 |
| JSON Schema 五件套 | `contracts/schemas/` | 完成 | A（PA-03/PA-04） | 5 个 schema + 6 个示例；用法见 `contracts/README.md` §6 |
| Rust 类型实现 | `crates/contracts` | 完成 | A（PA-05） | 全部领域类型 + 版本常量；`ts` feature 已由 D 接入（补 4 处派生 + 156 项导出测试，待 A 复核） |
| TS 类型与命令 client 生成链 | `apps/ui/src/lib/tauri-api`、`scripts/gen-types.*` | 完成 | D（PD-03） | 39 命令 / 7 事件 / 156 类型；`version.ts` 已产出（校验脚本不再 `[skip]`）；依赖 `crates/contracts` 的 4 处 `ts` 派生（评审 D-9，待 A 复核） |
| 集成 fixtures | `tests/integration/fixtures/` | 完成 | C（PC-03） | 12 个样例 + `manifest.json` 期望清单 + 自检脚本；大样例走 `remote/` |
| sidecar 黄金报文样例 | `tests/mocks/sidecar/` | 完成 | C（PC-02） | 16 个样例（5 方法对 + 6 错误码）；`python/parsers` 可回放并通过 schema 校验 |
| 契约评审签字 | `docs/contract-review-0.1.0.md` | 完成（待 A 收尾） | A 组织（PX-02），B/C/D 审核 | A 自查已过；B（2026-11-09）、C（2026-12-05）、D（2026-12-05）已签；D 意见见 §4.6（D-1~D-11） |

## 3. 任务看板（Phase-0，按角色）

> 状态：`未开始 / 进行中 / 待审核 / 完成 / 阻塞`。编号按角色：`PA` 平台、`PB` 检索、`PC` 数据管线、`PD` 前端、`PX` 跨角色。

### 3.1 A — 平台与知识库生命周期

| ID | 任务 | 状态 | 交付物 |
|---|---|---|---|
| PA-01 | 契约初稿（接口 / 数据模型 / 架构边界 / CHANGELOG） | 完成 | `contracts/*.md` |
| PA-02 | 文档治理（AGENTS / STATUS / project-structure / migrations 说明） | 完成 | 各文档 |
| PA-03 | JSON Schema 五件套（settings / manifest / events / sidecar） | 完成 | `contracts/schemas/`（5 schema + 6 示例） |
| PA-04 | schema 使用说明（是什么 / 怎么用 / CI 如何校验 / 示例） | 完成 | `contracts/README.md` §6 |
| PA-05 | `crates/contracts` 类型骨架 + `CONTRACT_VERSION` | 完成 | `crates/contracts`（16 个模块、30 错误码、7 事件） |
| PA-06 | `crates/core` 基础（`EventSink`/`CancelToken`/路径校验/哈希/时间/错误构造） | 完成 | `crates/core` |
| PA-07 | Rust workspace + crates 空壳（`Cargo.toml`、toolchain、各 crate 骨架） | 完成 | 根 `Cargo.toml`、`rust-toolchain.toml`、12 个 crate、`package.json`/`pnpm-workspace.yaml` |
| PA-08 | Tauri 壳骨架 + 命令注册空表 + `app_info` | 完成 | `apps/desktop/src-tauri`（39 条命令登记；`app_info` 已实现） |
| PA-09 | SQLite migrations `0001_init.sql`（app / kb 两条链） | 完成 | `crates/storage/migrations/{app,kb}/0001_init.sql`（3 / 12 表） |
| PA-10 | `scripts/` 校验脚本 + CI | 完成 | `scripts/`（5 个脚本 + 2 个 Python 辅助）、`.github/workflows/ci.yml`、PR 模板 |
| PA-11 | `LICENSES/THIRD-PARTY.md` 依赖许可清单 | 完成 | `LICENSES/THIRD-PARTY.md` |

### 3.2 B — 检索与 AI 链路

| ID | 任务 | 状态 | 交付物 |
|---|---|---|---|
| PB-01 | 审核 B 段契约：索引/检索/LLM/历史接口（`interface-contracts.md` §3.7/§3.8）、Qdrant payload 与 Tantivy（`data-model.md` §3.1/§3.2）、Qdrant 进程契约（配合 PX-01） | 待审核 | 审核意见（PR）+ 在 `docs/contract-review-0.1.0.md` 签字（B 2026-11-09 已签，附 F1–F7：F4/F5 需冻结前改，F1/F2/F6 须 W1 前定，见该文件 §4.4） |

### 3.3 C — 数据管线与同步

| ID | 任务 | 状态 | 交付物 |
|---|---|---|---|
| PC-01 | 审核 C 段契约：sidecar 协议（`interface-contracts.md` §6）、`FileNode`/`ParsedDocument`/`DocumentChunk`/`SyncEvent`（`data-model.md` §2.2/§2.4/§2.5/§2.10）、缓存布局（§7） | 完成 | `docs/contract-review-0.1.0.md` §4.5（10 条缺口 C-1~C-10）+ §5 签字；DEC-20261031-25/26 确认 |
| PC-02 | `python/parsers` 协议 echo 骨架（`protocol.py` + NDJSON）+ 黄金报文样例 | 完成 | `python/parsers`（protocol/models/server/__main__ + 63 项单测）、`tests/mocks/sidecar/` |
| PC-03 | 集成 fixtures（样例文件 + 期望结果清单） | 完成 | `tests/integration/fixtures/`（12 样例 + `manifest.json` + 生成/自检脚本） |

### 3.4 D — 前端基础设施与质量

| ID | 任务 | 状态 | 交付物 |
|---|---|---|---|
| PD-01 | 审核命令/事件与生成契约（`interface-contracts.md` §4/§5、生成规则、mock 规范） | 完成 | 审核意见 `docs/contract-review-0.1.0.md` §4.6（D-1~D-11）+ 签字（2026-12-05） |
| PD-02 | React 壳 + 路由 + 状态骨架 | 完成 | `apps/ui`（React 19 + Vite 6 + hash 路由 + zustand 切片 + 共享组件 + 11 项单测）；`tauri.conf.json` 改 `../../ui/dist`；`placeholder-dist` 已删；本地 typecheck/lint/test/build 全绿 |
| PD-03 | 命令 client 生成链（`ts-rs` 接入并产出一次） | 完成 | `scripts/gen-types.ps1` + `scripts/gen-types.mjs`；`lib/tauri-api`（39 命令 / 7 事件 / 156 类型，重跑 hash 一致）；前置为 `crates/contracts` 4 处 `ts` 派生（D-9） |
| PD-04 | E2E 框架骨架 | 完成（未实跑） | `tests/e2e`（Playwright 配置 + 3 条壳冒烟；`playwright test --list` 通过；浏览器未安装） |

### 3.5 跨角色

| ID | 任务 | 状态 | 交付物 |
|---|---|---|---|
| PX-01 | Qdrant 进程契约补全（A 起草，B 审核）：启动、端口回退、重启、单实例、数据目录迁移 | **待审核** | `data-model.md` §3.1.1 + DEC-20261031-25 |
| PX-02 | 契约评审与签字（A 组织，B/C/D 审核） | 完成（待 A 收尾） | `docs/contract-review-0.1.0.md`（B 2026-11-09、C 2026-12-05、D 2026-12-05 已签；A 待转 DEC、标 CHANGELOG） |

## 4. 下一步（按优先级）

1. **A 收尾冻结**：B（2026-11-09）、C（2026-12-05）、D（2026-12-05）均已签。A 需把 DEC-20261031-25/26 与 DEC-20261205-28 转 `Accepted`，`contracts/CHANGELOG.md` 标 0.1.0“已冻结”；并复核 D 在 `crates/contracts` 补的 4 处 `ts` 派生（评审 D-9，PD-03 前置）与 `LICENSES/` §2 前端依赖登记。D 的冻结前条件（D-1/D-2/D-4/D-8/D-10/D-11）见 `docs/contract-review-0.1.0.md` §4.6.2。C 的 C-1~C-10 见 §4.5.2。
2. **B**：`crates/index` 空 trait → Qdrant 进程实现骨架（按 §3.1.1 逐条落地）+ PB-01 审核。
3. **C**：PC-01/02/03 已完成（评审意见 + 签字、sidecar 骨架 + 黄金报文、fixtures + 期望清单）。等 A 对 C-2/C-3/C-7 的裁决后同步 `tests/mocks/sidecar/` 的 `rel_path` 与 health 形态；W1 起 `crates/pipeline`（txt/md/ipynb 解析 + `Chunker`）与 `crates/sync` 路由骨架；`fixtures/manifest.json` 的期望交 D 在 `scenarios/parse-matrix` 执行。
4. **D**：PD-01~04 已交付（签字、壳、生成链、E2E 骨架）。Phase-1：用 `lib/tauri-api` 的 `commands`/`EventPayloads` 接 `app_info` 版本闸门与 `sync://progress`/`index://status` 订阅；装 Chromium 后跑一次 E2E；`fixtures/manifest.json` 的期望在 `tests/integration/scenarios/parse-matrix` 执行（等 C 的 pipeline）。
5. **A**：Phase-1 起步补 `crates/storage` 的 `MetadataRepo` 端口与迁移 runner、`crates/kb`/`crates/settings` 服务骨架；命令按 `commands/table.rs` 的 `Pending` 列表逐个接上。
6. **CI 重跑**：workflow 语法已修（DEC-20261031-27），推送后重跑一次；`ui`/`gen-diff` 两条作业因 `apps/ui` 与 `scripts/gen-types.ps1` 已存在将**真正执行**（不再空转），需确认 `rust`、`contracts`、`guards`、`ui`、`gen-diff` 五条首绿。

## 5. 阻塞与待决

- **CI 首跑未完成**：首推因 workflow 语法被 GitHub 拒绝（job 级 `if` 不支持 `hashFiles`），已修并记 DEC-20261031-27；修复后需重跑一次，确认 `rust`（fmt/clippy/test）与 `contracts`/`guards` 作业首绿。
- **本机验证缺口**：沙箱默认拒绝 `cargo` 创建 `rustc` 子进程、`node`/`pnpm` 创建子进程，需放宽沙箱后才能跑。本轮已跑：`cargo fmt --all --check`（通过）、`cargo clippy -p perknow-contracts -p perknow-core --all-targets -- -D warnings`（通过）、`perknow-contracts` 的 `ts` 特性 156 项测试（通过）、五个校验脚本（全通过）、`pnpm --dir apps/ui typecheck/lint/test/build`（全绿）、`gen-types` 重跑 hash 一致。**未跑通**：`cargo clippy/test --workspace`（`libsqlite3-sys` 的 `cl.exe` 无法加载 `c1.dll`，环境限制而非代码错误）。**CI 仍是最终闸门**。
- **e2e 未实跑**：`tests/e2e` 已可被发现（3 条用例），但本机未安装 Chromium（`pnpm --dir apps/ui exec playwright install chromium`）；CI 暂无 e2e 作业（Phase-1 由 D 补）。
- **待 A 复核的三处跨目录改动**（用户已授权本轮保留，2026-12-05）：`crates/contracts` 的 4 处 `ts` 派生（评审 D-9，PD-03 前置，4 行、不改字段/取值）、`apps/desktop/src-tauri/tauri.conf.json`（PD-02 任务明确要求：`frontendDist` → `../../ui/dist`、删 `placeholder-dist`）、`LICENSES/THIRD-PARTY.md` §2（前端依赖按实际版本登记）。
- **D 段契约缺口待 A 裁决**：D-1（invoke 载荷键，D 暂按 `payload` 生成）、D-2/D-10/D-11（文档 PATCH）、D-4（`kb_delete.keep_export` 签名）、D-8（`events.schema` 枚举化 + 事件映射说明）、D-9（4 处 `ts` 派生）；D-3/D-5/D-6/D-7 在 W1 前补。见 `docs/contract-review-0.1.0.md` §4.6.2。
- **C 段契约缺口待 A 裁决**：C-1~C-10（`docs/contract-review-0.1.0.md` §4.5.2）。C-2（`health` 返回形态）/ C-3（`parse_file` 补 `rel_path`）/ C-7（-32001 不可重试）建议冻结前改；C-5（缓存根与缓存键）/ C-10（文档抽取图的位置基准）冻结前定口径；其余为 PATCH 澄清。`python/parsers` 与黄金报文已按 C-3 实现，A 若驳回只需删 1 个字段 + 1 个样例键。
- **CI 缺 python 作业**：`python/parsers` 的 63 项单测与 `tests/integration/fixtures/check_fixtures.py` 目前只能本地跑，未进门槛（`ci.yml` 归 A）。
- **本轮改动已提交（D）**：`Agent-Task: PD-01,PD-02,PD-03,PD-04,PX-02`、`Agent-Decision: DEC-20261205-28`；**未 push**（等 A 复核 4 行 `ts` 派生与 `LICENSES` §2 后由 A/用户决定 PR）。
- 待用户确认：`LICENSES/THIRD-PARTY.md` §3 的 Phase-1 依赖（qdrant-client / tantivy / ort / notify / reqwest / zip / keyring 等）选型与许可；MinerU（AGPL）以独立进程使用的边界。
- 开放问题见 [`decisions.md`](decisions.md) §5（历史上限、回收站、移动端构造、OCR 预留）。

## 6. 交接约定

**新会话/新 Agent 的阅读顺序**：`AGENTS.md` §1 → 本文件 → `decisions.md` §3 索引 → 与你任务相关的契约章节 → 代码。

**更新规则**：

1. 只改状态、链接、下一步；不写过程、不贴日志、不写“本次修改了…”。
2. 一条任务一行；完成的移到 §2/§3 并标 `完成`（不删除，便于对照）。
3. 影响他人的取舍写 `decisions.md`，本文件只留一句“见 DEC-xxx”。
4. 阻塞要写清“缺什么、谁来解、下一步动作”，否则视为未阻塞。
5. 新增根目录文件、计划外目录或模块时，同步更新 `docs/project-structure.md`（见 `AGENTS.md` §4.3）。
