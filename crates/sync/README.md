# perknow-sync（L3）

> owner：C　|　状态：W5 质量收敛（手动/自动同步 + 幂等/失败恢复补测 + 任务取消；W3 的 `notify` 监听/去抖/周期兜底保持）　|　契约：见下

## 职责

`SyncService`（`contracts/interface-contracts.md` §3.6）：`trigger`（手动全量/按路径对账）、`status`、`set_interval`、
`start`/`stop`、`route`；消费 `fs_*` 的 active `SyncEvent` 与 `notify` watcher 的 passive 事件，执行增量同步
（create/modify/delete/move，解析缓存复用）。

## 模块

| 文件 | 内容 |
|---|---|
| `src/ports.rs` | `SyncService` trait（§3.6 签名逐字对齐） |
| `src/router.rs` | `route_event` 纯路由（无副作用）；单测 5 条 |
| `src/service.rs` | `SyncServiceImpl`：每库运行期状态（running/pending/watched/watcher/last_*）、`trigger`、`submit` 入队、`maybe_start_next`（按事件 source 定 `trigger=watch|active`）、`start/stop/set_interval`、`spawn_watch_scan`（周期 All 对账）、**任务取消令牌登记/`cancel_task(task_id)`（W5-C1 固有方法，不改 trait）** |
| `src/watcher.rs` | `notify` 监听（W3-C1）：`WatchRoot` 路径归一化、`ChangeHint` 分类、`Debouncer` 500ms 去抖合并、`build_sync_events`、`spawn_watcher`/`watcher_loop`（事件通道 + 去抖截止 + 周期 tick）；单测 6 条 |
| `src/worker.rs` | 任务执行：scope → 工作清单（no-op 判定/删除）；事件 → `route_event` 分支；parse（缓存复用）→ chunk → embed → index → metadata；move 只改路径；`index_write_with_retry`（retryable 的 `INDEX_UNAVAILABLE` 最多 3 次 ×50ms，覆盖 process_file upsert/delete、delete_node、move update_path、unsupported 清理）；**取消检查点/`mark_cancelled`/`requeue_events`/`mark_index_stale` 修正 parse_status=parsed（W5-C1）** |
| `tests/sync_service.rs` | 真实 SQLite + 真实 Tantivy(BM25) + 真实 RecursiveChunker + 真实 `notify` watcher（临时目录）；parser 为可计数/可模拟缓存的替身（不启 sidecar；取消测试里模拟 cancel→CANCELLED），另 1 条大 CSV+图片用真实 SidecarParser（缺 Python 依赖 skip）；**17 条集成测试** |

## 行为口径

### 触发与任务
- **单库单任务**：`trigger` 时若该库 `running_task_id` 已占用 → `SYNC_IN_PROGRESS`；返回的 `SyncTask` 为 `queued`，
  后台 `tokio::spawn` 执行；状态以 `status` / `sync://progress` 为准；任务写入 `sync_task` 表（create → running → 终态 update）。
- **手动 scope**：`All` = 磁盘 `files/` 全量对账（磁盘没有的 DB 节点删除；磁盘文件逐个判 no-op/重解析；补目录节点）；
  `Paths` = 文件→处理、目录→其下所有文件 + 删已消失节点、不存在→按 DB 递归删除；`""` 等价 All。
- **事件**：fs 的 active 与 watcher 的 passive 事件进同一 FIFO（`pending_events = queue.len()`）；空闲时领取并起任务，
  `trigger` 按队列里是否有 `source=passive` 取 `watch` 或 `active`。运行中到达的事件排队，当前任务结束（`finalize`）后自动消费。
- **周期兜底（W3-C1）**：watcher 任务每 `AppSettings.watch.interval_secs`（10..=3600，默认 60）tick 一次；仅当该库空闲时起
  `trigger=watch`、`scope=All` 的对账任务（忙则跳过本次 tick；等价手动 All）。`set_interval` 校验后写设置；watcher 在跑时
  abort 并在新间隔下重挂（“重排 watcher”）。
