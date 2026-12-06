# 契约评审记录 · `contract_version 0.1.0`（PX-02）

> 目的：把“契约冻结”从口头约定变成可核对的签字流程。状态：**已冻结（2026-12-05）**（A 自查；B 2026-11-09、C 2026-12-05、D 2026-12-05 签字；A 已转 DEC、`CHANGELOG` 已标冻结，裁决见 §7/DEC-20261205-29）。
> 依据：`AGENTS.md` §4.2（契约唯一路径）、`contracts/README.md` §2（版本化）、`任务分工建议.md` §四 W0（审核分工）。

## 1. 评审对象

| 文件 | 内容 | 主笔 | 审核 |
|---|---|---|---|
| `contracts/interface-contracts.md` | trait、39 条命令、7 个事件、30 个错误码、sidecar 协议、时序 | A | B（§3.7/§3.8）、C（§6）、D（§4/§5） |
| `contracts/data-model.md` | 磁盘布局、对象/枚举、SQLite 12+3 表、Qdrant/Tantivy、导出包、解析缓存 | A | B（§3）、C（§2.4–§2.6、§7） |
| `contracts/architecture-boundaries.md` | 分层、依赖矩阵、22 条 BAN、共享模块治理 | A | 全员 |
| `contracts/schemas/` | 五件套 + 示例（PA-03） | A | B/C/D 按字段 |
| `crates/contracts` | 类型的唯一代码形态（PA-05） | A | 同上 |

## 2. 冻结条件（全部满足才可标“完成”）

- [x] A 自查：五条 CI 闸门在本地/CI 全绿（见 §3）
- [x] 文档与代码同版本：`contracts/*.md` 三处 + `CHANGELOG` + `crates/contracts/src/version.rs`
- [x] B 签字：检索/索引/LLM/历史接口 + Qdrant payload/进程契约（DEC-20261031-25）——2026-11-09，附条件（见 §4.4）
- [x] C 签字：sidecar 协议 + `ParsedDocument`/`FileNode`/`DocumentChunk`/`SyncEvent` + 缓存布局 + `BlockType` 大小写（DEC-20261031-26）——2026-12-05，**有条件同意冻结**（见 §4.5）
- [x] D 签字：39 条命令 / 7 个事件的前端可用性、生成物与 mock 规范——2026-12-05，附条件（见 §4.6）
- [x] 无 `Disputed` 状态的 DEC；`Proposed` 项已转 `Accepted` 或明确推迟到后续版本（DEC-20261205-29；`0.1.2`）

## 3. A 的自查结果（2026-10-31）

| 检查 | 命令 | 结果 |
|---|---|---|
| 契约版本四处一致 | `pwsh scripts/validate-contracts.ps1` | ok（`contracts/*.md` 三处 + CHANGELOG + `version.rs` 均为 0.1.0） |
| schema 与示例 | 同上（`validate-schemas.py`） | ok（5 个 schema + 6 个示例） |
| 命令表 39 条 | 同上 | ok（`interface-contracts.md` §4 ↔ `commands/table.rs`） |
| 错误码 30 个 | 同上 | ok（§2 ↔ `crates/contracts/src/error.rs`） |
| 事件名 7 个 | 同上 | ok（§5 ↔ `crates/contracts/src/events.rs`） |
| 依赖方向 | `pwsh scripts/check-deps.ps1` | ok（13 个 workspace 包） |
| 禁令扫描 | `pwsh scripts/check-boundaries.ps1` | ok（44 个 Rust 文件） |
| 迁移空库执行 | `pwsh scripts/check-migrations.ps1` | ok（app 3 表/1 索引；kb 12 表/17 索引；`SCHEMA_VERSION=1`） |
| 许可登记 | `pwsh scripts/check-licenses.ps1` | ok（12 个已声明依赖） |
| Rust 类型检查 | 直接调用 `rustc --emit=metadata` 编译 `crates/contracts` / `crates/core` / `apps/desktop/src-tauri`（本机沙箱内 `cargo` 无法 spawn `rustc`，用预构建依赖绕过） | ok（三 crate 均无错误） |
| Rust lint | `clippy-driver -W clippy::all -D warnings`（同上方式） | ok（无告警） |
| Rust 格式 | `rustfmt --check`（逐文件） | ok；CI 仍以 `cargo fmt --all --check` / `cargo clippy --workspace` 为准 |

## 4. 各 owner 审核清单

### 4.1 B（检索与 AI 链路）

- [x] `interface-contracts.md` §3.7 索引接口：`IndexService` 双写顺序、`ScoredChunk` 不含预览、快照/恢复语义
- [x] §3.8 检索/LLM/历史：三模式流程、降级规则、`Usage`、`LlmProbeResult`
- [x] `data-model.md` §3.1 Qdrant payload 字段与索引标记；§3.1.1 进程契约（DEC-20261031-25）
- [x] §3.2 Tantivy schema 与分词（`jieba` 降级路径）
- [x] `search.rs`/`llm.rs`/`index.rs`/`history.rs` 的字段名与默认值

> B 审核结论（2026-11-09）：以上 5 项逐条核对完毕，无异议项与待补缺口分别见 §4.4.1 / §4.4.2。

### 4.2 C（数据管线与同步）

- [x] `interface-contracts.md` §6 sidecar：方法集、`-320xx` 错误映射、生命周期、`max_parallel`
- [x] `data-model.md` §2.4 `ParsedDocument`/`Block`、§2.5 `DocumentChunk`、§2.10 `SyncEvent`、§7 缓存布局
- [x] `sidecar.schema.json` 与 `ParsedDocument` 字段一致；DEC-20261031-26 的 `BlockType` 大写
- [x] `parse.rs`/`sync.rs`/`file.rs` 的字段与枚举取值

> C 审核结论（2026-12-05）：以上 4 项逐条核对完毕；确认 DEC-20261031-25（无异议）与 DEC-20261031-26（`BlockType` 大写）。字段级异议清单见 §4.5.2（C-1 ~ C-10），其中 C-2/C-3/C-7 建议在冻结前修订。

