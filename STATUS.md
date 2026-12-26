# STATUS — 项目进度与交接

> **用途**：新会话/新成员的第一站，回答“现在做到哪、下一步做什么、卡在哪”。只写**当前状态**，不写历史与理由。
> **状态**：`未开始` / `进行中` / `待审核` / `完成` / `阻塞`。
> **写法**：只列未完成与进行中；完成项直接删除（记录留在 git、PR、`decisions.md`）；任务用可执行短语，不转载契约细节或评审编号。

## 1. 当前状态

| 项 | 值 |
|---|---|
| 阶段 | **Phase-1 / W5：质量收敛** |
| 契约版本 | `0.1.7` 已冻结（2026-12-25，历史完整快照；`SCHEMA_VERSION=3`）；下一增量走 `0.1.8`，流程见 `contracts/README.md` §2/§3 |
| 分支 | `ybr`（开发分支；`master` 稳定） |
| 当前里程碑 | W5：CI/打包、Qdrant/ORT/模型分发、E2E、检索与同步质量收敛、性能指标（A/C/B/D 已交付） |
| 本地启动 | 普通模式用 `powershell -ExecutionPolicy Bypass -File scripts/run-desktop.ps1`；约定见 [`AGENTS.md`](AGENTS.md) §11，执行要点见 §6 |
| 更新日期 | 2026-12-26（W5-A/C/B/D 完成；B 交付检索热路径/冷启动预热与快照导出 DEC-63/64，D 交付前端 E2E 22 用例 + 兼容冒烟/性能采集） |

W4（多格式 + 图片 + 历史/设置）已完成并收尾：A 完成索引快照导入导出、`kb_rebuild` 编排、设置导入导出与 0.1.6 契约落版；B 完成 `IndexService::snapshot/restore`（Tantivy + Qdrant 组合快照）、多语种 CLIP 图片向量化与 `SearchFilters` 全链路；C 完成 PDF/docx/html/csv/xlsx/图片 native 解析、图片块嵌入分流，并修复 sidecar 长路径缓存失败；D 完成历史 UI、设置导入导出与通用/高级设置、多格式/图片结果展示。W4 收尾确认 `DEC-20261221-56/57` 为 Accepted，`contracts/data-model.md` §5.2 已改为 native 解析路径；`onnx` 分支保护已由仓库管理员确认（W4-X2 完成）。

W4 验收反馈修复（2026-12-25，见 DEC-20261225-58）：历史“复现”改为页内展示当次保存的 `result_summary`/`hits` 快照，不再重检索、不占检索标签；`active_sync=false` 只关闭应用内 `fs_*` 主动触发，外部资源管理器变化仍由 watcher/周期兜底自动同步；设置页补齐存储地址/历史上限/混合权重/RRF/档位并加悬浮说明，检索请求实时读取 `top_k`/`preview_chars`/通道与权重，导入设置后自动刷新；新增知识库高级配置（分块策略可编辑，Embedding 当前固定只读展示）、三模式类型筛选（全部/文本/图片）、返回条数下拉、非文本预览“强制显示”门禁、图片改名后块摘要/跳转定位同步、DOCX 页级定位、建库目录图形化选择。

W4 验收续修（2026-12-26，见 DEC-20261226-59，契约 0.1.7/schema 3）：历史 `HistoryRecord` 新增可选 `summary`/`prompt` 快照（migration 0003）；总结/测试模式“复现”显示当时完整回答/提示词包，旧记录回退摘要并提示；历史命中点击与检索命中统一为文本内置预览、非文本保护/操作弹层（系统应用打开/定位/手动更新/删除/强制显示），不再系统应用直开；`active_sync` 固定 true 并移除设置开关，打开/切换库即增量对账，watcher 约 500ms 去抖即时响应外部变化，周期仅兜底；旧 DOCX 由 `native-2` + migration 0003 标记 `parse_status=pending,index_status=stale` + 打开对账重解析修复，旧数据 UI 兜底 `P1`。

W5（质量收敛）进展：A 完成便携包/自检/许可复核/模型 profile（DEC-61/62），C 完成同步取消/幂等恢复与大文件解析质量（DEC-60）；**B 完成 W5-B1/B2 并收尾遗留两项 🔴**（检索热路径/并发/冷启动预热、P-04 达 1.12×、快照 856→107MiB，DEC-20261226-63/64）；D 完成 E2E 实跑（22 用例）与兼容冒烟/性能采集。

## 2. Phase-1 里程碑

