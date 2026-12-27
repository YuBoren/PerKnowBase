# 验收追溯矩阵（acceptance-traceability）

> 落实立项报告“目标达成判定”第 7 条：目标—需求—验收—责任人—契约—测试 一一对应。
> 状态：W5 收口快照（2026-12-26）；W6 由 A 统一负责验收交付（不再按角色拆分）。本表记录已有测试落点与 W6 尚需补齐的真实环境验收项；证据以实际运行的测试/产物为准。

---

## 1. 功能需求

| FR | 摘要 | 验收 | 主责 | 协作 | 契约落点 | 测试落点 | 状态 |
|---|---|---|---|---|---|---|---|
| FR-01 | 知识库创建与副本隔离 | F-01 | A | C | `CreateKbRequest`、`KnowledgeBase`、`files/` 布局 | `crates/kb/src/service.rs`（`create_then_delete_roundtrip`/`registry_survives_reopen`/`failed_create_leaves_no_registry_row`）；E2E：[kb-manage.spec.ts](../tests/e2e/specs/kb-manage.spec.ts) | 已实现（Rust 单测 + E2E mock） |
| FR-02 | 知识依据浏览/增删/打开/定位 | F-02 | C | A、D | `FileNode`、`fs_*`、`FileSystemService` | `crates/fs/tests/fs_service.rs`（7）；`crates/sync/tests/sync_service.rs`；E2E：[knowledge-browser.spec.ts](../tests/e2e/specs/knowledge-browser.spec.ts)（文本预览/图片保护弹层） | 已实现（Rust + E2E mock；真实系统打开见 W6 手工冒烟） |
| FR-03 | 多格式解析、分块、索引（含 xlsx） | F-12 | C | B | `ParsedDocument`、`Chunker`、`FileKind` 矩阵 | `python/parsers/tests/`（112，其中 `test_integration_fixtures.py` 12 fixtures、`test_native_formats.py`、`test_w5_quality.py` 大文件/坏文件隔离）；`crates/pipeline/tests/multiformat_fixtures.rs`、`sidecar_roundtrip.rs`；docs/w4-manual-acceptance.md | 已实现（Python + Rust 真实 sidecar 回归；W6 输出最终格式矩阵/验收报告） |
| FR-04 | 图片语义解析与以文搜图 | F-11 | C | B | `EmbeddingRecord`、`image` 块、`SourceLocation.image` | `crates/pipeline/tests/image_embed.rs`；`crates/index/tests/filter_image_it.rs`；`crates/search/tests/w4_filter_image_it.rs`（真实 CLIP + Qdrant，本机实跑通过）；E2E：[knowledge-browser.spec.ts](../tests/e2e/specs/knowledge-browser.spec.ts)、`search.spec.ts` | 已实现（真实模型/Qdrant + E2E mock） |
| FR-05 | 极简模式 | F-03 | B | D | `SearchRequest/Result/Hit`、`SourceLocation` | `crates/search/tests/w2_search_it.rs`、`w4_filter_image_it.rs`；E2E：[search.spec.ts](../tests/e2e/specs/search.spec.ts) | 已实现（Rust 真实 Qdrant + E2E mock） |
| FR-06 | 总结模式（含降级） | F-04 | B | D | `SummaryResponse`、`Citation`、`degraded` | `crates/search/tests/w2_search_it.rs::summary_*`；`crates/llm/tests/llm_it.rs`；E2E：[search.spec.ts](../tests/e2e/specs/search.spec.ts)、`history.spec.ts`（完整回答快照） | 已实现（mock 网关 + 降级路径；真实 DeepSeek 需配置密钥，见 W6 验收） |
| FR-07 | 测试模式 | F-05 | B | D | `PromptPackage.rendered_prompt` | `crates/search/tests/w2_search_it.rs`；E2E：[search.spec.ts](../tests/e2e/specs/search.spec.ts)、`history.spec.ts`（完整提示词快照） | 已实现 |
| FR-08 | 增量同步 | F-06、P-03 | C | B | `SyncEvent/SyncTask`、动作映射 | `crates/sync/tests/sync_service.rs`（17：主动/被动增删改移、去抖/周期兜底、幂等重放、取消重入队与恢复、失败重试、真实 sidecar 大 CSV+图片）；`crates/sync/src` 单测 11 | 已实现（Rust 真实 sidecar/notify；W5 性能记录见 DEC-60） |
| FR-09 | 导入导出 | F-07 | A | C、B | `ExportManifest`、ZIP 布局 | `crates/kb/src/service.rs::export_then_import_roundtrip`、`export_import_restores_index_snapshot`；`crates/index/tests/snapshot_it.rs`（真实 Qdrant 快照/恢复/体积）；`crates/kb/src/archive.rs` 单测 | 后端已实现（Rust 集成）；W6 补正式导出包演示与 UI 验收 |
| FR-10 | 知识库融合 | F-08 | A | C、B | `MergeRequest`、`merge_op`/`merge_journal` | `crates/kb/src/merge.rs`（copy/move/冲突策略/回滚/取消 5 条 tokio 测试） | 后端已实现（Rust 集成）；W6 补验收演示（如无 UI 入口则记录范围） |
| FR-11 | 多知识库切换 | F-13 | A | D | `kb_switch`、`KbStatus` | `crates/kb/src/service.rs`（open/close/delete 生命周期单测）；E2E：[kb-manage.spec.ts](../tests/e2e/specs/kb-manage.spec.ts)（切换/当前标记/删除）；W5 打开/切换初始对账见 DEC-59 | 已实现（Rust + E2E mock；真实窗口切换见 W6 手工验收） |
| FR-12 | 多标签并行检索 | F-09、P-04 | D | B | tab 隔离、`tab_id`、并发预算 | `apps/ui/src/features/tabs/tab-store.test.ts`（14）；E2E：[search.spec.ts](../tests/e2e/specs/search.spec.ts)、`shell.spec.ts`；后端并发：`apps/desktop/src-tauri/tests/perf_it.rs` | 前端已实现（E2E 22 项通过）；P-04 后端基准达标，真实端到端并发指标见 §2（W6） |
| FR-13 | 检索历史 | F-10 | B | D | `HistoryRecord`、软引用快照、`summary`/`prompt` | `crates/history/tests/history_service.rs`（5，含完整快照仅 get 返回）；`crates/search/tests/w2_search_it.rs`；E2E：[history.spec.ts](../tests/e2e/specs/history.spec.ts) | 已实现（Rust + E2E mock） |
| FR-14 | 全局搜索（可选/【扩展】） | 扩展需求 | B | D | `SearchScope.global`（本期拒绝） | 不测 | 扩展 |
| FR-15 | 设置面板 | F-06、F-04 | A | D | `AppSettings`、`KbSettings`、`UpdateKbSettingsResult` | `crates/settings` 单测 6；`apps/desktop/src-tauri/tests/llm_wiring_it.rs`；E2E：[settings.spec.ts](../tests/e2e/specs/settings.spec.ts)；生成类型一致性 CI `gen-diff` | 已实现（Rust + E2E mock；真实系统凭据库见 W6 手工冒烟） |
| FR-16 | LLM API 网关 | F-04 | B | A | `LlmGateway`、`LlmCfg`、`LLM_*` 错误码 | `crates/llm/tests/llm_it.rs`（10，mock HTTP 鉴权/限流/超时/脱敏/探活）；`apps/desktop/src-tauri/tests/llm_wiring_it.rs`；真实 DeepSeek 可选 `real_deepseek_*`（默认环境变量未配置则不走） | 已实现（mock 全链路；W6 用真实密钥做最终验收） |
| FR-17 | 多模态与插件化（【扩展】） | 扩展需求 | C | B | `ParsedDocument`/`FileKind`/`IndexService` 扩展点 | 不测 | 扩展 |