### 4.3 D（前端基础设施与质量）

- [x] `interface-contracts.md` §4 命令清单（39 条）与 §5 事件载荷是否满足前端需求（分页、`has_more`、`preview_truncated`、`tab_id`）——满足；缺口见 D-1/D-7
- [x] 错误载荷 `AppError` 是否可直接驱动 UI（`retryable`、`user_message_key`）——可直接驱动
- [x] 生成链约束：`crates/contracts` 的 `ts` feature、`events.schema.json` 的可枚举性、mock 规范位置——`ts` feature 缺 4 处派生（D-9），`events.schema` 的 `name` 需枚举化（D-8）
- [x] `schemas/app-settings.schema.json` 与设置页字段一致（`max_tabs` 固定 5、`preview_chars` 80..2000）——一致（§4.6.1 第 6 项）

### 4.4 B 的审核意见（2026-11-09）

> 审核范围：`interface-contracts.md` §3.7 / §3.8；`data-model.md` §3.1 / §3.1.1 / §3.2，以及 §2.6 / §2.7 / §2.16 中 owner 为 B 的类型；`schemas/kb-settings.schema.json`、`schemas/events.schema.json`。
> 结论：**有条件同意冻结**。§3.1.1 七条均可在 `crates/index` 落地，其余段落无字段级异议；下列 5 条缺口不否定冻结，但会阻塞 W1–W3 的实现，须按标注时点补齐。

#### 4.4.1 已确认（无异议）

| # | 项 | 结论 |
|---|---|---|
| 1 | §3.7 双写顺序与失败语义 | 先 Qdrant `upsert`、再 Tantivy `commit`；任一失败标 `index_status=stale` 并回 `INDEX_UNAVAILABLE`（retryable），不写一半报成功。重试以 `chunk_id` 为幂等键，与 §3.1.1「已成功批次不重放」自洽，可实现。 |
| 2 | §3.7 `ScoredChunk` 不含预览 | 预览唯一来源 `chunk.content`，避免两套文本源，同意（须配套 F3 的批量端口，否则 P-01 不达）。 |
| 3 | §3.8 模式表与默认值 | `hybrid{bm25:0.5, vector:0.5}, rrf_k=60`（10..=200）、`top_k=10`（1..=50）、Summary 降级路径（`degraded=true` + 拼接上下文 + 原样引用 + `warnings`），按此实现。 |
| 4 | §3.1 Qdrant payload | 字段命名与索引标记合理；`content` 不入 payload、`source_location` 存 JSON 串、移动只改 `rel_path`，同意。**但缺 filters 下推所需字段，见 F6**。 |
| 5 | §3.1.1 Qdrant 进程契约（PX-01） | 按 DEC-20261031-25 的七条逐项核对：①二进制位置与 `config.yaml` 覆盖写、只用 HTTP REST 且绑回环；②端口 6333→6333..6342→系统分配，`runtime.json` 为唯一运行期来源；③`lock` 排他 + `runtime.json` 探活，残留锁可接管；④`/readyz` 200ms×30s、`/healthz` 10s×3；⑤重启退避 1/2/4s、5 分钟窗口上限 3 次；⑥关闭 SIGTERM（Windows `taskkill` 不带 `/F`）等 10s、空闲 30 分钟回收；⑦数据目录迁移 5 步 + 版本升级两条路径。均在 `crates/index` 实现范围内，**B 确认 DEC-20261031-25**，落地时在 PR 逐条勾选。 |
| 6 | §3.2 Tantivy schema | 8 字段 + `jieba`（缺依赖降级 ngram 且必须写 `warnings`）+ `k1=1.2, b=0.75` + 每批 `commit`/`reload`，同意。三项依赖在 `LICENSES/THIRD-PARTY.md` §3 已登记（状态「待确认」），仍需一条 DEC 覆盖引入并给出许可结论（BAN-20），B 在 W1 前补。 |
| 7 | `index://status` 事件 | 载荷 `{kb_id, indexed, total, failed, state, last_error?}`、`state ∈ idle\|indexing\|stale`、不含端口，满足前端展示且符合 BAN-16，同意。 |

#### 4.4.2 待补缺口（按截止时点排序）