| 周 | 目标 | 出口判据 |
|---|---|---|
| W1 | 文本 MVP（已完成） | 建库（txt/md/ipynb）、BM25 检索、UI 极简检索 |
| W2 | 极简模式闭环（已完成） | 混合检索（BM25+向量+RRF）、手动增量同步、多标签与行号跳转 |
| W3 | 总结/测试 + 自动同步（已完成） | LLM 总结带引用跳转；测试模式输出提示词；监听触发四类变更 |
| W4 | 多格式 + 图片（已完成） | PDF/docx/html/xlsx/csv/图片可解析检索；历史 UI；设置导入导出；索引快照 |
| **W5** | 质量收敛 | CI/打包/Qdrant/ORT/模型分发；性能与并发达标；E2E 与兼容冒烟 |
| W6 | 验收交付 | 安装包、导出包、性能报告、格式矩阵、验收脚本 |

> 周次与人员职责见 [`任务分工建议.md`](任务分工建议.md) §四；目录与 crate 见 [`docs/project-structure.md`](docs/project-structure.md)。

## 3. W5 任务看板

### A — 平台与知识库

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W5-A1 | Windows 打包与资源分发 | 完成 | `scripts/package-windows.ps1` 产出 `dist/PerKnowBase-0.1.0-win-x64.zip`（654 MB，便携包）：exe + exe 同目录 `onnxruntime.dll` 1.17.3 + `resources/qdrant/bin/qdrant.exe` 1.20.4 + `resources/models/{distiluse,multilingual-clip-vit-b32}` + `resources/manifest.json`(size/sha256) + `self-check.cmd`；应用侧模型目录 env→app_data→随包回退、ORT 自动写 `ORT_DYLIB_PATH`、Qdrant 首次启动 seed 到 `<app_data>/qdrant/bin`；`-NoModels` 瘦包（受控下载）；`-Smoke` 解压后全新 app_data 跑 `--self-check` 通过（exit 0, ok=true, distiluse 768/supports_images=true）。DEC-20261226-61 |
| W5-A2 | CI / 质量门禁与许可复核 | 完成 | CI 作业保持全绿（含 `onnx` required check，管理员已确认）；打包产物冒烟：便携 zip 解压→全新 app_data→`--self-check` exit 0/`ok=true`（probe_dim=768）；`LICENSES/THIRD-PARTY.md` 复核：ORT 1.17.3（MIT）、Qdrant 1.20.4（Apache-2.0）、distiluse/CLIP 模型条目（size+sha256 与本机文件一致）、Python §1b 齐全；移除从未引入的 qdrant-client 计划行，新增 W5-A1 随包组件复核注记 |
| W5-A3 | 多模型 Embedding 运行时与模型切换 | 完成 | `ConfiguredEmbedder` 装配层 profile：`PKE_EMBED_MODEL_ID`/`PKE_EMBED_DIM`/`PKE_IMAGE_MODEL_ID` 覆盖 model_id/dim（缺省=distiluse 768 + CLIP 512）；每次嵌入校验向量长度==声明 dim，不符 → `EMBED_FAILED`；`--self-check` 真实 probe 报 `probe_dim`；`default_kb_settings` 同步读 env，新库 `vector_model/vector_dim` 一致；旧库不一致由检索前 `rebuild_vectors` 自动重建；本地验证 768 匹配 ok=true / 1024 不匹配 exit 2。DEC-20261226-62；限制：设置页仍只读、图片塔维度固定 512 |

### B — 检索与 AI

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W5-B1 | 检索性能、并发与降级收敛 | 完成 | 极简装配不解析 LLM；collection 校验缓存（重建/恢复失效）；无图库跳过 CLIP；`chunk_get_many` 批量块读；查询缓存 + 8ms/目标 5 动态合批（同批去重、查询塔 8 线程、关 memory pattern/自旋）；桌面历史后台写线程（独立连接、`synchronous=NORMAL`）；启动 `prewarm` + `[perf]` 指标日志；抽取图重建缓存路径修复；`recreate_collection` 维度变化测试。P-01 混合 p50 15.6ms/p95 16.6ms；**P-04 5 标签不同查询 p95/single_p50 = 1.12×（同查询 0.60×），达标**。基准 `bench/run-perf.ps1` + `tests/perf_it.rs`（DEC-20261226-63/64 Proposed） |
| W5-B2 | 快照与导入导出性能验证 | 完成 | 实测（release，两命名向量）：collection 单段收敛（`default_segment_number=1` + WAL 4MiB，旧库自动 PATCH 合并）后 `qdrant.snapshot` **107.06 MiB**（原 856 MiB；旧库约 163 MiB）、Tantivy 0.14 MiB、快照 **0.73s**；zip **1.03 MiB**/打包 **0.44s**/`.export-tmp` 峰值 **108 MiB**；导入 **1.57s**（解包 0.32s + restore 1.25s）；快照下载边写边算 SHA-256、清理 `.export-tmp`/`.import-tmp` 残留空目录（DEC-20261226-63/64） |

