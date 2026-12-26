# perknow-storage（L2）

> owner：A　|　状态：Phase-1 / W2 已实现（连接、迁移、注册表、元数据/块、导入导出辅助）　|　契约：见下

## 职责

SQLite 连接与 PRAGMA、迁移执行与账本、`MetadataRepo`/`AppRepo` 端口与实现、事务边界（唯一 SQL 出口）。

## 边界

- 允许依赖：`perknow-contracts`、`perknow-core`
- 禁止：`tauri`、`qdrant-client`、`tantivy`、`ort`、任一 L3（BAN-03）
- 依赖方向与禁令：`contracts/architecture-boundaries.md` §2/§3.2；违规由 `scripts/check-deps.ps1`、`scripts/check-boundaries.ps1` 拦截。

## 契约指针

- `contracts/interface-contracts.md` §3.3
- `contracts/data-model.md` §4
- `crates/storage/migrations/README.md`
- 本 crate 依赖的外部库：rusqlite（bundled）/ serde_json / serde / thiserror

## Phase-1 / W1 实现状态

| 模块 | 内容 |
|---|---|
| `conn` | 打开/只读打开、`journal_mode=WAL`、`foreign_keys=ON`、`busy_timeout=5000`、单事务闭包 |
| `migrations` | app / kb 两条链（脚本 `include_str!` 编译期嵌入）、账本 + checksum 校验、`SCHEMA_VERSION` 上限 |
| `app_repo` | `app_settings` 单行读写、`kb_registry` 列表/读取/upsert/状态/最近打开/删除 |
| `kb_repo` | `kb_meta` 读写与 `index_version` 自增、`file_node` upsert/get/delete/children、`file_hash`、`chunk` 替换/读取、库级 `settings` 读写、`tx`；导入导出辅助：`checkpoint_wal`（WAL 打包）、`rekey`（导入换主键）、`reset_files`/`stats_refresh`（重建索引前后） |

**W3 已落地的调用方实现**（DEC-20261219-49/48）：
- `history_insert`/`history_list`/`history_get`/`history_delete`/`history_trim`：历史读写、SQL 过滤（query/mode/from/to）、`created_at DESC` 分页、裁剪（先条数后字节）。`history_hit.alive` 读取时按当前 `chunk` 表现算（快照块仍在块表 ⇔ 文件存在且内容未变；快照字段不改写）。
- `kb_meta_set_vector(kb_id, model_id, dim)`：重建索引后回写 `vector_model/vector_dim`（内部端口，DEC-20261219-48）。
`sync_task_create/update` 已在 0.1.3 实现。`journal_append`/`merge_op_put`/`rebuild_state_put` 仍为占位（W3/W4 调用方落地）。
migration 链：kb `0001_init` + `0002_file_is_dir` + `0003_history_snapshots`，`SCHEMA_VERSION=3`。

**W5-B1 检索性能辅助（DEC-20261226-63，无表结构变化）**：
- `chunk_get_many(kb_id, ids)`：端口默认逐条兼容测试替身；`SqliteKbRepo` 单 SQL `IN`（每批 ≤400），检索一次取回候选块。
- `has_image_chunks(kb_id)`：端口默认 `true`；`SqliteKbRepo` 走 `idx_chunk_kb_type`，无图片块的库跳过 CLIP 查询推理。
- `history_trim` 快速路径：先聚合 count/bytes，未超限直接返回；超限仍走原逐条精确删除。
- `set_synchronous_normal()`：仅桌面后台历史写线程的独立连接使用（WAL + `NORMAL`，提交不 fsync；主连接仍 `synchronous=FULL`，KB 数据结构不变）。

**排序（0.1.3）**：`file_children` 按 `is_dir DESC, rel_path` 返回，目录在前、同组按相对路径稳定排序（DEC-20261206-31）。

## 测试

`cargo test -p perknow-storage`（本机若受 MSVC/CL 工具链限制，以 CI 的 `rust` 作业为准）。
时间转换（RFC 3339 ↔ epoch 毫秒）的单测在 `crates/core`。

## 约定

- 公共 API 只从 `src/lib.rs` `pub use` 导出，禁止外部访问私有模块（BAN-09）。
- 错误一律返回 `perknow_contracts::AppError`，不在库里 `unwrap`/`expect`。
- 日志不含正文、密钥、绝对路径（BAN-16）。