| # | 缺口 | 证据 | 影响 | 建议处置 | 时点 |
|---|---|---|---|---|---|
| F1 | **查询向量无生产方** | §3.8 只收 `query: String`，`SearchRequest` 亦无 vector 字段；§3.7 `search_vector` 需 `VectorQuery.vector`；依赖矩阵禁止 `search` 依赖 `pipeline`，而 `Embedder`（§3.5）在 pipeline 职责内 | 三模式第一步即断链，Minimal 也跑不通；不是实现细节，是端口归属问题，须 A 裁决 | 三选一（成本递增）：①允许 `search` 依赖 `pipeline` 的 `Embedder` 端口并在 DEC 说明「BAN 只禁解析、不禁嵌入」；②端口 trait 下沉 `crates/contracts`（须同步放宽 contracts 的外部库限制，现仅 serde/uuid/ts-rs）；③新建 `crates/embed` 只放端口。无论哪种，`SearchService` 构造注入 `Arc<dyn Embedder>`，装配在 `apps/desktop` | W1 前（MINOR） |
| F2 | **`index_version` 的递增职责判给 B，但 B 无路径** | `data-model.md` §4.2 有该列、§4.4 判 owner=B「重建/恢复/融合递增」；而 §3.3 `MetadataRepo` 只暴露 `kb_meta_get`，BAN-03 禁止非 `storage` 的 crate 自建 SQLite 连接或拼 SQL | 责任与权限不匹配：`SearchResult.index_version` 与陈旧检测落不了地（D 的历史复现亦依赖） | **建议①**：A 在 `MetadataRepo` 增 `kb_meta_incr_index_version(kb_id) -> u64`（单事务 +1 返回新值）。理由：递增点有两个来源——A 的重建/融合、B 的索引恢复，只改 owner 解决不了 B 的那一半。备选②：`data-model.md` §4.4 该行 owner 改 A，B 只读 | W1 前（MINOR） |
| F3 | **预览补齐缺批量端口**（建议项，不阻塞） | §3.7 预览走 `MetadataRepo.chunk_get`；§3.3 仅单条 `chunk_get`；往返次数 = 返回命中数（默认 `top_k=10`，上限 50），候选 100 条只参与打分、不需要预览 | 单次检索 10～50 次点查，P-01 预算内可接受；但 P-04 五标签并发时按标签数线性放大 | 增 `chunk_get_many(kb_id, ids) -> Vec<DocumentChunk>`（单次 `IN` 查询） | W2 前（MINOR，可与 F1 合并一次补） |
| F4 | **历史列表返回类型自相矛盾** | §4 命令表 `history_list` 入参已是 `{kb_id, filter, offset, limit}`、返回 `HistoryPage`；而 §3.8 `HistoryService::list` 仍返回 `Vec<HistoryRecord>`，`HistoryPage{items,total,has_more}` 在 §2.16 注册（owner B）却无生产方 | 命令层要分页、服务层给不出 `total`/`has_more`；冻结后再改 trait 返回类型即 MAJOR | **冻结前**改为 `list(kb_id, f: HistoryFilter, offset: u32, limit: u32) -> Result<HistoryPage>`；同时 `trim(keep, max_bytes)` 与 `MetadataRepo::history_trim(keep)` 参数不一致，一并补齐 | **0.1.0 冻结前**（实现未写，成本为 0） |
| F5 | **`update_path` 缺 `content`，Tantivy 侧无法重建文档** | §3.7 签名 `update_path(kb_id, file_id, rel_path)`、注释「只改 payload/字段」；§3.2 `rel_path` 是 STORED 字段、Tantivy 无 update API（只能 delete + add，add 需 `content`）；依赖矩阵禁止 `index` 依赖 `storage`，`crates/index` 自己取不到 `chunk.content`（BAN-07 又限定语料只能来自它）；§5.4 又把 `move` 定义为「不解析、不嵌入」、只走 `meta_update → index_path_update` | 移动文件后 BM25 仍指向旧路径、跳转错文件；由于 move 明令不重新解析，现有签名下**没有任何合法实现路径** | 签名改为批量并带正文：`update_path(kb_id, items: &[PathUpdate{chunk_id, rel_path, content}])`，由调用方 `sync`（允许依赖 storage + index）从 `chunk_get` 取 `content` 传入；失败标 `stale` | **0.1.0 冻结前**（只改签名，实现未写，成本为 0） |
| F6 | **`SearchFilters` 有两个条件无法下推** | `SearchFilters` 含 `mtime_after` 与 `rel_path_prefix`（§2.7）；但 Qdrant payload 11 字段里**无 `mtime`**、Tantivy 8 字段里也无；`rel_path` 在 payload 侧是 keyword（仅精确匹配，无前缀语义；Tantivy 侧 raw 可做前缀查询，但与向量侧无法对齐）。契约全文未定义 filters 如何下推到索引 | `mtime_after` 只能事后回查元数据库（每命中一次点查，且过滤后可能不足 `top_k`，静默丢召回）；`rel_path_prefix` 若不定义策略，实现会各自发挥（全量后过滤 / 忽略） | ①payload 与 Tantivy 各加 `mtime`(integer/epoch ms)；②`rel_path_prefix` 二选一：加 `rel_dir` 字段（按目录精确匹配）或明确「由 `search` 取候选后本地前缀过滤 + 写 `warnings`」。`IndexItem` 需同步加 `mtime` 字段 | W1 前（MINOR，趁索引无数据，加了不用重建） |
| F7 | **检索侧 `warnings[].code` 无枚举**（建议项） | §2.7 `SearchResult.warnings: [{code,message}]`，但 §5.3 检索枚举里没有 `WarningCode`；对比 `ParseWarningCode` 与 30 个错误码都有大写枚举 | 前端无法按 code 分支渲染（降级、分词 fallback、过滤被忽略都只能靠 message 猜） | 在 §5.3 补 `WarningCode`：`BM25_TOKENIZER_FALLBACK`、`FILTER_POST_APPLIED`、`LLM_DEGRADED`、`HISTORY_TRUNCATED` | W1 前（PATCH/MINOR） |

> 签字附带条件：**F4、F5** 由 A 在 `contract_version 0.1.0` 冻结前修订（均为 trait 签名调整，实现未写，成本为 0）；**F1、F2、F6、F7** 归入后续 `0.1.2`，其中 F1/F2/F6 必须在 W1 动手前定（否则 `crates/index` 的 `IndexItem` 与 `SearchService` 装配要返工）；**F3** 为建议项，可与 F1 合并一次补。B 在 W1 动 `crates/index` 时按现有契约先行，不以此为阻塞。

### 4.5 C 的审核意见（2026-12-05）

> 审核范围：`interface-contracts.md` §3.4/§3.5/§3.6/§6；`data-model.md` §1.2（库目录与 cache）、§2.2/§2.3/§2.4/§2.5/§2.10、§2.16 中 owner 为 C 的类型、§5.2/§5.4、§7；`schemas/sidecar.schema.json`；`crates/contracts` 的 `file.rs`/`parse.rs`/`sync.rs`。
> 结论：**有条件同意冻结**。C 段字段定义与本侧实现口径无异议项见 §4.5.1；§4.5.2 的 10 条缺口按标注时点补齐。其中 **C-2/C-3/C-7** 属报文形态与错误语义，建议在 `contract_version 0.1.0` 冻结前修订（实现未写、黄金报文未定稿，成本≈0）。
> 配套交付（PC-02/PC-03）：`python/parsers` 协议骨架 + `tests/mocks/sidecar/` 16 个黄金报文 + `tests/integration/fixtures/` 12 个样例与期望清单；黄金报文已通过 `sidecar.schema.json` 校验，是 C-2/C-3/C-7 建议形态的可执行基线。