### C — 数据管线与同步

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W5-C1 | 同步幂等与解析失败恢复 | 完成 | 同步任务取消（`SyncServiceImpl::cancel_task` + `kb_cancel_op` 转发，parser/分块/嵌入/索引写前检查点；取消→`cancelled`+done 终态帧、`last_error` 不写、节点回退 pending、旧索引保留；事件批次当前+后续事件原序重入队、不自动重启、下次触发/周期对账恢复）；`mark_index_stale` 置 `parse_status=parsed`；集成补测 5 条：主动/被动 create+modify+delete+move 重放幂等（不重复解析/无重复块/不报错、删后重建新 file_id）、手动 All 取消+终态+恢复、事件批次取消重入队+恢复、flaky index 瞬时重试成功/持续失败 stale+旧块保留+下次恢复、真实 sidecar 大文件性能；sync 17 集成+11 单测全绿（DEC-20261226-60 Proposed） |
| W5-C2 | 多格式解析质量与性能收敛 | 完成 | Python native 大文件收敛：CSV 字段上限临时 16 MiB（大单元格）、PDF 单页异常→该页 PARTIAL 警告继续其余页（整份坏/加密仍 PARSE_FAILED）；`test_w5_quality.py` 9 条（CSV 20k×8、XLSX 3000+500 行、PDF 80 页、DOCX 600 段+120×4 表、HTML 4000 块、2MiB 图片仅元数据、坏大 xlsx/pdf/docx 隔离后 server 继续可用；本机 CSV ~92ms/XLSX ~605ms/PDF ~102ms/DOCX ~1756ms/HTML ~128ms）；长路径 assets 写入/原子覆盖回归 `test_write_assets_supports_long_paths_and_replaces_atomically`；真实 sidecar 5001 行 CSV+1MB 图片全量同步 ~2.36s、二次 no-op ~75ms；Python 112 单测 + `multiformat_fixtures` + `sidecar_roundtrip` 全绿（DEC-20261226-60） |

### D — 前端

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W5-D1 | E2E 实跑 | 完成 | 安装 Chromium；`tests/e2e/` 注入 mock Tauri IPC 层（`mocks/tauriMock.ts`+`fixtures.ts`）+ 6 组 spec（壳/建库/三模式检索+引用跳转/历史/设置/多格式图片）共 22 用例全绿（vite preview + Chromium）；修复 `playwright.config.ts` webServer 路径与 host 两处 Phase-0 缺陷 |
| W5-D2 | 兼容冒烟与性能指标 | 完成 | `tests/e2e/compat-smoke.ps1` 复用 `--self-check`：文本/图片模型与 Qdrant 有/缺失边界逐字段断言通过、冷启动自检 ~1.7s；`compat-checklist.md` 记录管理员/WebView2/断网手动项（管理员部分待用户提权回填）；`perf.spec.ts` 采集前端交互耗时入 `artifacts/perf-report.json` |

### 跨角色

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W5-X1 | `0.1.8` 契约增量 | 完成 | 评估结论：W5-A 的打包/自检/模型 profile 均为环境变量或 CLI 参数（`--self-check`），不改 Tauri 命令/DTO/表；契约保持 0.1.7（无需 0.1.8） |

## 4. 后续里程碑任务提纲

| 周 | A | B | C | D |
|---|---|---|---|---|
| W6 | 安装包；导出包；交付文档 | 性能报告；检索验收 | 格式矩阵；同步验收 | 验收脚本；演示；缺陷收敛 |

## 5. 阻塞与待决

> 已实现或已形成约定的运行事项统一见 [`AGENTS.md`](AGENTS.md) §11，执行要点摘要见 §6。

当前无未解决阻塞：W4 的索引快照真 Qdrant 测试、sidecar round-trip 本机失败均已修复并在 2026-12-22 收尾验证通过；`onnx` 分支保护已由管理员确认。W5 计划工作项与风险点见 §3（打包/模型分发、快照性能、维度变化重建、E2E）。

