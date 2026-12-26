# 数据模型契约（data-model）

> 版本：`contract_version = 0.1.7`　|　owner：A（存储/表结构）、B（Qdrant payload、Tantivy schema）、C（解析缓存、ParsedDocument）
> 规定：磁盘布局、核心领域对象字段、枚举与状态机、SQLite 表结构、向量/全文索引结构、导出包、版本与迁移。
> **字段命名、类型、必填性是硬约束**；实现偏离即视为契约违规。

---

## 1. 存储总览

### 1.1 应用级目录 `<app_data>`

| 平台 | 路径 |
|---|---|
| Windows | `%APPDATA%\PerKnowBase\` |
| Linux | `$XDG_DATA_HOME/PerKnowBase/`（默认 `~/.local/share/PerKnowBase/`） |

```
<app_data>/
├─ app.sqlite3            # 应用级：知识库注册表 + 应用设置（A）
├─ qdrant/                # Qdrant 单进程数据（B 管理）
│  └─ storage/
├─ tantivy/<kb_id>/       # 每库一个全文索引（B）
├─ models/                # ONNX 嵌入模型（C）
├─ parsers/               # sidecar 运行时/venv（C 提供产物，A 打包安装）
├─ logs/                  # 本地日志（A）
└─ tmp/                   # 临时文件，启动时清理
```

### 1.2 知识库目录 `storage_root/<kb_id>/`

`storage_root` 可由用户在设置中修改（`AppSettings.storage_root`），默认 `<app_data>/kbs`。

```
<storage_root>/
├─ <kb_id>/               # 一个知识库 = 一个自包含目录（库间不互通）
│  ├─ kb.sqlite3          # 元数据库（WAL 模式）
│  ├─ kb.sqlite3-wal / -shm
│  ├─ files/              # 知识依据副本根（保留目录结构与 mtime）
│  ├─ cache/<file_id>/<parser_version>-<options_hash>/<content_hash>/   # 解析缓存（C）
│  ├─ locks/kb.lock       # 单实例写锁（flock）
│  └─ tmp/                # 原子写中转
├─ <kb_id>.tmp/           # 创建中的暂存，成功后原子 rename；启动时清理
└─ .import-tmp/           # 导入解压暂存
```

**硬规则**

1. `rel_path` 一律相对于 `files/`，POSIX 分隔，不含前导 `/`，不含 `..`。
2. `root_dir`（绝对路径）只出现在 `KnowledgeBase` 与注册表；其余契约只用 `rel_path`。
3. 库内一切数据（含索引快照）不得跨库引用；跨库检索属于【扩展】。
4. `files/` 是唯一的知识依据事实源；`cache/` 可随时删除并重建。

---

## 2. 领域对象

> 类型记号：`string`、`u32/u64/i64`、`bool`、`f32`、`T[]`、`T|null`、`map<string, any>`。时间见 `README.md` §4。
> 所有对象序列化为 `snake_case` JSON；Rust 侧 `#[serde(rename_all = "snake_case")]`。

### 2.1 `KnowledgeBase`

| 字段 | 类型 | 必填 | 说明 |
|---|---|---|---|
| `kb_id` | string(UUIDv7) | ✔ | 全局唯一，同时是目录名 |
| `name` | string | ✔ | 显示名（用户可改，不影响目录） |
| `root_dir` | string(abs) | ✔ | `<storage_root>/<kb_id>` |
| `files_root` | string(abs) | ✔ | `<root_dir>/files`，UI 跳转基准 |
| `status` | `KbStatus` | ✔ | 见 §5.1 |
| `created_at` | time | ✔ | |
| `updated_at` | time | ✔ | |
| `schema_version` | u32 | ✔ | 库表版本 |
| `contract_version` | string | ✔ | 建库时契约版本 |
| `app_version` | string | ✔ | 建库时应用版本 |
| `index_version` | u64 | ✔ | 每次成功重建/恢复 +1，检索结果携带 |
| `settings_snapshot` | `KbSettings` | ✔ | 建库/改配置时快照，用于检测“配置已变更需重建” |
| `stats` | `KbStats` | ✔ | `{files, chunks, vectors, fail_count, size_bytes}` |

`KbSummary`（`kb_list` 用）：`kb_id/name/root_dir/status/last_opened_at/stats/app_version/schema_version/in_flight_op?`。

### 2.2 `FileNode`

| 字段 | 类型 | 必填 | 说明 |
|---|---|---|---|
| `file_id` | string(UUIDv7) | ✔ | 目录节点也分配 id（便于移动稳定引用） |
| `kb_id` | string | ✔ | |
| `parent_id` | string\|null | ✔ | 根为 null |
| `rel_path` | string | ✔ | 相对 `files/`，POSIX |
| `name` | string | ✔ | 同 `rel_path` 最后一段 |
| `kind` | `FileKind` | ✔ | 由扩展名 + 探测决定 |
| `is_dir` | bool | ✔ | 0.1.3 新增；目录 true，文件 false（缺省 false，兼容旧 JSON） |
| `ext` | string\|null | ✔ | 小写，不含点；目录为 null |
| `size` | u64 | ✔ | 字节；目录为 0 |
| `mtime` | time | ✔ | 副本 mtime |
| `content_hash` | string\|null | ✔ | 目录为 null；文件为 SHA-256 |
| `parse_status` | `ParseStatus` | ✔ | 目录恒为 `skipped` |
| `index_status` | `IndexStatus` | ✔ | |
| `error` | `{code, message}\|null` | ✔ | 最近一次失败原因（对应 DDL 的 `error_code`/`error_message`） |
| `metadata` | map<string,any>\|null | ✔ | 原始元数据（EXIF/PDF 标题/页数等），前后端可透传 |
| `created_at` / `updated_at` | time | ✔ | |

**派生规则**：`rel_path` 变更时必须同步更新 `chunk` 以外所有引用（`history_hit.rel_path` 走软引用，不改写）。

### 2.3 `SourceLocation`（联合类型，`kind` 判别）

```json
{"kind":"text","line_start":42,"line_end":48,"col_start":0,"col_end":0}
{"kind":"pdf","page":7,"bbox":[72.1,110.4,510.2,300.9]}
{"kind":"image","file":"notes/pics/a.png"}
{"kind":"table","sheet":"Sheet1","row":12,"col":3}
{"kind":"notebook","cell":5,"cell_kind":"code"}
```

| 变体 | 必填字段 | 备注 |
|---|---|---|
| `text` | `line_start`, `line_end` (1-based) | 文本/markdown/代码/html/json：行号必须可跳转 |
| `pdf` | `page` (1-based) | `bbox` 可选（PDF 坐标，左上原点）；用于高亮 |
| `image` | `file` | 图片只定位到文件 |
| `table` | `sheet`, 可选 `row`/`col` | csv：`sheet` 为文件名；xlsx：按 sheet 必填 |
| `notebook` | `cell`(0-based), `cell_kind` | ipynb code/markdown 分离后回指 |

**不变量**：`text.line_end >= line_start >= 1`；`pdf.page >= 1`；`image` 分两种合法情形：①独立图片，`image.file` 等于该 chunk 所属 `rel_path`；②文档内抽取图，`image.file` 以 `assets/` 开头、相对该文档的缓存目录（`cache/<file_id>/<parser_version>-<options_hash>/<content_hash>/`），不得回指 `files/`（C-10）。

### 2.4 `ParsedDocument`

