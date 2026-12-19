# 项目结构规划（project-structure）

> 状态：**规划稿，不含实现代码**。第 0 周只建目录、空 crate 与文档指针；实现按第 1 周起的进度表推进。
> 依据：`立项报告草稿.md` 四层架构 + `contracts/architecture-boundaries.md` 依赖矩阵 + `任务分工建议.md` 所有权。
> 目标：四个人在各自分支上，**不读对方代码也能确定自己的文件该放哪**。
> **维护**：新增根目录文件、计划外目录或模块，必须在同一 PR 更新本文件（目录树 + 归属 + 建仓顺序），见 `AGENTS.md` §4.3。

---

## 1. 顶层目录

```
PerKnowBase/
├─ AGENTS.md                     # 智能体入口（只指路，不写规则正文）
├─ STATUS.md                     # 进度与交接（当前状态/下一步/阻塞）
├─ 立项报告草稿.md                # 需求/验收 SSOT
├─ 任务分工建议.md                # 所有权与节奏
├─ decisions.md                  # 异步决策日志（跨分支/跨 Agent 上下文）
├─ contracts/                    # 接口/数据/边界契约（宪法）
│  ├─ README.md
│  ├─ interface-contracts.md
│  ├─ data-model.md
│  ├─ architecture-boundaries.md
│  ├─ CHANGELOG.md
│  └─ schemas/                   # 已建：五件套 *.schema.json + examples/
├─ docs/
│  ├─ project-structure.md       # 本文件
│  ├─ acceptance-traceability.md # FR→验收→责任人→契约/测试 追溯矩阵（立项报告“目标达成判定”第 7 条）
│  ├─ contract-review-0.1.0.md   # PX-02 评审记录与签字表
│  └─ decisions/                 # 决策日志按年归档（见 decisions.md §1.3）
├─ crates/                       # Rust workspace（后端全部逻辑）
├─ apps/
│  ├─ desktop/                   # Tauri 壳（A）
│  └─ ui/                        # React 前端（D 主，A/C 页面）
├─ python/
│  └─ parsers/                   # MinerU sidecar（C）
├─ tests/
│  ├─ integration/               # 跨模块集成（D 牵头）
│  ├─ mocks/                     # 协议级 mock：sidecar 黄金报文（C）、mock LLM（B，Phase-1）
│  └─ e2e/                       # 端到端与跨平台冒烟
├─ scripts/                      # 生成/校验脚本（A + D）
├─ LICENSES/                     # 第三方许可清单（A，Phase-0 建；至少含 THIRD-PARTY.md）
├─ Cargo.toml                    # workspace
├─ rust-toolchain.toml
├─ package.json / pnpm-workspace.yaml
└─ .github/workflows/            # CI（A）
```

**为什么 Rust 用 workspace 而不是单 crate**：四人需要物理隔离的编译单元与依赖边界；crate 边界即架构边界，CI 可直接检查依赖方向；编译可并行，避免“改前端等后端全量编译”。

---

## 2. crates/（12 个，对应契约分层）

| 目录 | package | 层 | owner | 职责 | 关键依赖（外部） |
|---|---|---|---|---|---|
| `crates/contracts` | `perknow-contracts` | L0 | A 主持 | 领域类型、枚举、错误码、`CONTRACT_VERSION`；`ts-rs` 导出 | `serde`, `ts-rs`, `uuid` |
| `crates/core` | `perknow-core` | L1 | A | `FileId/KbId` 生成、时间/哈希、路径规范化与校验、`EventSink`、`CancelToken`、日志初始化 | `uuid`, `sha2`, `tracing` |
| `crates/storage` | `perknow-storage` | L2 | A | SQLite 连接池、`MetadataRepo`/`AppRepo` 端口与实现、迁移执行、事务 | `rusqlite` 或 `sqlx`, `serde_json` |
| `crates/pipeline` | `perknow-pipeline` | L2 | C | `DocumentParser`（native sidecar 客户端）、`Chunker`、`Embedder`（Hashing / ONNX）、解析缓存 | `ort`（已引入，load-dynamic）、`image`（W4）、`serde_json`、`tokio` |
| `crates/index` | `perknow-index` | L2 | B | Qdrant/Tantivy 适配、进程生命周期、快照、BM25 分词 | `qdrant-client`, `tantivy`, `tantivy-jieba` |
| `crates/llm` | `perknow-llm` | L2 | B | OpenAI 兼容客户端、重试/超时/降级、Prompt 渲染工具 | `reqwest` |
| `crates/kb` | `perknow-kb` | L3 | A | 建库/开关/删除/导入导出/融合/重构编排、`MergeJournal` | `zip` |
| `crates/settings` | `perknow-settings` | L3 | A | 应用级/库级设置、密钥加密、导入导出 | `keyring` 或 `aes-gcm` |
| `crates/fs` | `perknow-fs` | L3 | C | 知识依据浏览与文件操作、路径安全、发 `SyncEvent` | `walkdir` |
| `crates/sync` | `perknow-sync` | L3 | C | `notify` 监听、去抖、`SyncRouter`、增量任务执行 | `notify` |
| `crates/search` | `perknow-search` | L3 | B | `SearchService` 三模式编排、`Retriever`（BM25+向量+RRF）、`PromptBuilder` | — |
| `crates/history` | `perknow-history` | L3 | B | 历史写入/查询/删除/裁剪、软引用快照 | — |