- **CI `ci.yml` 的 `push: branches: [main]` 与默认分支 `master` 不一致（A 的 CI 配置）**：直推 master 不触发 CI（目前靠 PR 流程已够用）；建议 A 顺手把 `main` 改为 `master`，或确认保留现状。
- **DEC-20261226-63/64 待复核（B）**：均 Proposed；DEC-63 涉及 A（storage 端口/`history_trim`/`set_synchronous_normal`/`Sha256Context`/kb 临时目录清理、tokio `rt-multi-thread`）、C（pipeline 查询缓存/合批、rebuild 抽取图路径）、D（P-04 口径）；DEC-64 为 P-04 并发达标（后端 p95/single_p50 1.12×，同查询 0.60×）与快照体积收敛（856→107MiB，契约/格式不变）的收尾修复，待 C/D 复核；请 D 在 `e2e/multi-tab-perf` 确认端到端口径。
- **W5-C 交接已确认（A，2026-12-26）**：`kb_cancel_op` 已转发 `services.sync.cancel_task(&payload.op_id)`（未知 id 幂等，不改 DTO/契约/命令表）；DEC-20261226-60 → Accepted。同步取消语义与 A 侧无冲突。

## 6. 交接约定

**接手执行要点**（完整约定见 [`AGENTS.md`](AGENTS.md) §11）：

- 普通模式启动用 `powershell -ExecutionPolicy Bypass -File scripts/run-desktop.ps1`；不要直接 `cargo run`（仓库低完整性标签使进程为 Low IL，AppData 与 `ShellExecuteW` 会被拒）。
- 启动前确保文本模型、图片模型与 ORT：首次运行执行 `scripts/fetch-embedding-model.ps1`（文本 `distiluse-base-multilingual-cased-v2` → `<app_data>/models/distiluse-base-multilingual-cased-v2/`；图片 `multilingual-clip-vit-b32` → `<app_data>/models/multilingual-clip-vit-b32/`，约 602 MiB）；ORT 1.17.3 动态库由 `ORT_DYLIB_PATH`/`PERKNOW_ORT_DYLIB` 提供（`run-desktop.ps1` 会探测 `%LOCALAPPDATA%\PerKnowBase\onnxruntime.dll` 与仓库 `.tmp\ort-win`）。任一模型或运行库缺失会直接启动失败，不回退纯文本/占位。
- 完整混合检索需确认 `<app_data>/qdrant/bin/qdrant(.exe)` 存在；缺失时自动 BM25-only 属预期降级。旧库/旧 collection 首次检索会按文本+图片模型自动重建向量索引（`rebuild_vectors`，首次可能较慢）。
- LLM：设置页启用后使用 `AppSettings.llm` + 系统凭据库密钥（`settings_set_llm_secret`）；默认 `enabled=false` 可用开发兜底环境变量 `PKE_LLM_*`；无配置时总结模式降级为拼接上下文。
- 导出默认含索引快照（`kb/index/**`、`manifest.index.tantivy=true`）；快照失败降级为不含索引并带 `index_warning`，导入优先 `restore`，失败/无快照则整库重建。Qdrant 快照体积/耗时与磁盘峰值为 W5 性能项（W5-B2）。
- 历史“复现”只展开本页保存的快照；总结/测试模式新记录通过 `history_get` 显示完整 `summary`/`prompt`（不重新检索/LLM），旧记录回退 `result_summary`/hits 并提示。`history_list` 为轻量列表；`alive=false` 仅禁止跳转，摘要仍按当时内容展示；历史快照不随文件改名/删除改写。命中点击统一：文本内置预览，非文本保护/操作弹层。
- 自动同步常开：应用内 `fs_*` 写操作始终主动触发（`active_sync` 兼容字段固定 true，无设置开关）；外部变化由 `notify` watcher（约 500ms 去抖）即时同步，`interval_secs` 只是漏事件/离线时周期兜底，不是正常同步等待周期；打开/切换库时立即触发一次增量对账；手动“刷新/手动更新”始终可全量对账。
- 设置保存后：检索默认值（`search.top_k`/`display.preview_chars`/`search.default_hybrid`/`rrf_k`）对新检索生效；固定 Embedding 模型当前只读，分块策略变更需重建索引；DOCX 定位为近似页（`P.pdf`），PDF 为真实页。
- 新依赖按 BAN-20 先 DEC + `LICENSES/`（W4-C1 Python sidecar 依赖已登记 §1b）；模型与 ORT/Qdrant 的分发/打包归 W5。sidecar 集成测试（`sidecar_roundtrip`、`multiformat_fixtures`）需 Python 能 import `perknow_parsers` 且 W4 依赖已安装（本机已装；`cargo test -p perknow-pipeline --test sidecar_roundtrip` 已验证通过）。
- W5 打包：`powershell -ExecutionPolicy Bypass -File scripts\package-windows.ps1 -Smoke`（完整便携包含模型，解压→`--self-check`）；`-NoModels` 瘦包；`-SkipBuild` 复用 release exe。产物在 `dist/`（不入库）。自检也可单跑：`PerKnowBase.exe --self-check --self-check-out self-check.json`（exit 0=通过，2=资源/模型不可用）。
- W5 可选模型：`PKE_EMBED_MODEL_ID`/`PKE_EMBED_DIM`/`PKE_IMAGE_MODEL_ID` 声明当前文本/图片模型身份与维度（缺省 distiluse 768 + CLIP 512）；输出维度与声明不一致直接 `EMBED_FAILED`；旧库首次检索自动 `rebuild_vectors`。图片塔维度固定 512，设置页仍只读展示模型。
- W5 回归：`cargo test -p perknow-sync --offline`（17 集成含取消/幂等/失败恢复/大 CSV+图片真实 sidecar）、`python -m unittest discover -s python/parsers/tests -t python/parsers`（112，含 `test_w5_quality.py` 大文件与坏文件隔离）；取消同步任务：`kb_cancel_op(op_id=sync_task_id 或 fs_refresh 的 op_id)`，取消后下一次周期/手动刷新/事件恢复。