| 字段 | 类型 | 必填 | 说明 |
|---|---|---|---|
| `file_id` | string | ✔ | |
| `rel_path` | string | ✔ | |
| `kind` | `FileKind` | ✔ | |
| `parser` | `{name, version, mode}` | ✔ | 例 `{mineru, 4.x, standard}` / `{native, 1, raw}` |
| `blocks` | `Block[]` | ✔ | 有序 |
| `warnings` | `ParseWarning[]` | ✔ | 可为空 |
| `page_count` | u32\|null | ✔ | PDF 页数；其他 null |
| `cache_path` | string(abs)\|null | ✔ | 命中/写入的缓存目录 |
| `parsed_at` | time | ✔ | |
| `elapsed_ms` | u64 | ✔ | |

`Block`：`block_id`(string)、`order`(u32, 0-based 全局序)、`block_type`(`TEXT|TITLE|TABLE|CODE|IMAGE|LIST`)、`text`(string\|null)、`source_location`(`SourceLocation`)、`level`(u32\|null，标题层级)、`table`(`{sheet, rows: string[][]}|null`)、`image`(`{rel_path}|\null`；`rel_path` 基准见 §2.3 的两种情形)、`metadata`(map\|null)。

`ParseWarning`：`code`(`ENCRYPTED|PARTIAL|EMPTY_TEXT|TOO_LARGE|OCR_REQUIRED|FALLBACK`)、`message`、`source_location?`。

### 2.5 `DocumentChunk`

| 字段 | 类型 | 必填 | 说明 |
|---|---|---|---|
| `chunk_id` | string(UUIDv7) | ✔ | 重解析后新生成；`content_hash` 相同时可复用 |
| `kb_id` | string | ✔ | |
| `file_id` | string | ✔ | |
| `seq` | u32 | ✔ | 文件内 0-based 顺序，`(kb_id,file_id,seq)` 唯一 |
| `content` | string | ✔ | **送入 BM25 与嵌入的唯一文本源** |
| `content_hash` | string | ✔ | `sha256(normalized_content)`；归一化=去首尾空白、CRLF→LF |
| `source_location` | `SourceLocation` | ✔ | 必填，用于溯源跳转 |
| `chunk_type` | `ChunkType` | ✔ | |
| `parent_id` | string\|null | ✔ | 父子分块时指向父块 |
| `token_count` | u32\|null | ✔ | 估算值 |
| `metadata` | map\|null | ✔ | `{heading_path[], sheet, row_range...}` |

### 2.6 `EmbeddingRecord`

| 字段 | 类型 | 必填 | 说明 |
|---|---|---|---|
| `chunk_id` | string | ✔ | |
| `model_id` | string | ✔ | 例 `embeddinggemma-2-768` |
| `dim` | u32 | ✔ | 768/512/256/128（Matryoshka） |
| `vector_ref` | `{store:"qdrant", collection, point_id}` | ✔ | 只存引用，不存裸向量 |
| `content_hash` | string | ✔ | 与 chunk 一致，用于跳过重复嵌入 |
| `created_at` | time | ✔ | |

### 2.7 `SearchRequest` / `SearchResult` / `SearchHit`

```json
{
  "request_id": "0199a1f0-5f1a-7c3a-9d2e-8b1f2a3c4d5e",
  "tab_id": "tab-3",
  "kb_id": "0199a1f0-1111-7c3a-9d2e-000000000001",
  "query": "硅的折射率",
  "mode": "minimal",
  "top_k": 10,
  "hybrid": {"kind":"hybrid","weights":{"bm25":0.5,"vector":0.5},"rrf_k":60},
  "filters": {"file_types":["csv","pdf"], "rel_path_prefix":"optics/", "chunk_types":["text","table"]},
  "scope": "local",
  "options": {"include_preview":true, "preview_chars":240}
}
```

| `SearchRequest` 字段 | 类型 | 必填 | 约束 |
|---|---|---|---|
| `request_id` | string(UUIDv7) | ✔ | 前端生成，用于取消与历史关联 |
| `kb_id` | string | ✔ | 必须已打开 |
| `query` | string | ✔ | 1..=500 字符，去首尾空白后非空 |
| `mode` | `SearchMode` | ✔ | 决定走哪个命令，命令与 mode 必须匹配 |
| `top_k` | u32 | ✔ | 1..=50，默认 10 |
| `hybrid` | `HybridSpec` | ✔ | 默认 `hybrid{0.5,0.5,60}` |
| `filters` | `SearchFilters`\|null | ✔ | 见下 |
| `scope` | `SearchScope` | ✔ | `local`；`global` 为【扩展】预留，本期传 `global` 返回 `SEARCH_INVALID_REQUEST` |
| `tab_id` | string\|null | ✔ | UI 上下文，仅用于事件回推，后端不持久化 |
| `options` | `{include_preview, preview_chars}` | ✔ | `preview_chars` 受 `AppSettings.display.preview_chars` 上限约束 |

`SearchFilters`：`file_types: FileKind[]`、`rel_path_prefix: string|null`、`chunk_types: ChunkType[]`、`mtime_after: time|null`。

`HybridSpec`：
- `{"kind":"bm25_only"}`
- `{"kind":"vector_only"}`
- `{"kind":"hybrid","weights":{"bm25":f32,"vector":f32},"rrf_k":u32}`，权重 ≥0 且和为 1（容差 1e-3），`rrf_k` 10..=200。

`SearchResult`：`request_id`、`kb_id`、`mode`、`query`、`hits: SearchHit[]`、`elapsed_ms`(u64)、`index_version`(u64)、`retrieval`(`{bm25_candidates, vector_candidates, fused, degraded:bool}`)、`warnings: [{code,message}]`。

`SearchHit`：

| 字段 | 类型 | 说明 |
|---|---|---|
| `chunk_id` / `file_id` | string | |
| `rel_path` | string | 用于打开/定位 |
| `file_type` | `FileKind` | 用于图标与筛选 |
| `source_location` | `SourceLocation` | **必填**，跳转依据 |
| `preview` | string | 由 `chunk.content` 截断；`include_preview=false` 时为空串（**不得为 null**） |
| `preview_truncated` | bool | `preview` 是否因 `preview_chars` 被截断（前端显示“…”） |
| `highlight_ranges` | `[u32,u32][]` | 相对 `preview` 的字节偏移半开区间 |
| `score` | f32 | RRF 融合分（越大越相关） |
| `rank` | u32 | 0-based，升序 |
| `retriever_scores` | `{bm25?:f32, vector?:f32}` | 单路原始分，调试/权重展示 |
| `chunk_type` | `ChunkType` | |

### 2.8 `Citation` / `PromptPackage` / `SummaryResponse`

`Citation`：`ref_no`(u32, 1-based, 与正文 `[n]` 对应)、`chunk_id`、`file_id`、`rel_path`、`source_location`、`quote?`(string，≤200 字)。

`PromptPackage`：

| 字段 | 类型 | 说明 |
|---|---|---|
| `query` | string | 原始查询 |
| `mode` | `SearchMode` | `summary` 或 `test` |
| `context_blocks` | `{ref_no, rel_path, source_location, text}[]` | 与 `hit_refs` 一一对应 |
| `instructions` | string | 系统指令（含引用格式要求 `[n]`） |
| `rendered_prompt` | string | **可直接复制到任意大模型**的完整文本 |
| `hit_refs` | `string[]` | `chunk_id` 顺序 = `ref_no` 顺序 |
| `token_estimate` | u32 | 估算 |
| `truncated` | bool | 是否因预算截断 |

`SummaryResponse`：`request_id`、`answer`(string)、`citations: Citation[]`、`degraded`(bool)、`degrade_reason?`、`usage`(`{prompt_tokens, completion_tokens, total_tokens}`\|null)、`elapsed_ms`、`model`、`warnings[]`。

**引用校验**：`answer` 中出现的 `[n]` 必须存在于 `citations`；LLM 返回越界引用 → 丢弃该引用并记 `warnings`；全部越界 → `LLM_RESPONSE_INVALID` 并降级。

