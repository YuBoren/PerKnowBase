# perknow-index（L2）

> owner：B　|　状态：W5 完成（W4：Qdrant 文本+图片命名向量/过滤下推/snapshot/restore；W5：collection 校验缓存、快照流式 SHA-256）　|　契约：见下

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
| `service.rs` | `IndexService`：`ensure_collection`（Tantivy + Qdrant 多向量）、双写 `upsert`、两路 `delete`/`update_path`、`search_vector`、`snapshot`/`restore`；`Bm25Searcher`（含过滤命中端口） / `VectorSearcher`（文本 + 图片命中端口） |
| `qdrant.rs` | W2 向量通道 + W4-B1 快照（创建/流式下载/校验 sha256/删除服务端快照/流式 multipart 上传/恢复后 payload rekey）+ W4-B2 多命名向量（`content`=文本 dim，`image`=图片 512）与 payload 过滤下推（DEC-20261221-52/53） |
| `bm25.rs` | W4-B2 `search_filtered`：`file_types`/`rel_path_prefix` 下推为 Tantivy 布尔子句；W4-B1 快照复制与恢复 rekey（改写文档 `kb_id`） |

**W4 行为边界**：

- **collection 多向量**：新建/校验的 collection 必须同时有 `content`（size=dim）与 `image`（size=512）；旧 collection 缺 `image` → `INDEX_VERSION_MISMATCH`（触发重建，不就地改配置——Qdrant PATCH 不支持新增向量名）。
- **图片点**：`IndexItem.chunk_type=image` 的向量写 `image` 命名向量且必须 512 维；文本块写 `content`；同 collection 单快照包含两者。
- **快照目录**：`out/tantivy/**` + 可选 `out/qdrant.snapshot`（对齐 `data-model.md` §6）；`out` 非空 → `PATH_CONFLICT`；Qdrant 快照流式读写并按服务端 sha256 校验、校验后删除服务端临时快照；恢复失败语义：缺目录 `PATH_NOT_FOUND`，缺/损坏/旧 schema `INDEX_VERSION_MISMATCH`，传输/通道问题 `INDEX_UNAVAILABLE`。
- **过滤**：`file_types`/`rel_path_prefix` 推给 Tantivy，`file_types`/`chunk_types` 推给 Qdrant；`chunk_types`（Tantivy 无字段）与 `mtime_after` 由检索层结合元数据库补过滤（候选过采样）。
- **W5-B1 collection 校验缓存**：`IndexStore` 进程内记录已校验的 `(kb_id, VectorCfg)`；`ensure_collection` 命中即返回（热路径不再打 Qdrant HTTP）；`collection_verified(kb_id, cfg)` 供装配层快判；`recreate_collection`（维度变化重建）与 `restore` 会失效对应缓存。
- **W5-B2 快照流式哈希与体积收敛**：`download_collection_snapshot` 边写盘边算 SHA-256（`perknow_core::Sha256Context`），返回 `(size, sha256)`；collection 创建时收敛为单段（`optimizers_config.default_segment_number=1`）+ WAL 4MiB，旧库在 `ensure_collection` 时自动 PATCH 优化器配置、快照前再等合并完成，小库 `qdrant.snapshot` 从约 856MiB 降到约 107MiB（旧库约 163MiB）；快照目录/文件名仍为 `tantivy/` + `qdrant.snapshot`（契约 §6/格式不变）。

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
- `tests/snapshot_it.rs`：Tantivy-only 快照/恢复与 rekey、目标目录校验、缺/损坏快照；真实 Qdrant 快照/覆盖恢复/`kb_id` rekey/损坏 tar 显式失败（需 `PKE_QDRANT_BIN`）。
- `tests/filter_image_it.rs`：Tantivy `file_types`/`rel_path_prefix` 下推；Qdrant `image` 命名向量检索与 `file_types`/`chunk_types` 过滤（需 `PKE_QDRANT_BIN`）。
- `tests/w5_collection_cache_it.rs`：collection 校验缓存、`recreate_collection` 维度 4→8 重建与旧规格 `INDEX_VERSION_MISMATCH`、`restore` 失效缓存（需 `PKE_QDRANT_BIN`）。
- 真 Qdrant 用例未设 `PKE_QDRANT_BIN` 时跳过并打印 `[skip]`。
- 集成测试已入库（`tests/qdrant_channel_it.rs`）；需要真 Qdrant 的用例未设 `PKE_QDRANT_BIN` 时打印 `[skip]` 并跳过（CI 即此路径），`bm25_only` 相关用例无外部依赖。

## 约定

- 公共 API 只从 `src/lib.rs` `pub use` 导出，禁止外部访问私有模块（BAN-09）。
- 错误一律返回 `perknow_contracts::AppError`，不在库里 `unwrap`/`expect`。
- 日志不含正文、密钥、绝对路径（BAN-16）。