- **`start`/`stop`（真实 watcher）**：`start` 幂等挂 `notify::recommended_watcher`（递归 watch `<root>/files`，**不触发扫描**）；
  `stop` 幂等 abort watcher（已入队/运行中任务继续到完成，不取消）。`status.watched` 反映 watcher 任务是否在跑。
- **`AppSettings.watch.active_sync`**：W4 起固定 true 并移除设置开关（DEC-20261226-59）；外部 watcher/passive 与周期 tick、应用内 fs_* 主动事件一律同步。旧字段仅为契约兼容保留（不再有门控分支）。

### 被动监听（W3-C1/C2，`notify` 8.2.2，CC0-1.0，DEC-20261221-51）
- `notify::recommended_watcher` 回调 → tokio unbounded channel → `watcher_loop` 的 `Debouncer`（纯状态机）：
  **最后一次原始事件后静默 500ms** 才 flush（§7.2 去抖）；flush 成 `SyncEvent{source: Passive}` 后经 `submit_passive_events` 入同一队列。
- 分类（`classify_event`，纯函数）：`Create` → Create；`Modify(Data/Metadata/…)` → Modify；`Remove` → Delete；
  `Modify(Name(From/To))`（Windows/Linux 常发成两条）配对成 **Move**（`old_rel_path=from`，不解析不嵌入）；`Name(Both)` 直接 Move；
  `Name(Any/Other)` 两路径同 Both，单路径按磁盘是否存在判 To/From。只到 To → 当 upsert；只到 From（移出 KB）→ flush 时 Delete。
  只有 `Access`/`Any`/`Other` 忽略。
- 合并规则：同路径 Create+Modify 合并（Create 标志优先）；Create+Delete → Delete（worker 对未知路径 no-op）；Delete+Create → upsert；
  删除父目录丢掉其下待执行 upsert；连续重命名 a→b→c 合并为 a→c；Move 后同路径 Modify 同时保留（upsert 幂等）。
- 输出顺序：**delete（最深优先）→ move → upsert**；`build_sync_events` 用磁盘元数据判定文件/目录存在性与 `is_dir`（目录 Move 的 `is_dir`
  缺失时回退 DB 节点的 `is_dir`）；删除时 `is_dir` 取 DB 节点 `is_dir` 或其后代存在；DB 完全未知的删除事件跳过。
- **目录**：Create(dir) → worker 递归列文件逐个处理；Delete(dir) → 递归 DB 子树（最深优先）；Move(dir) → 整棵子树改前缀；
  **纯 Modify(dir) 忽略**（Windows 子项变化会附带父目录元数据事件，避免整目录重扫）。
- 忽略：`files/` 之外/空/非法 rel_path；常见临时文件名（每段以 `.~` 或 `~$` 开头、以 `~`/`.swp`/`.swx`/`.tmp`/`.part`/`.partial`/`.crdownload` 结尾）。
- 路径：`strip_prefix(files_root)`（含 canonical 回退）后转 POSIX 相对路径。
- 自写重复：fs_* 的 active 操作也会触发 watcher → active/passive 可能各处理一次，靠执行器幂等兜底（见下）。

### 增量与缓存（W3-C3）
- no-op：`content_hash` 未变且 `parse_status=parsed && index_status=indexed` → **不调用 parser**（只修正父指针等漂移字段）。
- 否则 `parser.parse`（`SidecarParser` 按 `file_id + parser_version + options_hash + content_hash` 查解析缓存，**命中不启 sidecar**；
  内容改回旧版本可命中）→ `RecursiveChunker` → `Embedder`（`Some` 才嵌入，`None` 时 `vector=[]` BM25-only）→
  先 `index.delete` 旧 `chunk_id` 再 `index.upsert` 新点（`index_write_with_retry`）→ `chunk_replace_file` → `file_node`/`file_hash`。
  解析/分块选项与 A 的 `kb::ingest` 同口径。**W4-C1 图片**：`chunk_type=image` 的块不走 `embed_chunks`，而是构造 `ImageRef` 走 `embed_image_chunks`（独立图 `files/<rel_path>`；抽取图 `<document.cache_path>/assets/...`），`IndexItem.model_id` 用 `image_model_id()`；文本块仍走文本模型（与 `kb::ingest` 同分流）。任务开始时 `ensure_collection`（与 ingest 同 cfg）。