### 2.9 `LlmRequest` / `LlmResponse`

`LlmRequest`：`model`、`messages:[{role:system|user|assistant, content}]`、`temperature`(f32, 0..=2)、`max_tokens`(u32\|null)、`stream`(bool，本期一律 false)、`timeout_ms`(u64)。

`LlmResponse`：`model`、`content`、`usage`、`finish_reason`(`stop|length|content_filter|error`)、`elapsed_ms`。

`LlmCfg`（存于设置，密钥单独加密）：`provider`(`LlmProvider`)、`base_url`、`model`、`timeout_ms`、`max_tokens`、`has_key`(bool，只读)。

### 2.10 同步对象

`SyncEvent`：

| 字段 | 类型 | 说明 |
|---|---|---|
| `event_id` | string(UUIDv7) | |
| `kb_id` | string | |
| `rel_path` | string | 变更后路径 |
| `kind` | `SyncEventKind` | CREATE/MODIFY/DELETE/MOVE |
| `old_rel_path` | string\|null | MOVE 时必填 |
| `is_dir` | bool | 目录事件需要递归展开 |
| `detected_at` | time | |
| `source` | `SyncSource` | ACTIVE（fs 服务）/PASSIVE（watcher） |

`SyncAction`：`{kind: SyncActionKind, rel_path, file_id?}`；`SyncActionKind` 见 §5.4。

`SyncTask`：

| 字段 | 类型 | 说明 |
|---|---|---|
| `task_id` | string(UUIDv7) | |
| `kb_id` | string | |
| `status` | `SyncTaskStatus` | |
| `scope` | `SyncScope`：`{kind:"all"}` 或 `{kind:"paths","rel_paths":[...]}` | |
| `total`/`done`/`failed` | u32 | |
| `errors` | `{rel_path, code, message}[]` | 每条最多 100 条，超出计数截断 |
| `created_at`/`started_at`/`finished_at` | time\|null | |
| `trigger` | `manual`\|`watch`\|`active` | |

`SyncStatus`：`{running_task_id?, pending_events, watched:bool, interval_secs, last_success_at?, last_error?}`。

### 2.11 融合 / 重构 / 长任务

`MergeRequest`：

| 字段 | 类型 | 说明 |
|---|---|---|
| `source_kb_id` / `target_kb_id` | string | 必须都已在注册表；`source != target` |
| `target_rel_dir` | string | 目标库内相对目录，不存在则创建 |
| `mode` | `MergeMode` | `COPY` 保留源库；`MOVE` 成功后**自动删除源库**（立项报告 2.3，无独立布尔字段） |
| `conflict` | `skip\|overwrite\|rename` | 同名冲突策略，默认 `rename`（追加 ` (2)`） |

`MergeJournalEntry`：`entry_id`、`op_id`、`seq`、`action`(`copy_file|move_file|update_meta|upsert_index|delete_source`)、`source_path`、`target_path`、`status`(`planned|done|rolled_back`，**条目级**；整体状态见 §5.5 `MergeJournalStatus`)、`created_at`。

`RebuildPlan`：`kb_id`、`op_id`、`reason`(`RebuildReason`)、`reasons_detail`(`{field, old, new}[]`)、`steps`(`CLEAR_CACHE|REPARSE|RECHUNK|REEMBED|REINDEX|VERIFY`)、`affected_files`(u32)、`eta_ms`(u64\|null)、`requires_confirm`(bool=true)。

`OperationHandle`：`op_id`、`kb_id`、`kind`(`OpKind`)、`started_at`。UI 用 `kb_list`/`sync_status` 拉取权威进度，事件只做提示。

### 2.12 导入导出

`ExportManifest`（`manifest.json`，UTF-8）：

```json
{
  "format": "perknowbase.kb",
  "format_version": 1,
  "contract_version": "0.1.0",
  "schema_version": 1,
  "app_version": "0.1.0",
  "created_at": "2026-10-26T05:44:03.123Z",
  "kb": {"kb_id":"0199...","name":"光学笔记","created_at":"...","settings_snapshot":{}},
  "index": {"engine":"qdrant","collection":"kb_0199...","vector_model":"embeddinggemma-2-768","dim":768,"index_version":42,"tantivy":true},
  "files": [{"rel_path":"optics/a.md","size":1234,"content_hash":"<sha256>","mtime":"..."}],
  "counts": {"files": 120, "chunks": 3400, "vectors": 3400},
  "includes_cache": false,
  "checksums": {"algorithm":"sha256","file":"checksums.sha256"}
}
```

导入校验顺序：`format` → `format_version` → `contract_version`(≤当前) → `schema_version`(≤当前) → `checksums.sha256` 全量校验 → 文件数一致 → 才允许落盘。

### 2.13 历史

`HistoryRecord`：

| 字段 | 类型 | 说明 |
|---|---|---|
| `history_id` | string(UUIDv7) | |
| `kb_id` | string | |
| `query` | string | |
| `mode` | `SearchMode` | |
| `hybrid` | `HybridSpec` | 便于复现 |
| `top_k` | u32 | |
| `result_summary` | string | ≤200 字，纯文本摘要：总结模式为当时 LLM 答案截断（不存 LLM 全文），极简/测试模式为前三条预览摘要；历史复现直接展示快照，不重新检索 |
| `hit_count` | u32 | |
| `degraded` | bool | |
| `hits` | `HistoryHit[]` | 轻量快照，≤20 条 |
| `created_at` | time | |
| `summary` | `SummaryResponse \| null` | 0.1.7 新增；`mode=summary` 的新记录保存当时完整回答快照（含引用/降级/模型/用量），旧记录或其他模式为 `null`；`history_list` 为轻量返回 `null`，`history_get` 返回完整快照 |
| `prompt` | `PromptPackage \| null` | 0.1.7 新增；`mode=test` 的新记录保存当时完整提示词包快照，旧记录或其他模式为 `null`；`history_list` 返回 `null`，`history_get` 返回完整快照 |

`HistoryHit`：`chunk_id`、`file_id`、`rel_path`、`file_type`、`source_location`、`preview`(≤240 字)、`score`、`rank`、`alive`(bool：文件当前是否仍存在且 hash 未变)。

**软引用规则**：快照永不随文件变更而改写；`alive=false` 时 UI 置灰且禁止跳转（立项报告 2.3）。历史保存在 KB 库内，无跨库历史。

### 2.14 设置

`AppSettings`（`app.sqlite3.app_settings`，单行 JSON）：

| 分组 | 字段 | 说明 |
|---|---|---|
| `storage` | `storage_root`(abs)、`history_limit`(`{max_items, max_bytes}`) | 修改 `storage_root` 需迁移提示，本期只允许“新建库生效” |
| `watch` | `interval_secs`(10..=3600, 默认 60)、`active_sync`(bool，兼容字段固定 true) | 默认周期兜底 1 分钟（FR-08）；外部变化由 notify watcher 即时触发，周期只是漏事件兜底；应用内写操作始终自动触发，不再提供 active_sync 开关（DEC-20261225-58 续修） |
| `search` | `default_hybrid`(`HybridSpec`)、`top_k`(默认 10)、`rrf_k`(默认 60) | 混合检索权重 |
| `display` | `top_k_options[]`、`preview_chars`(80..=2000, 默认 240) | 显示项数/预览大小 |
| `llm` | `LlmCfg` + `enabled`(bool) | 密钥不入 JSON，只存 `has_key` |
| `ui` | `max_tabs`(固定 5)、`locale`、`theme` | `max_tabs` 不可由用户改 |

`KbSettings`（`kb.sqlite3.settings`，单行 JSON）：