**Phase-1 / W1 现状（2026-12-12）**：12 个 crate + `apps/desktop/src-tauri` 均已进入实现；W1 的建库/解析/分块/BM25/极简检索链路已接通，
`crates/kb` 新增 `ingest.rs`（建库后的入库编排），`apps/desktop` 新增 `commands/search.rs`。依赖方向由 `scripts/check-deps.ps1` 强制。

**每个 crate 的固定内部结构**（Phase-1 起）：

```
crates/<name>/
├─ Cargo.toml
├─ README.md              # 本模块职责、边界、契约引用、测试怎么跑
└─ src/
   ├─ lib.rs              # 唯一公共导出面（pub use），禁止外部访问私有模块
   ├─ model.rs            # 本 crate 私有结构（可选）
   ├─ service.rs          # trait 实现（应用服务层）
   ├─ ingest.rs           # 跨模块编排（可选；如 kb 建库入库）
   ├─ archive.rs          # 导入导出（ZIP + manifest/校验和；kb）
   ├─ ports.rs            # trait 定义（需被上层消费时）
   └─ tests/              # 模块内单测（tests/ 或 #[cfg(test)]）
```

### 2.1 `migrations` 是什么（SQLite 表结构升级脚本）

**定义**：`crates/storage/migrations/` 存的是 **SQLite 的 DDL 脚本**，用来“建表/加列/加索引/重建表”，让**已有数据库**跟上新版本代码。它**不是**数据迁移（搬文件、搬知识库），**不涉及 Qdrant**（Qdrant 的结构变更是重建 collection，见 `contracts/data-model.md` §3.1）。

**两个库、两条脚本链**：

```
crates/storage/migrations/
├─ app/0001_init.sql      # 应用库 app.sqlite3（全局一份：注册表、应用设置）
│  └─ 0002_*.sql ...
└─ kb/0001_init.sql       # 每个知识库的 kb.sqlite3（各一份：元数据、块、历史…）
   └─ 0002_*.sql ...
```

**什么时候执行**：

- **新建知识库**：新建空 `kb.sqlite3`，从 `kb/0001` 顺序执行到最新，得到当前结构的库（相当于“从零建库”，复用同一批脚本）。
- **打开旧知识库**：读 `schema_migrations` 表里已执行的最高版本，只执行比它新的脚本。
- **导入旧导出包**：解压后按包里的 `schema_version` 补齐缺失脚本，再打开；包版本高于应用则拒绝（`KB_SCHEMA_TOO_NEW`）。
- **应用启动**：对 `app.sqlite3` 做同样的“只跑未执行脚本”。

**账本**：`schema_migrations(version, applied_at, checksum)` 记录每个脚本是否执行、执行时间、脚本哈希；`schema_version` 是“已执行的最高版本”（同时写入 `kb_meta` 与导出包 manifest）。checksum 不一致说明历史脚本被改过，拒绝打开（`KB_CORRUPTED`）。

**典型需要迁移的场景**：新增列（如 `chunk.token_count`）、新增表（如 `merge_op`）、新增索引、SQLite 不支持直接修改时“建新表→拷数据→删旧表→改名”、导入旧版本包。

**不需要迁移的场景**：用户创建/删除/融合知识库、修改设置、切换 LLM——这些是数据或文件操作，结构不变。