## 2. 非功能与专项验收

| 编号 | 指标 | 主责 | 落点 | 测试/证据 | 状态 |
|---|---|---|---|---|---|
| P-01 | 极简 p95 ≤ 500ms | B | `SearchResult.elapsed_ms`、索引参数 | `bench/search_p95`（`bench/run-perf.ps1` → `apps/desktop/src-tauri/tests/perf_it.rs`；W5 release 实测 p95 ≈ 16–22ms，详见 `bench/README.md`） | 已达标（本机基准；W6 复测写入性能报告） |
| P-02 | 嵌入 ≥ 50 页/分钟 | C | `Embedder`、批量参数 | `bench/embed_throughput`；W5-C 质量测试有 CSV/XLSX/PDF/DOCX/HTML 单次耗时参考（非吞吐口径）；未单独形成 ≥50 页/分钟报告 | W6 补标准基准与报告 |
| P-03 | 单文件增量 ≤ 30s | C | `SyncTask` 计时 | W5-C 真实 sidecar：5001 行 CSV + 1MB 图片全量同步约 2.36s、二次 no-op 约 75ms（DEC-60）；`crates/sync/tests/sync_service.rs` | 已有证据；W6 汇总到性能报告 |
| P-04 | 5 标签并发 ≤ 1.5× | B、D | 限流 2/2/1、tab 隔离、查询合批/缓存 | B 参考 `perf_it.rs`：不同查询 1.12×、同查询 0.60×（DEC-64）；**A 审计复测当前 HEAD：不同查询 1.86×（30 docs）/2.03×（默认 60 docs）未达 ≤1.5×，同查询 0.88×–1.19×**（见 `bench/README.md` 审计段）；前端 `perf.spec.ts` 只采 mock 交互耗时，不等价于真实并发检索 | **未稳定达标**；W6-A3 复测/优化或如实记录未达标 |
| P-05 | 空闲内存 ≤ 500MB | A | 进程模型、sidecar 空闲回收 | `bench/idle_mem` 尚未采集（W5 未形成报告；模型常驻内存是主要占用） | W6 实测并记录（如超预算需优化/说明） |
| P-06 | 冷启动 ≤ 5s | A | 启动路径、索引懒加载 | `--self-check` 是模型/资源自检不是窗口冷启动；打包 `-Smoke` 记录自检耗时；需用真实窗口从启动到可交互测量（`bench/cold_start`） | W6 实测；不得以 self-check 替代窗口冷启动 |
| C-01/02 | Win10+ / Ubuntu22.04+ | D、A | 打包与 CI 矩阵 | CI `rust` matrix（ubuntu/windows）单测；便携包仅 Windows x64；实际 Win10+/Ubuntu22.04 安装与手工冒烟未完成（`compat-checklist.md` 管理员项未回填） | W6 兼容验收/限制说明 |
| C-03 | 移动端（【扩展】） | D | 仅保证可构建 | 不验收（扩展） | 扩展 |
| C-04 | 断网可用（除 LLM） | A | 启动期无外联 | 便携包本地启动/检索设计上不依赖网络；断网手工验收未形成记录 | W6 离线冒烟并记录 |
| NFR-03 | 崩溃不损坏、RTO/RPO | A | WAL、原子 rename、journal 回滚 | `crates/kb/src/merge.rs` 回滚/取消测试、`crates/kb/src/archive.rs` 错误处理、`crates/storage` 迁移/WAL；无完整断电/进程崩溃恢复演练 | W6 补故障注入/恢复验收 |
| NFR-06 | 密钥加密、不外传 | A、B | `settings_set_llm_secret`、BAN-16 | `crates/llm/tests/llm_it.rs`（错误脱敏）、`apps/desktop/src-tauri/tests/llm_wiring_it.rs`（设置+内存凭据库）、`crates/settings` secret 测试 | 已实现并回归（真实系统凭据库 W6 手工确认） |
| NFR-09 | 许可证完整 | A | `LICENSES/THIRD-PARTY.md` | `scripts/check-licenses.ps1` 通过；W5-A2 已复核随包 ORT/Qdrant/模型并登记 | 已通过（W6 随最终包复核清单） |