| 字段 | 说明 |
|---|---|
| `chunk` | `{strategy: recursive\|semantic\|parent_child\|ast, max_chars, overlap_chars, code_aware:bool}` |
| `embedding` | `{model_id, dim, batch_size, image_enabled:bool}` |
| `parse` | `{mineru_mode: flash\|basic\|standard\|advanced, cache_enabled:bool, keep_cache_on_export:bool}` |
| `search` | `{overrides: {default_hybrid?, rrf_k?}}`（库级覆盖应用级） |
| `created_from` | `{app_version, contract_version}` |

`UpdateKbSettingsResult`：`{settings: KbSettings, requires_rebuild: bool, plan: RebuildPlan|null}`。
变更 `chunk.strategy`/`chunk.max_chars`/`embedding.model_id`/`embedding.dim` 必然 `requires_rebuild=true`（DEC-20261026-05）。

### 2.15 分页与操作结果

`Page`：`{offset:u32, limit:u32}`。`ChildPage`：`{items: FileNode[], total:u32, has_more:bool}`。
`AddResult`：`{added:u32, skipped:u32, failed:[{source, code, message}]}`。
`RemoveResult`：`{removed:u32, failed:[{rel_path, code, message}]}`。
`MoveResult`：`{moved:u32, failed:[{from, code, message}]}`。
`MoveOp`：`{from:string, to_parent:string}`。

### 2.16 命令 DTO 与端口类型（最小定义）

> 跨模块传递的类型必须在此登记；未登记的“匿名 JSON”禁止出现在 trait/命令边界。

| 类型 | 定义 | owner |
|---|---|---|
| `CreateKbRequest` | `{name, source_dir(abs), options?: {parse_mode?, exclude_globs?: string[]}}`（完整复制，不支持“原地建库”） | A |
| `ImportKbRequest` | `{zip_path(abs), target_name?, target_storage_root?}` | A |
| `ExportRequest` | `{zip_path(abs), include_cache?: bool=false, include_index?: bool=true}` | A |
| `AppSettingsPatch` | `AppSettings` 的**部分字段**；未提供即不变；**不接受** `llm.api_key`（走 `settings_set_llm_secret`） | A |
| `KbSettingsPatch` | `KbSettings` 的部分字段；返回 `UpdateKbSettingsResult` | A |
| `HistoryFilter` | `{query?: string, mode?: SearchMode, from?: time, to?: time}`（`history_list` 过滤；`to` 闭区间） | B |
| `HistoryPage` | `{items: HistoryRecord[], total: u32, has_more: bool}` | B |
| `FileRef`（内部） | `{kb_id, file_id, rel_path, abs_path, kind, size, content_hash?}` | C |
| `ParseOptions`（内部） | `{mineru_mode, cache_enabled: bool, ocr: bool=false(扩展), page_range?: {start,end}}` | C |
| `ChunkOptions`（内部） | `{strategy, max_chars, overlap_chars, code_aware: bool}` | C |
| `ImageRef`（内部） | `{kb_id, file_id, chunk_id, rel_path, abs_path, content_hash}`（W4-B2 增 `chunk_id`/`content_hash` 以生成 `EmbeddedChunk.record`） | C |
| `IndexItem`（内部） | `{chunk_id, kb_id, file_id, rel_path, file_type, chunk_type, content, content_hash, model_id, seq, source_location, vector: f32[]}`；W1 BM25 允许 `vector=[]`；W4-B2 起 `chunk_type=image` 时 `vector` 为 512 维图片向量（写入 `image` 命名向量），其余写入 `content`（DEC-20261221-53） | B |
| `EmbeddedChunk`（内部） | `{record: EmbeddingRecord, vector: f32[]}`：嵌入端口输出，裸向量只供 `IndexItem`，不落库（DEC-20261211-32） | C |
| `Bm25Searcher` / `Bm25Hit`（内部） | 检索侧读取 BM25 的高信息量端口：`hit={chunk_id, kb_id, file_id, rel_path, file_type, source_location, score}`，避免为预览反查文件（DEC-20261208-32） | B |
| `VectorSearcher` / `VectorHit`（内部） | 向量检索高信息量端口：`search_vector_hits(kb_id, VectorQuery)`（`content` 文本向量）与 `search_image_vector_hits(kb_id, VectorQuery)`（`image` 图片向量，W4-B2）→ `VectorHit[]`；`hit` 字段同 `Bm25Hit`（`with_payload` 直接带回路径/定位），与 BM25 对称（DEC-20261219-39/53） | B |
| `HistoryRecorder`（内部端口） | `record(HistoryRecord) -> Result<()>`：检索服务写历史的端口（`search` 不依赖 `history`，由外壳适配到 `HistoryService`）（DEC-20261219-49） | B |
| `MetadataRepo` W5 检索辅助端口（内部） | `chunk_get_many(kb_id, ids) -> DocumentChunk[]`（默认逐条；Sqlite 单 SQL IN）与 `has_image_chunks(kb_id) -> bool`（默认 true；Sqlite 走 `chunk_type` 索引）：供检索热路径批量读块与无图片块的库跳过 CLIP 查询（DEC-20261226-63，无 wire 变化） | B |
| `TextPreview`（内部） | `{content: string, size: u64, truncated: bool}`：`fs_read_text` 的内置查看器内容；UTF-8 有损解码、超 `max_bytes` 截断（0.1.4，DEC-20261219-42） | C |
| `VectorCfg`（内部） | `{collection, dim, distance:"cosine", on_disk: true}` | B |
| `VectorQuery` / `Bm25Query`（内部） | `{query_or_vector, top_k, filters}`（前者为向量，后者为查询串） | B |
| `ScoredChunk`（内部） | `{chunk_id, score, retriever}`（**不含预览文本**，见 `interface-contracts.md` §3.7） | B |
| `PathUpdate`（内部） | `{chunk_id, rel_path, content}`：移动时批量交给 `IndexService::update_path`（Tantivy 无 update，需 delete+add；F5） | B |
| `LlmProbeResult` | `{ok, model?, latency_ms, error?}` | B |
| `ParserHealth` | `{ok, protocol_version, mineru_version, inflight, supported_formats[], uptime_ms?}`（无 `visited`；C-2） | C |
| `IndexHealth` | `{qdrant_ok, tantivy_ok, collections, error?}` | B |
| `HashRecord`（内部） | `{kb_id, rel_path, file_id, content_hash, size, mtime, hashed_at}` | A |
| `KbMetaRow`（内部） | `kb_meta` 表的一行（DB 映射，不直接暴露给 UI） | A |
| `MergeOpRow`（内部） | `merge_op` 表的一行：`{op_id, source_kb_id, target_kb_id, target_rel_dir, mode, conflict, status, entry_count, done_count, error, created_at, finished_at}` | A |
| `RebuildStateRow`（内部） | `rebuild_state` 表的一行：`{kb_id, op_id, reason, step, done, total, started_at, updated_at}` | A |
| `RepoTx`（内部） | 不透明事务句柄，仅 `MetadataRepo::tx` 内可见 | A |
| `AppInfo` | `{version, contract_version, schema_version, platform, parser_protocol_version}` | A |

### 2.17 `AppError`（统一错误载荷）

| 字段 | 类型 | 必填 | 说明 |
|---|---|---|---|
| `code` | `ErrorCode`（字符串枚举） | ✔ | 见 `interface-contracts.md` §2 的 30 个码；未知码按 `INTERNAL` 处理 |
| `message` | string | ✔ | 开发者可读；**不得**含文件正文/密钥/绝对路径 |
| `details` | map<string,any>\|null | ✔ | 结构化上下文（`kb_id`/`rel_path`/`op_id` 等） |
| `retryable` | bool | ✔ | 前端据此决定是否显示“重试” |
| `correlation_id` | string(UUIDv7) | ✔ | 与日志关联 |
| `user_message_key` | string | ✔ | i18n key（如 `error.kb.busy`），前端优先展示 |

