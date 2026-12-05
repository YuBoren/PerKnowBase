# STATUS — 项目进度与交接

> **用途**：新会话/新成员的第一站，回答“现在做到哪、下一步做什么、卡在哪”。只写**当前状态**，不写历史与理由（理由在 [`decisions.md`](decisions.md)）。
> **更新**：每个任务结束前由执行者花 2 分钟更新；只改状态、链接、下一步。
> **状态**：`未开始` / `进行中` / `待审核` / `完成` / `阻塞`。

## 1. 当前状态

| 项 | 值 |
|---|---|
| 阶段 | Phase-0 **已收尾**（契约冻结 + 工程骨架）；下一阶段 Phase-1（W1） |
| 契约版本 | `0.1.0` **已冻结（2026-12-05）**；B/C/D 已签，A 收尾完成（DEC-20261205-29） |
| 分支 | ybr(开发分支，master为稳定分支) |
| 下一里程碑 | W1：B `crates/index` 进程/索引骨架、C `pipeline`/`sync` 骨架、A storage/service 端口、D 前端接线（见 §4） |
| 更新日期 | 2026-12-05 |

## 2. 契约完成度

| 项 | 位置 | 状态 | 负责 | 备注 |
|---|---|---|---|---|
| 契约总览/命名/版本 | `contracts/README.md` | 完成 | A | 已标 0.1.0 冻结；§6 schema 使用说明 |
| 接口契约（trait/命令/事件/错误码） | `contracts/interface-contracts.md` | 完成 | A | 39 命令、7 事件、30 错误码、sidecar v1.0；冻结前修订见 DEC-20261205-29 |
| 数据模型（对象/枚举/表/索引/导出） | `contracts/data-model.md` | 完成 | A | 库级 12 表 + 应用级 3 表；缓存布局与抽取图基准已定 |
| Qdrant 进程契约 | `data-model.md` §3.1.1 | 完成 | A 起草（PX-01），B 审核 | DEC-20261031-25 已转 `Accepted` |
| 架构边界与禁令 | `contracts/architecture-boundaries.md` | 完成 | A | 22 条禁令、依赖矩阵；`search → pipeline(Embedder)` 例外（F1） |
| 变更记录 | `contracts/CHANGELOG.md` | 完成 | A | 0.1.0 已冻结 + 冻结前修订清单 |
| JSON Schema 五件套 | `contracts/schemas/` | 完成 | A（PA-03/PA-04） | 5 个 schema + 6 个示例；用法见 `contracts/README.md` §6 |
| Rust 类型实现 | `crates/contracts` | 完成 | A（PA-05） | 全部领域类型 + 版本常量；D-9 4 处 `ts` 派生已复核；新增 `PathUpdate`、`ParserHealth.uptime_ms` |
| TS 类型与命令 client 生成链 | `apps/ui/src/lib/tauri-api`、`scripts/gen-types.*` | 完成 | D（PD-03） | 39 命令 / 7 事件 / **157 类型**；重跑 hash 一致 |
| 集成 fixtures | `tests/integration/fixtures/` | 完成 | C（PC-03） | 12 个样例 + `manifest.json` 期望清单 + 自检脚本；大样例走 `remote/` |
| sidecar 黄金报文样例 | `tests/mocks/sidecar/` | 完成 | C（PC-02） | 16 个样例（5 方法对 + 6 错误码）；`python/parsers` 可回放并通过 schema 校验 |
| 契约评审签字 | `docs/contract-review-0.1.0.md` | 完成 | A 组织（PX-02），B/C/D 审核 | B（2026-11-09）、C（2026-12-05）、D（2026-12-05）已签；A 裁决见 §7/DEC-20261205-29 |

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
| PB-01 | 审核 B 段契约：索引/检索/LLM/历史接口（`interface-contracts.md` §3.7/§3.8）、Qdrant payload 与 Tantivy（`data-model.md` §3.1/§3.2）、Qdrant 进程契约（配合 PX-01） | 完成 | `docs/contract-review-0.1.0.md` §4.4 + 签字（2026-11-09）；F4/F5 已冻结前修，F1/F2 已裁决，F3/F6/F7 转 0.1.1 |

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
| PD-03 | 命令 client 生成链（`ts-rs` 接入并产出一次） | 完成 | `scripts/gen-types.ps1` + `scripts/gen-types.mjs`；`lib/tauri-api`（39 命令 / 7 事件 / 157 类型，重跑 hash 一致）；前置为 `crates/contracts` 4 处 `ts` 派生（D-9） |
| PD-04 | E2E 框架骨架 | 完成（未实跑） | `tests/e2e`（Playwright 配置 + 3 条壳冒烟；`playwright test --list` 通过；浏览器未安装） |

