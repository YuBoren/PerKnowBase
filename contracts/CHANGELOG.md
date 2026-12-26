# 契约变更记录（CHANGELOG）

> 记录 `contract_version` 变化；每次变更只在顶部新增一条（版本、日期、级别、影响面、DEC），不在此重述字段。
> 版本号须与 `README.md` 顶部、`crates/contracts/src/version.rs`、生成的 `lib/tauri-api/version.ts` 一致。

## [0.1.7] - 2026-12-25 - MINOR（历史完整快照与 DOCX 页级定位）

- `data-model.md` §2.13：`HistoryRecord` 新增可选 `summary: SummaryResponse | null` 与 `prompt: PromptPackage | null`（`#[serde(default)]`，兼容旧记录）；`history_list` 轻量返回 `null`，`history_get` 返回完整快照；历史页复现总结/测试模式显示当时完整回答/提示词包，不再重新检索（DEC-20261225-58 续修）。
- `data-model.md` §4：migration `kb/0003_history_snapshots.sql` 为 `history` 新增可空 `summary_json`/`prompt_json`；`SCHEMA_VERSION` 2→3。同时将旧 DOCX `file_node` 标记 `parse_status=pending`、`index_status=stale`，配合 `native-2` 重解析替换旧逻辑行号为近似页级 `SourceLocation.pdf(page)`；`watch.active_sync` 固定为 true（保留字段兼容，不再暴露开关；应用内写操作始终主动同步，外部由 watcher 即时监听 + 周期兜底）。
- `interface-contracts.md` §3.8：明确 `HistoryService::list` 轻量、`get` 含完整快照。命令数/事件数不变（40/7）；`contract_version` 0.1.6→0.1.7；生成 `HistoryRecord.ts`/`version.ts`。

## [0.1.6] - 2026-12-21 - MINOR（W4 增量：图片向量化、过滤全链路、索引快照与 TS 数值修正）

- `interface-contracts.md` §3.5：`Embedder` 新增 `embed_image_query(text)`、`supports_images()`、`image_model_id()`；`embed_chunks`/`embed_query` 语义限定为文本通道，`embed_image_chunks` 由多语种 CLIP 视觉塔支持（DEC-20261221-53）。
- `data-model.md` §2.16/§3.2：`ImageRef` 增 `chunk_id`/`content_hash`；`IndexItem.chunk_type=image` 时 `vector` 为 512 维图片向量并写入 Qdrant 命名向量 `image`；`VectorSearcher` 新增 `search_image_vector_hits`（DEC-20261221-53）。
- `data-model.md` §6：`kb/index/**` 由 `IndexService::snapshot/restore` 产出/恢复（`tantivy/` + 可选 `qdrant.snapshot`，导入到新 kb_id 时索引层 rekey）（DEC-20261221-52）。
- `SearchFilters`（`file_types`/`chunk_types`/`rel_path_prefix`/`mtime_after`）全链路生效：Tantivy/Qdrant 下推 + 元数据库补过滤（DEC-20261221-53）；字段定义不变。
- 生成物：`LlmCfg`/`LlmRequest`/`LlmResponse`/`LlmSettings`/`LlmProbeResult` 等 `u64` 字段的 TS 类型改为 `number`（避免前端传 BigInt 导致 `INTERNAL`，DEC-20261220-50 后续修复 `c9afb6f`）。
- 无新增命令/事件/DTO 删除；命令数不变（40）；`contract_version` 0.1.5 → 0.1.6，TS 重新生成 `version.ts`（B 已同步 `ImageRef.ts`）。
## [0.1.5] - 2026-12-20 - MINOR（W3 增量：LLM 密钥只读端口）

- `interface-contracts.md` §3.2：新增 Rust-only 端口 `SecretProvider`（`get_llm_secret` / `has_llm_secret`），由 `perknow-settings` 实现并经外壳注入 `LlmGateway`；不是 Tauri 命令。
- `interface-contracts.md` §3.2：明确 `settings_set_llm_secret` 的 `provider` 取 `LlmProvider` 字面值、`secret=""` 清除并回写 `has_key=false`、不写日志/事件（DEC-20261220-47）。
- 无新增命令/事件/DTO/表结构；Tauri 命令数不变（40）；`contract_version` 0.1.4 → 0.1.5，TS 仅重生成 `version.ts`。
## [0.1.4] - 2026-12-19 - MINOR（W2 验收修复：内置文本预览）

- `interface-contracts.md` §3.4/§4：新增 `FileSystemService::read_text` 与命令 `fs_read_text`（`{kb_id, rel_path, max_bytes?}` → `TextPreview{content,size,truncated}`），供前端内置查看器定位命中行（DEC-20261219-42）。
- `data-model.md` §2.16 登记内部类型 `TextPreview`。
- **无表结构/已有命令/事件变化**；命令数 39 → 40；`contract_version` 0.1.3 → 0.1.4，TS 重新生成命令 client/类型与 `version.ts`。

## [0.1.3] - 2026-12-19 - MINOR（W2 收尾：`FileNode.is_dir` 与 W2 内部端口对齐）

- `data-model.md` §2.2/§4.2：`FileNode` 与 `file_node` 新增 `is_dir`（JSON 缺省 false）；migration `kb/0002_file_is_dir.sql` 新增列并按 W2 目录约定回填旧库；`SCHEMA_VERSION` 1 → 2（DEC-20261206-31）。
- `interface-contracts.md` §3.3：`file_children` 改为目录优先（`is_dir=true` 在前）、同组按 `rel_path` 排序。
- `data-model.md` §2.16：登记 `VectorSearcher`/`VectorHit` 内部端口（DEC-20261219-39）；§3.7 的 W1 临时边界更新为 W2 装配说明（Qdrant 可选、BM25-only 降级）。
- `sync_task` 持久化与 `kb::ingest` 目录节点/`parent_id` 属实现补齐，不新增字段。
- **无命令、事件、表（除新增列）或 DTO 删除**；`contract_version` 0.1.2 → 0.1.3，TS 重新生成 `FileNode` 与 `version.ts`。

