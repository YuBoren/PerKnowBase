# 验收追溯矩阵（acceptance-traceability）

> 落实立项报告“目标达成判定”第 7 条：目标—需求—验收—责任人—契约—测试 一一对应。
> 状态：Phase-0 骨架（责任人/契约落点已定，测试用例第 1 周起填充）。维护：A 管结构，各 owner 管自己行，D 汇总测试落点。

---

## 1. 功能需求

| FR | 摘要 | 验收 | 主责 | 协作 | 契约落点 | 测试落点 | 状态 |
|---|---|---|---|---|---|---|---|
| FR-01 | 知识库创建与副本隔离 | F-01 | A | C | `CreateKbRequest`、`KnowledgeBase`、`files/` 布局 | `scenarios/kb-create` | 待实现 |
| FR-02 | 知识依据浏览/增删/打开/定位 | F-02 | C | A、D | `FileNode`、`fs_*`、`FileSystemService` | `scenarios/fs-browse`（样例数据：[fixtures](../tests/integration/fixtures/README.md)）；E2E：[knowledge-browser.spec.ts](../tests/e2e/specs/knowledge-browser.spec.ts) | E2E 已实现 |
| FR-03 | 多格式解析、分块、索引（含 xlsx） | F-12 | C | B | `ParsedDocument`、`Chunker`、`FileKind` 矩阵 | `scenarios/parse-matrix`（样例与期望：[fixtures](../tests/integration/fixtures/README.md)）+ `crates/pipeline/tests/sidecar_roundtrip.rs`（W1：txt/md/ipynb） | 待实现 |
| FR-04 | 图片语义解析与以文搜图 | F-11 | C | B | `EmbeddingRecord`、`image` 块、`SourceLocation.image` | `scenarios/image-search`（样例：[fixtures](../tests/integration/fixtures/README.md)）；E2E：[knowledge-browser.spec.ts](../tests/e2e/specs/knowledge-browser.spec.ts) | E2E 已实现 |
| FR-05 | 极简模式 | F-03 | B | D | `SearchRequest/Result/Hit`、`SourceLocation` | `scenarios/search-minimal`；E2E：[search.spec.ts](../tests/e2e/specs/search.spec.ts) | E2E 已实现 |
| FR-06 | 总结模式（含降级） | F-04 | B | D | `SummaryResponse`、`Citation`、`degraded` | `scenarios/search-summary`；E2E：[search.spec.ts](../tests/e2e/specs/search.spec.ts) | E2E 已实现 |
| FR-07 | 测试模式 | F-05 | B | D | `PromptPackage.rendered_prompt` | `scenarios/search-test`；E2E：[search.spec.ts](../tests/e2e/specs/search.spec.ts) | E2E 已实现 |
| FR-08 | 增量同步 | F-06、P-03 | C | B | `SyncEvent/SyncTask`、动作映射 | `scenarios/sync-incremental`（样例：[fixtures](../tests/integration/fixtures/README.md)） | 待实现 |
| FR-09 | 导入导出 | F-07 | A | C、B | `ExportManifest`、ZIP 布局 | `scenarios/export-import` | 待实现 |
| FR-10 | 知识库融合 | F-08 | A | C、B | `MergeRequest`、`merge_op`/`merge_journal` | `scenarios/merge` | 待实现 |
| FR-11 | 多知识库切换 | F-13 | A | D | `kb_switch`、`KbStatus` | `scenarios/kb-switch` | 待实现 |
| FR-12 | 多标签并行检索 | F-09、P-04 | D | B | tab 隔离、`tab_id`、并发预算 | `e2e/multi-tab`（[search.spec.ts](../tests/e2e/specs/search.spec.ts) + [shell.spec.ts](../tests/e2e/specs/shell.spec.ts)） | 已实现（E2E） |
| FR-13 | 检索历史 | F-10 | B | D | `HistoryRecord`、软引用快照 | `scenarios/history`；E2E：[history.spec.ts](../tests/e2e/specs/history.spec.ts) | E2E 已实现 |
| FR-14 | 全局搜索（可选/【扩展】） | 扩展需求 | B | D | `SearchScope.global`（本期拒绝） | 不测 | 扩展 |
| FR-15 | 设置面板 | F-06、F-04 | A | D | `AppSettings`、`KbSettings`、`UpdateKbSettingsResult` | `scenarios/settings`；E2E：[settings.spec.ts](../tests/e2e/specs/settings.spec.ts) | E2E 已实现 |
| FR-16 | LLM API 网关 | F-04 | B | A | `LlmGateway`、`LlmCfg`、`LLM_*` 错误码 | `scenarios/llm-gateway` | 待实现 |
| FR-17 | 多模态与插件化（【扩展】） | 扩展需求 | C | B | `ParsedDocument`/`FileKind`/`IndexService` 扩展点 | 不测 | 扩展 |

## 2. 非功能与专项验收

| 编号 | 指标 | 主责 | 落点 | 测试 |
|---|---|---|---|---|
| P-01 | 极简 p95 ≤ 500ms | B | `SearchResult.elapsed_ms`、索引参数 | `bench/search_p95`（`apps/desktop/src-tauri/tests/perf_it.rs` + `bench/run-perf.ps1`；release 实测 p95 ≈ 16–22ms） |
| P-02 | 嵌入 ≥ 50 页/分钟 | C | `Embedder`、批量参数 | `bench/embed_throughput` |
| P-03 | 单文件增量 ≤ 30s | C | `SyncTask` 计时 | `bench/sync_single` |
| P-04 | 5 标签并发 ≤ 1.5× | B、D | 限流 2/2/1、tab 隔离、查询合批/缓存 | `e2e/multi-tab-perf`（B 基准并发段见 `perf_it.rs`：不同查询 5 并发 p95/single_p50 = 1.12×、同查询 0.60×，后端已达标；端到端口径待 D 确认，见 DEC-20261226-64） |
| P-05 | 空闲内存 ≤ 500MB | A、D | 进程模型、sidecar 空闲回收 | `bench/idle_mem` |
| P-06 | 冷启动 ≤ 5s | A | 启动路径、索引懒加载 | `bench/cold_start` |
| C-01/02 | Win10+ / Ubuntu22.04+ | D、A | 打包与 CI 矩阵 | `e2e/platform-smoke` |
| C-03 | 移动端（【扩展】） | D | 仅保证可构建 | `ci/mobile-build` |
| C-04 | 断网可用（除 LLM） | A | 启动期无外联 | `e2e/offline` |
| NFR-03 | 崩溃不损坏、RTO/RPO | A | WAL、原子 rename、journal 回滚 | `scenarios/crash-recovery` |
| NFR-06 | 密钥加密、不外传 | A、B | `settings_set_llm_secret`、BAN-16 | `scenarios/secret-handling` |
| NFR-09 | 许可证完整 | A | `LICENSES/THIRD-PARTY.md` | CI `licenses` |

## 3. 规则

1. 每个 FR 至少 1 个 integration 场景，否则不得标“已验收”。
2. 验收编号以立项报告 4.1 为准；FR-14（全局搜索）本期不验收，二期再加。
3. 契约变更导致落点变化时，同一 PR 更新本表；冲突以立项报告为准。
