# 接口契约（interface-contracts）

> 版本：`contract_version = 0.1.7`　|　状态：**已冻结（2026-12-25，历史完整快照增量）**　|　owner：A（sidecar 段 C，检索/索引段 B）
> 本文件规定：模块间 Rust 接口、前端↔后端命令与事件、Rust↔Python sidecar 协议、错误码与关键时序。
> 字段级定义在 `data-model.md`；分层与禁令在 `architecture-boundaries.md`。**本文件与 `data-model.md` 冲突时，以 `data-model.md` 的字段定义为准，并立即提 PR 修正本文件。**

---

## 1. 通用约定

1. **异步模型**：所有 service trait 方法为 `async`、`Send + Sync`；不得内部阻塞超过 50ms（阻塞操作走 `spawn_blocking`）。禁止在 trait 方法内开线程池等待（并发由 shell/编排层控制）。
2. **取消**：长任务通过 `CancellationToken` 传入；`search_*`、`sync_*`、`kb_import/export/merge` 必须支持取消；取消后资源必须释放、不留半成品（见 §7 时序）。
3. **长任务一律异步化**：`kb_create/kb_import/kb_export/kb_merge/kb_delete/kb_rebuild/kb_switch` 返回 `OperationHandle`，进度走事件；**禁止在 command 内同步等待解析/索引完成**（1 万文件会超时）。
4. **幂等**：`fs_add_files`、`fs_move`、`sync_trigger`、`index_upsert`、`kb_import` 按 `(kb_id, rel_path, content_hash)` 幂等；重放不得产生重复行或重复向量。
5. **错误**：统一 `AppError`（§2）。**禁止** `unwrap`/`expect` 穿透到 command 边界；**禁止**把第三方错误字符串直接作为 `code`。
6. **排序与分页**：`hits` 按 `rank` 升序；`history_list` 按 `created_at` 降序；目录在前、名称本地化排序。列表必须分页（`limit <= 200`），单目录 >5000 项返回 `has_more`。
7. **日志与关联**：每次 command 生成 `correlation_id`，贯穿 Rust/sidecar 日志与 `error://toast`；日志不含正文与密钥。
8. **DTO 校验**：命令入参用独立 DTO（`deny_unknown_fields`），不得直接收领域对象。
9. **禁止跨层调用**：command 层只能调应用服务 trait，不得直接碰 `index`/`pipeline`/Qdrant/SQLite。

---

## 2. 错误契约

```json
{ "code": "KB_NOT_FOUND", "message": "知识库不存在或已被移动",
  "details": {"kb_id": "0199..."}, "retryable": false,
  "correlation_id": "0199a1f0-...", "user_message_key": "error.kb.not_found" }
```

| code | 触发条件 | retryable | user_message_key |
|---|---|---|---|
| `KB_NOT_FOUND` | kb_id 不在注册表或目录缺失 | false | `error.kb.not_found` |
| `KB_ALREADY_OPEN` | 重复打开同一 KB | false | `error.kb.already_open` |
| `KB_BUSY` | 同一 KB 有排他操作（融合/重构/导入）进行中 | true | `error.kb.busy` |
| `KB_CORRUPTED` | `kb.sqlite3` 校验/迁移失败 | false | `error.kb.corrupted` |
| `KB_SCHEMA_TOO_NEW` | 库 `schema_version` > 应用支持版本 | false | `error.kb.schema_too_new` |
| `PATH_NOT_FOUND` | 相对/绝对路径不存在 | false | `error.fs.path_not_found` |
| `PATH_OUTSIDE_KB` | 解析后的路径逃逸出 KB 根（含 `..`、符号链接） | false | `error.fs.path_outside` |
| `PATH_CONFLICT` | 移动/添加目标已存在 | false | `error.fs.conflict` |
| `FILE_LOCKED` | 文件被其他进程占用 | true | `error.fs.locked` |
| `PARSE_FAILED` | 单个文件解析失败（不中断批次） | true | `error.parse.failed` |
| `PARSE_UNSUPPORTED` | 格式不在支持矩阵 | false | `error.parse.unsupported` |
| `PARSER_UNAVAILABLE` | sidecar 启动失败或崩溃重启耗尽 | true | `error.parse.unavailable` |
| `EMBED_FAILED` | ONNX 推理失败 | true | `error.embed.failed` |
| `MODEL_NOT_READY` | 模型文件缺失/未下载 | false | `error.embed.model_missing` |
| `INDEX_UNAVAILABLE` | Qdrant 未就绪/连接失败 | true | `error.index.unavailable` |
| `INDEX_VERSION_MISMATCH` | 索引版本与元数据不一致，需重建 | false | `error.index.rebuild_required` |
| `SEARCH_INVALID_REQUEST` | 参数非法（top_k 越界、mode/hybrid 组合非法） | false | `error.search.invalid` |
| `SEARCH_CANCELLED` | 调用取消 | false | `error.search.cancelled` |
| `LLM_NOT_CONFIGURED` | 未配置 API，且模式需 LLM | false | `error.llm.not_configured` |
| `LLM_AUTH_FAILED` | 401/403 | false | `error.llm.auth` |
| `LLM_RATE_LIMITED` | 429 | true | `error.llm.rate_limited` |
| `LLM_TIMEOUT` | 超时/网络失败 | true | `error.llm.timeout` |
| `LLM_RESPONSE_INVALID` | 响应不可解析或引用越界 | true | `error.llm.invalid` |
| `SETTINGS_INVALID` | JSON 导入校验失败/密钥缺失 | false | `error.settings.invalid` |
| `EXPORT_INVALID` | manifest/校验和不符 | false | `error.export.invalid` |
| `EXPORT_VERSION_UNSUPPORTED` | 包 `contract_version`/`schema_version` 过高 | false | `error.export.version` |
| `SYNC_IN_PROGRESS` | 同 KB 同步任务已运行 | true | `error.sync.in_progress` |
| `CANCELLED` | 通用取消 | false | `error.cancelled` |
| `IO_ERROR` | 其他文件系统错误 | true | `error.io` |
| `INTERNAL` | 未分类缺陷 | false | `error.internal` |

**聚合规则**：批处理（导入、同步、解析）不因单文件失败而整体失败；失败计入 `warnings[]`/`errors[]` 并让任务状态为 `partial_failed`。只有致命错误才 `failed`。

---

## 3. Rust 服务接口契约