- 性能基准（W5-B）：`bench/README.md` + `bench/run-perf.ps1` 驱动 `apps/desktop/src-tauri/tests/perf_it.rs`（`PKE_PERF=1`，真实模型/Qdrant/解析器，缺一失败，默认 release）；`PKE_PERF_LOG=1` 额外输出 `[perf] search_prepare`。参考结果见 `bench/README.md`（P-01 余量充足；P-04 不同查询 5 并发 p95/single_p50 = 1.12× 达标，同查询 0.60×）。
- 启动预热与历史写入（W5-B）：窗口创建后后台执行 `Services::prewarm()`（文本/图片查询各一次 + 拉起 Qdrant，日志 `[perf] prewarm ...`）；桌面端检索历史由后台 `pke-history-writer` 线程 FIFO 落库（独立 SQLite 连接、`synchronous=NORMAL`，检索命令不再等 fsync），历史页可能极短延迟看到最新一条；直连 `HistoryService` 的测试仍同步。
- 检索热路径（W5-B）：极简检索 `build_minimal_search_service` 不解析 LLM/密钥；`IndexStore` collection 校验进程内缓存（重建/恢复失效）；无图片块的库跳过 CLIP 文本塔；候选块 `chunk_get_many` 批量读；文本/图片查询嵌入 64 槽缓存 + 8ms/目标 5 动态合批（同批相同查询去重；查询塔 8 线程/关 memory pattern/自旋）；抽取图重建按解析缓存目录定位（`<kb_root>/cache/<file_id>/<parser-hash>/<content_hash>/assets/...`）。
- 快照与导出导入（W5-B2）：新建 collection 设 `default_segment_number=1` + WAL 4MiB，旧 collection 在 `ensure_collection`/快照前自动 PATCH 为单段并等待优化器合并；新库 `qdrant.snapshot` 约 107 MiB（旧库合并后约 163 MiB；残余为 2 个命名向量 + payload 各 32MiB 页文件），导出临时峰值约 108 MiB；快照下载流式写盘并同步算 SHA-256；导出/导入结束清理 `.export-tmp`/`.import-tmp` 空目录。

**新会话阅读顺序**：`AGENTS.md` §1 → 本文件 → `decisions.md` §3 索引 → 与任务相关的契约/代码。

**更新规则**：

1. 同一阶段内保留 完成 状态（便于对照进度）；阶段收尾时把本阶段完成项汇总后删除，替换为下一阶段任务，保证同一阶段看板分工一致。
2. 每条任务一行，写“做什么 + 完成判据”，不转载契约或评审编号。
3. 影响他人的取舍写 `decisions.md`，本文件只留一句“见 DEC-xxx”。
4. 阻塞写清“缺什么、谁解、下一步”；新增根文件/目录同步更新 `docs/project-structure.md`（`AGENTS.md` §4.3）。