**硬规则**：只追加、不改已合入脚本；空库必须能顺序跑通（`scripts/check-migrations`）；只有 A 写脚本，B/C 提表需求（PR）。**当前状态（2026-12-19）**：app 链 `0001_init.sql`（3 表）；kb 链 `0001_init.sql`（12 表 17 索引）+ `0002_file_is_dir.sql`（`file_node.is_dir`，0.1.3）；`SCHEMA_VERSION=2` 与 kb 链最高版本一致。

---

## 3. 依赖图（与 architecture-boundaries §2 一致）

```
                 ┌─────────────┐
                 │  contracts  │◄────────────── 所有 crate
                 └─────────────┘
                        ▲
                     ┌──┴──┐
                     │core │◄──── 所有 L2/L3
                     └──┬──┘
        ┌───────────────┼───────────────┬──────────────┐
   ┌────┴────┐     ┌────┴────┐     ┌────┴────┐    ┌────┴────┐
   │ storage │     │pipeline │     │  index  │    │   llm   │   L2
   └────┬────┘     └────┬────┘     └────┬────┘    └────┬────┘
        │               │               │              │
   ┌────┴───────────────┴───────────────┴──────────────┴────┐
   │  L3: kb / settings / fs / sync / search / history      │
   └────────────────────────┬───────────────────────────────┘
                            │
                  ┌─────────┴─────────┐
                  │ apps/desktop (壳) │
                  └─────────┬─────────┘
                            │ Tauri IPC（生成 client）
                  ┌─────────┴─────────┐
                  │     apps/ui       │
                  └───────────────────┘
```

关键约束复述（详见边界文档）：

- `index` 与 `pipeline` **互不依赖**，由 `sync`/`kb` 编排。
- `storage` 是唯一 SQL 出口；`index` 是唯一 Qdrant/Tantivy 出口。
- 只有 `apps/desktop` 依赖 `tauri`；`apps/ui` 不依赖任何 Rust crate 源码，只用生成的 TS 类型。
- `contracts` 不依赖任何 workspace crate（防循环依赖）。

---

## 4. apps/

### 4.1 `apps/desktop`（Tauri 壳，A）

```
apps/desktop/
├─ src-tauri/
│  ├─ Cargo.toml
│  ├─ build.rs
│  ├─ tauri.conf.json
│  ├─ capabilities/default.json     # 最小权限：仅 core（文件打开由 crates/fs 调 OS API）
│  ├─ icons/                         # Phase-0 占位图标，发布前替换
│  └─ src/
│     ├─ main.rs                    # 启动、单实例、日志、崩溃钩子
│     ├─ lib.rs                      # AppState（打开中的 KB、服务句柄）、注册
│     ├─ commands/
│     │  ├─ mod.rs                  # 命令注册表（A 独占）
│     │  ├─ kb.rs                   # 调 KnowledgeBaseService
│     │  ├─ fs.rs                   # 调 FileSystemService
│     │  ├─ search.rs               # 调 SearchService
│     │  ├─ history.rs              # 调 HistoryService
│     │  ├─ settings.rs             # 调 SettingsService
│     │  └─ sync.rs                 # 调 SyncService
│     ├─ dto/                       # 命令入参 DTO（deny_unknown_fields）
│     ├─ error.rs                   # AppError → 前端结构 + user_message_key
│     ├─ events.rs                  # EventSink 实现（唯一 emit 点）
│     └─ state.rs                   # 打开的 KB、进行中的 Operation
└─ README.md                        # 命令清单指针、权限说明
```

规则：`commands/*.rs` 每个函数 ≤ 20 行；不允许出现循环、hash、解析、prompt 拼接；新增命令必须同步 `contracts/interface-contracts.md` §4 与生成 client。

本地运行：普通模式推荐 `powershell -ExecutionPolicy Bypass -File scripts/run-desktop.ps1`（先 build UI 与桌面、复制 exe 到 `%LOCALAPPDATA%\PerKnowBase\PerKnowBase.exe` 以 Medium 完整性启动；仓库目录若带 Low Mandatory Level，直接 `cargo run` 的进程会是 Low IL，AppData 不可写且 ShellExecute 打开/定位返回 ACCESS_DENIED）。等价手动步骤：`pnpm --dir apps/ui build` → `cargo build -p perknow-desktop` → 复制 `target\debug\perknow-desktop.exe` 到普通目录后启动副本。`tauri.conf.json` 只配置 `frontendDist`（无 `devUrl`），直接加载 `apps/ui/dist`，不会去连 `localhost:1420`；改前端后需重新 build。若执行环境禁止写 `%APPDATA%`，debug 构建会把应用数据退回 `<cwd>/.tmp/appdata` 并打印 warning；也可显式设 `PERKNOW_APP_DATA`。WebView2 用户数据固定在 `<app_data>/webview2`，与 AppData 解耦。