#### 4.5.1 已确认（无异议）

| # | 项 | 结论 |
|---|---|---|
| 1 | §2.4 `ParsedDocument`/`Block`/`ParseWarning` | 字段与必填齐全；`BlockType`/`ParseWarningCode` 大写（DEC-20261031-26）与 schema `$defs` 一致；`table`/`image`/`metadata` 用 null 而非缺省键，与 schema `required` 对得上，可直接作黄金报文基线。 |
| 2 | §2.3 `SourceLocation` 五个变体 | 判别字段与必填项清晰；text 1-based、pdf 1-based、notebook 0-based 足以实现 F-02 的跳转；独立图片与抽取图的位置基准见 C-10。 |
| 3 | §2.5 `DocumentChunk` | `content` 为 BM25/嵌入唯一文本源（BAN-07）、`(kb_id,file_id,seq)` 唯一、`content_hash=sha256(normalized)` 可支撑去重与增量；与 §3.5 `Chunker` 的确定性要求自洽。 |
| 4 | §2.2 `FileNode` | 目录也分配 `file_id`（移动后引用稳定）、`parse_status` 目录恒 `skipped`、`error{code,message}` 对应 DDL 两列；`fs_*` 与目录树 UI 可直接落地。 |
| 5 | §2.10 / §5.4 同步对象与路由 | 四类事件 × 动作序列明确，`move` 只改元数据与索引路径（不重解析）与立项报告 2.4 一致；`SyncEventKind`/`SyncSource`/`SyncActionKind` 小写取值与 `crates/contracts/src/sync.rs` 一致。 |
| 6 | §3.4/§3.5/§3.6 服务签名 | fs 写盘后发 active 事件、`DocumentParser`/`Chunker`/`Embedder` 端口分工、`SyncService::route` 纯路由无副作用，均可在 `crates/fs`/`pipeline`/`sync` 落地；与依赖矩阵（sync 可依赖 storage+index，pipeline 不依赖 index）不冲突。 |
| 7 | §6.1 传输与 §6.4 生命周期 | NDJSON/UTF-8/stdout 只放协议帧、32 MiB 单行、20s 启动（首次 120s）、5s 探活×3、崩溃重启≤3 次、空闲 5 分钟 `shutdown`、`max_parallel=2` 且排队在 Rust 侧——C 侧实现无歧义（大文档风险见 C-6）。 |
| 8 | `sidecar.schema.json` 与 §6.2/§6.3 | 信封 `additionalProperties:false` + 5 方法枚举 + 6 个 -320xx 映射；`ParsedDocument` 10 个必填键、`Block` 9 个键与 §2.4 一致；黄金报文逐条通过校验（含缺 `jsonschema` 时回退 `scripts/validate-schemas.py` 内置校验器的路径）。 |
| 9 | DEC-20261031-26 `BlockType` 大写 | **C 确认**：代码型枚举报大写（TEXT/TITLE/TABLE/CODE/IMAGE/LIST、`ParseWarning.code`），业务类别枚举小写（`FileKind`/`ChunkType`/`Sync*`）。`python/parsers` 的 `models.BLOCK_TYPES` 与黄金报文已按大写落地。 |
| 10 | DEC-20261031-25（PX-01，Qdrant 进程契约） | **C 无异议**：C 侧只在写入联调时消费 `runtime.json` 的端口与 `/healthz` 结果，不参与进程管理；"已成功批次不重放 + 置 `partial_failed`"对 `sync` 的任务语义无额外要求。 |

#### 4.5.2 待补缺口

