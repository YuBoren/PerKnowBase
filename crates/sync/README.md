# perknow-sync（L3）

> owner：C　|　状态：W2 已实现（手动触发/状态/周期 + 增量执行 + 四类事件）　|　契约：见下

## 职责

`SyncService`（`contracts/interface-contracts.md` §3.6）：`trigger`（手动全量/按路径对账）、`status`、`set_interval`、
`start`/`stop`、`route`；并通过 `perknow_fs::SyncEventSink` 消费 `fs_*` 的 active `SyncEvent`，以及 W3 watcher
（passive）与手动触发的增量执行。W3 才有 `notify` watcher（DEC-20261026-04）。

## 模块

| 文件 | 内容 |
|---|---|
| `src/ports.rs` | `SyncService` trait（§3.6 签名逐字对齐） |
| `src/router.rs` | `route_event` 纯路由（无副作用）；单测 5 条 |
| `src/service.rs` | `SyncServiceImpl`：每库运行期状态（running/pending/watched/last_*）、`trigger`、`submit` 入队、`maybe_start_next`、`set_interval` |
| `src/worker.rs` | 任务执行：手动 scope → 工作清单（no-op 判定/删除）；active 事件 → `route_event` 分支；parse（缓存复用）→ chunk → embed → index → metadata；move 只改路径 |
| `tests/sync_service.rs` | 真实 SQLite + 真实 Tantivy(BM25) + 真实 RecursiveChunker；parser 用可计数替身（不启 sidecar）；5 条集成测试 |

## 行为口径（W2）

- **单库单任务**：`trigger` 时若该库 `running_task_id` 已占用 → `SYNC_IN_PROGRESS`（retryable）；返回的 `SyncTask`
  为 `queued`，后台用 `tokio::spawn` 执行（状态查询走 `status` 或 `sync://progress`）。
- **手动 scope**：`All` = 枚举磁盘 `files/` 全量对账（磁盘没有的 DB 节点删除；磁盘文件逐个判 no-op/重解析；补目录节点）；
  `Paths` = 文件→处理、目录→其下所有文件 + 删已消失节点、不存在→按 DB 递归删除；`""` 等价 All。
- **active 事件**：`submit` 入队（`pending_events`）；空闲即起 `trigger=active` 任务批量消费（目录事件递归展开；
  delete 递归 DB 子树最深优先；move 只改 `rel_path`/`parent_id`/`file_hash.rel_path` + `index.update_path`）。
  运行中到达的事件留在队列，当前任务结束后自动消费（`finalize`/release 后 `maybe_start_next`）。
- **增量与缓存**：文件 `content_hash` 未变且 `parse_status=parsed && index_status=indexed` → **不调用 parser**（直接 no-op，仅修正漂移字段）；
  否则 `parser.parse`（`SidecarParser` 自己按 `content_hash+options` 查解析缓存，命中时不启 sidecar）→ `RecursiveChunker` →
  `Embedder`（`Some` 才嵌入；`None` 时 `vector=[]` 走 BM25-only）→ 先 `index.delete` 旧 `chunk_id` 再 `index.upsert` 新点 →
  `chunk_replace_file` → `file_node`/`file_hash` 更新。解析选项/分块选项与 A 的 `kb::ingest` 同口径。
- **失败口径**：单文件失败写 `file_node.error`（`parse_status=index_status=failed` 或索引失败 `stale`），记入 `task.errors`（≤100 条）
  并继续；有失败 → `partial_failed`，`status.last_error` 摘要；`errors[]` 具体内容只在任务对象里（当前内存态，见下）。
- **周期**：`set_interval` 校验 10..=3600（越界 `SETTINGS_INVALID`）→ 写 `AppSettings.watch.interval_secs`；
  W2 不启动定时器/watcher，`start`/`stop` 只维护期望的 `watched`（`status.watched`）。
- **进度事件**：`sync://progress`（`phase: scanning / indexing / done`，节流 ≥200ms，按 task 一帧合并），
  `kb_id/task_id/done/total/current_path` 按 §5；`finalize` 强制发最终帧（`phase=done`）。
- **`fs_refresh` 的关系**：`fs` 调 `RefreshScheduler` → `SyncServiceImpl::trigger`（手动任务，`trigger=manual`），
  `OperationHandle.op_id = task_id`；进度只走 `sync://progress`（不发 `kb://op-*`，那是 A 的域）。

## 已知边界 / 待协作（见 DEC-20261219-40 与 STATUS §5）

- **`sync_task` 持久化**：`crates/storage` 的 `MetadataRepo::sync_task_create/update` 目前是占位（返回 `INTERNAL`）；
  本服务**尽力调用**（失败只记 `tracing::debug!`，不阻断同步）→ 现在任务历史只在内存（`status` 快照），
  等 A 补齐 storage 实现后自动落库（调用点已就位）。
- **`start/stop`/定时**：W3 接 `notify`（需先按 BAN-20 走 DEC + LICENSES）时把 `watched` 变成真实 watcher 并读 `watch.interval_secs` 定时。
- **空任务最终帧**：`total=0` 时最终帧为 `done=0,total=0,phase=done`；D 的 `sync-status-store` 目前只看 `total>0 && done>=total`
  判定结束，会把空任务显示为“同步中”（已记 STATUS 待 D 按 `phase` 判定）。
- 取消（`SyncTaskStatus::Cancelled`）随 W3/W4 的取消 token 接入；当前手动任务不可取消（契约 §3.0 的 `sync_*` 取消能力待补）。
- 单文件串行处理（≤2 并发上限满足，性能优化留 W5）。

## 边界

- 允许依赖：`contracts`、`core`、`storage`、`pipeline`、`index`、`fs`（+ `async-trait`、`serde_json`、`tokio`、`tracing`，均已在 workspace/lock 与 LICENSES 中）
- 禁止：`tauri`、`kb`、`search`、`llm`、`history`
- 事件出口：只用 `EventSink::emit`（BAN-05）；`SyncEvent` 从 `perknow_fs::SyncEventSink` 进来（fs 不依赖 sync）。
- 不新增第三方依赖；`notify` 等 W3。

## 契约指针

- `contracts/interface-contracts.md` §3.6（服务签名）、§4（`sync_*` 命令）、§5（`sync://progress`）、§7.2（增量时序）
- `contracts/data-model.md` §2.10（同步对象）、§4.2（`sync_task`/`file_node`/`chunk`/`file_hash` DDL）、§4.3（单文件重解析事务）、§5.4（路由表/枚举）

## 测试

`cargo test -p perknow-sync`：路由纯函数 5 条 + 集成 5 条：
manual 增量（no-op 不重解析、单文件 modify 替换旧点、mtime-only 不重解析、新增/删除、目录删除对账）、
parser 失败 → partial_failed 且其它文件继续、单任务并发（`SYNC_IN_PROGRESS`）+ active 排队消费 + interval 校验与落设置 + start/stop 幂等 + 未注册 KB → `KB_NOT_FOUND`、
`fs_*` active 事件驱动 create/move/modify/delete（move 不重解析、索引 rel_path 更新、目录级增删）、`route` 经 trait 出口。

## 约定

- 公共 API 只从 `src/lib.rs` `pub use`（BAN-09）；错误统一 `perknow_contracts::AppError`。
- `route_event` 必须保持纯函数（不读文件/不写库/不发事件/不调 index/pipeline）。
- 日志/事件无正文、无绝对路径（BAN-16）；`task.errors` 的 path 是库内相对路径。