## 3. 规则

1. 每个 FR 至少 1 个 integration 场景，否则不得标“已验收”；W5 收口表中“后端已实现/E2E mock”不自动等同于最终验收，真实桌面/安装包/性能报告类证据由 W6 由 A 统一补齐。
2. 验收编号以立项报告 4.1 为准；FR-14（全局搜索）本期不验收，二期再加。
3. 契约变更导致落点变化时，同一 PR 更新本表；冲突以立项报告为准。
4. W6 起任务不再按 A/B/C/D 拆分，所有验收、打包、报告、演示与缺陷收敛由 A 统一执行（见 STATUS §3）。

---

## W6 实测补充（2026-12-27，含当晚优化复测，详见 [w6-acceptance-report.md](w6-acceptance-report.md)）

- 优化（DEC-20261227-65）：图片塔延迟加载 + ORT CPU arena 关闭 + 检索类型默认「文本」。
- NFR-01：P-01 p95 **52.65ms**（p50 33.93ms，≤500ms ✓）；P-02 **≈247 文件/分钟**（≥50 ✓）；P-03 既有实测 2.36s（≤30s ✓）；P-04 日常节奏（≥1s 间隔，`human_cadence_1s`）**1.50×**（边界）；严格同时并发不同查询 p95/single_p50 **2.18×** 仍 >1.5×（同查询 1.03×、p95/p95 1.41×、绝对 p95 73.98ms）→ 按用户 2026-12-27 口径“尽力优化、不作阻塞”。
- **P-05 空闲 WorkingSet 190.1MB ✓（≤500MB；优化前 1126.2MB）**；**P-06 日常启动 4677.4ms ✓（≤5000ms；优化前全新 profile 6864.3ms；首启 7501.4ms 仅参考）**；`Services::new` 3273→650ms；图片塔首次按需加载 ≈2.32s。
- 测试数据 §E:\test\测试数据§：native 解析 **22/22 成功、861 块、0 警告**（txt/md/pdf/docx/xlsx/csv/html/json/cpp/h/jpg/png）。
- 本地 LLM §http://localhost:8080/v1§ 探活 200（llama.cpp，§qwen3-5-4B-Q4_K_M.gguf§）；真实 UI 总结调用/全部人工 UI 走查、管理员 UAC、断网、万文件规模、Win10/Ubuntu 桌面/Fedora 实机仍待用户手动（清单见验收报告 §6）。
- 本次复跑（优化后）：pipeline lib 24 / storage 12 / settings 6 / kb 13 / history 5 / sync_service 17 测试全过；fmt/clippy 通过；UI 65 tests、E2E 23 passed；5 个校验脚本 PASS；便携包重打（685,908,944 B，sha256 6b926761…ef40）+ -Smoke 通过。

