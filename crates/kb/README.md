# perknow-kb（L3）

> owner：A　|　状态：Phase-1 / W4 已实现（W1 建库/入库 + W2 导入导出 + W3 融合初版）　|　契约：见下

## 职责

`KnowledgeBaseService`：建库/打开/切换/关闭/删除、导入导出、融合与回滚、重构编排。

## 边界

- 允许依赖：`contracts`、`core`、`storage`、`pipeline`、`index`、`fs`、`settings`、`sync`
- 禁止：`tauri`、`perknow-search`（禁止编排检索）
- 依赖方向与禁令：`contracts/architecture-boundaries.md` §2/§3.2；违规由 `scripts/check-deps.ps1`、`scripts/check-boundaries.ps1` 拦截。

## 契约指针

- `contracts/interface-contracts.md` §3.1/§7
- `contracts/data-model.md` §2.11/§2.12/§6
- 本 crate 依赖的外部库：`async-trait`、`serde_json`、`zip`（DEC-20261213-36）、`sha2`

## Phase-1 实现状态（W1 + W2）

| 方法 | 状态 |
|---|---|
| `list` | 已实现：注册表顺序；目录缺失时 `status=missing`（不写库）；在途任务填 `in_flight_op` |
| `create` | 已实现“复制副本 → 建库（迁移 + `kb_meta` + `settings`）→ 原子 rename → 注册 → 解析/分块/BM25 索引”：**立即返回句柄**，工作在线程里，结束发 `kb://op-done`；失败清理 `.tmp` |
| `open` | 已实现：校验 `KB_SCHEMA_TOO_NEW`/`KB_CORRUPTED`、更新 `last_opened_at`、发 `kb://changed(meta)` |
| `close` / `switch` | 已实现：关闭幂等；切换失败恢复旧库 |
| `delete` | 已实现：后台删目录 + 注册表，结束发 `kb://op-done`；`keep_export=true` 在 W3 |
| `export` | 已实现：导出当前打开库 → `manifest.json` + `checksums.sha256` + `kb/kb.sqlite3` + `kb/files/**`（`include_cache` 可含缓存）+ `kb/index/**` 索引快照（`include_index=true` 且 `IndexService::snapshot` 成功；失败降级为不含索引并带 `index_warning`）；W5-B1 起快照临时目录用后清理 `.export-tmp`（空时） |
| `import` | 已实现：§2.12 校验顺序 → 解压到 `.import-tmp` → 重写主键/root_dir → 注册 → 有索引快照则 `IndexService::restore(new_kb_id)`，失败/无快照先标 `stale` 再整库重建 BM25；W5-B1 起成功/失败后清理空 `.import-tmp/<id>.tmp` 与 `.import-tmp` 父目录 |
| `cancel` | 已实现：在途任务发 `kb://op-progress`，取消触发 `CANCELLED` 并清理半成品 |
| `merge` | 已实现（W3-A1 初版，`merge.rs`）：`copy`/`move`；冲突 `skip`/`overwrite`/`rename`；`merge_op`+`merge_journal`；失败/取消逆序回滚；`move` 提交后删源库（DEC-20261220-48） |
| `rebuild` | 已实现（W4-A2 初版，`rebuild.rs`）：`ClearCache` → 按旧 chunk id 删索引项 → `reset_files` → `ingest_files`（当前设置）→ `Verify`；每步写 `rebuild_state`，成功清行；`rebuild_for_kb(kb_id)` 供 `kb_rebuild {kb_id}` 生成计划（DEC-20261221-55） |

**入库**：`ingest.rs` 写 `file_node` → 调 C 的 `DocumentParser`/`Chunker` → 交 B 的 `IndexService` 建 BM25；单文件失败写 `file_node.error` 并计入 `partial_failed`。向量通道随 W2-B4 接入。
**导入导出**：`archive.rs`；导出前对 WAL 做 `checkpoint(TRUNCATE)`，导入成功后清空旧 `file_node/chunk` 再重建索引。
**融合/覆盖入库**：`ingest_paths` 只处理指定 rel_path；同一 rel_path 再入库会替换旧节点、旧块与旧索引项。
**未做**：`locks/kb.lock` 文件锁；`exclude_globs`；重建按步骤断点续跑（初版=幂等重跑整库）；嵌入维度变化时的 Qdrant collection 重建（`recreate_collection` 不在 `IndexService` trait 内，见 DEC-20261221-55）。

## 测试

`cargo test -p perknow-kb`（本机若受 MSVC/CL 限制以 CI 为准）。

## 约定

- 公共 API 只从 `src/lib.rs` `pub use` 导出，禁止外部访问私有模块（BAN-09）。
- 错误一律返回 `perknow_contracts::AppError`，不在库里 `unwrap`/`expect`。
- 日志不含正文、密钥、绝对路径（BAN-16）。