### 4.2 `apps/ui`（React 19 + TS，D 主）

**Phase-0 现状（2026-12-05，PD-02）**：壳已建立——Vite 6 + React 19 + hash 路由（启动/管理/浏览/检索/历史/设置）+ zustand 切片（按 tab 隔离，≤5）+ 共享组件 + 11 项 vitest 单测；`tauri.conf.json` 的 `frontendDist` 已指向 `../../ui/dist`，`placeholder-dist` 已删除。`lib/tauri-api` 的生成物随 PD-03 产出（见 DEC-20261205-28）。

```
apps/ui/
├─ index.html
├─ vite.config.ts
├─ tsconfig.json
├─ package.json
├─ eslint.config.js
└─ src/
   ├─ main.tsx / App.tsx
   ├─ app/
   │  ├─ router.tsx              # 路由：启动/管理/浏览器/搜索/历史/设置
   │  ├─ providers.tsx           # 主题、i18n、通知
   │  ├─ VersionGate.tsx         # 启动契约版本闸门
   │  └─ layout/                 # 侧边栏、状态栏（同步/索引状态）
   ├─ pages/
   │  ├─ kb-manage/              # A：创建/打开/切换/删除/导入导出/融合
   │  ├─ settings/               # A：通用/高级配置、LLM、导入导出
   │  ├─ knowledge-browser/      # C：目录树、右键菜单、拖拽移动
   │  ├─ search-workspace/       # D：多标签（≤5）、三模式、结果与跳转
   │  └─ history/                # D：列表、筛选、复现
   ├─ features/
   │  ├─ tabs/                   # D：标签生命周期、每 tab 独立状态切片
   │  ├─ search/                 # D：结果卡片、引用、复制提示词
   │  └─ sync-status/            # D：进度与索引状态（订阅事件）
   ├─ components/                # D：共享组件（禁止页面私藏可复用组件）
   ├─ lib/
   │  ├─ tauri-api/              # D 维护生成器；产物禁止手改
   │  ├─ store/                  # zustand 切片（按 tab 分域）
   │  ├─ format/                 # 时间/大小/路径/定位展示
   │  ├─ id/                     # UUIDv7 生成（request_id）
   │  └─ errors.ts               # AppError 规整（toAppError）
   ├─ locales/                   # zh-CN（默认）/ en-US（Phase-2）
   └─ assets/
```

前端规则：

1. 只有 `lib/tauri-api/` 允许 `invoke`；页面与组件通过 hooks 调用。
2. 每 tab 独立状态；跨 tab 共享只允许“只读配置”。
3. 页面只能使用 `components/` 中的组件；若缺组件，向 D 提 PR 需求（不复制粘贴）。
4. 事件订阅集中在 `features/sync-status`（和其他域 hooks），页面不直接 `listen`。
5. 所有可跳转结果必须用统一 `useOpenAt()`，保证行/页/图片行为一致。

### 4.3 `python/parsers`（MinerU sidecar，C）

```
python/parsers/
├─ pyproject.toml
├─ README.md                    # 协议指针、本地跑法、依赖版本
├─ src/perknow_parsers/
│  ├─ __main__.py               # 入口：stdio 循环
│  ├─ protocol.py               # NDJSON JSON-RPC 编解码、错误码
│  ├─ server.py                 # 方法分发、并发上限、取消
│  ├─ mineru_adapter.py         # MinerU 4.x 调用、四档模式、定位符
│  ├─ native_parser.py          # txt/md/json/code/ipynb 直读（可回退 Rust 实现）
│  ├─ cache.py                   # cache/<file_id>/<content_hash>/ 读写
│  └─ models.py                 # 报文 dataclass（与契约字段一一对应）
└─ tests/                        # 协议黄金样例、缓存命中、取消
```

规则：sidecar 不写 `kb.sqlite3`、不连 Qdrant、不改 `files/`；只写 `cache_dir`；stdout 只能输出协议帧（BAN-10）。

---

## 5. tests/

