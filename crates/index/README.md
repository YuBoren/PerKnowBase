# perknow-index（L2）

> owner：B　|　状态：W2 已落地 Qdrant 向量通道（HTTP REST）；快照/恢复在 W4　|　契约：见下

## 职责

Qdrant/Tantivy 适配、Qdrant 进程生命周期与端口回退、快照、BM25 分词（唯一索引出口）。

## 边界

- 允许依赖：`perknow-contracts`、`perknow-core`
- 禁止：`tauri`、`rusqlite`、`perknow-storage`、`perknow-pipeline`（BAN-04/BAN-13）
- 依赖方向与禁令：`contracts/architecture-boundaries.md` §2/§3.2；违规由 `scripts/check-deps.ps1`、`scripts/check-boundaries.ps1` 拦截。

## 已实现（W1）

| 模块 | 内容 |
|---|---|
| `model.rs` | Tantivy 8 字段 schema（契约 §3.2）、`Bm25Hit`、STORED 字段的 JSON 编解码 |
| `bm25.rs` | 建索引（幂等）、`upsert`（按 `chunk_id` 先删后加）、`delete`、`update_path`（delete+add）、`search`（jieba 分词，解析失败退化为短语） |
| `proc.rs` | Qdrant 进程：端口 6333→6342→系统分配、`create_new` 排他锁 + `runtime.json` 探活与残留接管、`/readyz` 200ms×30s、`/healthz`、优雅关闭（`taskkill` 不带 `/F` → 超时强杀） |
| `qdrant.rs` | W2 向量通道（手写 HTTP REST，不引 `qdrant-client`）：建/校验 collection、points upsert（批 64 `wait=true`）、delete、payload 改 `rel_path`、search（`with_payload=true` 回传元信息）、列 collection |
| `service.rs` | `IndexService`：`ensure_collection`（Tantivy + Qdrant）、双写 `upsert`、两路 `delete`/`update_path`、`search_vector`；`Bm25Searcher` / `VectorSearcher` 富命中端口 |

**行为边界（都是刻意的，不要当 bug 改回去）**：

- **读路径不建索引**：`search`/`doc_count` 对未建索引的库返回 `INDEX_UNAVAILABLE`，不会凭空造目录、也不会返回「0 命中」。
- **向量批次**：批内全部带向量 → 先 Qdrant 后 Tantivy 双写；全部为空向量 → 只写 Tantivy（BM25-only 降级）；**混批（部分有向量）→ `INDEX_UNAVAILABLE`**，拒绝半写。
- **装配**：`IndexStore::new` = BM25-only；`IndexStore::with_qdrant` = 强制启用向量通道；`with_qdrant_if_installed` = 仅当 `<app_data>/qdrant/bin/qdrant(.exe)` 存在才启用（桌面壳用这个，队友不装 Qdrant 也能跑）。
- **`ensure_collection` 维度不一致 → `INDEX_VERSION_MISMATCH`**；索引写入失败由调用方 `kb::ingest` 标 `index_status=stale`。
- **`kb_id` 走 `validate_kb_id`**：只允许 `[0-9a-z_-]`，挡住 `..`/绝对路径（`PathBuf::join` 会把整段路径替换掉）。
- **每批新建 writer + 全量 commit**：调用方须按 ≥100 条/批调用；逐条调用在 10 万块规模下会慢到不可用（W2 再换常驻 writer）。

## 契约指针

- `contracts/data-model.md` §3（§3.1.1 进程契约）
- `contracts/interface-contracts.md` §3.7
- 依赖：`tantivy 0.26.2` + `tantivy-jieba 0.21.0`（**必须成对**，见 DEC-20261208-32）

## 测试

```bash
cargo test -p perknow-index                       # BM25 索引用例
PKE_QDRANT_BIN=/e/dev/qdrant/qdrant.exe cargo test -p perknow-index -- --test-threads=1
```

- `tests/qdrant_channel_it.rs`：collection 建/幂等/维度校验、双写 upsert、向量检索、更新 `rel_path`、删除、混批拒绝、BM25-only 降级。
- 真 Qdrant 用例未设 `PKE_QDRANT_BIN` 时跳过并打印 `[skip]`。
- 集成测试已入库（`tests/qdrant_channel_it.rs`）；需要真 Qdrant 的用例未设 `PKE_QDRANT_BIN` 时打印 `[skip]` 并跳过（CI 即此路径），`bm25_only` 相关用例无外部依赖。

## 约定

- 公共 API 只从 `src/lib.rs` `pub use` 导出，禁止外部访问私有模块（BAN-09）。
- 错误一律返回 `perknow_contracts::AppError`，不在库里 `unwrap`/`expect`。
- 日志不含正文、密钥、绝对路径（BAN-16）。