### 验收反馈修复（2026-12-27 下午，DEC-20261227-66）
- 文本类筛选排除 PDF/DOCX 抽取图片块（chunk_types 非 image），后端跳过图片向量通道（文本检索不加载 CLIP）；文本筛选 image_hits=0。
- BM25：jieba 逐词析取 + 标点清洗 + rel_path 子串正则（CJK 词 boost 3.0）→ CSV/XLSX 文件名可检索；回归 `crates/index/tests/bm25_query_it.rs` 2 条。
- PDF sidecar request_timeout 60→300s（548 页 PDF 抽取图解析约 113s）；群论/group theory 命中 Discrete PDF。
- 建库锁：UI 锁定到 kb://op-done + 双击 ref 锁；后端 create KB_BUSY 串行。状态栏中文（索引：就绪/索引中/索引需重建；同步：空闲/同步中）。
- 验证：index/kb 13/search lib 7 通过；UI 65、E2E 23 passed；fmt/clippy 通过。

### 验收反馈修复（二轮，2026-12-27 晚，DEC-20261227-67）
- KbManagePage 新增导入（ZIP）/导出/融合 UI 入口（kb_import / kb_export / kb_merge）。
- “图片”筛选 = chunk_types ["image"]（file_types 不限）→ 含 PDF/DOCX 抽取图；文本/全部不变。
- 新增 crates/search/src/glossary.rs：中英双语别名表 17 条，BM25 查询扩展（vector 保持原查询）；search lib 9、bm25_query_it 3（含双语别名）通过；E2E 24 passed、UI 65。
- 限制：别名表经验性、非通用翻译；泛化跨语言召回需更强模型或翻译层。

### 验收反馈修复（三轮，2026-12-27 晚，DEC-20261227-68）
- rebuild/merge 的 take_opened 后自动恢复：全局 useKbReopenAfterOp hook 在 kb://op-done 后 kb_switch 当前 kbId（失败清空）。
- index://status：settings.update_kb requires_rebuild → Stale；rebuild worker Indexing → Idle/Stale（失败/取消）。
- KbAdvancedSettings：页内待重建提示（原因 old→new + 立即重建/稍后）；策略/字段注释（标注 semantic/parent_child/ast 与 recursive 等价）；“更换 Embedding 模型…”说明按钮（限制：需 env+重启，无热切换）。
- 导出无反应：capabilities 增 dialog:allow-save；save()/open() 包 try/catch。
- 验证：UI 65 + E2E 24；kb 13 / settings 6；fmt/clippy。