### 3.5 跨角色

| ID | 任务 | 状态 | 交付物 |
|---|---|---|---|
| PX-01 | Qdrant 进程契约补全（A 起草，B 审核）：启动、端口回退、重启、单实例、数据目录迁移 | 完成 | `data-model.md` §3.1.1 + DEC-20261031-25（`Accepted`） |
| PX-02 | 契约评审与签字（A 组织，B/C/D 审核） | 完成 | `docs/contract-review-0.1.0.md`（B/C/D 已签；A 收尾完成，0.1.0 已冻结） |

## 4. 下一步（Phase-1 / W1，按优先级）

1. **B**：`crates/index` 索引骨架 + Qdrant 进程实现（按 `data-model.md` §3.1.1 逐条落地）；同时把 F3/F6/F7 纳入 0.1.1（`chunk_get_many`、`mtime` 下推 / `rel_path_prefix`、`WarningCode`）。
2. **C**：`crates/pipeline`（txt/md/ipynb 解析 + `Chunker`）与 `crates/sync` 路由骨架；黄金报文按冻结后的 `rel_path`/health 形态对齐（已基本一致）；`fixtures/manifest.json` 的期望交 D 在 `scenarios/parse-matrix` 执行。
3. **A**：Phase-1 起步补 `crates/storage` 的 `MetadataRepo` 端口与迁移 runner（含 `kb_meta_incr_index_version`）、`crates/kb`/`crates/settings` 服务骨架；命令按 `commands/table.rs` 的 `Pending` 列表逐个接上（载荷键 `payload`）。
4. **D**：用 `lib/tauri-api` 的 `commands`/`EventPayloads` 接 `app_info` 版本闸门与 `sync://progress`/`index://status` 订阅；装 Chromium 后跑一次 E2E；生成物随 `PathUpdate`/`ParserHealth.uptime_ms` 重新生成一次。
5. **A（CI）**：`ci.yml` 增 `python` 作业：sidecar 单测 + fixtures 自检进门槛。
6. **契约维护**：0.1.0 已冻结；上述 F3/F6/F7、C-1/C-4/C-6/C-8/C-9、D-3/D-5/D-6/D-7 统一进 **0.1.1**，按 `contracts/README.md` §2/§3 走 DEC + PR。

## 5. 阻塞与待决

- **本机验证缺口**：`cargo clippy/test --workspace` 本机仍受 `libsqlite3-sys` 的 `cl.exe`/`c1.dll` 环境限制；**CI 是最终闸门**，W1 首推后确认。
- **e2e 未实跑**：`tests/e2e` 已可发现（3 条用例），本机未装 Chromium；Phase-1 由 D 补跑，CI 暂无 e2e 作业。
- **A 已复核并关闭**（2026-12-05）：`crates/contracts` 4 处 `ts` 派生（D-9）、`tauri.conf.json` 的 `frontendDist`、`LICENSES/THIRD-PARTY.md` §2 前端依赖。
- **评审缺口已裁决**：冻结前项见 DEC-20261205-29；剩余 B（F3/F6/F7）、C（C-1/C-4/C-6/C-8/C-9）、D（D-3/D-5/D-6/D-7）转 0.1.1，W1 前完成契约增量。
- **CI 缺 python 作业**：`python/parsers` 63 项单测与 `tests/integration/fixtures/check_fixtures.py` 尚未进门禁（A 在 W1 补）。
- **LICENSES §3**：Phase-1 依赖（qdrant-client / tantivy / ort / notify / reqwest / zip / keyring 等）选型已确认；W1 逐项引入时补 DEC 与许可结论；MinerU 仍按独立进程 + JSON-RPC 使用（AGPL 边界不变）。
- 需求侧开放问题（历史上限、回收站、移动端、OCR）已确认按 `decisions.md` §5 建议执行，不阻塞 W1。

## 6. 交接约定

**新会话/新 Agent 的阅读顺序**：`AGENTS.md` §1 → 本文件 → `decisions.md` §3 索引 → 与你任务相关的契约章节 → 代码。

**更新规则**：

1. 只改状态、链接、下一步；不写过程、不贴日志、不写“本次修改了…”。
2. 一条任务一行；完成的移到 §2/§3 并标 `完成`（不删除，便于对照）。
3. 影响他人的取舍写 `decisions.md`，本文件只留一句“见 DEC-xxx”。
4. 阻塞要写清“缺什么、谁来解、下一步动作”，否则视为未阻塞。
5. 新增根目录文件、计划外目录或模块时，同步更新 `docs/project-structure.md`（见 `AGENTS.md` §4.3）。