- move 不解析不嵌入：只改 `rel_path`/`name`/`parent_id`/`file_hash.rel_path` + `index.update_path`；delete：先 `index.delete` 再 `file_delete`。
- **失败恢复**：单文件失败写 `file_node.error`（`index_status=failed|stale`），记 `task.errors`（≤100）并继续 → `partial_failed`；
  `status.last_error` 只放摘要。失败/悬空文件在后续被动事件、周期 All/手动 All 时因 no-op 条件不满足而被重试（不设单独死信队列）。
  **W5-C1 修正**：`mark_index_stale` 在索引写失败时置 `parse_status=parsed` + `index_status=stale`（解析/分块/嵌入已成功，不留在 parsing）；`index_write_with_retry` 瞬时失败重试成功不重解析；持续失败时 DB 旧块保留，下次 All 重试成功后替换；**delete/update_path/unsupported 清理同样走重试**（此前仅 process_file delete/upsert；并发下 delete 瞬时失败会清元数据但留索引残影）；`sync_service.rs::transient_index_failures_retry_then_stale_file_recovers_on_rescan` 覆盖 upsert 与 delete 两条重试路径。

### 任务取消与恢复（W5-C1，DEC-20261226-60）
- 入口：`SyncServiceImpl::cancel_task(task_id) -> bool` 固有方法（§3.6 trait 不变）；外壳 `kb_cancel_op(op_id)` 在 `kb.cancel` 后可传 **SyncTask.task_id**（`sync_trigger` 返回值；`fs_refresh` 的 `OperationHandle.op_id` 就是 task_id）。未知/已完成 id → `false`（命令仍 Ok 幂等）。
- 令牌：每个任务（手动/事件批次/周期）在领取时登记独立 `CancelToken`（`Shared.cancels`），终态移除；`parser.parse` 收到该 token（`SidecarParser` 会发 cancel/杀子进程并返回 CANCELLED）。
- 检查点：`execute_scope`/`apply_event`/`event_delete` 每个条目/事件前；`process_file` 开始、parse 后（chunk 后）、embed 后、**删旧索引点前**。一旦进入“删旧点→upsert 新点→chunk_replace_file→node indexed”不再响应取消（无半截索引/半截块）。
- 取消时未进入索引写的文件：`parse_status=pending,index_status=pending,error=null`（`mark_cancelled`，不算失败）；旧块/旧索引保留。取消后任务 `status=cancelled`、发 `sync://progress done` 终态帧、释放 `running_task_id`、**不写 `status.last_error`**。
- 事件批次取消：当前事件（可能部分处理，重放幂等）+ 后续事件按原顺序 `requeue_events` 回队首；**不自动重启**（`finalize` 对 cancelled 不调 `maybe_start_next`），`pending_events` 保留，等下一次触发/周期兜底/事件再消费。手动/All/fs_refresh 取消后剩余文件同样由下一次对账恢复（pending 或 parsed+stale 都不是 no-op → 重试）。`stop` 仍不取消运行中任务（仅停 watcher）。

### 事件与进度
- 进度 `sync://progress`：`phase = scanning`（开始）→ `indexing`（逐项，≥200ms 节流合并）→ `done`（终态帧，`done=total`；空任务 `0/0`）。
  收尾顺序：`persist_task` → `record_finish`（清 `running_task_id`、更新 `last_success_at/last_error`）→ 发 `done` 帧 → `maybe_start_next`。
- `status`：`running_task_id / pending_events(queue.len) / watched / interval_secs(AppSettings) / last_success_at / last_error`。
- `fs_refresh` 复用 sync 任务（`OperationHandle.op_id = task_id`），进度走 `sync://progress`。
- 任务状态写入 `sync_task`（storage 的 `sync_task_create/update` 已实现）；`errors[]` 仍只在任务对象/表里（`status.last_error` 是摘要）。

