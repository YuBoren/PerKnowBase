# perknow-fs（L3）

> owner：C　|　状态：W2 已实现（`fs_*` 8 条命令可用）　|　契约：见下

## 职责

`FileSystemService`（`contracts/interface-contracts.md` §3.4）：知识依据浏览/增删/移动/打开/对账，
路径安全、写磁盘后发 `SyncEvent{source: active}`。**不**直接调 `index`/`pipeline`（由 `perknow-sync` 消费事件）。

## 模块

| 文件 | 内容 |
|---|---|
| `src/ports.rs` | `FileSystemService` trait + 外壳注入点：`KbLocator`（当前打开库的根/共享 `SqliteKbRepo`）、`SyncEventSink`（交给 sync）、`RefreshScheduler`（`fs_refresh` → sync 任务） |
| `src/service.rs` | `FsServiceImpl`：list/add_files/add_folder/remove/move/open/reveal/refresh |
| `src/tree.rs` | 目录节点维护、`ensure_dir_node`（建目录行 + 修正 `parent_id`）、BFS 枚举、磁盘遍历、扩展名→`FileKind` 映射（与 pipeline 同表） |
| `src/system.rs` | `open_external`/`reveal` 的系统默认应用/资源管理器调用（Windows explorer / macOS open / Linux xdg-open） |
| `tests/fs_service.rs` | 真实临时目录 + 真实 SQLite 的集成测试（7 条） |

## 行为口径（W2）

- **先磁盘、再 `file_node`、最后**发 `SyncEvent{source: Active}`；解析/索引/状态由 sync 事件任务更新。
- `add_files`：同内容（hash 相同）→ `skipped`；重名不同内容或目标在 DB 里已有陈旧节点 → `failed[PATH_CONFLICT]`，**不覆盖**。
  `add_folder`：递归复制（跳过符号链接），目标同名目录已存在则合并，文件按同规则跳过/冲突；事件只按**文件**发。
- `remove`：成功才发 `delete`（`is_dir` 标明目录）；不存在/越界记 `failed`。**不**删 DB（sync 的 `index_delete → meta_delete`）。
- `move_entries`：只用 `std::fs::rename`（同库同卷）；目标父目录必须存在；冲突/移到自身/目录移进自身记 `failed`；
  成功发 `move`（`old_rel_path` 必填，`is_dir` 标明目录）。DB 路径与索引路径由 sync 更新。
- `list_children` 是**只读**方法：按 `rel_path` 的父目录分组（`tree::all_nodes`），不写库；`total/has_more` 按分页计算，`limit` 缺省/超过都夹到 200；0.1.3 前按 `rel_path` 排序。
- `open_external` 的 `at`（行/页/图片提示）在 W2 **不**传给系统默认应用（尽力而为语义）；路径缺失/不是文件 → `PATH_NOT_FOUND`。
  `reveal` 任一缺失即 `PATH_NOT_FOUND`（无部分成功）；多路径时定位第一个（其余已做存在性校验）。
- `refresh`：`rel_dir=None` → `SyncScope::All`；`Some(dir)` → `Paths{rel_paths:[dir]}`。返回的 `OperationHandle`
  与 sync 任务**共用 id**（`op_id = task_id`，`kind = fs_refresh`），进度走 `sync://progress`（见 DEC-20261219-40）。

## 目录节点表示（0.1.3 前，见 DEC-20261219-40）

`file_node` 没有 `is_dir` 列；本 crate 约定目录节点为
`kind=other, ext=null, content_hash=null, size=0, parse_status=skipped`（`tree::is_dir_node`）。
`ensure_dir_node` 在增/移/同步写路径上补建目录节点并修正 `parent_id`；W1 `ingest` 写的扁平节点
（所有 `parent_id=null`、无目录行）在第一次 refresh/sync 后自愈——**在此之前根目录列表看不到仅由嵌套文件隐含的目录**
（需 A 的 `kb::ingest` 补目录行，或 W4 浏览器先触发 `fs_refresh`）。0.1.3 落地后改为写/读 `is_dir` 并恢复目录优先排序。

## 边界

- 允许依赖：`contracts`、`core`、`storage`（+ `async-trait`）
- 禁止：`tauri`、`pipeline`、`index`、`sync`、`search`、`kb`
- 依赖方向与禁令：`contracts/architecture-boundaries.md` §2/§3.2；违规由 `scripts/check-deps.ps1`、`scripts/check-boundaries.ps1` 拦截。
- 事件出口：`EventSink` 只用于 sync 的 `sync://progress`；fs 只发内部 `SyncEvent`（经 `SyncEventSink`），不直接 emit。

## 契约指针

- `contracts/interface-contracts.md` §3.4（服务）、§4（`fs_*` 命令）、§7.2
- `contracts/data-model.md` §1.2/§2.2（文件节点）、§2.15/`AddResult`/`RemoveResult`/`MoveResult`、§5.4（同步事件）
- 本 crate 未新增第三方依赖（`std::fs`/`std::process` 足够；`notify` 属 W3，待 DEC + LICENSES）

## 测试

`cargo test -p perknow-fs`：7 条集成测试（add_files 跳过/冲突、add_folder 结构与分页、remove 文件/目录/越界、
move 文件/目录/冲突/移进自身、list 校验、refresh 调度与句柄）。测试数据放在 `CARGO_TARGET_TMPDIR` 下并自行清理。

## 约定

- 公共 API 只从 `src/lib.rs` `pub use` 导出，禁止外部访问私有模块（BAN-09）。
- 错误一律返回 `perknow_contracts::AppError`，不在库里 `unwrap`/`expect`。
- 日志不含正文、密钥、绝对路径（BAN-16）；失败明细的 `source`/`from` 按契约允许带调用方给的路径。

## 外壳接入（`apps/desktop/src-tauri/src/services.rs`）

`OpenKbLocator`（`KbLocator`，只暴露当前打开的库：`KbServiceImpl::current/current_repo`）、
`SyncRefreshScheduler`（`RefreshScheduler` → `SyncServiceImpl::trigger`）；
`commands/fs.rs` 的 8 个 `#[tauri::command]` 已在 `lib.rs::invoke_handler` 注册，`commands/table.rs` 标 `Implemented`。