> 签名是规范；`Result<T> = std::result::Result<T, AppError>`。所有 trait 由应用服务层持有，实现放在各自 crate。

### 3.0 方法语义约定（所有 trait 共通）

> 本节是方法注释的公共前提；方法注释只写**该方法特有**的语义。

1. **读方法无副作用**：不改库、不改文件、不发事件；可并发调用。
2. **写方法先校验后写**：一次调用要么在单事务内完成，要么不留下部分持久化状态；事件在成功后发布。
3. **错误只用 `§2` 的错误码**；本文件未列的错误条件按最接近的码处理，并在实现 PR 中补充说明。
4. **并发**：同一 KB 的写操作串行（由服务层锁保证）；读可与写并发；跨 KB 可并行。
5. **取消**：带 `CancellationToken` 的方法在取消后返回 `CANCELLED`（检索域用 `SEARCH_CANCELLED`），并清理临时文件。
6. **未特别说明时**：`kb_id` 未注册或目录缺失 → `KB_NOT_FOUND`；路径越界 → `PATH_OUTSIDE_KB`；索引不可用 → `INDEX_UNAVAILABLE`（可重试）。
7. **返回集合一律稳定排序**：除非方法注释另行说明，按业务主键升序，保证快照/测试可复现。

### 3.1 知识库（A）

```rust
#[async_trait]
pub trait KnowledgeBaseService: Send + Sync {
    /// 列出已注册的知识库（只读，不打开库、不读索引）。
    /// 顺序：`last_opened_at` 降序，未打开过的按 `name`；目录缺失的条目仍返回，`status=missing`。
    async fn list(&self) -> Result<Vec<KbSummary>>;
    /// 从 `source_dir` 建库（异步）：复制副本 → 解析/索引；返回时任务已开始。
    /// 完成前不写注册表；失败只留 `.tmp`；目标名冲突不覆盖（`PATH_CONFLICT`）。
    async fn create(&self, req: CreateKbRequest) -> Result<OperationHandle>;
    /// 打开已注册库：校验 schema/迁移、获取写锁、启动监听；不因索引暂不可用而失败（检索另行报错）。
    /// 重复打开 → `KB_ALREADY_OPEN`。
    async fn open(&self, kb_id: &str) -> Result<KnowledgeBase>;
    /// 关闭：flush 元数据、停 watcher、释放写锁与索引句柄；未打开时幂等返回 `Ok`。
    async fn close(&self, kb_id: &str) -> Result<()>;
    /// 切换：close 旧库 → open 新库；新库打开失败时恢复旧库并返回错误；同一 kb 为 no-op。
    async fn switch(&self, kb_id: &str) -> Result<KnowledgeBase>;
    /// 删除（异步）：默认删副本+索引+元数据；`keep_export=Some(true)` 先导出到默认位置。
    /// 已打开则先 close；失败不删注册表；有排他操作 → `KB_BUSY`。
    async fn delete(&self, kb_id: &str, keep_export: Option<bool>) -> Result<OperationHandle>;
    /// 导入 ZIP（异步）：校验 manifest/版本/校验和后解压、注册为新库；不覆盖已有库。
    async fn import(&self, req: ImportKbRequest) -> Result<OperationHandle>;
    /// 导出 ZIP（异步）：持写锁，打包副本/元数据/索引/manifest；不修改库内容。
    async fn export(&self, req: ExportRequest) -> Result<OperationHandle>;
    /// 融合（异步）：两库写锁 + journal；`copy` 保留源库，`move` 成功后删源；失败按 journal 回滚。
    async fn merge(&self, req: MergeRequest) -> Result<OperationHandle>;
    /// 按 `RebuildPlan` 重建（异步、可续跑）；只由“确认重构”调用，不自动触发。
    async fn rebuild(&self, plan: RebuildPlan) -> Result<OperationHandle>;
    /// 取消长任务：幂等；未知/已完成的 `op_id` 返回 `Ok`；取消后清理临时产物。
    async fn cancel(&self, op_id: &str) -> Result<()>;
}
```

语义约束：

- `create`：先在 `storage_root/<kb_id>.tmp/` 构建，**全部成功后原子 rename** 为 `storage_root/<kb_id>/`；中途崩溃只留 `.tmp`（启动时清理）。
- `switch`：先 `close` 旧库并 `flush`，再 `open` 新库；失败必须回滚到旧库仍可用。
- `delete`：默认删除副本 + 索引 + 元数据；`keep_export=Some(true)` 时先导出到默认位置再删（自定义位置请先 `kb_export`）。
- `merge`：见 §7.5；失败必须按 `merge_journal` 回滚到合并前快照。
- `rebuild`：由 `SettingsService` 判定高级配置变更后发起；中断可续跑（进度落 `merge_journal` 类似的 `rebuild_state`）。

### 3.2 设置（A）