### 便携包完善（2026-12-27 晚，DEC-20261227-69）
- 便携包内嵌 Python 3.12.1 解析运行时（scripts/prepare-python-runtime.ps1 → resources/python/；services.rs sidecar_config 优先随包 Python；LICENSES §1c PSF-2.0）；解包 import 通过；-Smoke exit 0。
- docs/portable-readme.txt 重写：<app_data>=%APPDATA%\com.perknowbase.desktop（非 %LOCALAPPDATA%）；模型格式/ONNX 输入输出/维度；环境变量；SmartScreen（Unblock-File / 更多信息-仍要运行 / SHA-256 校验）；删除 W4 术语，改写 MinerU 表述。
- 新包 704,641,727 B，SHA-256 36ea30ac…8949。

### 便携包双击无反应（2026-12-27 晚，DEC-20261227-70）
- 根因 Low Mandatory Level（仓库/受限解压目录）→ exe 低完整性 → WebView2 无法在 %LOCALAPPDATA% 建目录 → 0x8000FFFF 退出；管理员 High IL 可启动；非 SmartScreen。
- 修复：随包 `启动 PerKnowBase.cmd`（复制 exe+ort 到 %LOCALAPPDATA%\PerKnowBase，PERKNOW_RESOURCES_DIR 指向本包 resources，WEBVIEW2_USER_DATA_FOLDER 指向 LocalAppData）；README 情况 A/B（SmartScreen vs Low IL）与 icacls 检查。
- 实测（Low IL 仓库内、非管理员）：launcher 启动后窗口标题 PerKnowBase、MainWindowHandle≠0、WS≈193MB。新包 704,642,711 B，SHA-256 873e805d…6493。

### 便携包反馈（2026-12-27 晚，DEC-20261227-71）
- sidecar spawn 加 Windows CREATE_NO_WINDOW（0x08000000）→ 不再弹 python.exe 控制台（关闭窗口杀死 sidecar 导致解析失败）。
- KB create worker 发 index://status（Indexing 进度 → 最终 Idle/Stale）。
- 随包 Python sidecar 协议实测：initialize OK；md/xlsx/548 页 PDF（106.9s）parse OK。E:\test\测试数据 建库失败根因=关闭 python 窗口杀 sidecar。
- 验证：kb 13 / pipeline 24 lib tests、clippy/fmt；新包重打。

### 便携包建库 4/4 失败（2026-12-27 晚，DEC-20261227-72）
- 现象：4 md 建库 failed（INTERNAL sidecar 内部异常），无 cache。根因：随包 python.exe 继承 Low 标签 → 低完整性 → 不能写 AppData 的解析缓存 → PermissionError，sidecar 包成 -32099。
- 修复：services.rs bundled_python_exe 把 <resources>/python 复制到 <app_data>/python-runtime（普通完整性，带 stamp 源变才重拷）；sidecar_config 优先用它。
- 验证：Medium 副本 parse 用户 KB 实际 md → OK 45 blocks、cache 写入成功；launcher 启动实机生成 python-runtime（962 文件）且窗口正常。新包 704649184 B，sha bde864162a33cee0b6ef0055d93527f2f97953ccd066c5001449ef74623215a2。旧失败库需删库重建或重建索引。

### 融合与同步并发 / SYNC_IN_PROGRESS（2026-12-27 晚，DEC-20261227-73）
- 现场：融合 20:07:30→20:14:08；融合中 20:10:38 的 manual sync 任务卡在 running（total 0），内存占位不释放 → 后续刷新 SYNC_IN_PROGRESS。
- 修复：sync_trigger 见 KbStatus::Busy → KB_BUSY；kb_merge/kb_rebuild 前 ensure_sync_idle（有同步运行→KB_BUSY）并 sync.stop 停 watcher；UI 刷新遇 SYNC_IN_PROGRESS → 等待既有同步完成再刷新。
- 速度：4 md 建库 ~18s；融合 6m38s 主要 548 页 PDF（~5m18s 解析+嵌入）与 xlsx 51s。旧卡住状态重启清除。新包 704656354 B，sha c3704c24fa3f831e023411a9f06f0ce42fa873d93299e28f62f6532ff7c052e2。