| # | 缺口 | 证据 | 影响 | 建议处置 | 时点 |
|---|---|---|---|---|---|
| C-1 | **`ParseOptions` 线上字段名与 Rust 类型不一致** | §6.2 `options:{mode, page_range?, keep_cache, ocr}`；§2.16 `ParseOptions{mineru_mode, cache_enabled, ocr, page_range}` | Rust 侧若直接序列化领域类型，sidecar 读不到 `mode` 会静默回落 `standard`、`keep_cache` 丢失导致重复解析，且 §7 的 `parse_options_hash` 与实际行为不符 | §6.2 补一行映射（`mode`↔`mineru_mode`、`keep_cache`↔`cache_enabled`），`crates/pipeline` 用独立 wire DTO，禁止直接序列化领域类型；本骨架已把映射收敛在 `models.ParseOptions.from_wire/to_wire` 一处 | PATCH，W1 前 |
| C-2 | **`health` 返回形态与 `ParserHealth` 冲突，`visited` 未定义** | §6.2 `health → {ok, uptime_ms, inflight, visited}`；§2.16 `ParserHealth{ok, protocol_version, mineru_version, inflight, supported_formats[]}`；`crates/contracts/src/parse.rs` 的 `ParserHealth` 与后者一致、无 `uptime_ms`/`visited`，且全文无 `visited` 定义 | §3.5 `DocumentParser::health()` 的返回类型无法同时满足两处；D 的状态栏要 `supported_formats` 时无来源；Rust 反序列化真实 `health` 帧会因未知字段失败（若 `deny_unknown_fields`） | 以 §2.16 为规范：`health` result = `ParserHealth` + 可选 `uptime_ms`；删除 `visited`（若确有用途，改名 `parsed_documents` 并给定义）。黄金报文已按此形态（`tests/mocks/sidecar/health.response.json`） | **冻结前**（报文形态，成本≈0） |
| C-3 | **`parse_file` 缺 `rel_path`，`ParsedDocument.rel_path` 无处填充** | §6.2 参数只有 `{file_id, kb_id, abs_path, format, cache_dir, options}`；§2.4 要求 `rel_path` 必填；§6.4.6 与 BAN-12 规定路径校验在 Rust 侧 | sidecar 拿不到 `rel_path` 也无法安全推导（KB 根不在报文里）；只能由 Rust 回填 → §2.4 的 ParsedDocument 不再自洽，mock 与真实实现各写一套 | params 增 `rel_path`（POSIX，相对 `files/`，Rust 已校验），并把 `abs_path` 的含义写死为“位于 `files/` 副本根或待导入源目录内”。本骨架已按此实现（`models.ParseFileParams` 与黄金请求），A 不采纳时删该字段即可 | **冻结前**（报文形态，成本≈0） |
| C-4 | **`cancel` 的 `params.id` 与信封 `id` 同名** | §6.2 `cancel ({id:"<被取消的 parse_file id>"})` 与信封 `{"id":"<frame id>"}` 两层同名 | 日志/错误里“id=…”二义；客户端漏套一层会把目标与请求 id 搞混，取消静默失效 | params 改 `target_id`（PATCH），并在 §6.2 写明“`params.id` 指被取消的请求 id，不含信封 id”；本骨架两者都接受 | PATCH，W1 前（黄金报文改一个键） |
| C-5 | **解析缓存根与缓存键互相矛盾** | §1.2/§7 布局固定为 `<kb_root>/cache/<file_id>/<content_hash>/`；§7 规则 1 说键 = `(file_id, content_hash, parser_version, parse_options_hash)`，但布局里没有 parser_version/options 层；§6.2 `initialize.cache_root` 是应用级（示例 `/app_data/PerKnowBase/parsers/cache`），`parse_file` 又单独传 `cache_dir` | 重构（`RebuildReason=parse_mode` / DEC-20261026-05）改了解析模式仍会命中同一 content_hash 目录，把旧 ParsedDocument 当新结果；导出 `include_cache` 时缓存归属不明 | 定稿前二选一并写死：①（建议）缓存跟随库 `<kb_root>/cache/<file_id>/<parser_version>-<options_hash>/<content_hash>/`，`cache_root` 只作模型/临时文件根；②缓存跟随应用 `cache_root/<kb_id>/...` 且导出不带缓存。无论哪种，§7 的键与布局必须一一对应 | 冻结前定口径（文档级），实现 W1+ |
| C-6 | **32 MiB 单行上限会把合法大文档变成重启循环** | §6.1 “超限视为协议错误并重启 sidecar”；§2.4 `blocks[]` 全量返回；§7 已预留 `blocks.jsonl`（可选）说明大文档真实存在 | 百页级 PDF/大表格的 ParsedDocument 可达数十 MiB；超限 → Rust 重启 → 同一文件再次超限，该文件永远 `failed` 并反复重启影响整批（F-12 长文档、DR-03） | W1 前选一条：①上限提到 64 MiB + 块数/字节软上限 + `warnings[TOO_LARGE]`；②大文档只回 `cache_path` + 摘要（`parsed.json` 由 Rust 读）；③同文件超限只重启一次并直接标 `failed`（禁止循环）。本骨架不解析，不受影响 | W1 前定（MINOR） |
| C-7 | **-32001 的 `retryable` 语义自相矛盾** | §6.3 `-32001 → PARSER_UNAVAILABLE`，而 §2 该码 `retryable=true`；§6.5 “MAJOR 不同 → 拒绝启动并提示重装”；§6.2 又写“返回 -32001 PROTOCOL_MISMATCH”，但 `PROTOCOL_MISMATCH` 不在 30 个错误码里 | Rust 侧若按 `retryable` 决定重启，MAJOR 不匹配会无限重启；若按 §6.5 直接失败，则与 §2 的 retryable 值冲突，两处实现必然不一致 | §6.3 补：-32001 的 `data.retryable=false`、`data.reason=protocol_major_mismatch`，§6.4 重启策略排除协议不匹配；把 §6.2 的“PROTOCOL_MISMATCH”措辞改成“-32001（app_code=PARSER_UNAVAILABLE，不可重试）”。黄金报文已按此实现 | **冻结前**（一句话 + 一个样例） |
| C-8 | **标准 JSON-RPC 错误码没有 app_code 映射** | §6.3 只映射 6 个 -320xx；实际还会出现 -32600（信封非法）、-32601（§6.5 MINOR 缺方法）、-32602（参数非法）、-32603/-32099（内部异常）、-32700（帧不可解析） | Rust 映射表有空洞 → 只能兜底 `INTERNAL`，`user_message_key` 对不上（§2.17），前端提示千篇一律；`-32601`（能力缺失）与内部异常无法区分 | §6.3 表尾补一行：标准码 → `INTERNAL`（`retryable=false`），用 `data.reason` 区分 `method_not_found`/`invalid_params`/`parse_error`/`internal_error`；-32700/-32600 由 Rust 处理为“重启 sidecar”，不进入 AppError 映射 | PATCH，W1 前 |
| C-9 | **`format` 取值集未定义** | §6.2 `parse_file` 参数写 `format`，未说明取 `FileKind`（§5.2 小写）还是扩展名；与返回 `kind` 的关系不明 | Rust 与 Python 两侧各自猜测（`md` vs `markdown`），`PARSE_UNSUPPORTED` 判定可能与支持矩阵不一致 | 明确 `format` = `FileKind` 小写取值（与 §5.2 一致），扩展名→kind 的映射在 Rust 侧完成后传入；`kind` 由 sidecar 原样回填 | PATCH，W1 前 |
| C-10 | **文档内抽取的图片块没有合法位置表示** | §2.3 不变量“`image.file` 必须等于该 chunk 所属 `rel_path`”；§7 又允许 `assets/`“抽取的图片/表格截图（可被 chunk 引用）”；§2.4 `Block.image` 只有 `{rel_path}`，未定义基准（`files/` 还是 `cache/`） | PDF/docx 内插图：chunk 所属 rel_path 是文档本身，`image.file` 若是 `assets/p1.png` 就违反不变量；若禁止引用 assets，F-11“以文搜图”只能覆盖独立图片文件 | 把不变量改写为两种合法情形：①独立图片 `image.file == chunk.rel_path`；②文档抽取图 `image.file` 是 cache 内 `assets/` 相对路径、以 `cache/` 为基准且不得回指 `files/`；同时给 `Block.image.rel_path` 补基准说明 | **冻结前**定口径（文档级；样例与黄金报文暂不涉及抽取图） |