```
tests/
├─ integration/                 # D 牵头（Rust 集成测试 + TS 契约测试）
│  ├─ scenarios/                # 建库→解析→检索→跳转 等端到端场景
│  └─ fixtures/                 # 小体积样例（C，PC-03）：md/pdf/docx/xlsx/csv/ipynb/html/png + manifest.json 期望清单 + tools/ 生成脚本
├─ mocks/                       # 协议级 mock（唯一来源）
│  ├─ sidecar/                  # sidecar 黄金报文（C，PC-02）：5 方法对 + 6 个错误码
│  └─ llm/                      # mock LLM 报文（B，Phase-1；尚未建立）
└─ e2e/                         # Playwright/WebDriver：多标签、跳转、导入导出
```

**Phase-0 现状（2026-12-05，PD-04）**：`tests/e2e` 已建（Playwright 配置 + 3 条壳冒烟，`playwright test --list` 通过）；浏览器未安装、未实跑；CI 的 `integration-smoke` 只扫 `tests/integration/**/*.rs`，e2e 作业待 Phase-1 补。

约定：

- **禁止**把大文件（>1MB）提交到仓库；大样例放 `fixtures/remote/README.md` 说明获取方式。
- mock sidecar 必须复用 `tests/mocks/sidecar/` 的报文样例（其内容即 `interfaces-contracts.md` §6 的黄金帧），避免“mock 与真实协议漂移”；样例可由 `python/parsers` 以 `--mode golden` 直接回放。
- fixtures 与 mocks 的分工：`fixtures/` 是**输入样例文件**（带期望，C 维护），`mocks/` 是**线上报文**（协议级断言，按 owner 分工）。
- 每个 FR 至少 1 个 integration 场景，映射写入 `docs/acceptance-traceability.md`。

---

## 6. scripts/ 与 CI

| 脚本 | 作用 | owner | 何时跑 |
|---|---|---|---|
| `validate-contracts.ps1`（+ `validate-schemas.py`） | 版本四处一致、schema/示例、命令表、错误码、事件名 | A | 每次 PR |
| `check-deps.ps1` | 解析各 `Cargo.toml` 的依赖声明，对照依赖矩阵 | A | 每次 PR |
| `check-boundaries.ps1` | 扫描禁用 API（tauri/rusqlite/qdrant_client/tantivy/ort/SQL）与前端 `invoke`/`fetch` | A | 每次 PR |
| `check-migrations.ps1`（+ `check-migrations.py`） | 空库顺序执行、版本单调、`SCHEMA_VERSION` 一致 | A | 改 storage 时 |
| `check-licenses.ps1` | 声明的依赖都已登记 `LICENSES/THIRD-PARTY.md` | A | 新增依赖时 |
| `gen-types.ps1` / `.sh` | Rust→TS 类型与 command client 生成 | D（A 评审） | 改契约后 |
| `dev.*` | 一键起 Tauri + Vite + sidecar（开发态） | D | 本地 |

**Phase-0 现状**：前五个脚本已可跑（用法与降级行为见 `scripts/README.md`）；`gen-types` 与 `dev` 由 D 在 Phase-1 提供。

模块级自检（由 CI 的 `python` 作业执行）：`python/parsers/tests/`（`python -m unittest discover -s python/parsers/tests -t python/parsers`）与 `tests/integration/fixtures/check_fixtures.py`（样例清单/体积/哈希）。

CI 作业（`.github/workflows/ci.yml`）：`rust`（fmt+clippy+test）→ `contracts` → `guards`（deps/boundaries/migrations/licenses）→ `python`（sidecar 单测 + fixtures 自检）→ `ui`（tsc+lint+unit）→ `gen-diff` → `integration-smoke`。全部为 **required checks**。

---

## 7. 根配置文件（Phase-0 建）

| 文件 | 要点 |
|---|---|
| `Cargo.toml` | `[workspace] members = ["crates/*", "apps/desktop/src-tauri"]`；`resolver = "2"`；统一 `license = "MIT OR Apache-2.0"`；`[workspace.dependencies]` 锁版本 |
| `rust-toolchain.toml` | 固定 stable + 组件 `rustfmt, clippy`（跨平台一致） |
| `package.json` + `pnpm-workspace.yaml` | `apps/ui` 单包；scripts：`dev/build/typecheck/lint/test/gen` |
| `.editorconfig` / `.gitattributes` | LF、UTF-8；`*.png` 二进制；`*.sql` diff 友好 |
| `.gitignore` | `target/`、`node_modules/`、`.tmp`、`*.snapshot`、`fixtures/remote/*`、`python .venv` |
| `.github/PULL_REQUEST_TEMPLATE.md` | 必填 `Affects:` `DEC:` `Contract-Version:`；自检清单见 `contracts/architecture-boundaries.md` §8.2 |
| `LICENSES/THIRD-PARTY.md` | 依赖 → 版本 → 许可 → 用途；新增依赖必须登记 |