## [0.1.2] - 2026-12-12 - MINOR（W1 收尾：管线/索引端口与 sidecar 字段对齐）

- `interface-contracts.md` §3.5：`Chunker::chunk` 增 `kb_id`；`Embedder` 改为 `embed_chunks`/`embed_image_chunks`/`embed_query`，返回 `EmbeddedChunk{record, vector}`（DEC-20261211-32）。
- `interface-contracts.md` §6.2/§6.3：明确 `options.mode/keep_cache` 映射、`cancel.target_id`、标准 JSON-RPC 错误码与 `format` 小写字面（DEC-20261211-33）。
- `data-model.md` §2.16：登记 `EmbeddedChunk`、`Bm25Searcher`/`Bm25Hit`；Tantivy `content` 的 jieba 在 W1 为硬依赖（降级分支 W2）。
- `interface-contracts.md` §3.7：写明 W1 仅 Tantivy/BM25、Qdrant 与向量通道 W2（DEC-20261208-32）。
- **无 DTO、表结构、命令、事件变化**；`contract_version` 0.1.1 → 0.1.2，TS 仅重生成 `version.ts`。

## [0.1.1] - 2026-12-06 - MINOR（方法级行为语义补充）

- `interface-contracts.md`：新增 §3.0 共通语义，并为 `KnowledgeBaseService`、`SettingsService`、`MetadataRepo`、`FileSystemService`、`DocumentParser`/`Chunker`/`Embedder`、`SyncService`、`IndexService`、`SearchService`/`Retriever`/`PromptBuilder`/`LlmGateway`/`HistoryService` 的每个方法补注释（前置、行为、错误、并发/幂等、返回值）。
- **无签名、DTO、表结构、命令或事件变化**；目的仅是消除“同一方法各自解释”的空间（DEC-20261206-30）。
- 同步：`README.md` 状态、`crates/contracts/src/version.rs`、生成 `lib/tauri-api/version.ts` 均为 `0.1.1`。
- **不含** 0.1.0 冻结时留待的契约增量（按主题顺延到 `0.1.2`/`0.1.3`）。

## [0.1.0] - 2026-12-05 - **已冻结**

- 范围：接口契约、数据模型契约（磁盘布局、对象/枚举、表结构、Qdrant/Tantivy、导出包、解析缓存）、架构边界与禁令、`schemas/` 五件套。
- 评审：`docs/contract-review-0.1.0.md`（A 自查；B 2026-11-09、C 2026-12-05、D 2026-12-05 签字）；A 收尾完成，DEC-20261031-25/26、DEC-20261205-28 转 `Accepted`，裁决见 DEC-20261205-29。
- 格式矩阵含 `.xlsx`；全局搜索为【扩展】，仅保留 `SearchScope.global` 预留。

### 冻结前修订（2026-12-05，均在 0.1.0 内，无版本号变化）

- **F4**：`HistoryService::list` / `MetadataRepo::history_list` 改为分页（`offset/limit → HistoryPage`），`history_trim` 增加 `max_bytes`。
- **F5**：`IndexService::update_path` 改为批量 `&[PathUpdate{chunk_id, rel_path, content}]`（Tantivy 无 update，需 delete+add）。
- **F1/F2**：允许 `search` 依赖 `pipeline` 的 `Embedder` 端口；`MetadataRepo` 增加 `kb_meta_incr_index_version`（MINOR，W1 前落地）。
- **C-2**：`health` 返回 `ParserHealth`（无 `visited`，`uptime_ms` 可选）；**C-3**：`parse_file` 参数补 `rel_path`；**C-7**：`-32001` 明确 `retryable=false`、不参与重启。
- **C-5**：解析缓存键与布局统一为 `cache/<file_id>/<parser_version>-<options_hash>/<content_hash>/`；**C-10**：抽取图以缓存 `assets/` 为基准，独立图片仍以 `files/` 为基准。
- **D-1**：命令 IPC 载荷键固定 `payload`；**D-2**：`app_info` 补 `parser_protocol_version`；**D-4**：`kb_delete.keep_export` 定为 `boolean`；**D-8**：`events.schema` 的 `name` 改为 7 值枚举并约定生成 `EventPayloadMap`；**D-10**：生成 TS 沿用 serde 线上 `snake_case`；**D-11**：检索模式由命令名决定。
- 代码同步：`crates/contracts` 的 `ParserHealth` 增可选 `uptime_ms`、新增 `PathUpdate`；`crates/contracts` 4 处 `ts` 派生由 D 补齐并经 A 复核（D-9）。

### 留待 0.1.2（不阻塞冻结）

- B：F3（`chunk_get_many`）、F6（payload/Tantivy/`IndexItem` 加 `mtime` + `rel_path_prefix` 策略）、F7（`WarningCode`）。
- C：C-1（`ParseOptions` 线上字段映射）、C-4（`cancel.target_id`）、C-6（大文档 32 MiB 策略）、C-8（标准 JSON-RPC 错误码映射）、C-9（`format` = `FileKind`）。
- D：D-3（`history_clear.before`）、D-5（`OpResult`）、D-6（同 F7）、D-7（`fs_list_children` 默认分页参数）。