> 签字附带条件：**C-2、C-3、C-7** 建议在 `contract_version 0.1.0` 冻结前修订（报文形态/错误语义，实现未写、黄金报文未定稿，成本≈0）；**C-5、C-10** 冻结前定口径（文档级），实现从 W1 起；**C-1、C-4、C-8、C-9** 为 PATCH 澄清，W1 前随手改；**C-6** 是 W1 前必须定的实现策略，不影响冻结。C 侧不以此为阻塞：`python/parsers` 已按“当前契约 + C-3 补 `rel_path`”落地，A 定稿后同步一次黄金报文即可（改动集中在 `models.ParseFileParams` 与 1 个请求样例）。

### 4.6 D 的审核意见（2026-12-05）

> 审核范围：`interface-contracts.md` §2（错误载荷）/§4（39 条命令）/§5（7 个事件）/§8.2；`contracts/README.md` §4（命名约定）；`schemas/app-settings.schema.json`、`schemas/events.schema.json`；`crates/contracts` 的 `ts` feature 与 `app.rs`/`error.rs`/`events.rs`/`settings.rs`/`search.rs`/`history.rs`/`file.rs`。
> 结论：**有条件同意冻结**。命令/事件清单、分页、预览截断、`tab_id`、错误载荷、设置页字段六项满足前端需要（§4.6.1）；**`ts` feature 当前无法编译**，是生成链的前置阻塞（D-9）；§4.6.2 的 11 条按标注时点补齐，其中 D-1/D-2/D-4/D-8/D-9/D-10/D-11 冻结前处理（文档/派生补齐，实现未写，成本≈0）。

#### 4.6.1 已确认（无异议）

| # | 项 | 结论 |
|---|---|---|
| 1 | §4 命令清单 39 条 | 覆盖启动（`app_info`/`kb_*`）、目录（`fs_*`）、检索（`search_*`）、历史（`history_*`）、设置（`settings_*`）、同步（`sync_*`）、LLM（`llm_probe`）；命令名与 `commands/table.rs` 的 `COMMANDS` 一致；`app_info` 足以支撑 §8.2 的启动版本闸门。 |
| 2 | 分页与列表 | `ChildPage`/`HistoryPage` 均带 `total`/`has_more`；`fs_list_children` 支持 `offset`/`limit`，大目录可增量加载（补 D-7 的默认值后可用）；`history_list` 入参已是 `{kb_id, filter, offset, limit}`。 |
| 3 | 检索结果载荷 | `SearchHit` 带 `rel_path`/`source_location`/`preview`/`preview_truncated`/`highlight_ranges`/`retriever_scores`/`rank`，足以渲染结果卡片、截断提示与行/页/图跳转；`request_id` 由前端生成，`search_cancel` 可直接取消。 |
| 4 | 多标签隔离 | `SearchRequest.tab_id` 存在（`Option<String>`，仅事件回推、不落库），与 BAN-21 自洽；每 tab 独立 `request_id` 即可区分响应与取消。 |
| 5 | 错误载荷 | `AppError{code,message,details,retryable,correlation_id,user_message_key}` 可直接驱动 toast、重试按钮与 i18n 文案；`error://toast` 载荷同构，无需前端再包一层。 |
| 6 | 设置页字段 | `app-settings.schema.json` 与 `AppSettings` 一致：`ui.max_tabs` 固定 5（`const: 5` + 默认 5）、`display.preview_chars` 80..=2000、`llm.has_key` 只读、`AppSettingsPatch` 按组可选、密钥不出现在返回里。 |
| 7 | 事件集合 | 7 个事件名固定，载荷覆盖状态栏、进度、确认框与错误提示（`sync://progress`、`index://status`、`kb://changed`、`kb://op-progress`、`kb://op-done`、`kb://rebuild-required`、`error://toast`）；“订阅方容忍未知字段/未知 `phase`”已写明，前端可安全加默认分支。 |
| 8 | DEC-20261031-25 / DEC-20261031-26 | **D 无异议**：Qdrant 进程细节对前端不可见（只消费 `index://status.state` 与 `index://status.failed`）；`BlockType` 大写只影响展示文案映射，不影响 TS 类型可用性（生成端按字面值输出联合类型）。 |

#### 4.6.2 待补缺口