---

## 8. 建仓顺序（Phase-0，第 0 周，仍然“不写业务代码”）

1. **A**：建上述目录骨架、workspace `Cargo.toml`、空 crate（仅 `lib.rs` 含 `//! module doc` + 契约指针）、CI 空跑、`scripts/` 四个校验脚本骨架、`LICENSES/THIRD-PARTY.md`。
2. **A**：`crates/contracts` 落类型骨架（能编译、`ts-rs` 导出可跑），`crates/core` 落 `EventSink`/`CancelToken`/路径校验签名。
3. **B**：`contracts/data-model.md` §3 索引段与 `crates/index` 空 trait 实现骨架。
4. **C**：`python/parsers` 的 `protocol.py` + 黄金报文样例（先跑通 stdio echo，不做真实解析）。
5. **D**：`apps/ui` 壳 + 路由 + `gen-types` 产物接入 + 一个假数据页面（验证 IPC 端到端）。
6. **全员**：合入契约 PR（`contract_version=0.1.0`），再各自在分支上写实现。

**Phase-0 完成判据**：`cargo build` 通过、`pnpm build` 通过、CI 全绿、`app_info` 能返回 `contract_version`、五个校验脚本能在无违规时通过并在故意违规时报错。

**当前状态（2026-10-31）**：
- [x] 步骤 1（A）：目录骨架、workspace `Cargo.toml`、12 个空 crate、`.github/workflows/ci.yml`、`scripts/` 五个校验脚本、`LICENSES/THIRD-PARTY.md`
- [x] 步骤 2（A）：`crates/contracts` 类型骨架 + `CONTRACT_VERSION`；`crates/core` 的 `EventSink`/`CancelToken`/路径校验/哈希/时间
- [x] A 的补充项：`crates/storage/migrations/{app,kb}/0001_init.sql`、Tauri 壳骨架（`app_info` + 39 条命令登记）、`contracts/schemas/` 五件套、`docs/contract-review-0.1.0.md`
- [x] 步骤 4（C，2026-12-05）：`python/parsers` 协议 echo 骨架（`protocol.py`/`models.py`/`server.py` + 单测）、`tests/mocks/sidecar/` 黄金报文、`tests/integration/fixtures/` 样例与期望清单
- [x] 步骤 5（D，2026-12-05，PD-02）：`apps/ui` 壳 + 路由 + zustand 状态骨架 + 共享组件（`pnpm --dir apps/ui typecheck/lint/test/build` 本地全绿）
- [ ] 步骤 3（B）：`crates/index` 空 trait → Qdrant 进程实现骨架
- [ ] 步骤 5 的生成链（D，PD-03）：`scripts/gen-types.ps1` + `lib/tauri-api` 产物；前置是 A 补 `crates/contracts` 的 4 处 `ts` 派生（`docs/contract-review-0.1.0.md` §4.6 D-9）
- [x] `pnpm build` 本地验证（D，2026-12-05）：`vite v6.4.6` 构建通过；`cargo build/test/clippy` 仍需在放开 rustc 子进程的环境跑（本机 cargo 在默认沙箱下无法创建 rustc 进程）

---

## 9. 约定速查

| 项 | 约定 |
|---|---|
| 分支 | 各自 clone 后开分支；`main` 受保护；`feat/<owner>-<主题>`、`fix/…`、`contract/…`、`dec/…` |
| worktree | 仅同一人用多个 Agent 并行改多个功能时使用；跨机器协作不需要 |
| commit | Conventional Commits + trailer `Agent-Task:`、`Agent-Decision:`；一条 commit 一件事 |
| 文件放置 | 新公共组件先放 `components/`；新表先改 `data-model.md`；新命令先改 `interface-contracts.md` §4 |
| 命名 | Rust `snake_case` 模块/函数、`CamelCase` 类型；TS 组件 `PascalCase`、hooks `useXxx`；文件 `kebab-case` |
| 禁止 | 在 `apps/ui` 里手写 IPC 类型；在 `crates/*` 里 `unwrap`；提交 `.env`/密钥/大样例 |
| 依赖新增 | 先 `DEC` → 再 `LICENSES/` → 再 `Cargo.toml`/`package.json` |

