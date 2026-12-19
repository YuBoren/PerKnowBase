# perknow-search（L3）

> owner：B　|　状态：W3：混合检索 + 真实 LLM 总结（`with_llm`）；历史写入待接　|　契约：见下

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
| `filters` | W1 做**内存后过滤**（`file_types`/`rel_path_prefix`/`chunk_types`）；`mtime_after` 无索引字段，返回 `FILTER_MTIME_UNSUPPORTED` 警告，不静默忽略（§4.4.2 F6） |
| `rank` | 过滤后重新编号，保证 0-based 连续 |
| `kb_id` 未注册 | `KB_NOT_FOUND`（不再拿 `index_version=0` 糊过去） |

## 契约指针

- `contracts/interface-contracts.md` §3.8/§7.3
- `contracts/data-model.md` §2.7/§2.8
- 本 crate 依赖的外部库：（Phase-1 按 DEC 引入：serde_json 等）

## 测试

```bash
cargo test -p perknow-search
```

`tests/w2_search_it.rs` 跑真实闭环：`SqliteKbRepo` + `IndexStore`（Tantivy，`PKE_QDRANT_BIN` 存在时含 Qdrant）+ `SearchServiceImpl`，
断言 RRF 融合、向量/仅 BM25 降级、提示词包、降级总结、取消与 mode 校验。
`tests/w2_search_it.rs` 已入库；`hybrid_rrf_with_qdrant` 需要真 Qdrant（未设 `PKE_QDRANT_BIN` 时打印 `[skip]` 并跳过），其余用例不依赖外部进程。

## 约定

- 公共 API 只从 `src/lib.rs` `pub use` 导出，禁止外部访问私有模块（BAN-09）。
- 错误一律返回 `perknow_contracts::AppError`，不在库里 `unwrap`/`expect`。
- 日志不含正文、密钥、绝对路径（BAN-16）。