```rust
#[async_trait]
pub trait SettingsService: Send + Sync {
    /// 读应用设置（只读）；密钥只返回 `has_key`，不回显明文；`app_settings` 行缺失时返回默认值（不写库）。
    async fn get_app(&self) -> Result<AppSettings>;
    /// 局部更新应用设置：校验范围与不可变项（`ui.max_tabs`）；单事务写；成功后发 `kb://changed(settings)`；返回脱敏全量。
    async fn update_app(&self, patch: AppSettingsPatch) -> Result<AppSettings>;
    /// 读库级设置（只读）：`kb_id` 必须已注册，**不要求已打开**；直接读 `kb.sqlite3`。
    /// `settings` 行缺失视为 `KB_CORRUPTED`（建库/迁移必须写入该行）；不触发重建。
    async fn get_kb(&self, kb_id: &str) -> Result<KbSettings>;
    /// 局部更新库级设置：校验 → 单事务写 → 返回 `requires_rebuild`/`plan`；**不自动重建**；发 `kb://changed(settings)`。
    async fn update_kb(&self, kb_id: &str, patch: KbSettingsPatch) -> Result<UpdateKbSettingsResult>;
    /// 导出应用设置 JSON：脱敏、字段顺序稳定；不含密钥，不含库级设置。
    async fn export_json(&self) -> Result<String>;
    /// 导入应用设置 JSON：schema 校验、拒绝未知字段；**不覆盖已存密钥**；不触碰库级设置；发 `kb://changed(settings)`。
    async fn import_json(&self, json: &str) -> Result<AppSettings>;
    /// 写入/清除 LLM 密钥：空串表示清除；仅系统凭据库或加密存储；不写日志/事件。
    async fn set_llm_secret(&self, provider: &str, secret: &str) -> Result<()>;
}
```

- 密钥永不出现在 `get_app`/`export_json` 的明文里；日志与事件不得包含密钥。
- `update_kb` 若变更 `chunk.strategy` 或 `embedding.model`，返回 `requires_rebuild=true` 并**不**自动执行；由 shell 提示用户后调 `kb_rebuild`（DEC-20261026-05）。

**密钥读取端口（Rust-only，0.1.5）**：

```rust
/// 只读密钥端口：由 `perknow-settings` 的 `SettingsServiceImpl` 实现，经外壳注入 B 的 `LlmGateway`；
/// `llm` crate 不依赖 `settings`（依赖矩阵），因此端口单独声明。**不得**暴露为 Tauri 命令。
pub trait SecretProvider: Send + Sync {
    /// 取明文密钥；未配置 → `LLM_NOT_CONFIGURED`。调用方不得记录或回显。
    fn get_llm_secret(&self, provider: &str) -> Result<String>;
    /// 是否已配置（等价于 `LlmCfg.has_key`）。
    fn has_llm_secret(&self, provider: &str) -> Result<bool>;
}
```

- `settings_set_llm_secret` 的 `provider` 必须是 `LlmProvider` 字面值之一（`openai_compat`｜`ollama`｜`llama_cpp`｜`custom`），否则 `SETTINGS_INVALID`；`secret=""` 表示清除，并把 `LlmCfg.has_key` 置为 `false`。
- 密钥后端为系统凭据库（keyring）；明文不写入 SQLite / 设置 JSON / 日志 / 事件；`set_llm_secret` 不发事件（D3 面板写入后自行 `settings_get_app` 刷新 `has_key`）。
- `llm_probe` 只用于探活，不改变持久化配置；真正调用补全时由 `LlmGateway` 通过注入的 `Arc<dyn SecretProvider>` 取密钥（W3-B1）。

### 3.3 存储（A，唯一 SQL 出口）

```rust
pub trait MetadataRepo: Send + Sync {
    // 知识库/文件
    /// 读 `kb_meta`；不存在返回 `None`（不报错、不创建）。
    fn kb_meta_get(&self, kb_id: &str) -> Result<Option<KbMetaRow>>;
    /// 单事务 +1 并返回新值；`kb_meta` 行缺失 → `KB_CORRUPTED`。
    fn kb_meta_incr_index_version(&self, kb_id: &str) -> Result<u64>;
    /// 按 `file_id` upsert；不删除未出现的节点；批量更新树时由调用方保证同一事务。
    fn file_upsert(&self, nodes: &[FileNode]) -> Result<()>;
    /// 按 `(kb_id, rel_path)` 精确读取；不存在返回 `None`。
    fn file_get(&self, kb_id: &str, rel_path: &str) -> Result<Option<FileNode>>;
    /// 删除文件/目录（FK 级联 `file_hash`/`chunk`）；返回删除的 `file_node` 行数；不存在返回 0。
    fn file_delete(&self, kb_id: &str, paths: &[String]) -> Result<usize>;
    /// 只返回**直接子节点**（不递归）；目录优先（`FileNode.is_dir=true` 在前），同组按 `rel_path` 稳定排序；`offset/limit` 作用于子节点。
    fn file_children(&self, kb_id: &str, rel_dir: &str, offset: u32, limit: u32) -> Result<Vec<FileNode>>;
    // 哈希
    /// 读文件级哈希；不存在返回 `None`。
    fn file_hash_get(&self, kb_id: &str, rel_path: &str) -> Result<Option<HashRecord>>;
    /// 按 `(kb_id, rel_path)` upsert 文件级哈希。
    fn file_hash_put(&self, rec: &HashRecord) -> Result<()>;
    // 块
    /// 单事务替换一个文件的全部块：删旧 → 插新 → 更新 `file_node.index_status`；空切片表示只删。
    fn chunk_replace_file(&self, kb_id: &str, file_id: &str, chunks: &[DocumentChunk]) -> Result<()>;
    /// 按 `chunk_id` 读取；不存在返回 `None`。
    fn chunk_get(&self, kb_id: &str, chunk_id: &str) -> Result<Option<DocumentChunk>>;
    /// 返回文件的全部 `chunk_id`，按 `seq` 升序。
    fn chunk_ids_by_file(&self, kb_id: &str, file_id: &str) -> Result<Vec<String>>;
    // 同步任务 / 历史 / 合并日志
    /// 插入任务；`task_id` 已存在 → `INTERNAL`（任务 id 由调用方生成且唯一）。
    fn sync_task_create(&self, t: &SyncTask) -> Result<()>;
    /// 按 `task_id` 更新可变字段（状态/计数/错误/时间）；不存在 → `INTERNAL`。
    fn sync_task_update(&self, t: &SyncTask) -> Result<()>;
    /// 单事务写 `history` + `history_hit` 快照。
    fn history_insert(&self, h: &HistoryRecord) -> Result<()>;
    /// 按 `created_at` 降序分页；`total`/`has_more` 与过滤条件一致。
    fn history_list(&self, kb_id: &str, f: HistoryFilter, offset: u32, limit: u32) -> Result<HistoryPage>;
    /// 删除指定历史（级联 hits）；返回删除条数；不存在返回 0。
    fn history_delete(&self, kb_id: &str, ids: &[String]) -> Result<usize>;
    /// 先按 `keep` 条数、再按 `max_bytes` 总量从旧到新裁剪；返回删除条数。
    fn history_trim(&self, kb_id: &str, keep: u32, max_bytes: u64) -> Result<u32>;
    /// 追加 journal 条目（只增不改，`(op_id, seq)` 唯一）。
    fn journal_append(&self, e: &MergeJournalEntry) -> Result<()>;
    /// 按 `op_id` upsert 融合整体状态。
    fn merge_op_put(&self, op: &MergeOpRow) -> Result<()>;
    /// 按 `kb_id` upsert 重构断点。
    fn rebuild_state_put(&self, s: &RebuildStateRow) -> Result<()>;
    /// 在单事务中执行闭包；闭包返回 `Err` 时整体回滚；禁止嵌套调用。
    fn tx<T>(&self, f: impl FnOnce(&dyn RepoTx) -> Result<T>) -> Result<T>;
}
```

- **禁止** `crates/*` 之外的任何代码持有 SQLite 连接；禁止在 `MetadataRepo` 之外拼 SQL（禁令 BAN-05）。
- 一个文件的重解析 + 块替换必须在**单事务**内完成：删除旧块 → 插入新块 → 更新 `file_node.index_status`。

### 3.4 文件系统（C）

```rust
#[async_trait]
pub trait FileSystemService: Send + Sync {
    /// 只返回 `rel_dir` 的直接子节点（不递归）；目录在前、名称排序；`has_more` 由 `total` 与 `offset/limit` 计算。
    async fn list_children(&self, kb_id: &str, rel_dir: &str, p: Page) -> Result<ChildPage>;
    /// 复制外部文件到库内：同内容（hash 相同）跳过；重名不覆盖，记入 `failed`；成功后逐文件发 active create 事件。
    async fn add_files(&self, kb_id: &str, target_rel_dir: &str, sources: &[PathBuf]) -> Result<AddResult>;
    /// 递归复制文件夹，保留目录结构；冲突策略同 `add_files`；成功后按文件发 active create 事件。
    async fn add_folder(&self, kb_id: &str, target_rel_dir: &str, source: &Path) -> Result<AddResult>;
    /// 删除文件/目录；不存在的路径记入 `failed`；成功的路径发 active delete 事件。
    async fn remove(&self, kb_id: &str, rel_paths: &[String]) -> Result<RemoveResult>;
    /// 同库内移动/重命名；目标父目录必须存在；冲突记入 `failed`；成功的条目发 active move 事件（带 `old_rel_path`）。
    async fn move_entries(&self, kb_id: &str, ops: &[MoveOp]) -> Result<MoveResult>;
    /// 用系统默认应用打开；`at` 为跳转提示（行/页/图片），实现可尽力而为；路径缺失 → `PATH_NOT_FOUND`。
    async fn open_external(&self, kb_id: &str, rel_path: &str, at: Option<SourceLocation>) -> Result<()>;
    /// 在系统资源管理器中定位；任一路径缺失 → `PATH_NOT_FOUND`（不做部分成功）。
    async fn reveal(&self, kb_id: &str, rel_paths: &[String]) -> Result<()>;
    /// 读取文件文本预览（只读；最多 `max_bytes`，超限截断；0.1.4）。不允许越出 `files/`。
    async fn read_text(&self, kb_id: &str, rel_path: &str, max_bytes: u32) -> Result<TextPreview>;
    /// 对指定目录（`None`=全库）做一次全量对账，返回长任务句柄；不直接写索引。
    async fn refresh(&self, kb_id: &str, rel_dir: Option<String>) -> Result<OperationHandle>;
}
```

- 所有写操作先落磁盘再发 `SyncEvent{source: active}`，由 `SyncRouter` 统一处理 → **禁止** fs 层直接调 `index`/`pipeline`。
- `open_external` 只允许系统默认应用/资源管理器；若文件已被删除或历史记录悬空，返回 `PATH_NOT_FOUND`，前端显示“原文件已变更，无法跳转”。

### 3.5 管线（C）

```rust
#[async_trait]
pub trait DocumentParser: Send + Sync {
    /// 解析一个文件：先按缓存键查缓存，命中直接返回；未命中才调 sidecar。
    /// 不写元数据库、不改 `files/`；失败不写缓存；取消返回 `CANCELLED`。
    async fn parse(&self, file: FileRef, opts: ParseOptions, cancel: CancellationToken) -> Result<ParsedDocument>;
    /// 纯能力判断：按 `FileKind` + 扩展名（大小写不敏感）判断，不访问磁盘、不启动 sidecar。
    fn supports(&self, kind: FileKind, ext: &str) -> bool;
    /// 探活：返回 `ParserHealth`；sidecar 不可用 → `PARSER_UNAVAILABLE`（不重试）。
    async fn health(&self) -> Result<ParserHealth>;
}
pub trait Chunker: Send + Sync {
    /// 纯函数、确定性：同一 `kb_id + ParsedDocument + ChunkOptions` 必须产出完全一致的块（含 `source_location`）；`chunk_id` 除外。
    /// 不读写磁盘/数据库；参数由调用方保证合法（无效输入视为实现缺陷，不引入新的错误码）。
    fn chunk(&self, kb_id: &str, doc: &ParsedDocument, opts: &ChunkOptions) -> Result<Vec<DocumentChunk>>;
}
#[async_trait]
pub trait Embedder: Send + Sync {
    /// 批量嵌入块：输出与输入**等长、同序**；`EmbeddedChunk { record, vector }` 同时给出记录与裸向量（`IndexItem.vector` 需要）。
    /// 不写库；模型未就绪 → `MODEL_NOT_READY`，推理失败 → `EMBED_FAILED`。
    async fn embed_chunks(&self, chunks: &[DocumentChunk]) -> Result<Vec<EmbeddedChunk>>;
    /// 批量嵌入图片：输出与输入**等长、同序**；错误语义同 `embed_chunks`（W4-B2 由多语种 CLIP 视觉塔支持）。
    async fn embed_image_chunks(&self, images: &[ImageRef]) -> Result<Vec<EmbeddedChunk>>;
    /// 查询文本向量（文本块检索侧使用）；与 `embed_chunks` 使用同一模型与维度。
    async fn embed_query(&self, text: &str) -> Result<Vec<f32>>;
    /// 图片检索的查询文本向量（W4-B2：多语种 CLIP 文本塔，512 维，与 `embed_image_chunks` 同一空间）。
    async fn embed_image_query(&self, text: &str) -> Result<Vec<f32>>;
    /// 当前模型维度（常量，不随请求变化）。
    fn dim(&self) -> u32;
    /// 当前模型标识（常量，与 `EmbeddingRecord.model_id` 一致）。
    fn model_id(&self) -> &str;
    /// 是否支持图片向量化/以文搜图（仅装配视觉塔的嵌入器返回 true；未装配时检索只走文本向量）。
    fn supports_images(&self) -> bool;
    /// 图片嵌入模型标识（未装配视觉塔时回退 `model_id`）。
    fn image_model_id(&self) -> &str;
}
```

- `Chunker` 必须**确定性**：同一 `kb_id + ParsedDocument + ChunkOptions` 的块内容/定位/顺序完全一致（`chunk_id` 每次新生成，身份由 `content_hash` 保证）。
- `Embedder` 的 `EmbeddedChunk` 是 **Rust 内部类型**（`data-model.md` §2.16）：`EmbeddingRecord` 保持契约字段不变，裸向量只用于 `IndexItem`，不落元数据库。
- `ParsedDocument` 的 `cache_path` 必须命中解析缓存布局；命中缓存时不重新调 sidecar。

### 3.6 同步（C）

```rust
#[async_trait]
pub trait SyncService: Send + Sync {
    /// 启动监听（幂等）：已启动为 no-op；只挂 watcher，不触发扫描。
    async fn start(&self, kb_id: &str) -> Result<()>;
    /// 停止监听（幂等）：已停止为 no-op；已入队任务继续执行到完成，不在此取消。
    async fn stop(&self, kb_id: &str) -> Result<()>;
    /// 手动触发：同库同时最多一个 running（否则 `SYNC_IN_PROGRESS`）；排队后返回任务。
    async fn trigger(&self, kb_id: &str, scope: SyncScope) -> Result<SyncTask>;
    /// 只读快照：运行中任务、待处理事件数、监听状态、最近成功/失败。
    async fn status(&self, kb_id: &str) -> Result<SyncStatus>;
    /// 设置被动监听周期（10..=3600 秒，默认 60）：写应用设置并重排 watcher；越界 → `SETTINGS_INVALID`。
    async fn set_interval(&self, kb_id: &str, secs: u32) -> Result<()>;
    /// 纯路由：根据事件返回动作序列；不读文件、不写库、不发事件、不调 index/pipeline。
    async fn route(&self, ev: SyncEvent) -> Result<Vec<SyncAction>>;
}
```

`SyncAction` 取值与落库映射见 `data-model.md` §5.4；路由必须满足“移动只更元数据路径”。

### 3.7 索引（B）

```rust
#[async_trait]
pub trait IndexService: Send + Sync {
    /// 幂等：collection 已存在且配置一致则 no-op；不存在则创建；维度/模型不一致 → `INDEX_VERSION_MISMATCH`。
    async fn ensure_collection(&self, kb_id: &str, cfg: &VectorCfg) -> Result<()>;
    /// 批量双写：先 Qdrant upsert，再 Tantivy commit；按 `chunk_id` 幂等；空切片 no-op。
    /// 任一失败 → 标 `index_status=stale` 并返回 `INDEX_UNAVAILABLE`（可重试），不得只写一半报成功。
    async fn upsert(&self, kb_id: &str, items: &[IndexItem]) -> Result<()>;
    /// 按 `chunk_id` 删除；不存在的 id 忽略；幂等。
    async fn delete(&self, kb_id: &str, chunk_ids: &[String]) -> Result<()>;
    /// 移动：批量更新 payload，并对 Tantivy 执行 delete+add（`content` 由调用方从 `chunk.content` 取）；幂等。
    async fn update_path(&self, kb_id: &str, items: &[PathUpdate]) -> Result<()>;
    /// 只读向量检索：返回按分数降序的 `ScoredChunk`（不含预览）；`top_k` 由调用方裁剪。
    async fn search_vector(&self, kb_id: &str, q: &VectorQuery) -> Result<Vec<ScoredChunk>>;
    /// 只读 BM25 检索：语料必须来自 `chunk.content`；返回按分数降序的 `ScoredChunk`（不含预览）。
    async fn search_bm25(&self, kb_id: &str, q: &Bm25Query) -> Result<Vec<ScoredChunk>>;
    /// 导出 collection 快照到 `out`；不改动现有索引。
    async fn snapshot(&self, kb_id: &str, out: &Path) -> Result<()>;
    /// 从快照恢复：调用方保证无并发写；失败后索引标记 `stale`，由上层决定重建。
    async fn restore(&self, kb_id: &str, snapshot: &Path) -> Result<()>;
    /// 只读健康检查：Qdrant/Tantivy 可用性与 collection 状态。
    async fn health(&self) -> Result<IndexHealth>;
}
```

- 双写顺序：先 Qdrant upsert，再 Tantivy commit；任一失败标记 `index_status=stale` 并返回 `INDEX_UNAVAILABLE`（可重试），**不得**只写一半后报告成功。
- **装配边界**：配置了 Qdrant（`IndexStore::with_qdrant_if_installed`）时 `ensure_collection` 建/校验 collection（W4-B2 起为命名向量 `content` + `image`），`upsert` 对全带向量批双写、全空向量批只写 Tantivy；未安装 Qdrant 的装配自动退回 BM25-only。W4-B1 已实现 `snapshot`/`restore`（DEC-20261221-52），快照目录布局与 `data-model.md` §6 的 `kb/index/**` 对齐。
- `search_vector`/`search_bm25` 只返回 `ScoredChunk{chunk_id, score, retriever}`，**不返回预览文本**；预览由 `MetadataRepo.chunk_get` 补齐（避免两套文本源）。

### 3.8 检索与 AI（B）

```rust
#[async_trait]
pub trait SearchService: Send + Sync {
    /// 极简模式：混合检索 → 取预览 → `SearchResult`；不调 LLM。
    /// 成功后异步写历史（失败不影响返回）；取消返回 `SEARCH_CANCELLED`。
    async fn search(&self, req: SearchRequest, cancel: CancellationToken) -> Result<SearchResult>;
    /// 总结模式：检索 → PromptBuilder → LlmGateway → 校验引用 → `SummaryResponse`。
    /// 未配置/调用失败时降级（`degraded=true` + 拼接上下文），错误进 `warnings`；成功后异步写历史。
    async fn summarize(&self, req: SearchRequest, cancel: CancellationToken) -> Result<SummaryResponse>;
    /// 测试模式：检索 → PromptBuilder → `PromptPackage`；**不调 LLM**；成功后异步写历史。
    async fn build_prompt(&self, req: SearchRequest) -> Result<PromptPackage>;
    /// 取消进行中的检索请求（幂等）；未知/已完成 id 返回 `Ok`。
    async fn cancel(&self, request_id: &str) -> Result<()>;
}
pub trait Retriever: Send + Sync {
    /// 纯检索：BM25 + Vector + RRF，返回带 `index_version` 的结果；不写历史、不发事件。
    async fn retrieve(&self, req: &SearchRequest) -> Result<SearchResult>;
}
pub trait PromptBuilder: Send + Sync {
    /// 纯函数：按 `mode` 拼上下文与指令；超预算时截断并置 `truncated=true`；不调 LLM、不读写库。
    fn build(&self, r: &SearchResult, mode: SearchMode) -> Result<PromptPackage>;
}
#[async_trait]
pub trait LlmGateway: Send + Sync {
    /// 单次补全：超时/重试由本层处理；`stream=false`；密钥不进日志/错误详情。
    /// 错误按 `LLM_*` 映射；返回的 `content` 由调用方校验引用。
    async fn complete(&self, req: LlmRequest) -> Result<LlmResponse>;
    /// 连通性探测：不改变持久化配置；失败返回对应 `LLM_*`，不重试。
    async fn probe(&self, cfg: &LlmCfg) -> Result<LlmProbeResult>;
}
#[async_trait]
pub trait HistoryService: Send + Sync {
    /// 写一条历史（含 hits 快照，以及 summary/test 模式的完整 `summary`/`prompt` 快照）；由检索服务在成功后异步调用；失败可忽略，不影响检索结果。
    async fn record(&self, rec: HistoryRecord) -> Result<()>;
    /// 按 `created_at` 降序分页；`filter` 在 SQL 层生效；返回 `total/has_more`。列表为轻量快照，`summary`/`prompt` 为 `null`（需要完整回答时调 `history_get`）。
    async fn list(&self, kb_id: &str, f: HistoryFilter, offset: u32, limit: u32) -> Result<HistoryPage>;
    /// 删除指定历史；返回删除条数；幂等。
    async fn delete(&self, kb_id: &str, ids: &[String]) -> Result<usize>;
    /// 读单条历史（含 hits 与完整 `summary`/`prompt` 快照）；不存在 → `PATH_NOT_FOUND`；快照悬空不报错，`alive=false`。
    async fn get(&self, kb_id: &str, id: &str) -> Result<HistoryRecord>;
    /// 从旧到新裁剪：先按条数、再按 `max_bytes`；返回删除条数；幂等。
    async fn trim(&self, kb_id: &str, keep: u32, max_bytes: u64) -> Result<u32>;
}
```

模式契约：

| 模式 | 流程 | LLM | 降级 |
|---|---|---|---|
| Minimal | 混合检索 → 取预览 → 返回 `SearchResult` | 否 | — |
| Summary | 混合检索 → PromptBuilder → LlmGateway → 解析引用 → `SummaryResponse` | 是 | 未配置/失败：`degraded=true`，返回“拼接上下文”文本 + 原样引用，错误进 `warnings` |
| Test | 混合检索 → PromptBuilder → 返回 `PromptPackage` | 否 | — |

`SearchRequest.hybrid` 默认 `Hybrid{weights:{bm25:0.5, vector:0.5}, rrf_k:60}`（DEC-20261026-08）；`top_k` 默认 10，范围 1..=50。

### 3.9 应用外壳（A 拥有注册，实现按 owner）

```rust
pub trait CommandRouter: Send + Sync {
    /// 只做命令注册；不实现业务、不解析业务参数、不访问 DB/索引。
    fn register(&self, app: &mut tauri::App);
}
```

- shell 只做：参数反序列化 → 调 service → `AppError` 映射（含 `user_message_key`）→ 返回 DTO。
- shell **不得**：直接 `use qdrant_client`/`rusqlite`/`tantivy`、写业务分支、拼接 prompt、计算 hash。

---

## 4. Tauri 命令契约

> 命名 `snake_case`；带参命令的 IPC 载荷键**固定为 `payload`**（shell 签名 `async fn kb_x(payload: XxxDto)`），无参命令不带第二参数。所有命令返回 `Result<T, AppError>`；`search_*` 的模式由命令名决定，`SearchRequest.mode` 不一致时返回 `SEARCH_INVALID_REQUEST`（D-1/D-11）。`OperationHandle` 见 `data-model.md`。

| 命令 | 入参（DTO） | 返回 | owner | 主要错误 |
|---|---|---|---|---|
| `kb_list` | — | `Vec<KbSummary>` | A | — |
| `kb_create` | `CreateKbRequest` | `OperationHandle` | A | `PATH_NOT_FOUND`、`KB_BUSY`、`PARSE_FAILED`(部分) |
| `kb_open` | `{kb_id}` | `KnowledgeBase` | A | `KB_NOT_FOUND`、`KB_SCHEMA_TOO_NEW`、`KB_CORRUPTED` |
| `kb_close` | `{kb_id}` | `()` | A | `KB_NOT_FOUND` |
| `kb_switch` | `{kb_id}` | `KnowledgeBase` | A | `KB_NOT_FOUND`、`KB_BUSY` |
| `kb_delete` | `{kb_id, keep_export?}` | `OperationHandle` | A | `KB_BUSY` |
| `kb_export` | `ExportRequest` | `OperationHandle` | A | `IO_ERROR` |
| `kb_import` | `ImportKbRequest` | `OperationHandle` | A | `EXPORT_INVALID`、`EXPORT_VERSION_UNSUPPORTED` |
| `kb_merge` | `MergeRequest` | `OperationHandle` | A | `KB_BUSY`、`PATH_CONFLICT` |
| `kb_rebuild` | `{kb_id}` | `OperationHandle` | A | `KB_BUSY`、`MODEL_NOT_READY` |
| `kb_cancel_op` | `{op_id}` | `()` | A | `CANCELLED` |
| `fs_list_children` | `{kb_id, rel_dir, offset?, limit?}` | `ChildPage` | C | `PATH_NOT_FOUND`、`PATH_OUTSIDE_KB` |
| `fs_add_files` | `{kb_id, target_rel_dir, source_paths[]}` | `AddResult` | C | `PATH_CONFLICT`、`FILE_LOCKED` |
| `fs_add_folder` | `{kb_id, target_rel_dir, source_path}` | `AddResult` | C | 同上 |
| `fs_remove` | `{kb_id, rel_paths[]}` | `RemoveResult` | C | `PATH_NOT_FOUND` |
| `fs_move` | `{kb_id, ops[{from, to_parent}]}` | `MoveResult` | C | `PATH_CONFLICT` |
| `fs_open` | `{kb_id, rel_path, at?}` | `()` | C | `PATH_NOT_FOUND` |
| `fs_reveal` | `{kb_id, rel_paths[]}` | `()` | C | `PATH_NOT_FOUND` |
| `fs_refresh` | `{kb_id, rel_dir?}` | `OperationHandle` | C | `KB_BUSY` |
| `fs_read_text` | `{kb_id, rel_path, max_bytes?}` | `TextPreview` | C | `PATH_NOT_FOUND` |
| `search_minimal` | `SearchRequest` | `SearchResult` | B | `SEARCH_INVALID_REQUEST`、`INDEX_UNAVAILABLE` |
| `search_summary` | `SearchRequest` | `SummaryResponse` | B | 上述 + `LLM_*`（可降级） |
| `search_test` | `SearchRequest` | `PromptPackage` | B | `SEARCH_INVALID_REQUEST` |
| `search_cancel` | `{request_id}` | `()` | B | `SEARCH_CANCELLED` |
| `history_list` | `{kb_id, filter, offset, limit}` | `HistoryPage` | B | — |
| `history_delete` | `{kb_id, ids[]}` | `{deleted}` | B | — |
| `history_clear` | `{kb_id, before?}` | `{deleted}` | B | — |
| `history_get` | `{kb_id, id}` | `HistoryRecord` | B | `PATH_NOT_FOUND`(快照悬空时不报错，返回标记) |
| `settings_get_app` | — | `AppSettings` | A | — |
| `settings_update_app` | `AppSettingsPatch` | `AppSettings` | A | `SETTINGS_INVALID` |
| `settings_get_kb` | `{kb_id}` | `KbSettings` | A | `KB_NOT_FOUND` |
| `settings_update_kb` | `{kb_id, patch}` | `UpdateKbSettingsResult` | A | `KB_BUSY` |
| `settings_export` | — | `{json}` | A | — |
| `settings_import` | `{json}` | `AppSettings` | A | `SETTINGS_INVALID` |
| `settings_set_llm_secret` | `{provider, secret}` | `()` | A | `SETTINGS_INVALID` |
| `sync_trigger` | `{kb_id, scope}` | `SyncTask` | C | `SYNC_IN_PROGRESS` |
| `sync_status` | `{kb_id}` | `SyncStatus` | C | — |
| `sync_set_interval` | `{kb_id, secs}` | `()` | C | `SETTINGS_INVALID`(10..=3600 越界) |
| `llm_probe` | `{cfg?}` | `LlmProbeResult` | B | `LLM_*` |
| `app_info` | — | `AppInfo{version, contract_version, schema_version, platform, parser_protocol_version}` | A | — |

**命令禁令**：不得新增未列入本表的 command；新增必须 PR 更新本表 + `crates/contracts` + 生成 client（MAJOR/MINOR 按 `contracts/README.md` §2）。

> `kb_delete.keep_export` 的类型是 **`boolean`**（`Option<bool>`，默认 `false`），含义仅为“删除前先导出到默认位置”；要自定义导出位置请先调 `kb_export` 再 `kb_delete`（D-4）。生成器按 `{kb_id, keep_export?}` 形态产出 `keep_export?: boolean`。

---

## 5. 事件契约

> 事件名固定为 `域://事件`，载荷为 JSON。**发布者只能发布自己域的事件**；事件定义（字段）只能由 A 在本节修改。

| 事件 | 载荷 | 发布者 | 订阅者 | 频率/合并 |
|---|---|---|---|---|
| `sync://progress` | `{kb_id, task_id, phase, done, total, current_path?}` | C | D | 节流 ≥200ms，按 task 合并 |
| `index://status` | `{kb_id, indexed, total, failed, state: idle\|indexing\|stale, last_error?}` | B | D | 节流 ≥500ms |
| `kb://changed` | `{kb_id, what: META\|SETTINGS\|FILES\|INDEX}` | A | D | 直接转发 |
| `kb://op-progress` | `{op_id, kb_id, kind, phase, done, total, message?}` | A | D | 节流 ≥200ms |
| `kb://op-done` | `{op_id, kb_id, kind, status: succeeded\|partial_failed\|failed\|cancelled, result?, error?}` | A | D | 每 op 一次 |
| `kb://rebuild-required` | `{kb_id, plan: RebuildPlan}` | A | D（提示用户）→ 用户确认后调 `kb_rebuild` | 每变更一次 |
| `error://toast` | `{code, message, retryable, correlation_id, context?}` | 全员 | D | 同类合并 3s |

规则：

1. 事件是**通知**不是数据源：前端收到事件后仍需调用命令拉取权威状态（避免事件丢失导致 UI 漂移）。
2. 事件载荷不得包含文件正文、Prompt 全文、API 密钥、绝对路径（`root_dir` 除外）。
3. 事件只由 Rust 侧发出；sidecar 不发事件（由 C 转译）。
4. 订阅方必须容忍未知字段与未知 `phase` 字符串。
5. 生成端按 `EventName` 与同名 `*Event` 结构生成 `EventPayloadMap`（`listen(name)` 返回对应载荷类型）；`events.schema.json` 的 `name` 为 7 值枚举（D-8）。

---

## 6. Rust ↔ Python sidecar 协议（C 定义，A 评审）

### 6.1 传输与帧格式

- **stdio**，`stdin`/`stdout` 为协议通道；**一行一个 JSON 对象（NDJSON，UTF-8，无 BOM，无多余空白行）**；不允许在 stdout 打日志（日志走 stderr）。
- JSON-RPC 2.0：请求 `{"jsonrpc":"2.0","id":"<uuid>","method":"...","params":{...}}`；响应 `{"jsonrpc":"2.0","id":"...","result":{...}}` 或 `{"jsonrpc":"2.0","id":"...","error":{"code":-32000,"message":"...","data":{...}}}`。
- 单行上限 32 MiB；超限视为协议错误并重启 sidecar。

### 6.2 方法

| 方法 | 方向 | 说明 |
|---|---|---|
| `initialize` | Rust→sidecar（请求） | `{protocol_version:"1.0", app_version, cache_root, log_level, max_parallel}`；返回 `{protocol_version, mineru_version, supported_formats[], device}`；版本不兼容返回 `-32001`（`app_code=PARSER_UNAVAILABLE`，**不可重试**，见 §6.3） |
| `health` | Rust→sidecar | `{}` → `ParserHealth`（`data-model.md` §2.16：`ok/protocol_version/mineru_version/inflight/supported_formats[]` + 可选 `uptime_ms`；**没有 `visited`**） |
| `parse_file` | Rust→sidecar | `{file_id, kb_id, rel_path, abs_path, format, cache_dir, options:{mode:"flash\|basic\|standard\|advanced", page_range?, keep_cache:true, ocr:false}}` → `ParsedDocument`（见 `data-model.md` §2.4）；`options.mode` ↔ Rust `ParseOptions.mineru_mode`、`options.keep_cache` ↔ `cache_enabled`（**领域类型不得直接序列化**）；`rel_path` 由 Rust 校验后传入，`abs_path` 必须位于 `files/` 副本根或待导入源目录内 |
| `cancel` | Rust→sidecar | `{target_id:"<被取消的 parse_file 请求 id>"}` → `{cancelled:true}`；`target_id` 与信封 `id` 无关；被取消请求返回 `-32002 CANCELLED`（实现同时兼容旧名 `id`） |
| `shutdown` | Rust→sidecar | `{}` → `{ok:true}` 后进程退出 |

- `format` 固定为 `FileKind` 小写字面（`text|markdown|pdf|docx|html|csv|xlsx|json|notebook|code|image|other`）；扩展名→kind 的映射在 Rust 侧完成，`ParsedDocument.kind` 由 sidecar 原样回填。
- W1 运行形态：sidecar 单进程单飞（`max_parallel` 只上报，排队在 Rust 侧）；`mineru_version` 在 W4 前上报 `unavailable`，`supported_formats` 只上报 native 能实际处理的 kind。

### 6.3 错误映射

```json
{"code": -32010, "message": "parse failed", "data": {"app_code": "PARSE_FAILED",
 "retryable": true, "file_id": "...", "reason": "encrypted pdf", "page": 3}}
```

| JSON-RPC code | app_code | 说明 |
|---|---|---|
| -32001 | `PARSER_UNAVAILABLE` | 协议 MAJOR 不匹配：`data.retryable=false`、`data.reason=protocol_major_mismatch`；**不参与重启重试** |
| -32002 | `CANCELLED` | 被取消 |
| -32010 | `PARSE_FAILED` | 单文件解析失败（可重试） |
| -32011 | `PARSE_UNSUPPORTED` | 格式不支持 |
| -32012 | `PATH_NOT_FOUND` | 文件在调用时已被删除 |
| -32099 | `INTERNAL` | sidecar 内部异常 |
| -32600 / -32601 / -32602 / -32603 / -32700 | `INTERNAL` | 标准 JSON-RPC 错误；`data.reason` 分别标 `invalid_request`/`method_not_found`/`invalid_params`/`internal_error`/`parse_error`；-32700/-32600 由 Rust 重启 sidecar |

### 6.4 生命周期（A 实现进程管理，C 提供可执行入口）

1. **按需启动**：首个解析请求时拉起；启动超时 20s（首次可放宽到 120s 用于模型下载提示）。
2. **探活**：`initialize` 成功后 5s 一次 `health`；连续 3 次失败判定不可用。
3. **重启**：崩溃后指数退避重启，最多 3 次；仍失败 → `PARSER_UNAVAILABLE`，任务 `partial_failed`，UI 提示“解析服务不可用”。**协议 MAJOR 不匹配（-32001）不重启**，直接失败并提示重装。
4. **空闲回收**：无在途请求 5 分钟后 `shutdown`；再次需要时重启（冷启动要能被 UI 感知，`index://status.state` 不变，但 `PARSE` 进度可能停顿）。
5. **并发**：sidecar 内最多 `max_parallel`（默认 2）并发解析，其余在 Rust 队列排队；**禁止** Rust 侧无界并发拉 sidecar。
6. **路径**：sidecar 只接受绝对路径，且必须位于当前 KB 副本根或待导入源目录；Rust 侧负责校验（BAN-12）。
7. **数据边界**：sidecar **不得**写 `kb.sqlite3`、不得直连 Qdrant、不得改 `files/` 下原文件；只写 `cache_dir`。

### 6.5 版本

`protocol_version` 独立于 `contract_version`，`MAJOR.MINOR`。MAJOR 不同 → 拒绝启动并提示重装；MINOR 不同 → 以降级能力运行（缺方法时返回 `-32601`）。

---

## 7. 关键时序

### 7.1 创建知识库

`kb_create` → 建 `<storage_root>/<kb_id>.tmp/` 并复制副本 → 建 `kb.sqlite3`、写 `kb_meta`、标记全部 `pending` → 发 `kb://op-progress(copy)` → C 管线（≤2 并发）解析/分块/嵌入，逐文件交 B `index.upsert`，A 事务更新状态 → 全部成功后原子 rename 为 `<kb_id>/` 并写注册表 → `kb://op-done`。中途取消/崩溃保留 `.tmp`，注册表不写。

### 7.2 增量同步

监听（passive）或 `fs_*`（active）→ 去抖 500ms → `SyncEvent` → `SyncRouter`：`create/modify` 走 parse→chunk→embed→index_upsert→meta_update；`delete` 走 index_delete→meta_delete；`move` 只改元数据与索引路径（不重新解析）。过程中发 `sync://progress`；单文件失败记 `warnings` 并置 `index_status=failed`，任务 `partial_failed`。

### 7.3 三模式检索

`search_minimal/summary/test`：校验请求 → BM25(top50) + Vector(top50) → RRF(k=60) → 过滤/截断 → 用 `chunk` 补 `preview` → 返回 `SearchResult`。**summary** 再经 `PromptBuilder` + `LlmGateway`，校验 `[n]` 引用存在（越界则降级）；**test** 只返回 `PromptPackage`，不调 LLM；成功后异步写历史，失败不影响检索结果。

### 7.4 其余流程（要点）

- **导入/导出**：导出持 KB 写锁打包 `manifest.json + files/ + kb.sqlite3 + index/ + checksums`；导入先在 `.import-tmp` 校验版本与校验和，再原子 rename，然后 C 重建缓存、B 恢复索引（失败则整库重建索引）。
- **融合**：预检 → 写 `merge_journal(planned)` 并 fsync → 逐文件复制/移动并更新 `kb_id/rel_path` → B 更新 payload → `committed`；`move` 成功后删源库；失败按 journal 逆序回滚。
- **重构**：由 `kb://rebuild-required` 触发 → 冻结 watcher → 清 cache、重解析/嵌入 → B 重建索引 → 更新 `index_version` → 解冻；断点记在 `rebuild_state`，可续跑。

---

## 8. 兼容性

1. 同一 MAJOR 内新增命令/事件/可选字段必须保持旧客户端可用；旧字段标记废弃不删除。
2. 前端启动校验 `app_info.contract_version` 与生成 client 一致，不一致提示重装。
3. sidecar 协议与契约版本解耦，`app_info` 同时返回 `parser_protocol_version`。
4. 废弃项需在 `contracts/CHANGELOG.md` 标注 `deprecated_since` 与移除版本，并在 `decisions.md` 留 DEC。