## 10. 运行约定与本机限制（非阻塞）

以下事项已经实现或已形成约定，**不作为 W3 阻塞项**；W3 计划中的工作项见 [`STATUS.md`](../STATUS.md) §3，只有仍真正阻塞的事项留在 [`STATUS.md`](../STATUS.md) §5。

| 项 | 约定 / 现状 | 归属 / 计划 |
|---|---|---|
| Qdrant 二进制 | W2 已支持手写 HTTP REST 向量通道；仅当 `<app_data>/qdrant/bin/qdrant(.exe)` 存在时启用，否则自动降级 BM25-only（界面/结果给出降级说明）。二进制不随仓库分发。 | 安装/打包集成留 W5（STATUS §4）；本机普通/管理员数据目录已分别放过二进制，仅作验收便利 |
| ONNX Runtime | 本机缺运行库时 `OnnxEmbedder` 自动退回 `HashingEmbedder`（仍可跑通向量通道）；CI 的 `onnx` 作业下载并缓存 ONNX Runtime 1.17.3，实跑 `onnx_interim`。 | GitHub 分支保护把 `onnx` 设为 required check 需人工在仓库设置确认，已登记 W3-X2；其余见 DEC-20261211-34 / DEC-20261213-38 |
| 本机 MSVC / 低完整性 / 前端加载 | dev profile 关闭第三方调试信息解决 cl D8050。仓库目录若带 `Low Mandatory Level`，直接 `cargo run` 的普通进程为 Low IL：AppData 不可写会退回 `<cwd>/.tmp/appdata`，进程内 `ShellExecuteW` 也会被拒（os error 5），仅管理员可用。普通模式用 [`scripts/run-desktop.ps1`](../scripts/run-desktop.ps1)：构建后复制 exe 到 `%LOCALAPPDATA%\PerKnowBase\PerKnowBase.exe`（Medium IL）启动，默认沿用 `.tmp\appdata` 数据。`cargo run`/构建产物直接加载 `apps/ui/dist`（改前端后先 build），但仍受低完整性影响；详见 §4.1 与 DEC-20261219-46。 | A/D 开发环境约定；不是产品权限缺陷 |
| sidecar round-trip 本机限制 | Windows 长临时路径下 `cargo test -p perknow-pipeline --test sidecar_roundtrip` 失败（`parse failed: INTERNAL: sidecar 内部异常`；sidecar 直接调用同参数可成功）；CI Linux 该测试为必过项。 | 当前未解决、保留在 STATUS §5：C 复现并判断缩短临时路径或调整 sidecar 参数/工作目录传递；修复前本机以 CI 为准 |
| E2E | 本机无 Chromium，E2E 未实跑；tests/e2e 已建（Playwright 配置 + 壳冒烟）。 | W5 前由 D 安装浏览器并跑通（STATUS §4 W5） |
| W3 新依赖许可 | `reqwest`（B 的 LLM 网关）、`notify`（C 的 watcher）、`keyring`/加密库（A/D 密钥）等一律按 BAN-20：先写 DEC → 登记 `LICENSES/THIRD-PARTY.md` → 再改 `Cargo.toml`/`package.json`。MinerU 保持独立进程 + JSON-RPC，AGPL 边界不变。 | 全员流程约定；已写入 §9 与 `contracts/architecture-boundaries.md` BAN-20 |
| W2 导出包与索引快照 | `kb_export` 暂只含 `kb.sqlite3` + `files/**`（+可选 cache），`manifest.index.tantivy=false`；回导后重建 BM25。属于已接受的阶段性约定（DEC-20261213-37），不是缺陷。 | 索引快照由 W3-A3 接入（STATUS §3） |
| W2 语义检索兜底 | `EmbeddingGemma` 目前仅占位；本机无 ONNX Runtime 时用 `HashingEmbedder`（词面哈希），不是语义模型。`search::expand` 提供英文复数与小型双语概念表的确定性召回兜底（doctors↔doctor、apple↔苹果），**不是通用语义理解**。 | 真实多语种 embedding 接入与重建索引登记为 W3-B5（DEC-20261219-44） |
