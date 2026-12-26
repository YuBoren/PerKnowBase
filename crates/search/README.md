# perknow-search（L3）

> owner：B　|　状态：W5 完成：混合检索 + 真实 LLM 总结 + 历史写入端口 + 向量重建 + 热路径/并发收敛（DEC-20261226-63）　|　契约：见下

## 职责

`SearchService` 三模式编排、BM25+向量+RRF、`PromptBuilder`、引用校验。

## 边界

- 允许依赖：`contracts`、`core`、`storage`、`index`、`pipeline`（仅 `Embedder` 端口，F1 方案①）、`llm`
- 禁止：`tauri`、`pipeline` 的解析/分块端口、`kb`、`fs`、`sync`
- 依赖方向与禁令：`contracts/architecture-boundaries.md` §2/§3.2；违规由 `scripts/check-deps.ps1`、`scripts/check-boundaries.ps1` 拦截。

## 已实现（W2）

| 项 | 说明 |
|---|---|
| `SearchService::search` | 极简模式：BM25 + 向量（各 top50）→ 加权 RRF → 过滤/截断 → 取 `chunk.content` 补预览 → `SearchResult` |
| 降级规则 | `Hybrid` 任一路不可用/失败 → 单路返回并置 `retrieval.degraded=true` + 警告（`VECTOR_CHANNEL_UNAVAILABLE`/`BM25_CHANNEL_UNAVAILABLE`）；`VectorOnly` 不可用 → `INDEX_UNAVAILABLE`，不偷偷用 BM25 顶替；`Bm25Only` 只走 BM25 |
| `SearchService::summarize` | 检索 → `PromptBuilderImpl` → `LlmGateway::complete` → 解析并校验 `[n]` 引用 → `SummaryResponse`（`degraded=false`，带 `citations`/`usage`/`model`）；网关缺失 → `LLM_NOT_CONFIGURED` 降级；调用失败 → `LLM_CALL_FAILED` 降级；引用缺失/越界 → `LLM_CITATIONS_INVALID` 降级 |
| `SearchService::build_prompt` | 测试模式：返回 `PromptPackage`（`context_blocks`/`instructions`/`rendered_prompt`/`hit_refs`/`token_estimate`/`truncated`），不调 LLM |
| `SearchService::cancel` | 通过共享 `SearchCancels` 登记表取消在途请求；未知/已完成 id 幂等 `Ok` |
| 预览 | 按 `preview_chars`（80..=2000）截断，尽量从首个命中词开始；`include_preview=false` 返回空串（契约要求不得为 null） |
| 高亮 | 预览内查询串（含空白分词）的字节半开区间，最多 32 段，落在字符边界 |
| 校验 | 查询 1..=500 字符、`top_k` 1..=50、`scope=global`、`mode` 与命令不一致、hybrid 权重和≠1(±1e-3)、`rrf_k` 越界 → `SEARCH_INVALID_REQUEST`；取消 → `SEARCH_CANCELLED` |
| `filters` | W4-B2 全链路：`file_types`/`rel_path_prefix` 下推 Tantivy，`file_types`/`chunk_types` 下推 Qdrant；`chunk_types`（BM25）与 `mtime_after`（元数据库 `file_node.mtime`，含下界）在融合前按元数据库过滤，候选按 50→2000 分批过采样；非法时间 → `SEARCH_INVALID_REQUEST`；不再产生 `FILTER_MTIME_UNSUPPORTED` |
| 图片/以文搜图 | W4-B2：向量通道同时查 `content`（distiluse 768）与 `image`（多语种 CLIP 512）两个命名向量，按 RRF 秩合并；W5-B1 起仅当 `repo.has_image_chunks(kb_id)` 为真时才跑 CLIP 文本塔（纯文本库省一次推理）；图片块由 chunker 产出 `chunk_type=image`，`rebuild_vectors` 同步重算图片向量 |
| 热路径（W5-B1） | 并发检索先 `await` 向量通道（让 `OnnxEmbedder` 查询合批），再做 BM25；候选块一次 `chunk_get_many` 取回（替代逐条 `chunk_get`）；极简命令在装配层走 `build_minimal_search_service`（不解析 LLM/密钥） |
| 重建抽取图（W5-B1） | `rebuild_vectors` 对 `assets/...` 抽取图按 `<kb_root>/cache/<file_id>/<parser-hash>/<content_hash>/assets/...` 解析（不再只拼 `files/`）；探不到时回退并由嵌入器明确报 `EMBED_FAILED` |
| `rank` | 过滤后重新编号，保证 0-based 连续 |
| `kb_id` 未注册 | `KB_NOT_FOUND`（不再拿 `index_version=0` 糊过去） |
| 历史写入（W3-B2） | `HistoryRecorder` 端口（`with_history` 注入，`search` 不直接依赖 `history` crate）；minimal/summary/test 成功后写入一条历史（`history_id` UUIDv7、`result_summary` ≤200 字、`hits` ≤20、`preview` ≤240 字）；失败只记错误码不影响结果 |
| 语义召回（W3-B5） | 已删除 `expand.rs` 小词表查询扩展；`doctors↔doctor`、`apple↔苹果` 由真实多语种嵌入模型（DEC-20261219-48）承担 |
| 重建索引（W3-B5） | `rebuild_vectors(repo, index, embedder, kb_id)`：重建 Qdrant collection、按元数据块重算向量并 upsert、回写 `kb_meta.vector_model/vector_dim`、`index_version+1`；无向量通道显式 `INDEX_UNAVAILABLE` |

## 契约指针

- `contracts/interface-contracts.md` §3.8/§7.3
- `contracts/data-model.md` §2.7/§2.8
- 本 crate 依赖的外部库：（Phase-1 按 DEC 引入：serde_json 等）

## 测试

```bash
cargo test -p perknow-search
```

- `tests/w2_search_it.rs`：真实闭环 `SqliteKbRepo` + `IndexStore` + `SearchServiceImpl`，覆盖 RRF 融合、向量/仅 BM25 降级、提示词包（含预算截断/模式校验单测）、真实/降级总结、取消、历史写入端口（三模式写历史、失败不影响检索）；`hybrid_rrf_with_qdrant` 需要真 Qdrant（未设 `PKE_QDRANT_BIN` 时 `[skip]`）。
- `tests/w3_rebuild_it.rs`：真实 Qdrant 下验证旧模型/旧维度 collection → `rebuild_vectors` 重建、元数据对齐、检索命中、幂等、无向量通道失败（需要 `PKE_QDRANT_BIN`，否则 `[skip]`）。
- `tests/w3_semantic_search_it.rs`：真实语义模型 + Qdrant 的召回验证（`PKE_EMBED_MODEL_DIR` + `ORT_DYLIB_PATH` + `PKE_QDRANT_BIN`，缺一 `[skip]`）：英文 `apple` → 中文“苹果”文档（无 BM25 词面命中）、`doctors` → `doctor`、混合模式跨语种召回。
- `tests/w4_filter_image_it.rs`：`SearchFilters` 全链路（60 块压满 top50 时 `chunk_types`/`mtime_after` 仍可召回、组合过滤、非法时间）；真实 CLIP + Qdrant 以文搜图（中文 `折线图` 命中 `pics/diagram.png`、`chunk_types=image` / `file_types=markdown` 过滤）。

## 约定

- 公共 API 只从 `src/lib.rs` `pub use` 导出，禁止外部访问私有模块（BAN-09）。
- 错误一律返回 `perknow_contracts::AppError`，不在库里 `unwrap`/`expect`。
- 日志不含正文、密钥、绝对路径（BAN-16）。