| # | 缺口 | 证据 | 影响 | 建议处置 | 时点 |
|---|---|---|---|---|---|
| D-1 | **命令的 invoke 载荷键未定义** | §4 的“入参（DTO）”列只给类型名（`CreateKbRequest`/`SearchRequest`/`AppSettingsPatch`…）；Tauri `invoke(命令, 载荷)` 的载荷键必须等于 Rust 命令函数的参数名，全文未定义 | 生成器无法产出稳定的 `commands.ts`：猜错键 = 所有调用失败，而 `gen-diff` 抓不到（生成物与实现一起错） | 冻结前在 §4 定统一约定：**带参命令的载荷键固定为 `payload`**（shell 写 `async fn kb_x(payload: XxxDto)`），无参命令不带第二参数；若 A 选 tauri-specta 由真实函数生成，则按生成的键为准。D 的生成器默认按 `payload` 产出，A 改约定只需改生成器常量并重生成 | **冻结前**（文档一行） |
| D-2 | **`AppInfo` 文档行缺 `parser_protocol_version`** | §4 `app_info` 返回写 `{version, contract_version, schema_version, platform}`；`crates/contracts/src/app.rs` 与 §8.3 都有 `parser_protocol_version`，`commands/app_info.rs` 也返回 5 个字段 | 生成类型与文档表不一致；D 的启动校验与“sidecar 版本不匹配”提示无法按文档实现 | §4 该行补第 5 个字段 `parser_protocol_version`（PATCH） | **冻结前** |
| D-3 | **`history_clear` 的 `before` 未定义** | §4 `history_clear {kb_id, before?}`；§3.8 `HistoryService` 只有 `record/list/delete/get/trim`，无 `clear`；`data-model.md` §2.13 未定义 `before` | 前端“清空历史（可保留最近 N 天）”不知道传时间戳还是条数，也无法判断后端是否实现 | 定稿为 `before?: Timestamp`（RFC 3339，不传=全清），并在 §3.8 注明由 `history_trim`+`history_delete` 组合实现或增 `history_clear` | W1 前（PATCH） |
| D-4 | **`kb_delete.keep_export` 类型与 §3.1 冲突** | §4 `{kb_id, keep_export?}`；§3.1 `delete(&self, kb_id, keep_export: Option<ExportRequest>)` | 生成 client 只能二选一（`boolean` 还是 `ExportRequest`），前端无法确定怎么传 | 定稿为 `keep_export?: boolean`（仅“删除前先导出到默认位置”），§3.1 同步改 `Option<bool>`；需要自定义导出位置时先 `kb_export` 再 `kb_delete`。签名未实现，改成本≈0 | **冻结前**（签名调整） |
| D-5 | **`kb://op-done.result` 无类型** | §5 `result?` 为自由 JSON（`KbOpDoneEvent.result: Option<Value>`），§4 的 `OperationHandle`/`OpKind` 无结果 DTO | 导入/导出/融合完成后前端无法渲染摘要（新增/跳过/失败数、字节数），只能显示“完成”；事件又不能放正文（§5 规则 2） | 在 §5 或 `data-model.md` §2.11 增 `OpResult`（至少覆盖 `kb_import/kb_export/kb_merge/kb_rebuild` 的计数摘要），或直接给四类具名结果 DTO | W1 前（MINOR） |
| D-6 | **`SearchWarning.code` 无枚举** | §2.7 `warnings: [{code,message}]`，§5.3 无 `WarningCode` | 前端无法按码分支渲染“分词降级/过滤被忽略/LLM 降级/历史截断”，只能靠 message 猜 | 与 **B 的 F7** 同一问题：支持 F7 在 W1 前补 `WarningCode`；补齐前 D 侧按字符串兜底，未知码走默认文案 | W1 前（PATCH/MINOR） |
| D-7 | **`fs_list_children` 分页参数无默认值** | §4 `{kb_id, rel_dir, offset?, limit?}`；`Page{offset:u32, limit:u32}` 无 `Default`；§1.6 只说 `limit<=200` | 前端省略 `offset/limit` 时 Rust 反序列化会因缺字段失败（除非 DTO 加 `#[serde(default)]`，契约未写） | 明确 `offset` 默认 0、`limit` 默认 200（且 ≤200），并要求 DTO 加 `#[serde(default)]` | PATCH，W1 前 |
| D-8 | **事件载荷映射不可生成** | §5 只有人读的“载荷”列；`events.schema.json` 的 `envelope.name` 是 `type: string`（各分支用 `const` 细化）；`Event{name,payload:Value}` 也不是线上形态（Tauri 是 `emit(name, payload)`） | 生成器无法产出“事件名 → 载荷类型”的映射；前端 `listen("index://status")` 只能拿到 `unknown`，手写类型即违反 BAN-08 | ① `events.schema.json` 的 `envelope.name` 改为 7 值 `enum`；② §5 加一句“生成端按 `EventName` 与同名 `*Event` 结构生成 `EventPayloadMap`”；③ 若改用 tauri-specta，则按 `tauri_specta::Event` 派生 | **冻结前**（文档 + schema） |
| D-9 | **`ts` feature 无法编译（生成链前置阻塞）** | `TS_RS_EXPORT_DIR=… cargo test -p perknow-contracts --features ts` 报 E0277 ×4：`ErrorCode`（`error.rs:14`）、`EventName`（`events.rs:14`）、`BlockType`（`parse.rs:26`）、`ParseWarningCode` 缺 `#[cfg_attr(feature = "ts", derive(ts_rs::TS))]`（其余类型已齐） | 生成链一行都跑不出来：PD-03 无法产出 `lib/tauri-api`，`version.ts` 版本比对与 `gen-diff` 作业继续 `[skip]` | D 已按用户授权补 4 处派生 + `ts(export)`（4 行、不改字段/取值；PATCH 级，A 复核即可），并用它产出 `lib/tauri-api`；A 复核这 4 行后可关闭本条 | **冻结前**（A 复核） |
| D-10 | **生成 TS 的字段命名与文档冲突** | `contracts/README.md` §4 写“生成 TS 为 `camelCase`”；但 `crates/contracts` 除枚举外无 `rename_all`，serde 线上就是 `snake_case`，ts-rs 直出也是 `snake_case` | 按文档手改生成物 = 违反 BAN-08；全量改 `rename_all = "camelCase"` = MAJOR（改线上载荷、sidecar 报文与全部 mock） | 改文档为“生成 TS 沿用 serde 线上字段名（本仓 `snake_case`）；`camelCase` 只用于 TS 内部变量与组件 props” | **冻结前**（PATCH） |
| D-11 | **命令名与 `SearchRequest.mode` 双来源** | §4 分 `search_minimal/summary/test` 三条命令，`SearchRequest.mode` 又必填；`search.rs` 注释写“命令与 mode 必须一致”，§4 未写 | 前端可传 `search_minimal` + `mode: summary`，行为未定义 | §4 加一句：**模式由命令名决定，`mode` 不一致返回 `SEARCH_INVALID_REQUEST`**（D 侧按命令名选择并在发送前校验） | **冻结前**（PATCH） |

> 签字附带条件：**D-1、D-2、D-4、D-8、D-9、D-10、D-11** 在 `contract_version 0.1.0` 冻结前处理（其中 D-9 是 A 的 4 行派生补齐，是 PD-03 的唯一硬前置）；**D-3、D-5、D-6、D-7** 在 W1 前补齐；D 侧不以此为阻塞：生成器与 UI 壳按“当前契约 + `payload` 约定”先行，A 定稿后只需重生成一次。