---

## 3. 索引契约

### 3.1 Qdrant（B）

| 项 | 约定 |
|---|---|
| 进程 | 单进程，`127.0.0.1:<端口>`；数据目录 `<app_data>/qdrant/storage`（DEC-20261026-06）；启动参数、端口回退、单实例、健康/重启、关闭、数据目录迁移见 §3.1.1 |
| collection | `kb_<kb_id 去掉连字符>`（例 `kb_0199a1f011117c3a...`）；**每库一个** |
| vector | 命名向量 `content`（文本块；`size = KbSettings.embedding.dim`，当前 768）与 `image`（图片块；`size = 512`，多语种 CLIP）；`distance = Cosine`；`on_disk = true`（W4-B2，DEC-20261221-53） |
| point id | `chunk_id`（UUID 字符串） |
| HNSW | `m=16, ef_construct=100`；查询 `hnsw_ef=64`；可按 P-01 调优但需记录 |
| 写入 | 批量 `upsert`，批大小 64；`wait=true`（保证读己写） |

### 3.1.1 Qdrant 进程契约（A 起草、B 审核；PX-01）

> `crates/index` 独占进程生命周期与连接串；其他 crate 不得 spawn 或连接（BAN-04）。
> A 只负责把二进制打进安装包并确定安装布局，不参与连接管理。

**二进制与配置**

| 项 | 约定 |
|---|---|
| 位置 | `<app_data>/qdrant/bin/qdrant(.exe)`，随应用安装包分发 |
| 配置 | 每次启动覆盖写 `<app_data>/qdrant/config/config.yaml`（生成物，禁止手改） |
| 关键项 | `storage.storage_path`、`service.host=127.0.0.1`、`service.http_port`、`telemetry_disabled=true`、`log_level=WARN` |
| 协议 | 只用 HTTP REST（不启用 gRPC）；不设 API key，但**必须**绑定回环地址，禁止 0.0.0.0（NFR-10） |

**端口选择与回退**

1. 首选 6333。
2. 被占用 → 顺序尝试 6333..6342。
3. 仍失败 → 由系统分配空闲端口（bind 0 取端口后立即释放，再交给 Qdrant）。
4. 选定端口写入 `<app_data>/qdrant/runtime.json`：`{port, pid, version, started_at, storage_path}`；进程正常退出时删除。
   `runtime.json` 是**唯一**运行期端口来源：端口不得写入 `files/`、事件载荷或日志正文（BAN-16）。

**单实例**

- 启动前对 `<app_data>/qdrant/lock` 取排他文件锁。
- 取不到锁 → 读 `runtime.json` 并探活 `/readyz`：
  - 成功：复用已有进程（另一个窗口或上次未退干净），**不启动第二个**；
  - 失败：等 5 秒重试一次；仍失败 → `INDEX_UNAVAILABLE`，错误 `details` 只带 `pid`/`port`，提示用户结束残留进程。
- 残留锁判定：进程不存在（pid 不在 / 锁可获取）即视为残留，接管并覆盖 `runtime.json`。
- **永不**让两个 Qdrant 指向同一 `storage`：Qdrant 自身也会因目录锁失败，但必须先判断，避免把“占用中”误报成数据损坏。

**就绪与健康**

| 项 | 约定 |
|---|---|
| 就绪探针 | `GET /readyz`，间隔 200ms，超时 30s（首次启动含目录初始化）；超时则杀进程并报 `INDEX_UNAVAILABLE` |
| 运行期健康 | 每 10s `GET /healthz`；连续 3 次失败进入重启流程，并把该库 `index_status` 置 `stale`（§5.2） |
| 对外表达 | 通过 `index://status` 事件 `state=stale\|indexing\|idle`，载荷不含端口（§5 规则 2） |

**重启与退避**

- 触发：进程退出、探活连续失败、单请求连续超时 3 次。
- 退避：1s → 2s → 4s，**5 分钟窗口内最多 3 次**；仍失败 → `INDEX_UNAVAILABLE`，停止自动重启，等下一次显式操作或 10 分钟冷却后重置计数。
- 重启期间进行中的索引写入按批失败，任务置 `partial_failed`；已成功批次**不重放**（`chunk_id` 幂等键保证重放安全）。

**关闭**

- 应用退出：先停止新请求并 flush 在途批次，再发 SIGTERM（Windows 用 `taskkill /PID <pid>`，**不带** /F），等待最长 10s 落盘；超时才强杀。
- 空闲回收：无在途请求且无打开的知识库超过 30 分钟 → 优雅关闭；下次需要时冷启动，UI 通过 `index://status` 的 `stale → indexing` 感知恢复。

**数据目录迁移**

- `storage_root`（知识库根，`AppSettings.storage`）变更**不影响** Qdrant 数据目录：`<app_data>/qdrant/storage` 始终跟随应用数据目录。
- 仅“应用数据目录整体搬迁”或“目录布局升级”需要迁移，步骤固定：
  1. 关闭进程，确认 `runtime.json` 已删除、`lock` 可获取；
  2. 复制/移动到新目录（同盘用原子 rename，跨盘用“复制→校验→删旧”）；
  3. 启动新目录并 probe `/collections`，逐 collection 校验 `points_count`；
  4. 旧目录保留为 `storage.bak.<yyyymmdd>`，7 天后清理；
  5. 任一步失败 → 回滚到旧目录并返回 `IO_ERROR`（不得留下半迁移目录被当作文档使用）。
- 迁移**不**改变 payload 结构；需要重建索引时走 `RebuildPlan`（DEC-20261026-05）。

**版本升级**

| 升级类型 | 动作 |
|---|---|
| storage 格式兼容（通常 MINOR/PATCH） | 直接启动，启动后 probe `/collections` 校验数量 |
| 格式不兼容 / MAJOR | 旧版本逐 collection 导出快照 → 新版本空目录 → 恢复快照 → 校验 `points_count` → 更新 `runtime.json.version` |
| 失败 | 恢复旧二进制与旧目录，返回 `INDEX_UNAVAILABLE`，`index_status=stale` |

**不支持降级**：Qdrant 不保证向下兼容；安装包回滚需连同 `storage` 快照一起回滚（由 A 的打包流程负责）。

**失败语义**

| 场景 | code | retryable | 附加行为 |
|---|---|---|---|
| 二进制缺失/不可执行 | `INDEX_UNAVAILABLE` | true | 提示“安装不完整”，不重试 |
| 端口全被占用 | `INDEX_UNAVAILABLE` | true | `details` 记录尝试范围 |
| 就绪超时 | `INDEX_UNAVAILABLE` | true | 杀进程，保留脱敏日志片段 |
| `storage` 不可写 | `IO_ERROR` | true | 不启动进程 |
| collection/payload 与元数据不一致 | `INDEX_VERSION_MISMATCH` | false | 提示重建索引 |

**禁止**

- A/C/前端直接连接 Qdrant 或读写其数据文件（BAN-02/BAN-04）。
- 端口、数据目录进 `files/`、事件载荷、日志正文（BAN-16）。
- 两个 PerKnowBase 实例共用同一 `<app_data>`（Tauri 单实例 + `lock` 双保险）。
- 在 `crates/index` 之外 spawn `qdrant`。

**payload**（字段名即契约；新增需 MINOR）：

