# perknow-kb（L3）

> owner：A　|　状态：Phase-1 / W1 已实现（建库 → 解析/分块 → BM25 → 关闭/删除）　|　契约：见下

## 职责

`KnowledgeBaseService`：建库/打开/切换/关闭/删除、导入导出、融合与回滚、重构编排。

## 边界

- 允许依赖：`contracts`、`core`、`storage`、`pipeline`、`index`、`fs`、`settings`、`sync`
- 禁止：`tauri`、`perknow-search`（禁止编排检索）
- 依赖方向与禁令：`contracts/architecture-boundaries.md` §2/§3.2；违规由 `scripts/check-deps.ps1`、`scripts/check-boundaries.ps1` 拦截。

## 契约指针

- `contracts/interface-contracts.md` §3.1/§7
- `contracts/data-model.md` §2.11/§2.12/§6
- 本 crate 依赖的外部库：`async-trait`、`serde_json`（W2 起按 DEC 引入 zip 等）

## Phase-1 / W1 实现状态

| 方法 | 状态 |
|---|---|
| `list` | 已实现：注册表顺序；目录缺失时 `status=missing`（不写库） |
| `create` | 已实现“复制副本 → 建库（迁移 + `kb_meta` + `settings`）→ 原子 rename → 注册 → 解析/分块/BM25 索引”：**立即返回句柄**，工作在线程里，结束发 `kb://op-done`；失败清理 `.tmp` |
| `open` | 已实现：校验 `KB_SCHEMA_TOO_NEW`/`KB_CORRUPTED`、更新 `last_opened_at`、发 `kb://changed(meta)` |
| `close` / `switch` | 已实现：关闭幂等；切换失败恢复旧库 |
| `delete` | 已实现：后台删目录 + 注册表，结束发 `kb://op-done`；`keep_export=true` 在 W2 |
| `import`/`export`/`merge`/`rebuild` | 未实现（W2/W3，返回 `INTERNAL`） |

**W1 入库**：`ingest.rs` 写 `file_node` → 调 C 的 `DocumentParser`/`Chunker` → 交 B 的 `IndexService` 建 BM25；单文件失败写 `file_node.error` 并计入 `partial_failed`。向量通道/W2 同步另接。
**未做**：`locks/kb.lock` 文件锁（需要 flock 能力，见 STATUS §5）；`exclude_globs`（随解析管线）；导入导出/融合/重构（W2/W3）。

## 测试

`cargo test -p perknow-kb`（本机若受 MSVC/CL 限制以 CI 为准）。

## 约定

- 公共 API 只从 `src/lib.rs` `pub use` 导出，禁止外部访问私有模块（BAN-09）。
- 错误一律返回 `perknow_contracts::AppError`，不在库里 `unwrap`/`expect`。
- 日志不含正文、密钥、绝对路径（BAN-16）。