## 5. 签字

| 角色 | 结论 | 日期 | 备注 |
|---|---|---|---|
| A | 同意冻结（收尾完成） | 2026-10-31 / 2026-12-05 | 见 §3 自查与 §7 裁决；DEC-20261031-25/26、DEC-20261205-28 已转 `Accepted` |
| B | 有条件同意冻结（F4/F5 冻结前改；F1/F2/F6 须 W1 前定；F3/F7 从容） | 2026-11-09 | 已确认 DEC-20261031-25；意见见 §4.4 |
| C | 有条件同意冻结（C-2/C-3/C-7 冻结前改；C-5/C-10 冻结前定口径；C-1/C-4/C-8/C-9 PATCH；C-6 W1 前定） | 2026-12-05 | 已确认 DEC-20261031-25（无异议）与 DEC-20261031-26（`BlockType` 大写）；意见见 §4.5；PC-02/PC-03 已交付 |
| D | 有条件同意冻结（D-1/D-2/D-4/D-8/D-9/D-10/D-11 冻结前处理；D-3/D-5/D-6/D-7 W1 前） | 2026-12-05 | 已确认 DEC-20261031-25（对前端不可见）与 DEC-20261031-26（`BlockType` 大写）；意见见 §4.6；PD-01 完成 |

签字方式：在本表追加一行结论（或 PR approve 并在 `decisions.md` 的对应 DEC 的 `确认` 字段留言），然后在 `STATUS.md` §3.5 把 PX-02 置 `完成`，并在 `contracts/CHANGELOG.md` 顶部把 0.1.0 标为“已冻结”。

## 6. 已知遗留（不阻塞本轮签字，但必须记录）

| 事项 | 归属 | 计划 |
|---|---|---|
| `crates/contracts` 的 `ts` feature 缺 4 处派生（`ErrorCode`/`EventName`/`BlockType`/`ParseWarningCode`） | A（D 以最小补丁提交，见 D-9） | **已补**（2026-12-05，PD-03）：`ts` 特性 157 项 ts-rs 导出测试通过；`gen-diff` 作业随 `scripts/gen-types.ps1` 生效 |
| `apps/ui` 与 `lib/tauri-api` 生成物 | D | **已完成**（2026-12-05，PD-02/PD-03）：`check-boundaries` 扫描 185 个 TS 文件；`version.ts` 版本比对已启用；39 命令 / 7 事件 / 157 类型 |
| `cargo build`/`clippy` 未在评审机验证（无 crates 缓存） | A | CI `rust` 作业（ubuntu + windows） |
| sidecar 黄金报文样例（PC-02） | C | **已完成**（2026-12-05）：`tests/mocks/sidecar/` 16 个样例（5 方法对 + 6 个错误码）+ `python/parsers` 回放与校验单测 |
| CI 没有 python 作业：sidecar 单测与 fixtures 自检未进门禁 | A | 在 `ci.yml` 增加 `python` 作业：`python -m unittest discover -s python/parsers/tests -t python/parsers` + `python tests/integration/fixtures/check_fixtures.py`（W1） |
| `tests/mocks/` 之前不在 `docs/project-structure.md` 目录树（PC-02 新建） | C | 已在同一 PR 补入 §1/§5 目录树并注明归属 |
| `.gitignore` 的 `tests/integration/fixtures/remote/*` 会把说明文件一并忽略 | C | 已在同一 PR 加 `!tests/integration/fixtures/remote/README.md`（2026-12-05） |

## 7. A 的收尾裁决（2026-12-05，DEC-20261205-29）

**冻结前已修（0.1.0 内）**：

| 项 | 处理 |
|---|---|
| F4 | `HistoryService::list` / `MetadataRepo::history_list` → 分页 `(offset, limit) -> HistoryPage`；`history_trim` 增加 `max_bytes` |
| F5 | `IndexService::update_path` → `&[PathUpdate{chunk_id, rel_path, content}]`；新增 `PathUpdate` 类型 |
| F1 | 允许 `search` 依赖 `pipeline` 的 `Embedder` 端口（仅端口；解析/分块仍禁），矩阵与说明已改 |
| F2 | `MetadataRepo` 增 `kb_meta_incr_index_version`（单事务 +1 返回） |
| C-2 | `health → ParserHealth`（`uptime_ms` 可选；删除 `visited`） |
| C-3 | `parse_file` 参数补 `rel_path`，`abs_path` 位置写死 |
| C-7 | `-32001` 明确 `retryable=false`、`reason=protocol_major_mismatch`、不参与重启 |
| C-5 | 缓存跟随库：`cache/<file_id>/<parser_version>-<options_hash>/<content_hash>/`；`cache_root` 只作模型/临时根 |
| C-10 | 抽取图以缓存 `assets/` 为基准；独立图片仍以 `files/` 为基准 |
| D-1 | 命令 IPC 载荷键固定 `payload` |
| D-2 | `app_info` 补 `parser_protocol_version` |
| D-4 | `kb_delete.keep_export` 定为 `boolean`；`delete` 签名同步 |
| D-8 | `events.schema.json` 的 `name` 改 7 值枚举；约定生成 `EventPayloadMap` |
| D-10 | 生成 TS 沿用 serde 线上 `snake_case`；`camelCase` 仅 TS 内部 |
| D-11 | 检索模式由命令名决定，`mode` 不一致返回 `SEARCH_INVALID_REQUEST` |
| D-9 | 4 处 `ts` 派生复核通过（D 已补） |

**推迟到 `0.1.2` / W1 前**：F3、F6、F7；C-1、C-4、C-6、C-8、C-9；D-3、D-5、D-6、D-7。

**冻结结论**：`contract_version 0.1.0` 自 2026-12-05 起冻结；后续任何变更按 `contracts/README.md` §2/§3 执行。