| 字段 | 类型 | 索引 | 说明 |
|---|---|---|---|
| `kb_id` | keyword | ✔ | 冗余便于校验与【扩展】跨库 |
| `file_id` | keyword | ✔ | |
| `chunk_id` | keyword | — | 与 point id 一致 |
| `rel_path` | keyword | ✔ | 移动时只改此字段 |
| `file_type` | keyword | ✔ | `FileKind` 小写 |
| `chunk_type` | keyword | ✔ | |
| `source_location` | json→string | — | 序列化后的 `SourceLocation` |
| `content_hash` | keyword | — | 复用判定 |
| `model_id` | keyword | ✔ | 换模型时用于校验 |
| `seq` | integer | — | 文件内序号 |
| `created_at` | integer(epoch ms) | — | |

**禁止**把 `content` 全文放进 payload（体积与一致性风险）；预览从元数据库取。

### 3.2 Tantivy（B）

| 项 | 约定 |
|---|---|
| 位置 | `<app_data>/tantivy/<kb_id>/`；每库一套 |
| schema | 见下表；`kb_id` 保留（为【扩展】跨库合并预留） |
| 分词 | `content` 使用 `jieba` 中文分词；W1 为**硬依赖**（无 jieba 不启动索引），降级 `default`+ngram 分支 W2 补（DEC-20261208-32）；`rel_path` 用 `raw` |
| BM25 | `k1=1.2, b=0.75` |
| commit | 每批 upsert 后 `commit()`；`reader.reload()` 保证可见 |

| 字段 | 类型 | 选项 |
|---|---|---|
| `chunk_id` | STRING | STORED, RAW/STRING |
| `kb_id` | STRING | STORED |
| `file_id` | STRING | STORED |
| `content` | TEXT | STORED, `jieba` |
| `rel_path` | STRING | STORED |
| `file_type` | STRING | STORED |
| `source_location` | STRING | STORED（JSON 串） |
| `seq` | u64 | STORED, FAST |

**语料铁律**：`content` 必须来自 `chunk.content`（元数据库已分块内容），**禁止**取解析原始产物或原文文件（立项报告 2.4 / 禁令 BAN-07）。

---

## 4. SQLite 表结构

> 每库一个 `kb.sqlite3`（`PRAGMA journal_mode=WAL; foreign_keys=ON; busy_timeout=5000`）；应用级一个 `app.sqlite3`。
> 所有表：`created_at`/`updated_at` 为 epoch 毫秒 `INTEGER NOT NULL`（除注明）。JSON 列以 `TEXT` 存，写入前必须通过 schema 校验。

### 4.1 应用级 `app.sqlite3`

**`app_settings`**

| 列 | 类型 | 约束 |
|---|---|---|
| `id` | INTEGER | PK, `CHECK (id = 1)` |
| `json` | TEXT | NOT NULL，`AppSettings` |
| `updated_at` | INTEGER | NOT NULL |

**`kb_registry`**

| 列 | 类型 | 约束 |
|---|---|---|
| `kb_id` | TEXT | PK |
| `name` | TEXT | NOT NULL |
| `root_dir` | TEXT | NOT NULL, UNIQUE |
| `status` | TEXT | NOT NULL（`KbStatus`） |
| `app_version` / `schema_version` / `contract_version` | TEXT/INTEGER/TEXT | NOT NULL |
| `created_at` / `last_opened_at` | INTEGER | NOT NULL / NULL |
| `stats_files` / `stats_chunks` / `size_bytes` | INTEGER | NOT NULL DEFAULT 0 |

**`app_schema_migrations`**：`version INTEGER PK, applied_at INTEGER NOT NULL, checksum TEXT NOT NULL`。

### 4.2 知识库库 `kb.sqlite3`

**`kb_meta`**（单行）

| 列 | 类型 | 约束 |
|---|---|---|
| `kb_id` | TEXT | PK |
| `name` | TEXT | NOT NULL |
| `root_dir` | TEXT | NOT NULL |
| `status` | TEXT | NOT NULL |
| `created_at` / `updated_at` | INTEGER | NOT NULL |
| `schema_version` | INTEGER | NOT NULL |
| `contract_version` | TEXT | NOT NULL |
| `app_version` | TEXT | NOT NULL |
| `index_version` | INTEGER | NOT NULL DEFAULT 0 |
| `vector_model` | TEXT | NOT NULL |
| `vector_dim` | INTEGER | NOT NULL |
| `settings_snapshot` | TEXT | NOT NULL（`KbSettings` JSON） |
| `stats_files` / `stats_chunks` / `stats_vectors` / `stats_failed` | INTEGER | NOT NULL DEFAULT 0 |

**`file_node`**

| 列 | 类型 | 约束 |
|---|---|---|
| `file_id` | TEXT | PK |
| `kb_id` | TEXT | NOT NULL |
| `parent_id` | TEXT | NULL, FK→`file_node.file_id` ON DELETE CASCADE |
| `rel_path` | TEXT | NOT NULL |
| `name` | TEXT | NOT NULL |
| `kind` | TEXT | NOT NULL（`FileKind`） |
| `is_dir` | INTEGER | NOT NULL DEFAULT 0（0.1.3 / migration 0002） |
| `ext` | TEXT | NULL |
| `size` | INTEGER | NOT NULL DEFAULT 0 |
| `mtime` | INTEGER | NOT NULL |
| `content_hash` | TEXT | NULL |
| `parse_status` | TEXT | NOT NULL DEFAULT `pending` |
| `index_status` | TEXT | NOT NULL DEFAULT `pending` |
| `error_code` | TEXT | NULL |
| `error_message` | TEXT | NULL |
| `metadata` | TEXT | NULL |
| `created_at` / `updated_at` | INTEGER | NOT NULL |

唯一/索引：`UNIQUE(kb_id, rel_path)`；`INDEX(kb_id, parent_id)`；`INDEX(kb_id, kind)`；`INDEX(kb_id, content_hash)`；`INDEX(kb_id, parse_status)`；`INDEX(kb_id, index_status)`。

> `is_dir`（0.1.3，migration `0002_file_is_dir.sql`）：目录节点显式置 1；migration 会把旧库中符合 W2 目录约定的行回填为 1。`file_children` 按 `is_dir DESC, rel_path` 排序（DEC-20261206-31）。

**`file_hash`**（文件级哈希，独立表——立项报告 2.4）

| 列 | 类型 | 约束 |
|---|---|---|
| `file_id` | TEXT | PK, FK→`file_node` ON DELETE CASCADE |
| `kb_id` | TEXT | NOT NULL |
| `rel_path` | TEXT | NOT NULL |
| `content_hash` | TEXT | NOT NULL |
| `algorithm` | TEXT | NOT NULL DEFAULT `sha256` |
| `size` | INTEGER | NOT NULL |
| `mtime` | INTEGER | NOT NULL |
| `hashed_at` | INTEGER | NOT NULL |

唯一/索引：`UNIQUE(kb_id, rel_path)`；`INDEX(kb_id, content_hash)`。

**`chunk`**（块内容与块哈希**同表**——立项报告 2.4，禁止拆出 `chunk_hash` 表，DEC-20261026-09）

| 列 | 类型 | 约束 |
|---|---|---|
| `chunk_id` | TEXT | PK |
| `kb_id` | TEXT | NOT NULL |
| `file_id` | TEXT | NOT NULL, FK→`file_node` ON DELETE CASCADE |
| `seq` | INTEGER | NOT NULL |
| `content` | TEXT | NOT NULL |
| `content_hash` | TEXT | NOT NULL |
| `source_location` | TEXT | NOT NULL（JSON） |
| `chunk_type` | TEXT | NOT NULL |
| `parent_id` | TEXT | NULL, FK→`chunk.chunk_id` |
| `token_count` | INTEGER | NULL |
| `metadata` | TEXT | NULL |
| `created_at` | INTEGER | NOT NULL |