## 边界

- 允许依赖：`contracts`、`core`、`storage`、`pipeline`、`index`、`fs`（+ `notify 8.2.0`→lock 8.2.2、`async-trait`、`serde_json`、`tokio`、`tracing`）
- 禁止：`tauri`、`kb`、`search`、`llm`、`history`
- 事件出口：只用 `EventSink::emit`（BAN-05）；`SyncEvent` 从 `perknow_fs::SyncEventSink` 进来（fs 不依赖 sync）。
- 新依赖按 BAN-20：`notify` 已写 DEC-20261221-51 并登记 `LICENSES/THIRD-PARTY.md`。

## 契约指针

- `contracts/interface-contracts.md` §3.6（服务签名）、§4（`sync_*` 命令）、§5（`sync://progress`）、§7.2（去抖 500ms / 增量时序）
- `contracts/data-model.md` §2.10（同步对象）、§4.2（`sync_task`/`file_node`/`chunk`/`file_hash` DDL）、§4.3（单文件重解析事务）、§5.4（路由表/枚举）
- DEC-20261221-51（notify + 去抖/周期/起停接线）、DEC-20261026-04（监听用 notify）、DEC-20261226-59（active_sync 固定）、**DEC-20261226-60（W5-C1 取消/恢复/重试，W5-C2 大文件性能）**

## 测试

`cargo test -p perknow-sync`：
- 单测 11 条：router 5 条；watcher 6 条（分类、忽略、rename 模式、去抖合并、重命名链/孤立 From、canonical 根别名）。
- 集成 17 条：**W5** 主动/被动 create+modify+delete+move 重放幂等（只解析一次/no-op/不报错、删后重建新 file_id、一个块）；手动 All 取消→终态帧/`last_error` 空/pending→恢复全索引；事件批次取消→当前+后续事件重入队（pending=3）、不自动重启、All 恢复；flaky index 前两次瞬时失败→第 3 次成功、持续失败→stale+旧块保留→下次 All 恢复且新内容命中；真实 sidecar 5001 行 CSV + 约 1MB 图片→索引 ≤30s（本机 ~2.4s）、二次对账 no-op（~75ms、chunk id 不变）；原 manual 增量（no-op 不重解析、单文件 modify 替换旧点、mtime-only 不重解析、新增/删除、目录删除对账）；parser 失败 → partial_failed 且其它文件继续；
  单任务并发（`SYNC_IN_PROGRESS`）+ active 排队消费 + interval 校验与落设置 + start/stop 幂等 + 未注册 KB → `KB_NOT_FOUND`；
  `fs_*` active 事件驱动 create/move/modify/delete；**真实 notify watcher** 发现外部 create/modify/rename(文件+目录)/delete(文件+目录单测/整目录)；
  重复 passive 事件幂等；失败文件在下一条 passive Modify 与 All 重扫后恢复；解析缓存命中不启 sidecar（A→B→A）；`set_interval` 重挂 watcher 与
  `active_sync=false` 门控；**周期 tick 兜底**（忽略规则命名文件只能由 10s tick 的 All 对账捡回）；进度帧 scanning/indexing/done 与空任务终态 0/0。

## 约定

- 公共 API 只从 `src/lib.rs` `pub use`（BAN-09）；错误统一 `perknow_contracts::AppError`。
- `route_event` 必须保持纯函数（不读文件/不写库/不发事件/不调 index/pipeline）；`watcher.rs` 的分类/去抖也是纯函数（除 `build_sync_events` 只读磁盘/DB）。
- 日志/事件无正文、无绝对路径（BAN-16）；`task.errors` 的 path 是库内相对路径。
- 外壳起停：`apps/desktop/src-tauri/src/commands/kb.rs` 的 `kb_open/kb_switch`（start 新库、switch 停旧）、`kb_close/kb_delete`（stop）；watcher 失败不影响 open。