唯一/索引：`UNIQUE(kb_id, file_id, seq)`；`INDEX(kb_id, file_id)`；`INDEX(kb_id, content_hash)`；`INDEX(kb_id, chunk_type)`。

**`settings`**（库级设置，单行）

| 列 | 类型 | 约束 |
|---|---|---|
| `kb_id` | TEXT | PK |
| `json` | TEXT | NOT NULL（`KbSettings`） |
| `updated_at` | INTEGER | NOT NULL |

**`sync_task`**

| 列 | 类型 | 约束 |
|---|---|---|
| `task_id` | TEXT | PK |
| `kb_id` | TEXT | NOT NULL |
| `status` | TEXT | NOT NULL（`SyncTaskStatus`） |
| `trigger` | TEXT | NOT NULL（`manual/watch/active`） |
| `scope` | TEXT | NOT NULL（JSON） |
| `total` / `done` / `failed` | INTEGER | NOT NULL DEFAULT 0 |
| `errors` | TEXT | NULL（JSON 数组，≤100 条） |
| `created_at` | INTEGER | NOT NULL |
| `started_at` / `finished_at` | INTEGER | NULL |

索引：`INDEX(kb_id, created_at DESC)`；`INDEX(status)`。

**`history`**

| 列 | 类型 | 约束 |
|---|---|---|
| `history_id` | TEXT | PK |
| `kb_id` | TEXT | NOT NULL |
| `query` | TEXT | NOT NULL |
| `mode` | TEXT | NOT NULL（`SearchMode`） |
| `hybrid` | TEXT | NOT NULL（JSON） |
| `top_k` | INTEGER | NOT NULL |
| `result_summary` | TEXT | NOT NULL |
| `hit_count` | INTEGER | NOT NULL |
| `degraded` | INTEGER | NOT NULL DEFAULT 0 |
| `created_at` | INTEGER | NOT NULL |
| `summary_json` | TEXT | NULL（migration 0003；`SummaryResponse` JSON 快照） |
| `prompt_json` | TEXT | NULL（migration 0003；`PromptPackage` JSON 快照） |

索引：`INDEX(kb_id, created_at DESC)`；`INDEX(kb_id, mode)`。

> `0003_history_snapshots.sql`（`SCHEMA_VERSION` 2→3，contract 0.1.7）：新增 `summary_json`/`prompt_json` 可空列，旧记录保持 NULL；同时把旧版 DOCX `file_node` 标记为 `parse_status=pending`、`index_status=stale`，由 `native-2` 重解析后以页级定位替换旧逻辑行号（无需重建其他格式）。

**`history_hit`**（软引用轻量快照）

| 列 | 类型 | 约束 |
|---|---|---|
| `history_id` | TEXT | PK(复合1), FK→`history` ON DELETE CASCADE |
| `rank` | INTEGER | PK(复合2) |
| `chunk_id` / `file_id` | TEXT | NOT NULL |
| `rel_path` | TEXT | NOT NULL |
| `file_type` | TEXT | NOT NULL |
| `source_location` | TEXT | NOT NULL（JSON） |
| `preview` | TEXT | NOT NULL |
| `score` | REAL | NOT NULL |
| `alive` | INTEGER | NOT NULL DEFAULT 1 |

**`merge_op`**（一次融合操作的整体状态；条目级明细在 `merge_journal`）

| 列 | 类型 | 约束 |
|---|---|---|
| `op_id` | TEXT | PK |
| `source_kb_id` / `target_kb_id` | TEXT | NOT NULL |
| `target_rel_dir` | TEXT | NOT NULL |
| `mode` | TEXT | NOT NULL（`copy`/`move`） |
| `conflict` | TEXT | NOT NULL（`skip`/`overwrite`/`rename`） |
| `status` | TEXT | NOT NULL（`MergeJournalStatus`） |
| `entry_count` / `done_count` | INTEGER | NOT NULL DEFAULT 0 |
| `error` | TEXT | NULL（JSON） |
| `created_at` / `finished_at` | INTEGER | NOT NULL / NULL |

**`merge_journal`**

| 列 | 类型 | 约束 |
|---|---|---|
| `entry_id` | TEXT | PK |
| `op_id` | TEXT | NOT NULL, FK→`merge_op.op_id` ON DELETE CASCADE |
| `seq` | INTEGER | NOT NULL |
| `kb_id_src` / `kb_id_dst` | TEXT | NOT NULL |
| `action` | TEXT | NOT NULL |
| `source_path` / `target_path` | TEXT | NULL |
| `status` | TEXT | NOT NULL（**条目级** `MergeJournalEntryStatus`：`planned`/`done`/`rolled_back`；整体状态在 `merge_op.status`） |
| `created_at` | INTEGER | NOT NULL |

索引：`UNIQUE(op_id, seq)`。

**`rebuild_state`**

| 列 | 类型 | 约束 |
|---|---|---|
| `kb_id` | TEXT | PK |
| `op_id` | TEXT | NOT NULL |
| `reason` | TEXT | NOT NULL |
| `step` | TEXT | NOT NULL |
| `done` / `total` | INTEGER | NOT NULL DEFAULT 0 |
| `started_at` / `updated_at` | INTEGER | NOT NULL |

**`schema_migrations`**：`version INTEGER PK, applied_at INTEGER NOT NULL, checksum TEXT NOT NULL`。

### 4.3 一致性与事务规则

1. **单文件重解析**：`BEGIN` → 删旧 `chunk` → 插新 `chunk` → 更新 `file_hash`、`file_node.parse_status`、`file_node.index_status=indexing` → `COMMIT` → 索引 upsert → 更新 `index_status=indexed`（独立语句）。
2. **索引与元数据是最终一致**：检索时若 `chunk_id` 在元数据缺失 → 丢弃该命中（不报错）；若元数据有而索引缺失 → 由对账修复。**元数据库是权威，索引是派生物。**
3. **文件移动**：单事务更新 `file_node.rel_path/parent_id` + `chunk` 无需改（chunk 不含 rel_path）+ `file_hash.rel_path` → 再更新 Qdrant payload 与 Tantivy 存储字段；不重新解析、不重新嵌入。
4. **删除**：先删索引 → 再事务删 `file_node`（级联 `file_hash`/`chunk`）；软删除目录走 `trash` 暂存 24h 后清理（可配置，Phase-2）。
5. **计数**：`kb_meta.stats_*` 作为缓存值，允许最终一致；UI 以 `kb_list` 为准并在 `kb://changed` 后刷新。
6. **迁移**：只追加，不改已合入脚本；`checksum` 不符拒绝打开（`KB_CORRUPTED`）。

### 4.4 版本与迁移策略

| 版本 | 归属 | 规则 |
|---|---|---|
| `contract_version` | 契约 | 见 `contracts/README.md` §2 |
| `schema_version`（库） | A | 从 1 递增；应用只升不降；库版本 > 应用支持 → `KB_SCHEMA_TOO_NEW` |
| `index_version` | B | 每次“全库重建/索引恢复/融合”递增；检索结果携带；与 `kb_meta` 不一致 → 提示重建 |
| `format_version`（导出包） | A | 包格式，与 `schema_version` 同步递增 |

**触发重建的变更**（必须 `requires_rebuild=true`）：`chunk.strategy`、`chunk.max_chars`、`chunk.overlap_chars`、`embedding.model_id`、`embedding.dim`、`parse.mineru_mode`、向量引擎/分词器升级。

**不触发重建**：`display.*`、`search.*`、`watch.*`、`storage_root`（仅新建库生效）、`llm.*`、`history_limit`。

---

## 5. 枚举与状态机

### 5.1 `KbStatus`

`creating` → `ready` ⇄ `busy` → `ready`；`ready` → `missing`（目录被移走/删除）；`ready` → `corrupted`（迁移/校验失败）。
不变量：`busy` 时拒绝 `kb_merge/kb_rebuild/kb_delete/fs_refresh`（`KB_BUSY`）。

### 5.2 文件状态

`ParseStatus`：`pending → parsing → parsed | failed | unsupported`；目录恒 `skipped`；内容未变（hash 相同）从 `pending` 直接 `parsed`。

`IndexStatus`：`pending → indexing → indexed | stale | failed`；`indexed` 在路径/元数据变更后仍为 `indexed`（payload 已同步）；索引不可用时全局置 `stale`。

`FileKind`：`text | markdown | pdf | docx | html | csv | xlsx | json | notebook | code | image | other`。

| 扩展名 | kind | 解析路径 |
|---|---|---|
| .txt/.log | text | native 直读 |
| .md/.markdown | markdown | native（保留标题层级） |
| .pdf | pdf | native（pypdf 文本层逐页抽取；`page_range` 可选；扫描件无文本 → `EMPTY_TEXT`；MinerU 留作后续可选增强，DEC-20261221-56） |
| .docx | docx | native（python-docx；标题/段落/列表/表格/内嵌图；按显式分页符/lastRenderedPageBreak 近似 `SourceLocation.pdf(page)` 定位，不接受行号定位，DEC-20261221-56/58） |
| .html/.htm | html | native（stdlib html.parser 抽正文；源码真实行号，DEC-20261221-56） |
| .csv | csv | native 表格读取 → `table` 块（`sheet` 为文件名，DEC-20261221-56） |
| .xlsx | xlsx | native（openpyxl 按 sheet 拆分 → `table` 块，`sheet` 必填）；`.xls` 尽力支持（打不开 → `PARSE_FAILED`），不计入验收（DEC-20261221-56） |
| .json | json | native |
| .ipynb | notebook | native：code cells + markdown cells 分别解析（立项报告 2.4） |
| .c/.cpp/.rs/.py/.js/.ts/... | code | native，AST 感知分块 |
| .jpg/.jpeg/.png | image | native：单 `IMAGE` 块直接嵌入 CLIP 视觉塔（不解析文本；OCR 为【扩展】，DEC-20261221-53/56） |
| 其他 | other | 标记 `unsupported`，UI 提示 |

### 5.3 检索枚举

`SearchMode`：`minimal | summary | test`（命令与 mode 必须一致）。
`SearchScope`：`local | global`（`global` 为【扩展】预留，本期返回 `SEARCH_INVALID_REQUEST`）。
`HybridKind`：`bm25_only | vector_only | hybrid`。
`ChunkType`：`text | heading | table | code | image`。
`Retriever`：`bm25 | vector | rrf`。

### 5.4 同步枚举

`SyncEventKind`：`create | modify | delete | move`；`SyncSource`：`active | passive`。
`SyncScope`：`{"kind":"all"}` 或 `{"kind":"paths","rel_paths":["a/b.md"]}`。
`SyncActionKind`：`parse | chunk | embed | index_upsert | index_delete | index_path_update | meta_update | meta_delete`。

| 事件 | 动作序列 | 备注 |
|---|---|---|
| `create` | parse → chunk → embed → index_upsert → meta_update | hash 已存在可复用嵌入 |
| `modify` | parse → chunk → embed → index_upsert（先删旧 point）→ meta_update | 块级 hash 相同时跳过嵌入 |
| `delete` | index_delete → meta_delete | 目录删除递归 |
| `move` | meta_update（rel_path）→ index_path_update | **不解析、不嵌入**（立项报告 2.4） |

`SyncTaskStatus`：`queued → running → succeeded | partial_failed | failed | cancelled`。
不变量：同库同时最多 1 个 `running` 任务（`SYNC_IN_PROGRESS`）；`partial_failed` 必须带 `errors[]`。

### 5.5 融合 / 长任务枚举

`MergeMode`：`copy | move`（`move` 成功后删除源库）。
`MergeJournalStatus`：`planned → copying → meta_updating → indexing → committed`；异常 → `rolling_back → rolled_back | failed`。
`OpKind`：`kb_create | kb_import | kb_export | kb_merge | kb_delete | kb_rebuild | fs_refresh`。
`OpStatus`：`running → succeeded | partial_failed | failed | cancelled`。
`RebuildReason`：`chunk_strategy | embedding_model | parse_mode | index_corrupt | manual`。
`KbChangeKind`（`kb://changed.what`）：`meta | settings | files | index`。

### 5.6 LLM 枚举

`LlmProvider`：`openai_compat | ollama | llama_cpp | custom`。
`FinishReason`：`stop | length | content_filter | error`。

---

## 6. 导出包布局

```
<name>-<kb_id>-<app_version>.zip
├─ manifest.json
├─ checksums.sha256              # "<sha256>  <相对路径>"
├─ kb/
│  ├─ kb.sqlite3                 # 导出前 checkpoint WAL
│  ├─ files/                     # 完整副本（含 mtime 元数据）
│  ├─ cache/                     # 可选：includes_cache=true 时
│  └─ index/
│     ├─ qdrant.snapshot         # collection 快照
│     └─ tantivy/                # 全文索引目录
```

导出要求：

1. 导出期间对 KB 持写锁（`busy`），UI 显示进度；导出中禁止 `fs_*` 写操作。
2. `files` 的 `content_hash` 必须与 `file_hash` 表一致，否则中止（数据已损坏）。
3. `includes_cache` 默认 `false`；`true` 时 `cache/` 参与 `checksums.sha256`。
4. 导入失败不得污染已有库：全部在 `.import-tmp` 内完成校验。
5. `kb/index/**` 由 `IndexService::snapshot/restore` 产出/恢复（W4-B1/DEC-20261221-52）：`tantivy/` 为该库全文索引文件，`qdrant.snapshot` 为 collection 快照（BM25-only 时省略）；导入到新 `kb_id` 时索引层负责 rekey `kb_id`。

---

## 7. 解析缓存布局（C）

> 缓存跟随知识库，不跟随应用：`initialize.cache_root` 只作模型/临时文件根，**不是**解析缓存根（C-5）。

```
<kb_root>/cache/<file_id>/<parser_version>-<options_hash>/<content_hash>/
├─ parsed.json        # ParsedDocument 序列化（不含绝对路径）
├─ blocks.jsonl       # 可选：大文档分块流
├─ assets/            # 抽取的图片/表格截图（可被 chunk 引用，基准为本目录）
└─ meta.json          # {parser, version, mode, created_at, source_hash}
```

规则：

1. 缓存键 = `(file_id, parser_version, parse_options_hash, content_hash)`，与上述目录层级**一一对应**；任一变化即未命中。
2. 缓存只增不改，删除文件时级联清理；可安全删除（等价首次解析）。
3. `parsed.json` 内只用 `rel_path`；导出时按 `ExportRequest.include_cache` 决定是否打包。
4. 抽取图 `assets/` 的引用基准是本缓存目录（见 §2.3 情形②），**不得**写入 `files/`。

---

## 8. 数据边界

1. 日志/事件/错误不得含文件正文；`preview` 只出现在显式响应中。
2. 发往 LLM 的内容仅限：`query` + 检索到的 `context_blocks` + 指令；禁止绝对路径、目录结构、密钥。
3. 密钥不明文入 SQLite：用系统凭据库，不可用时 AES-GCM + 0600 主密钥文件。
4. 删除知识库 = 删 `root_dir` + Qdrant collection + Tantivy 目录 + 注册表行，要么全成功要么全失败（失败保留注册表并提供“清理残留”）。
