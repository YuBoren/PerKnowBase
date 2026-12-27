# 决策日志（decisions.md）

> **作用**：异步、版本化的上下文沉淀。会影响对方模块的决定，先写这里，再改契约，再改代码；聊天里的结论不算数。
> **日志版本**：`v1.16`　|　**基线**：`contract_version = 0.1.7`　|　**最近更新**：2026-12-26
> **追加式**：条目只允许改 `状态` 与追加 `后续` 行，不删除、不改写既成事实。历史版本由 git 提供。
> 阅读方式：先看 §3 索引，找与自己模块相关的 `Accepted` 条目，按“影响”执行。

---

## 1. 使用规则

### 1.1 必须写 DEC 的情形

1. 改动或新增 `contracts/` 中被多方消费的字段、命令、事件、表、枚举。
2. 与立项报告字面不一致的实现选择（含“按更合理解释”）。
3. 新增/替换第三方依赖，或升级会改变行为的版本。
4. 豁免 `architecture-boundaries.md` 的禁令。
5. 改变共享模块语义（`contracts/`、`crates/contracts`、`crates/core`、migrations、`lib/tauri-api`、`components/`、CI）。
6. 改变跨模块时序或所有权（谁调谁、谁写哪张表、谁负责哪项验收）。
7. 影响性能、隐私、许可的取舍。

不必写：自己模块内部实现、错别字、纯链接修复、已被现有 DEC 覆盖且无偏离的实现。

### 1.2 流程（全异步）

1. 复制 §2 模板，追加到 §4 顶部，编号 `DEC-YYYYMMDD-NN`，状态 `Proposed`。
2. 提 `[dec]` PR（只需链接条目与 `Affects:`）。
3. 在条目的 `通知` 字段列出受影响 owner，并在 PR 描述 `Notify:`。
4. 受影响 owner 在 `确认` 字段追加同意或异议。
5. 无异议 → 改 `Accepted` → 才能合并契约/代码 PR。

| 变更等级 | 响应窗口 | 超时 |
|---|---|---|
| 普通 / MINOR | 24h 响应 | 48h 无异议视为同意 |
| MAJOR / 表结构 / 安全隐私 / 许可 | 必须显式确认 | 不适用，48h 未响应升级同步评审 |
| 紧急（阻塞集成日） | 立即，可事后补 | 标 `emergency`，48h 内补评审 |

状态机：`Proposed → Accepted`；异议转 `Disputed`；被替代转 `Superseded(by DEC-…)`；放弃转 `Rejected`；长期未决转 `Deferred`（写解冻条件）。

### 1.3 版本化与归档

- 每条记录 `契约版本`（生效版本或 `target:x.y.z`）。
- 每季度或每次契约 MAJOR 时打 tag `contract-vX.Y.Z`，并刷新 §3 索引。
- 文件超过 ~1500 行按年归档为 `docs/decisions/archive-YYYY.md`，主文件保留索引与近 12 个月条目（移动，不删除）。

---

## 2. 条目模板

```markdown
### DEC-YYYYMMDD-NN <一句话标题>

- 日期 / 决策者 / 状态 / 契约版本
- 影响模块 / 通知 / 确认 / 关联（DEC、BAN、PR）

**决策**：结论 + 关键细节（字段名、默认值、顺序）。

**理由**：2–3 条。

**影响**：
- [ ] 模块 X：动作，截止周
- [ ] 契约/CHANGELOG/测试

**回滚**：失败时如何退回。
```

---

## 3. 索引

| 编号 | 标题 | 状态 | 影响 | 契约版本 |
|---|---|---|---|---|
| DEC-20261227-73 | W6 融合与同步并发：融合/重建期间拒绝 sync_trigger（KB_BUSY）并停 watcher；有同步在跑时拒绝融合/重建；UI 刷新遇 SYNC_IN_PROGRESS 改为等待既有同步 | Accepted | A、C、D | — |
| DEC-20261227-72 | 便携包建库 4/4 失败根因：随包 python.exe 继承 Low 标签 → 低完整性进程无法写 AppData 解析缓存（sidecar 内部异常）→ 启动前把 runtime 复制到 <app_data>/python-runtime 以普通完整性运行 | Accepted | A、C | — |
| DEC-20261227-71 | W6 便携包反馈：sidecar 子进程 CREATE_NO_WINDOW（消除 python.exe 黑窗/关闭致解析失败）、建库期间推送 index://status | Accepted | A、C | — |
| DEC-20261227-70 | 便携包双击无反应根因：Low Mandatory Level 继承（WebView2 无法建窗）→ 随包“启动 PerKnowBase.cmd”（复制 exe 到 %LOCALAPPDATA% 普通完整性启动）+ README 说明 | Accepted | A、D | — |
| DEC-20261227-69 | W6 便携包完善：内嵌 Python 3.12 解析运行时（免装 Python）、用户向 README 重写（app_data 路径/模型格式/SmartScreen）、移除 W4 术语 | Accepted | A、C、D | — |
| DEC-20261227-68 | W6 验收反馈（三轮）：重建/融合后自动重开当前库、index://status 状态事件、高级配置注释与待重建提示、导出 save 权限 | Accepted | A、B、C、D | — |
| DEC-20261227-67 | W6 验收反馈（二轮）：补 UI 导入/导出/融合入口、图片筛选含抽取图、中英双语 BM25 别名扩展 | Accepted | A、B、C、D | — |
| DEC-20261227-66 | W6 验收反馈修复：文本筛选排除抽取图/跳过图片通道、BM25 析取+文件名检索、PDF 解析超时 60→300s、建库重复提交锁定、状态栏文案 | Accepted | A、B、C、D | — |
| DEC-20261227-65 | W6 性能收口：图片塔延迟加载 + ORT CPU arena 关闭 + 检索类型默认「文本」；P-04 日常节奏口径 | Accepted | A、B、C、D | — |
| DEC-20261226-64 | W5-B 收尾修复：P-04 查询塔调优/合批窗口/同批去重（B 参考 1.12×；A 审计复测 1.86–2.03× 未稳定达标，W6 收口）；Qdrant collection 单段收敛使小库快照 856→107 MiB | Accepted（实现）；P-04 指标 W6 跟踪 | B、C、D | 0.1.7（无 wire/表/格式变化） |
| DEC-20261226-63 | W5-B1/B2 质量收敛：检索热路径/并发/冷启动预热、快照与导出导入性能验证（流式哈希、临时目录清理） | Accepted | B、A、C、D | 0.1.7（无 wire/表变化） |
| DEC-20261226-62 | W5-A3 可选文本/图片嵌入模型：装配层 profile（`PKE_EMBED_MODEL_ID`/`PKE_EMBED_DIM`/`PKE_IMAGE_MODEL_ID`）+ 维度校验 + 设置默认值同步 | Accepted | A、B、C、D | — |
| DEC-20261226-61 | W5-A1 Windows 便携包与资源分发：随包 ORT/Qdrant/模型 + `--self-check` + 打包脚本 | Accepted | A、C、B、D | — |
| DEC-20261226-60 | W5-C 同步质量收敛：任务取消/恢复与幂等补测；大文件解析性能与失败隔离（CSV 上限/PDF 单页 PARTIAL） | Accepted | C、A、B、D | 0.1.7 |
| DEC-20261226-59 | W4 验收续修：历史保存总结/测试完整快照（0.1.7/schema 3）、预览统一、active_sync 固定、旧 DOCX 重解析 | Accepted | A、B、C、D | 0.1.7（schema 2→3） |
| DEC-20261225-58 | W4 验收修复：历史页内快照复现、`active_sync` 仅控应用内主动事件、设置项/检索默认值生效、类型筛选、图片改名定位与 DOCX 页级定位 | Accepted | A、B、C、D | 0.1.6（行为/文档澄清，无 wire 字段变化） |
| DEC-20261221-57 | W4-C2 sidecar round-trip 长路径失败根因（Windows MAX_PATH 缓存临时文件名）与 `\\?\` 修复 | Accepted | C、A、B | 0.1.6 |
| DEC-20261221-56 | W4-C1 多格式解析：sidecar native 扩展 PDF/docx/html/csv/xlsx/图片（pypdf + python-docx + openpyxl） | Accepted | C、A、B、D | 0.1.6 |
| DEC-20261221-55 | W4-A2 `kb_rebuild` 初版编排：整库重建 + `rebuild_state` 断点 + 设置快照对齐 | Accepted | A、B、C、D | 0.1.6（实现） |
| DEC-20261221-54 | W4-A1 导出/导入接入索引快照：`kb/index/**`、`manifest.index.tantivy`、恢复失败回退整库重建 | Accepted | A、B、C | 0.1.6（实现） |
| DEC-20261221-53 | W4-B2 图片向量化 + `SearchFilters` 全链路：多语种 CLIP（512 维 `image` 命名向量）+ 引入 `image` 0.25；`ImageRef`/`Embedder` 增图片字段与方法（契约 0.1.6 候选） | Accepted | B、C、A、D、CI | 0.1.6（待 A 落版本号） |
| DEC-20261221-52 | W4-B1 `IndexService::snapshot/restore`：Tantivy + Qdrant 组合快照（`kb/index/{tantivy,qdrant.snapshot}`）+ 导入 rekey | Accepted | B、A、C | 0.1.5（实现，无外部字段变化） |
| DEC-20261221-51 | W3-C 自动监听：引入 `notify` 8.2.0（BAN-20）+ 被动事件去抖/周期兜底 + 外壳起停接线 | Accepted | C、A、D | 0.1.5 |
| DEC-20261220-50 | W3-B1 接线：外壳适配 `SecretProvider` 注入 `LlmGateway` + `AppSettings.llm` 动态配置（env 仅作开发兜底） | Accepted | B、A、D | 0.1.5 |
| DEC-20261220-49 | 契约 0.1.5：密钥只读端口 `SecretProvider` 与 `settings_set_llm_secret` 语义 | Accepted | A、B、D | 0.1.5 |
| DEC-20261220-48 | `kb_merge` 初版：复制/移动 + merge_op/merge_journal + 失败回滚 | Accepted | A、B、C、D | 0.1.2（实现，无契约改动） |
| DEC-20261220-47 | 引入 `keyring` 3.6 存 LLM 密钥（系统凭据库）；`SecretStore`/`SecretProvider` 端口 | Accepted | A、B、D、CI | —（0.1.5 文档见 49） |
| DEC-20261219-49 | W3-B2 历史服务落地：`HistoryService` + storage `history_*` + `history_*` 四命令；检索经 `HistoryRecorder` 端口写历史 | Accepted | B、A、C、D | 0.1.4 |
| DEC-20261219-48 | W3-B5 接入真实多语种语义嵌入模型（distiluse-base-multilingual-cased-v2 int8，768 维）+ WordPiece 分词 + 模型变更重建索引；移除 Hashing/小词表兜底 | Accepted | B、A、C、D、CI | 0.1.4（示例默认值） |
| DEC-20261219-47 | W3-B 引入 `reqwest`（rustls）实现 OpenAI 兼容 `LlmGateway`，总结模式接真实 LLM（DeepSeek 实测） | Accepted | B、A、C、D | 0.1.2 |
| DEC-20261219-46 | 系统打开/定位改为进程内 `ShellExecuteW`（windows-sys）；修复 `open::that` 仍派生子进程的问题 | Accepted | C、A | — |
| DEC-20261219-45 | 系统打开/定位改用 `open` crate（ShellExecute，无子进程）；拖拽目标放宽到文件/空白=根目录 | Accepted（实现由 46 修订） | C、D、A | — |
| DEC-20261219-44 | W2 验收续修：向量统计回读、删除级联（temp_store=MEMORY）、查询扩展兜底、系统打开/reveal 走 shell start | Accepted | A、B、C、D | — |
| DEC-20261219-43 | 知识依据浏览器图标操作/拖拽/导入：引入 Tauri dialog 插件（BAN-20） | Accepted | D、A、CI | — |
| DEC-20261219-42 | W2 验收修复：内置文本预览命令 `fs_read_text`（0.1.4） | Accepted | C、D、A | 0.1.4 |
| DEC-20261219-41 | W2 收尾：`is_dir` 0.1.3 落地、sync_task 持久化、ingest 目录节点与 D 空任务修复 | Accepted | 全员 | 0.1.3 |
| DEC-20261219-40 | W2-C 同步/文件系统接入：目录节点约定、fs_refresh 复用 sync 任务、sync_task 持久化待 storage | Accepted | C、A、D | 0.1.3 |
| DEC-20261219-39 | W2-B 检索与索引：手写 Qdrant HTTP REST 向量通道 + Hybrid/RRF + PromptBuilder 降级 | Accepted | B、A、C、D | 0.1.3 |
| DEC-20261213-38 | CI 新增 `onnx` 作业：下载并缓存 ONNX Runtime 1.17.3，实跑 `onnx_interim` | Accepted | A、C、CI | — |
| DEC-20261213-37 | W2 导入导出骨架：先不打包索引快照，回导后重建 BM25 | Accepted | A、B、C | 0.1.2 |
| DEC-20261213-36 | 引入 `zip` 2.4 作为知识库导入导出打包格式（BAN-20） | Accepted | A、B、C、CI | 0.1.2 |
| DEC-20261212-35 | W1 合并收尾：接受 C/B 端口与依赖、接通建库入库与 `search_minimal` | Accepted | 全员 | 0.1.2 |
| DEC-20261211-34 | 引入 `ort`（ONNX Runtime）与 W1 占位嵌入模型 | Accepted | C、A、CI | — |
| DEC-20261211-33 | sidecar 0.1.2 小项（options 映射 / cancel 参数名 / 标准错误码 / format 取值） | Accepted | A、C、B | 0.1.2 |
| DEC-20261211-32 | 管线端口签名与嵌入数据类型（Chunker kb_id、Embedder 产出向量） | Accepted | C、B、A | 0.1.2 |
| DEC-20261208-32 | 索引/检索引入 `tantivy` 0.26.2 + `tantivy-jieba` 0.21.0（BAN-20） | Accepted | B、A、C | 0.1.2 |
| DEC-20261206-31 | `FileNode` 增 `is_dir`（0.1.3 落地） | Accepted | C、D、A、B | 0.1.3 |
| DEC-20261206-30 | 接口契约补方法级行为语义（0.1.1） | Accepted | 全员 | 0.1.1 |
| DEC-20261205-29 | A 对 0.1.0 评审意见的裁决与冻结 | Accepted | 全员 | 0.1.0 |
| DEC-20261205-28 | 前端依赖集合与命令 client 生成链（PD-02/PD-03） | Accepted | D、A、CI | 0.1.0 |
| DEC-20261031-27 | CI 跳过机制改为 step 级检测（job 级 if 不支持 `hashFiles`） | Accepted | A、D、全员 | — |
| DEC-20261031-26 | `BlockType` 取值大小写：以字面为准（代码型枚举报大写） | Accepted | C、A、B | 0.1.0 |
| DEC-20261031-25 | Qdrant 进程契约补全（PX-01） | Accepted | B、A、C | 0.1.0 |
| DEC-20261031-24 | `migrations` 范围澄清与文档补齐 | Accepted | 全员 | — |
| DEC-20261030-23 | AGENTS 精简与工程结构变更约束 | Accepted | 全员 | — |
| DEC-20261030-22 | 契约撰写分工：A 主笔、B/C/D 审核；任务分工表述口径 | Accepted | 全员 | 0.1.0 |
| DEC-20261030-21 | 引入 `STATUS.md` 作为进度与交接看板 | Accepted | 全员 | — |
| DEC-20261028-20 | PR 的落地方式（GitHub Pull Request） | Accepted | 全员 | — |
| DEC-20261028-19 | `.xlsx` 纳入本期需求与验收 | Accepted | C、B、D | 0.1.0 |
| DEC-20261028-18 | 全局搜索移出本期验收；知识库切换改为 F-13 | Accepted | A、B、D | 0.1.0 |
| DEC-20261028-17 | 文档职责收敛与去冗余 | Accepted | 全员 | 0.1.0 |
| DEC-20261028-16 | 协作模型：分支优先，worktree 仅用于单人并行 | Accepted | 全员 | — |
| DEC-20261028-15 | 文档只保留最新结果，不保留修订痕迹 | Accepted | 全员 | — |
| DEC-20261026-14 | 决策日志协议（异步、超时默认通过、只追加） | Accepted | 全员 | 0.1.0 |
| DEC-20261026-13 | BM25 中文分词用 `tantivy-jieba` | Accepted | B、C、A | 0.1.0 |
| DEC-20261026-12 | 领域对象统一命名 `KnowledgeBase` | Accepted | A、B、D | 0.1.0 |
| DEC-20261026-11 | F-14/15/16 验收条目缺失的回填责任 | Superseded(by 18) | — | — |
| DEC-20261026-10 | 全局搜索按【扩展】处理 | Superseded(by 18) | — | — |
| DEC-20261026-09 | `chunk` 表内含 `content_hash`，不建 `chunk_hash` 表 | Accepted | A、C、B | 0.1.0 |
| DEC-20261026-08 | 默认检索为 Hybrid(RRF) | Accepted | B、D | 0.1.0 |
| DEC-20261026-07 | 设置分层：应用级 + 库级 | Accepted | A、D、B | 0.1.0 |
| DEC-20261026-06 | Qdrant 单进程 + 每库一 collection + 快照导出 | Accepted | A、B、C | 0.1.0 |
| DEC-20261026-05 | 高级配置变更 → `RebuildPlan` + 人工确认 | Accepted | A、C、B、D | 0.1.0 |
| DEC-20261026-04 | 监听用 Rust `notify`，不进 sidecar | Accepted | C、A | 0.1.0 |
| DEC-20261026-03 | Python 解析走 sidecar JSON-RPC，PyO3 备选 | Accepted | C、A | 0.1.0 |
| DEC-20261026-02 | Tauri 单进程 + sidecar，无常驻 HTTP 服务 | Accepted | 全员 | 0.1.0 |
| DEC-20261026-01 | 事实源层级与契约冻结顺序 | Accepted | 全员 | 0.1.0 |

---

### DEC-20261226-64 W5-B 收尾修复：P-04 并发达标与 Qdrant 快照体积收敛

- 日期：2026-12-26　决策者：B　状态：Accepted　契约版本：0.1.7（无 wire 字段/命令/表/快照格式变化）
- 影响：B（pipeline/index）、C（pipeline 查询塔会话与合批）、D（P-04 口径复核）　通知：@A @C @D　确认：A/C/D 于 2026-12-26 W5 收口复核（A 确认 storage/kb/tokio 改动与快照测试；C 确认查询塔会话/合批；D 确认 `e2e/perf.spec.ts` 仅采前端 mock 交互，P-04 以后端 `perf_it.rs` 口径验收，真实端到端并发指标归 W6 实测报告）　关联：DEC-20261226-63、W5-B1/W5-B2、P-01/P-04

**背景**：DEC-63 遗留两项 🔴（P-04 不同查询并发约 2–3×；小库 `qdrant.snapshot` 固定约 856 MiB）。本次不改契约/快照布局、不新增依赖，均在 B 范围内收敛：

① **P-04 不同查询 5 标签并发达标（1.12× ≤ 1.5×）**：
- 查询塔会话调优：`open_query_session` 固定 `intra_op_num_threads = clamp(logical/2, 2, 8)`（本机 20 逻辑核取 8）、关闭 memory pattern（输入 batch/seq 动态变化）、关闭 intra/inter 线程自旋；文本语义塔与 CLIP 文本塔使用，视觉塔/占位塔保持默认（`session.intra_op.allow_spinning=0` 也用于视觉等会话，避免空闲塔自旋抢占）。
- 动态合批改为“目标批大小 5 立即发车 + 8ms 上限窗口 + 0.25ms 短睡轮询”：窗口内凑齐 5 个并发查询（FR-12 最大标签数）立即推理；窗口由 Windows 上 `Condvar::wait_timeout` 改为 `std::thread::sleep` 轮询（前者按系统时钟粒度约 15.6ms 取整，会把毫秒窗口放大成 15ms）。同批相同查询去重，只推理一次并复用向量（同查冷启动不再重复 5 次推理）。
- 不采用会话池：实测 2–5 个 ONNX 会话并发（含合批）受内存带宽限制，5 并发 p50 10.9–11.5ms，与单会话 5 条合批 9.8ms 同量级甚至更差，且每会话约 +150MB（牵动 P-05），故拒绝。
- 实测（release，30 篇/120 块，`perf_it.rs`）：单标签混合 p50 **15.62ms**/p95 16.60ms（P-01 预算 500ms）；5 并发不同查询 p50 **16.20ms**/p95 **17.44ms**，**p95/single_p50 = 1.12×**（≤1.5×）；同查询 5 并发 p50 4.73ms/p95 9.42ms（0.60×）；文本查询嵌入单条 12.2ms、图片查询 15.6ms。代价：单条未缓存查询增加约 7ms 合批等待（窗口 1→8ms），绝对延迟仍远低于 P-01，且 P-04 尾部抖动从 p95 约 66ms 降到 17ms。
- 口径：后端基准按 `p95(concurrent) / p50(single)` 判定；D 的 `e2e/multi-tab-perf` 端到端口径仍需最终确认（后端已不构成瓶颈）。

② **Qdrant 小库快照体积收敛（856 MiB → 107 MiB，不改 §6 布局/格式）**：
- 根因：Qdrant `optimizers_config.default_segment_number` 默认 `0`（按 CPU 核数自动分段），每个段会为 `on_disk` 命名向量与 payload 预分配 32MiB 稀疏页文件；tar 快照不保留稀疏性，小库也被物化成数百 MiB 零页；WAL 默认 32MiB×2。
- 修复：新建 collection 时设 `optimizers_config.default_segment_number=1`、`wal_config.wal_capacity_mb=4`；`ensure_collection` GET 发现旧 collection 非 1 段时 PATCH 优化器配置（后台自动合并）；`snapshot_to` 前调用 `compact_collection_for_snapshot`（旧库先 PATCH 再轮询 `segments_count<=1 && optimizer_status=ok`，最多等 15s，超时不阻断导出）。
- 实测：新库 `qdrant.snapshot` **107.06 MiB**（原 856 MiB，约 8× 下降；构成为 2 命名向量各 32MiB 页文件 + payload 32MiB + WAL 4MiB×2），快照 **0.73s**（原 6.7s）；导出 zip **1.03 MiB**、打包 **0.44s**（原 3.9s）、`.export-tmp` 峰值 **108 MiB**（原 858 MiB）；导入总计 **1.57s**（解包 0.32s + restore 1.25s，原约 12s）。旧库 PATCH 后合并为 1 段，但既有 WAL 文件仍为 64MiB，快照约 163 MiB，直至重新建库/重建；契约 §6、文件名 tar 格式与 A 的 `archive.rs` 均无需改动。
- 残余下限：单段下 2 个命名向量 + payload 的 32MiB 稀疏页是 Qdrant 固定开销；进一步压缩需改快照格式（契约 §6）或减少命名向量，暂不做。

**测试**：`crates/index/tests/snapshot_it.rs` 增加快照 <180MiB 断言与 `legacy_collection_is_compacted_on_ensure`（旧配置 collection 经 `ensure_collection` 自动 PATCH 并收敛快照）；`crates/pipeline/tests/query_batch.rs` 增加 5 并发相同查询去重一致性断言；`PKE_PERF=1` 基准复测通过（P-01/P-04/快照/导出导入）。

**影响**：
- [x] `crates/pipeline/src/onnx.rs`（查询塔会话选项、8ms/目标 5 合批、短睡轮询、同批去重）、`tests/query_batch.rs`
- [x] `crates/index/src/{qdrant.rs,service.rs}`（collection 单段/WAL 配置、旧库 PATCH、快照前收敛等待）、`tests/snapshot_it.rs`
- [x] A/C/D 复核（2026-12-26）：A 确认 storage/kb/tokio 与迁移/快照回归；C 确认查询塔会话/合批改动；D 确认 `e2e/perf.spec.ts` 仅采前端 mock 交互，P-04 后端基准口径已验收；真实桌面端并发指标在 W6 性能报告实测，避免把 mock 耗时冒充 P-04 端到端证据

**后续（2026-12-26 晚，A 审计复测）**：修复 `bench/run-perf.ps1` 的 PowerShell 参数展开/临时目录问题后实跑当前 HEAD（release），B 记录的 P-04 1.12× **未复现**：README 参考规模（30 docs/20 queries/3 rounds）单标签混合 cmd p50 38.63ms/p95 42.70ms，5 并发不同查询 p50 67.77ms/p95 71.86ms → p95/single_p50 **1.86×**；默认规模（60 docs/40 queries/3 rounds）单标签 p50 39.68ms/p95 45.59ms，并发 p95 80.68ms → **2.03×**；同查询并发 0.88×–1.19×。P-01 绝对延迟仍远低于 500ms；快照 107.06 MiB 与 zip/临时峰值改善可复现（详见 `bench/README.md` 审计段）。该结果可能是本机后台负载/频率导致，但当前没有可重复 ≤1.5× 证据；**P-04 验收状态改为“未稳定达标，W6-A3 复测/优化或如实报告”**，不得以 B 历史参考值直接通过。

**回滚**：查询塔恢复默认会话选项、合批窗口回 1ms/去掉目标触发与去重即回 DEC-63 行为；Qdrant 侧仅影响新建 collection 与旧库 PATCH，不改快照格式。

---

### DEC-20261226-63 W5-B1/B2 质量收敛：检索热路径/并发/冷启动预热 + 快照与导出导入性能验证

- 日期：2026-12-26　决策者：B　状态：Accepted　契约版本：0.1.7（无 wire 字段/命令/表变化）
- 影响：B（pipeline/index/search/storage/core/desktop 装配）、A（storage 端口/`history_trim`/`set_synchronous_normal`、core `Sha256Context`、kb 导出导入临时目录清理）、C（pipeline 查询合批/缓存、rebuild 抽取图路径）、D（检索响应/历史异步落库时机、性能口径）　通知：@A @C @D　确认：A/C/D 于 2026-12-26 W5 收口复核（A 确认 storage/kb/tokio 改动；C 确认查询合批/缓存/抽取图路径；D 确认历史异步落库可见延迟与 perf 报告口径；P-04 真实端到端并发与 P-05/P-06 实测归 W6）　关联：W5-B1/W5-B2、P-01/P-04、DEC-20261221-52/53、DEC-20261226-59

**决策**：
① **W5-B1 检索热路径**：
- 极简命令 `search_minimal` 改走 `build_minimal_search_service`（不解析 LLM/密钥；总结/测试模式仍走 `build_search_service`）。
- 进程内 collection 校验缓存：`IndexStore` 记录已校验 `(kb_id, VectorCfg)`；`ensure_index_matches_model` 命中 `collection_verified` 时直接返回（不再查 kb_meta / 打 Qdrant HTTP）；`recreate_collection`/`restore` 先失效缓存。首次检索仍核对 `kb_meta.vector_model/vector_dim` 与 collection（含 `image` 命名向量）。
- 无图片块跳过 CLIP 文本塔：`MetadataRepo::has_image_chunks(kb_id)`（端口默认 `true` 兼容测试替身；`SqliteKbRepo` 走 `idx_chunk_kb_type` 索引）。
- 候选块批量读：`MetadataRepo::chunk_get_many(kb_id, ids)`（默认逐条；`SqliteKbRepo` 单 SQL `IN`，每批 ≤400）；`build_result` 一次取回候选块再组装命中。
- 历史裁剪快速路径：`history_trim` 先聚合 count/bytes，未超限直接返回（原先每次写历史都按行做相关子查询）；超限仍走原精确删除逻辑。
- 桌面端历史后台写入：`Services` 启动时起单线程 `pke-history-writer`（std mpsc FIFO）；`SearchHistoryRecorder` 投递 `(kb_id, db_path, record, limit)` 立即返回 Ok；写线程用 `SqliteKbRepo::open_existing` 独立连接并 `set_synchronous_normal()` 写入（WAL 下读写互不阻塞、提交不 fsync；失败只记日志），连接用完即关（不占删除句柄）；线程不可用退回同步写入。`SearchService` 层与集成测试/E2E 直连 `HistoryService` 的写入语义不变。
- 查询嵌入缓存 + 动态合批：`OnnxEmbedder` 增文本/图片各 64 槽查询向量缓存；并发查询经后台线程 `1ms` 窗口合并为一次 ONNX 推理（`Session::run` 需 `&mut` 串行），批量/缓存结果与单条推理一致（`query_batch` 测试）。`retrieve` 先 await 向量通道（让并发查询尽快合批）再做 BM25。
- 冷启动预热与指标：`Services::prewarm()` 在窗口创建后由后台任务执行（文本/图片查询各一次 + 拉起 Qdrant），输出 `[perf] prewarm text=.. image=.. qdrant=.. total=..`；`PKE_PERF_LOG=1` 时每次装配打印 `[perf] search_prepare ensure=.. total=..`；`rebuild_vectors` 已有 `[rebuild]` 日志；`SearchResult.elapsed_ms` 保持由 retrieve 计时。
- 重建路径修复：`rebuild_vectors` 对文档抽取图（`assets/...`）按 `<kb_root>/cache/<file_id>/<parser-hash>/<content_hash>/assets/...` 解析（原先只拼 `files/`，旧库/维度变更重建会 `EMBED_FAILED`）；新增单测。`IndexStore::recreate_collection` 维度变化重建 + 缓存失效补集成测试 `crates/index/tests/w5_collection_cache_it.rs`。
② **W5-B2 快照与导出导入性能**（实测 release，30 篇/120 块合成库，详见 `bench/README.md`）：
- 现状：Qdrant collection 快照 `qdrant.snapshot` ≈ **856.38 MiB**（`content` 768 + `image` 512 两个 on_disk 命名向量各约 428 MiB 页文件；小库同样大小，绝大多数为零页）；Tantivy ≈ 0.14 MiB；快照总耗时 ≈ 6.7s。导出 zip ≈ **1.80 MiB**、打包 ≈ 3.9s、`.export-tmp` 临时峰值 ≈ 858 MiB（Qdrant 服务端另短暂 ≈ 856 MiB）；导入解包 ≈ 2.4s + `IndexService::restore` ≈ 9.5s ≈ 12s。
- 优化：`download_collection_snapshot` 边写盘边算 SHA-256（`perknow_core::Sha256Context`），省一次 856MB 读取/哈希；导出后清空 `.export-tmp`、导入后清理空 `.import-tmp/<id>.tmp` 与 `.import-tmp` 父目录。快照目录布局与文件名保持契约 §6（`tantivy/` + `qdrant.snapshot`）不变。
③ **基准与指标**：新增 `bench/README.md`、`bench/run-perf.ps1` 与 `apps/desktop/src-tauri/tests/perf_it.rs`（`PKE_PERF=1` 开启；真实模型/Qdrant/解析器，缺一失败；覆盖 P-01 延迟、P-04 并发、嵌入/冷启动、B2 快照/导出/导入，末尾输出 `[perf-json]` 汇总）。
④ **依赖**：根 `Cargo.toml` 给 workspace `tokio` 增加 `rt-multi-thread` 特性（多线程基准/并发测试用；无新增 crate、无新许可见 `LICENSES`）。

**已知限制（明确未满足项）**：
- ~~🔴 **P-04「5 标签并发 ≤ 单标签 1.5×」未稳定达标**~~（已由 DEC-20261226-64 收敛：后端基准 p95/single_p50 = 1.12×，保留原记录）：同一查询（缓存命中）p50 与单标签同量级（≈0.8–1.1×）；**不同查询**时单进程 ONNX `Session` 必须串行推理（已加动态合批 + 缓存），p50 约 2–3×（绝对 p50 ≈ 32–40ms、p95 受宿主后台负载影响约 100ms 级，远低于 P-01 500ms 预算）。硬达 1.5× 需会话池（每会话约 +150MB 内存，牵动 P-05）或把推理/调度进一步并行化，留 W6 决策。
- ~~Qdrant 小库快照固定 ≈ 856 MiB（两命名向量 on_disk 页文件）~~（已由 DEC-20261226-64 收敛至约 107 MiB，保留原记录）：zip 后仅 ≈1.8 MiB，但导出临时磁盘峰值 ≈858 MiB（+服务端 ≈856 MiB）。根治需改 `qdrant.snapshot` 压缩/流式格式（契约 §6 与 A 的 `archive.rs` 联动），W6 评估。

**影响**：
- [x] `crates/pipeline/src/onnx.rs`（QueryCache/QueryBatcher）、`tests/query_batch.rs`
- [x] `crates/index/src/{service.rs,qdrant.rs}`（collection 校验缓存、流式 SHA-256）、`tests/w5_collection_cache_it.rs`
- [x] `crates/search/src/{service.rs,rebuild.rs}`（无图跳 CLIP、`chunk_get_many`、先向量后 BM25、抽取图缓存路径 + 单测）
- [x] `crates/storage/src/{ports.rs,kb_repo.rs}`（`chunk_get_many`/`has_image_chunks`、`history_trim` 快速路径、`set_synchronous_normal`）
- [x] `crates/core/src/{hash.rs,lib.rs}`（`Sha256Context`）、`crates/kb/src/{archive.rs,service.rs}`（临时目录清理）
- [x] `apps/desktop/src-tauri/src/{services.rs,commands/search.rs,lib.rs}`（minimal 装配、prewarm、后台历史写线程）、`tests/{perf_it.rs,e2e_local_it.rs}`
- [x] `bench/{README.md,run-perf.ps1}`、`Cargo.toml`（tokio `rt-multi-thread`）
- [x] A/C/D 复核（2026-12-26）：A 确认 storage/kb 小改与 tokio `rt-multi-thread` 特性；C 确认 pipeline 查询缓存/合批与抽取图定位；D 确认历史后台写入的极短可见延迟已记录、E2E 性能仅前端 mock；W6 补真实端到端/NFR 性能实测报告

**后续（2026-12-26 晚，A 审计复测）**：`bench/run-perf.ps1` 修复后当前 HEAD 实跑，性能与缓存/预热核心改动通过回归与 P-01 绝对预算（p95≈42.7–45.6ms）；但 P-04 不同查询 5 并发比值 1.86×–2.03× 未复现 B 的 1.12×，W6-A3 跟踪；W5-B2 体积/导出导入改善可复现（快照约 107.06 MiB）。详见 DEC-20261226-64 后续与 `bench/README.md`。

**回滚**：去掉 QueryCache/QueryBatcher、`prewarm` 调用、后台历史线程（回同步写）与各缓存即回 W4 行为；快照格式未变，无需数据迁移。

---

### DEC-20261227-73 W6 融合与同步并发：融合/重建期间拒绝 sync_trigger（KB_BUSY）并停 watcher；有同步在跑时拒绝融合/重建；UI 刷新遇 SYNC_IN_PROGRESS 改为等待既有同步

- 日期：2026-12-27　决策者：A　状态：Accepted　契约版本：—（无字段/表变更）
- 影响：A（apps/desktop/src-tauri/src/commands/kb.rs、sync.rs）、D（apps/ui 两页刷新逻辑）；通知 @C @D　确认：用户 2026-12-27 反馈融合卡 0/10、切页后忙碌、合并成功后刷新报 SYN​C_IN_PROGRESS　关联：W6-A1/A2、DEC-20261227-66/68/71

**现场证据（用户机器 DB，库“验收1”=01a2b75b…）**：
- `merge_op` 20:07:30 开始 → 20:14:08 完成（6m38s，11 条）；**融合进行中**的 20:10:38 产生了一条 `sync_task`（trigger=manual, scope=all）→ status=`running`, total=0, done=0, finished_at=NULL，一直没结束。
- 内存 `KbRuntime.running_task_id` 被该任务占住 → 之后所有 `sync_trigger` 都返回 `SYNC_IN_PROGRESS`（“无论怎么刷新”）。重启应用可清内存态，但根因是并发。
- 根因：`kb_merge` 指挥 `KbService.merge`（`take_opened` 关闭打开库，但 **sync watcher 未停**、运行中同步任务也不受控）；`sync_trigger` 不检查 KB 是否处于融合/重建（registry 状态 Busy）。同步与融合并行使用同一索引/嵌入资源 → 同步任务卡死（未走到 finalize，DB 行永远 running）。
- 速度：验收1 建库（4 个 md，19:55:39→19:55:57 约 18s，含首次模型加载）正常偏慢；融合 6m38s 主要是“其他类型”里 548 页 PDF（20:07:30→20:12:48 约 5m18s，解析 ~107s + 2256 块 CPU 嵌入）与 xlsx（~51s）——不是卡死，是 CPU 嵌入耗时。

**修复**：
- `commands/sync.rs::sync_trigger`：先 `services.kb.list()` 找该库；`KbStatus::Busy`（融合/重建/建库进行中）→ 返回 `KB_BUSY`（"knowledge base has an operation in flight (merge/rebuild); wait for it to finish before refreshing"），不启动新同步。需引入 `KnowledgeBaseService` trait。
- `commands/kb.rs`：新增 `ensure_sync_idle`（`sync.status(id).running_task_id.is_some()` → `KB_BUSY`，提示等同步完成）；`kb_merge` 对源/目标两库检查后 `sync.stop`（停 watcher，避免融合写文件触发 watcher 同步），`kb_rebuild` 对库同样处理。
- UI：`KnowledgeBrowserPage.refreshAll` 与 `KbManagePage.runManualSync` 捕获 `SYNC_IN_PROGRESS` → 不再当错误，提示“已有同步任务在运行，正在等待它完成…”并 `waitForSyncIdle` 后刷新列表（打开库的自动对账 watch 同步在跑时点刷新，就复用/等待它）。

**限制/恢复**：已卡住的旧状态在重启应用后清除（内存态）；DB 里那条旧 `running` 行会成为历史记录，不影响。融合/重建期间点刷新会得到 KB_BUSY 提示（等操作结束）。速度未改（大 PDF 的解析+嵌入仍是分钟级；以后可考虑复用源库索引/并行嵌入）。

**验证**：`cargo clippy --workspace --all-targets -D warnings`、fmt 通过；UI typecheck/lint、65 unit、E2E 24 passed；新包见 STATUS W6-A1（**704656354 B，SHA-256 `c3704c24fa3f831e023411a9f06f0ce42fa873d93299e28f62f6532ff7c052e2`**，`-Smoke` exit 0/ok=true）。

**回滚**：移除 sync_trigger 的 Busy 检查、ensure_sync_idle/kb_merge/kb_rebuild 的 sync 处理、两页的 SYNC_IN_PROGRESS 处理。无 schema/契约变化。

---

### DEC-20261227-72 便携包建库 4/4 失败根因：随包 python.exe 继承 Low 标签 → 低完整性进程无法写 AppData 解析缓存（sidecar 内部异常）→ 启动前把 runtime 复制到 <app_data>/python-runtime 以普通完整性运行

- 日期：2026-12-27　决策者：A　状态：Accepted　契约版本：—（无契约/依赖变化）
- 影响：A（apps/desktop/src-tauri/src/services.rs）、C（pipeline/sidecar 无改）；通知 @C @D　确认：用户 2026-12-27 反馈“4 item(s) failed（4 个纯 md）刷新无用”　关联：W6-A1/A2、DEC-20261227-69/70/71

**定位**：
- 用户新建库“验收1”的 `%APPDATA%\com.perknowbase.desktop\kbs\01a2b752…\kb.sqlite3` `file_node` 显示 4 个 md 全部 `parse_status=failed/index_status=failed, error_code=INTERNAL, error_message=sidecar 内部异常`；KB 下无 cache 目录。
- 用随包 `resources\python\python.exe` 直接走 sidecar 协议，对 KB 复制的 `files\前置知识.md` + 应用会用的 `cache_dir=<kb>\files\cache\<file_id>\…` 发 `parse_file` → JSON-RPC `-32099 sidecar 内部异常`；stderr 显示 `File "cache.py" line 120 …_long_path(target).mkdir(parents=True, exist_ok=True)` → `PermissionError: [WinError 5] 拒绝访问 ...\files\cache`。
- 原因：`resources\python\python.exe` 继承了解压目录的 `Mandatory Label\Low Mandatory Level`（icacls 证实）；Windows 执行低标签 exe 时进程为低完整性 → 不能写普通完整性的 `%APPDATA%\…\kbs\…`（解析缓存目录），mkdir 被拒。上一轮 launcher 只把 `PerKnowBase.exe`+`onnxruntime.dll` 复制到 `%LOCALAPPDATA%\PerKnowBase`（普通完整性）以解决 WebView2，但 Python 仍从解压目录（Low 标签）启动。开发态用系统 python（Medium）所以不显现。
- 实测：同一 bundled python 的 Medium 副本（复制到普通目录）对同一文件/同一 cache_dir → `OK blocks=45`、cache 目录创建成功；原 Low 标签副本 → PermissionError。→ 与“低完整性 python 不能写 Medium AppData”结论一致。

**修复**：`services.rs` 新增 `bundled_python_exe(paths)` / `copy_dir_recursive`：sidecar 启动前由本进程（普通完整性）把 `<resources>/python`（约 38MB / 961 文件）复制到 `<app_data>/python-runtime`（新文件继承该目录的普通完整性），写 `.source-stamp`（exe 长度+mtime+perknow_parsers/__init__.py mtime）；源未变则复用，不重复复制。`sidecar_config` 优先使用复制后的 `python.exe`（`PERKNOW_PARSERS_PYTHONPATH` 覆盖仍最优先；无随包 runtime 回退开发态仓库路径）。

**验证（实机）**：新包 launcher 启动 → `%APPDATA%\com.perknowbase.desktop\python-runtime\python.exe` 已由应用创建（962 文件含 stamp）、无 Low 标签；主窗口 PerKnowBase 正常。Medium 副本 sidecar parse 用户 KB 实际文件 → OK 45 blocks，AppData cache 写入成功。

**给用户的操作**：旧失败库 `验收1` 的 file_node 已标记 failed，刷新（列表 reload）不会自动重试——请删除该库后重新建（源文件 E:\ 不受影响），或对该库执行重建索引。新包见 STATUS W6-A1：**704649184 B，SHA-256 `bde864162a33cee0b6ef0055d93527f2f97953ccd066c5001449ef74623215a2`**。

**回滚**：删除 bundled_python_exe/copy_dir_recursive，sidecar_config 回到直接使用 <resources>/python。无 schema/契约变化。

---

### DEC-20261227-71 W6 便携包反馈：sidecar 子进程 CREATE_NO_WINDOW（消除 python.exe 黑窗/关闭致解析失败）、建库期间推送 index://status

- 日期：2026-12-27　决策者：A　状态：Accepted　契约版本：—（无字段/表变更；新增发送已有 index://status）
- 影响：A（apps/desktop 无改）、C（crates/pipeline、crates/kb）；通知 @C @D　确认：用户 2026-12-27 便携包反馈　关联：W6-A1/A2、DEC-20261227-69/70

**问题与修复**：
- ① **点击按钮弹出 “python.exe” 黑窗、关闭后有时重新弹起**：`SidecarTransport::spawn`（crates/pipeline/src/sidecar.rs）用 `Command::new(python)` 启动控制台程序，未设 Windows `CREATE_NO_WINDOW` → 从 GUI 进程（便携包 exe）启动 sidecar 时每次解析都新开一个 python.exe 控制台窗口；用户关闭窗口 = 杀死解析子进程 → 当前/后续 parse_file 失败，下一次调用 transport 重启 sidecar 再弹窗（“关闭后有时又弹起”）。修复：Windows 下 `use std::os::windows::process::CommandExt; command.creation_flags(0x0800_0000)`（与 `crates/index/src/proc.rs` 的 qdrant 启动一致）。
- ② **建库时底栏“索引：就绪”不及时更新**：`KbServiceImpl::create` 的 worker 只发 `kb://op-progress`，从未发 `index://status`（之前只有 settings/rebuild 发送）。修复：入库 `ingest_progress` 每步发 `IndexState::Indexing {indexed=done,total, failed:0}`；开始入库发 Indexing(0, copied_files)；入库结束发最终状态：成功 → Idle；有失败（summary.failed>0 / 状态 PartialFailed）→ Stale；取消 → Idle（该库随后清理）；无 ingest 数据不发。底部状态栏现在创建期间显示“索引中（done/total）”，结束回到“就绪/索引需重建”。
- ③ **用 E:\\test\\测试数据 新建库失败、块/向量=0、无法检索**：根因与①相同——弹出的 python.exe 控制台被用户关闭 → sidecar 被杀 → parse_file 全部失败 → ingest summary.failed=N、indexed=0 → kb.stats chunks/vectors=0（之前 dev 用系统 python 时控制台挂在终端下没黑窗，便携包用随包 python.exe 才显现）。修①后 sidecar 无窗口、无人误关；另已实测随包 Python（resources/python/python.exe）sidecar 协议：initialize OK；parse_file markdown 210ms/2 blocks、xlsx 829ms/1 block、10MB 548 页 PDF 106.9s/548 blocks（<300s timeout）；所以问题不在随包 Python 本身，而在控制台窗口被关闭。修复后新建库应从“索引中”推进到“就绪”，块/向量正常。

**验证**：cargo fmt；clippy workspace（修复 if_same_then_else lint）；`cargo test -p perknow-kb --lib` 13 passed、`perknow-pipeline --lib` 24 passed；随包 Python sidecar 手动协议测试（initialize/parse_file）通过；新便携包见 STATUS W6-A1（修后重打 + -Smoke）。
**限制**：548 页 PDF 解析 ~107s，且 2200+ 长块 CPU 嵌入需数分钟——建库期间请等待“索引中”进度走完（部分失败会显示“索引需重建”）。
**回滚**：去掉 creation_flags 行；删除 create 中的 index_status emit。无 schema/契约变化。

---

### DEC-20261227-70 便携包双击无反应根因：Low Mandatory Level 继承（WebView2 无法建窗）→ 随包“启动 PerKnowBase.cmd”（复制 exe 到 %LOCALAPPDATA% 普通完整性启动）+ README 说明

- 日期：2026-12-27　决策者：A　状态：Accepted　契约版本：—（无契约/依赖变化）
- 影响：A（scripts/package-windows.ps1、docs/portable-readme.txt、README）；通知 @D　确认：用户 2026-12-27 反馈“点仍要运行仍无反应，只有管理员能启动”　关联：W6-A1/A6、DEC-20261219-46（Low IL 与 run-desktop.ps1）、DEC-20261227-69

**根因**：用户把 zip 解压到了仓库/受限目录（本机 icacls 显示 `Mandatory Label\Low Mandatory Level`，见 repo 根、`dist\`、解压后的 `PerKnowBase.exe` 均带 (I)(NW) 低标签）。exe 继承 Low IL：
- WebView2 需要在 `%LOCALAPPDATA%` 创建用户数据目录（Medium），Low IL 无写权限 → `WebView2 error 0x8000FFFF 灾难性故障` → 进程退出、看不到任何窗口（=“没反应”）；用管理员身份（High IL）运行绕过限制所以能启动。
- 这不是 SmartScreen（点“仍要运行”之后才发生的失败）；也不是程序损坏。

**修复**：
- `scripts/package-windows.ps1` 随包生成 `启动 PerKnowBase.cmd`：把 `PerKnowBase.exe` 与 `onnxruntime.dll` 复制到 `%LOCALAPPDATA%\PerKnowBase\`（普通完整性目录，复制后文件不再带 Low 标签），设置 `PERKNOW_RESOURCES_DIR=<解压目录>\resources`（模型/Qdrant/Python 资源仍用本包）、`WEBVIEW2_USER_DATA_FOLDER=%LOCALAPPDATA%\PerKnowBase\webview2`（未设置时），`start` 启动副本；无需整包复制。
- README（`docs/portable-readme.txt`）：第一节改为推荐双击“启动 PerKnowBase.cmd”；第二节拆为 **情况 A（SmartScreen）** 与 **情况 B（点仍要运行仍无界面 / 仅管理员能启动 → Low Mandatory Level）**，给出 `icacls <目录>` 检查、三种解决办法（launcher / 解压到普通目录 / 临时管理员），并说明与 SmartScreen 的区别；根 README 同步一句。
- 验证（本机 Low IL 仓库内、不加管理员）：用新包 launcher 启动 → `PerKnowBase` 进程存活、MainWindowTitle=`PerKnowBase`、MainWindowHandle 非 0、WorkingSet≈193MB；关闭后清理。旧路径直接双击/直接 spawn 仍会因 Low IL 失败（环境属性）。

**回滚**：删 launcher 生成与 README 情况 B 说明；无 Rust/契约变更。

---

### DEC-20261227-69 W6 便携包完善：内嵌 Python 3.12 解析运行时（免装 Python）、用户向 README 重写（app_data 路径/模型格式/SmartScreen）、移除 W4 术语

- 日期：2026-12-27　决策者：A　状态：Accepted　契约版本：—（无契约/依赖声明变化；新增随包分发 Python 运行时）
- 影响：A（scripts/、apps/desktop、docs/）、C（python/parsers 打进便携包）、D（文档）　通知 @B @C @D　确认：用户 2026-12-27 便携包验收反馈　关联：W6-A1/A6、DEC-20261227-65/66/68

**修复**：
- ① **便携包此前不含 Python 解析运行时**（`sidecar_config` 开发态用系统 `python` + 仓库 `python/parsers/src`）→ 换机后所有文档解析都会失败，与“可独立运行”不符。新增：
  - `scripts/prepare-python-runtime.ps1`：下载 python.org **python-3.12.1-embed-amd64.zip**，解压到 `.tmp/python-embed/runtime`；改 `python312._pth`（加入 `Lib\site-packages`、`import site`）；用宿主 Python 的 pip 以 `--target runtime\Lib\site-packages` 安装固定版本 `pypdf==7.4.2 python-docx==1.2.0 openpyxl==3.1.5 lxml==5.3.0 typing_extensions==4.16.0 et-xmlfile==2.0.0`；把 `python/parsers/src/perknow_parsers` 复制进 site-packages（embed 的 `._pth` 是 isolated 模式，忽略 PYTHONPATH，必须进 site-packages）；用 embed `python.exe` 自检 import。
  - `scripts/package-windows.ps1`：runtime 不存在时调用上面的脚本；把 runtime 整目录复制到 `resources/python/`；manifest 增 `python_runtime: true`。
  - `apps/desktop/src-tauri/src/services.rs::sidecar_config`：优先级 `PERKNOW_PARSERS_PYTHONPATH`（显式覆盖）→ 随包 `<resources>/python/python.exe`（program=该 exe，不再需 PYTHONPATH）→ 开发态仓库 `python/parsers/src`。这样便携包不要求本机安装 Python。
  - `LICENSES/THIRD-PARTY.md` 增 §1c：Python 3.12.1 embeddable（PSF-2.0）+ 上述解析依赖（§1b 同版本），随包分发；zip 由 685,722,755 B 增至 **704,641,727 B**（+18.9MB）。
  - 验证：解包后 `resources\python\python.exe -c "import perknow_parsers, pypdf, docx, openpyxl, lxml"` 通过；`-Smoke`（self-check）exit 0 / ok=true。
- ② **便携包 README 重写**：模板移到 `docs/portable-readme.txt`（`{{VERSION}}` 占位，打包时以 `-Encoding UTF8` 读取替换；PS 5.1 读无 BOM 文件会按 ANSI 解码——已修并给模板加 BOM）。内容：
  - 明确 **`<app_data>` = 应用数据目录**，Windows 默认 `%APPDATA%\com.perknowbase.desktop`（即 `C:\Users\<用户名>\AppData\Roaming\com.perknowbase.desktop`；**不是** `%LOCALAPPDATA%`），`PERKNOW_APP_DATA` 可覆盖；`self-check.cmd` 用 `<解压目录>\data`。
  - **模型格式**：文本 `distiluse-base-multilingual-cased-v2\{model_quantized.onnx,vocab.txt}`（WordPiece，inputs `input_ids`/`attention_mask` int64，输出 last_hidden_state [batch,seq,768]，mean-pool+L2；`PKE_EMBED_MODEL_ID/DIM/DIR`）；图片 `multilingual-clip-vit-b32\{vision_model_quantized.onnx,text_model.onnx,vocab.txt}`（pixel_values [batch,3,224,224]→512；text 模型第 2 输出 sentence_embedding 512；`PKE_IMAGE_MODEL_DIR/ID`）；缺文件/维度不符会明确报错。
  - 环境变量表、自检、常见故障、许可、内嵌 Python。
  - 删除“W4 支持的格式走 native 解析路径”等开发术语：改为“文档解析由独立的本机子进程完成：内嵌 Python 3.12 运行时 + perknow_parsers（pypdf/python-docx/openpyxl/lxml）；支持格式 …；本应用不使用也不包含 MinerU（第三方 PDF/文档解析引擎，AGPL-3.0 许可）。”
  - **SmartScreen**：说明便携包未做代码签名（需受信任 CA 证书）；被拦时先对 zip `Unblock-File`（或右键属性→解除锁定）再解压，或在提示中点“更多信息 → 仍要运行”；并给出 `Get-FileHash … -Algorithm SHA256` 校验方法；脚本无法绕过 SmartScreen，彻底消除需代码签名。
- 同步更新根 README 便携包段落、scripts/README.md、docs/project-structure.md、AGENTS §11。

**回滚**：删 prepare-python-runtime.ps1 与 package 中 runtime 复制；sidecar_config 恢复仅 env/仓库路径；删 docs/portable-readme.txt 恢复内嵌 README 数组。无 schema/契约变更。

---

### DEC-20261227-68 W6 验收反馈（三轮）：重建/融合后自动重开当前库、index://status 状态事件、高级配置注释与待重建提示、导出 save 权限

- 日期：2026-12-27　决策者：A　状态：Accepted　契约版本：—（无字段/命令/表变更；新增发送已有 index://status 事件）
- 影响：A（apps/ui、apps/desktop capabilities）、B（crates/index 无改，search 无改）、C（crates/kb、crates/settings）、D（providers 全局 hook）　通知 @B @C @D　确认：用户 2026-12-27 三轮验收反馈　关联：W6-A2/A4、DEC-20261227-67、`docs/w6-acceptance-report.md`

**修复**：
- ① **改分块后浏览/知识库页报 `KB_NOT_FOUND: no knowledge base is currently open`、融合完成后须重新点“打开/切换”**：`KbServiceImpl::rebuild` 与 `merge` 开始前会 `take_opened()` 关闭当前打开库（避免写锁冲突），完成后从不恢复；UI `useAppStore.kbId` 仍显示“当前/可用”。修复：新增全局 hook `useKbReopenAfterOp`（apps/ui/src/features/kb-events/use-kb-reopen-after-op.ts，接在 AppProviders）：监听 `kb://op-done`，kind 为 `kb_rebuild`/`kb_merge` 且 store 有 kbId → 自动 `kb_switch({kb_id})` 重开；若失败（move 合并删掉了当前源库）→ 清空 kbId。这样重建/融合完成后当前库保持打开，无需手动再点。
- ② **底部状态栏永远“索引：就绪 空闲”**：全仓库此前没有任何地方 emit `index://status`（contract 事件只有类型）。新增发送：`SettingsServiceImpl::update_kb` 当 `requires_rebuild=true` → `IndexState::Stale`（状态栏立刻显示“索引需重建”）；`KbServiceImpl::rebuild` worker：开始 → `Indexing(total=affected_files)`，成功 → `Idle`（failed>0 或 warnings>0 时 `Stale`，indexed/total/failed 按结果），取消 → `Idle`，失败 → `Stale + last_error=错误码`。事件用既有 `Event::index_status`/`IndexStatusEvent`，契约不变。
- ③ **修改块切分方式“没有提示”**：KbAdvancedSettings 不再用 `window.confirm`（Tauri 下提示易丢失）；`settings_update_kb` 返回 `requires_rebuild` 后在页内常驻显示待重建原因（每个 `field: old → new`）+ 按钮 **[立即重建索引]** / **[稍后再说]**；提交重建后提示会显示底部状态栏“索引中”。同时设置更新后状态栏已变“索引需重建”。（原流程：确认后 `kb_rebuild` → 后端 take_opened 导致页面报 KB_NOT_FOUND，见①。）
- ④ **高级配置缺注释**：分块策略逐项说明（`recursive`=当前唯一实际生效；`semantic`/`parent_child`/`ast` 当前与递归切分等价、仅记录偏好——切换会触发重建但切分结果不变，建议保持默认）；最大字符数/重叠字符数/code_aware 均加 title 说明与整段说明；注明需重建后才生效。
- ⑤ **没有切换 Embedding 模型的按钮**：高级配置新增模型信息与 **“更换 Embedding 模型…”** 按钮（展开操作说明）：安装包只带默认一套（distiluse 768 + CLIP 512）；更换 = 将兼容 ONNX 模型目录放 `<app_data>/models/<新目录>/`，设置 `PKE_EMBED_MODEL_DIR`/`PKE_EMBED_MODEL_ID`/`PKE_EMBED_DIM`（图片 `PKE_IMAGE_MODEL_DIR`/`PKE_IMAGE_MODEL_ID`）后**重启**，`--self-check`/启动时校验维度；旧库首次检索发现模型/维度变化自动重建向量索引。**限制：运行期热切换未实现，需重启 + 环境变量**（已在界面与报告写明）。
- ⑥ **点击“导出”毫无作用**：`apps/desktop/src-tauri/capabilities/default.json` 只授权了 `dialog:allow-open`，`save()` 被拒绝抛错且调用在 try/catch 之外 → 未处理的 Promise 拒绝，界面无反馈。修复：capability 增 `dialog:allow-save`；KbManagePage 中 `save()`/`open()` 都包 `try/catch` → `setError(toAppError(...))` 保证有可见错误。

**验证**：UI typecheck/lint、unit 65、E2E 24 passed；cargo test perknow-kb 13 / perknow-settings 6 passed；fmt/clippy workspace 通过。新便携包见 STATUS W6-A1（修后重打 + Smoke）。

**限制/未做**：Embedding 运行期热切换（仍为环境变量+重启 profile，W5-A3）；`index://status` 仅由 settings/rebuild 发送（sync 路径未接，状态栏“同步”仍由 sync://progress 驱动）；chunker 仅 `recursive` 实际生效。
**回滚**：删除 auto-reopen hook 及 providers 调用、去掉 index://status emit、恢复 KbAdvancedSettings 旧版、撤销 capability `dialog:allow-save`；无 schema/依赖变更。

---

### DEC-20261227-67 W6 验收反馈（二轮）：补 UI 导入/导出/融合入口、图片筛选含抽取图、中英双语 BM25 别名扩展

- 日期：2026-12-27　决策者：A　状态：Accepted　契约版本：—（无字段/命令/表变更）
- 影响：A（apps/ui KbManagePage）、B（crates/search glossary、crates/index 无改）、D（E2E selectors）；通知 @B @C @D　确认：用户 2026-12-27 二轮验收反馈　关联：W6-A2/A4、DEC-20261227-66、`docs/w6-acceptance-report.md`

**修复**：
- ① **UI 缺导入/导出/融合入口**：[KbManagePage.tsx](apps/ui/src/pages/kb-manage/KbManagePage.tsx) 增：`导入知识库（ZIP）`（open 对话框选 zip → `kb_import{zip_path,target_name:null,target_storage_root:null}`）；每条知识库 `导出`（`save` 对话框选目标 zip → 非当前库先 `kb_switch` → `kb_export{zip_path,include_cache:false,include_index:true}`）；`融合知识库` 表单（源库/目标库/目标目录（默认 `merged`）/模式 copy|move/冲突 rename|skip|overwrite → `kb_merge`，move 前 confirm）。`kb://op-done` succeeded 时按 kind 更新完成 notice 并刷新列表。后端命令/契约不变。
- ② **“图片”筛选看不到 PDF 抽取图**：原 `buildSearchFilters("image")` = `file_types:["image"]`（仅独立图片文件）；抽取图父文件是 pdf/docx。改为 `file_types: []` + `chunk_types: ["image"]` → 所有 image 块（独立图片 + PDF/DOCX 抽取图）；后端 `image_chunks_allowed` 已允许（chunk_types 含 Image）→ 走图片通道。E2E/单元测试同步。
- ③ **中英文语义检索不一致（图论↔graph theory、爱丽丝↔Alice）**：新增 `crates/search/src/glossary.rs`：小型中英术语/人名别名表（17 条：图论↔graph theory、群论↔group theory、高斯过程↔gaussian process、随机过程↔stochastic process、折射率↔refractive index、光学↔optics、半导体↔semiconductor、机器学习↔machine learning、爱丽丝↔Alice 等）。`expand_bilingual_query(query)`：命中中文词时追加英文别名（原样/小写/Title Case），命中英文别名时追加中文词。**只用于 BM25 查询**（`SearchServiceImpl::retrieve` 中 `bm25_query`），向量查询仍用原串（避免稀释）。索引结构/嵌入模型不变 → 旧索引无需重建。

**理由/实测证据**：
- 多语言嵌入探测（distiluse，直接算 cosine）：`图论↔graph theory 0.439`、`图论↔Topics in Graph Theory 0.354`（与中文无关词也 0.497 → 区分度弱）；`爱丽丝↔Alice 0.759` 但 `Alice↔character.json 内容 0.172`（短 JSON 内容嵌入差）。因此“Alice”能检索到 character.json 主要靠 BM25 的英文字面匹配，中文/换语言就失效 → 用 BM25 别名扩展补跨语言召回。
- 单元：`cargo test -p perknow-search --lib` 9 passed（含 glossary 2）；`cargo test -p perknow-index --test bm25_query_it` 3 passed（新增“图论 graph theory…命中 Graph Theory 段落；爱丽丝 Alice…命中 character.json”）；E2E 24 passed（新增导入/导出/融合入口可见用例；KB 名称断言 scope 到 `.kb-list`，因为融合下拉 option 也显示库名）；UI Typecheck/lint/65 tests 通过；fmt/clippy 通过。
- 限制：别名表是经验集合（可扩展），不是通用翻译；更泛化的跨语言召回需更强多语言嵌入模型或翻译层（记入已知限制）。别名扩展不改变向量排序，因此纯语义（无字面别名）的跨语言短语仍可能弱于同语言。

**回滚**：删除 glossary 模块及调用、图片筛选恢复 file_types:["image"]、KbManagePage 去掉新增 UI 与 handlers、E2E 恢复选择器；无 schema/契约/依赖变更。

---

### DEC-20261227-66 W6 验收反馈修复：文本筛选排除抽取图/跳过图片通道、BM25 析取+文件名检索、PDF 解析超时 60→300s、建库重复提交锁定、状态栏文案

- 日期：2026-12-27　决策者：A　状态：Accepted　契约版本：—（无字段/命令/表变更；检索行为增强 + UI 文案）
- 影响：A（apps/ui、apps/desktop）、B（crates/index、crates/search）、C（crates/pipeline、python 行为未改）、D（search/kb-manage/StatusBar）；通知 @B @C @D　确认：用户 2026-12-27 验收反馈　关联：W6-A2/A4、`docs/w6-acceptance-report.md`、DEC-20261221-53、DEC-20261227-65

**问题与修复**：
- ① **“文本”筛选仍出现 assets/pdf-xxxx.png 等抽取图**：PDF/DOCX 抽取图的父文件 kind 是 pdf/docx，仅 file_types 过滤放行；且 `search::vector_hits` 只要库内有 image 块就查询图片向量通道并 RRF 混入。修复：`buildSearchFilters("text")` 同时设 `chunk_types: ["text","heading","table","code"]`（`TEXT_CHUNK_TYPES`）；`vector_hits` 在 `filters.chunk_types` 非空且不含 `Image` 时**跳过图片通道**（不再调用 embed_image_query → 文本检索不再触发 CLIP 懒加载，也不会返回无关图片命中）。`all`/`image` 过滤不变（仍需图片命中时切“全部/图片”）。
- ② **BM25 中文自然语言查询 0 命中 / 不能按文件名找文档**：原 `QueryParser` 默认合取（AND）+ 无空格的连续词被判成 PhraseQuery → “高斯过程的定义？”“硅的折射率”等 BM25 命中 0；`rel_path` 为 raw 分词不可检索。修复（crates/index/src/bm25.rs::search_filtered）：用 jieba 逐词构造 `TermQuery(Should)`（去重，min_should_match=1，BM25 排序 + RRF 融合）替代 QueryParser；查询串把非 `is_alphanumeric()` 字符替换为空格；新增 `rel_path_query`：jieba 切词，仅取含非 ASCII 的 CJK 词，对 `rel_path` 做 `.*word.*` 子串正则（`BoostQuery 3.0`）作为额外 Should 子句。回归测试 `crates/index/tests/bm25_query_it.rs`（2 条：自然语言析取命中；“硅的折射率”命中 CSV 路径、“选课表”命中 XLSX 路径）。
- ③ **大 PDF 解析超时导致文件完全不入索引**：`crates/pipeline/src/sidecar.rs` 的 `request_timeout` 60s → **300s**。实测 10MB/548 页 `Discrete+Mathematical+Structures.pdf` 开启图片抽取（with_assets）解析约 **113s**，原 60s 超时 → `PARSER_UNAVAILABLE: parser sidecar timed out` → parse=Failed、chunks=0；这正是“群论”找不到该 PDF 的直接原因。放宽后复测：该 PDF parsed/indexed（chunks 2256 的库中），"群论" vector 命中该 PDF，"group theory" BM25/vector 命中其 group theory 段落。
- ④ **建库等待期间按钮仍可点**：旧 `pollList` 每 500ms 拉列表最多 10s；超时后 `finally setBusy(false)`，但建库仍在复制/入库 → 按钮可点 → 再次 `kb_create` 会创建**第二个 kb_id/副本目录**（重复复制 + 重复解析/嵌入），进度/notice 也只显示后一次。修复：UI `creatingOpId` 置为 handle.op_id 后保持锁定，直到 `kb://op-done`（任何终态）才解除；`submitLockRef` 防 React 状态更新前同 tick 双击；所有输入/按钮 `disabled={locked}`；按钮文案“建库中…”；`doneCreateOps` 集合处理 op-done 早到竞态。后端 `KbServiceImpl::create` 增 `has_op_of_kind(OpKind::KbCreate)` → `KB_BUSY`（`another knowledge base create is already in progress`）兜底多入口/重复提交。
- ⑤ **状态栏“索引：idle / 空闲”看不懂**：`StatusBar` 将索引状态映射为中文（idle→就绪、indexing→索引中、stale→索引需重建），同步状态显示“同步：空闲/同步中”。含义：索引状态来自 `index://status` 事件；空闲/就绪=当前无索引任务（不是未建索引）；同步：空闲=当前无 sync 任务在跑。

**实测（2026-12-27 下午诊断，真实 sidecar + distiluse + Qdrant）**：
- CSV/XLSX/MD 子集（216 chunks）："高斯过程的定义？" hybrid #1 = 高斯过程定义段（bm25 11.66）；"硅的折射率" hybrid 命中 CSV（#2/#3，bm25 6.0 路径命中）；"选课表" hybrid 前 5 全为 XLSX（bm25 6.0）；"折射率" hybrid #1 = CSV；"选课" 前 5 全 XLSX。
- 548 页 PDF（2256 chunks 库）："群论" hybrid #1 = Discrete...pdf；"group theory" hybrid 前 5 全部为该 PDF group theory 段落。
- 文本筛选（chunk_types 非 image）：image_hits=0。
- 测试：index（含新 bm25 2 条）通过；kb 13；search lib 7；UI 65；E2E 23 passed；fmt/clippy 通过。

**已知观察/限制**：548 页 PDF 开启图片抽取解析 ~113s；含大量长块的入库嵌入在 CPU int8 下需数分钟（超出 P-02 合成基准口径，非 W6 阻塞项）；`assets/pdf-<page>-<index>.<ext>` = 该 PDF 第 <page> 页第 <index> 张抽取图（1-based；DOCX 为 `assets/docx-<n>.<ext>`），图片块 content 即该资产相对路径（仅用于展示/定位），`SourceLocation::Image` 目前不显式携带页码（W4 设计，未改契约；页码可从命名读出）。

**回滚**：恢复 UI filter 仅 file_types、`vector_hits` 图片通道条件、BM25 QueryParser 原逻辑 + 60s 超时 + 旧 `busy` 轮询逻辑与状态栏原英文枚举显示即可；无 schema/迁移/新依赖。

---

### DEC-20261227-65 W6 性能收口：图片塔延迟加载 + ORT CPU arena 关闭 + 检索类型默认「文本」；P-04 日常节奏口径

- 日期：2026-12-27　决策者：A　状态：Accepted　契约版本：—（不改字段/命令/表；`SearchFilters` 不变）
- 影响：A（`apps/desktop`、`apps/ui` 的 tab 默认值、`bench/`）、B（search 接到 UI 传入的默认 filters）、C（`crates/pipeline/src/onnx.rs` `OnnxEmbedder`）、D（search 工作区默认筛选）　通知：@B @C @D　确认：用户 2026-12-27 明确指示（P-05 延迟加载图片塔 + ORT arena 收紧、检索默认文本；P-06 延迟加载图片塔 + 口径澄清；P-04 按用户查询间隔 >1s 的现状尽力优化）　关联：W6-A3、W6-A5、DEC-20261221-53、DEC-20261226-63/64、`docs/w6-acceptance-report.md`

**决策**：
- ① **图片塔延迟加载（P-05/P-06 主杠杆）**：`OnnxEmbedder::semantic_model_with_vision` 启动时只校验图片模型文件存在/词表可读（保持“缺模型即启动失败、不降级”的语义），CLIP 视觉塔 + CLIP 文本塔两个 ONNX 会话（约 600MB）改为首次 `embed_image_chunks` / `embed_image_query` 时才创建（`LazyImageTower`：`Mutex<Option<Arc<ImageTower>>>`，只加载一份、并发首调串行等待）。`supports_images()` 仍为 true；`Services::prewarm` 不再预热图片塔（只预热文本模型与 Qdrant）。
- ② **ORT CPU arena 关闭**：所有 ONNX 会话（文本查询塔、视觉塔、CLIP 文本塔）用 `with_execution_providers([ort::ep::CPU::default().with_arena_allocator(false).build()])` 创建（仅 CPU EP），不再保留推理 arena 内存。“延迟加载图片塔 + ORT arena 收紧”组合见用户 2026-12-27 指示。
- ③ **检索类型默认「文本」**：新标签的 `typeFilter` 默认 `"text"`（`apps/ui/src/features/tabs/tab-store.ts`），`use-search.ts` 兜底同为 `"text"`；用户可在“类型筛选”切到“全部”/“图片”触发图片塔加载（切到图片类查询时才付出 ≈2.3s 首次加载）。E2E `search.spec.ts` 增默认值断言，原“含文本与图片”用例显式选“全部”。
- ④ **P-04 口径（用户 2026-12-27）**：用户打开新标签并输入查询的间隔 >1s，日常不存在同时在飞的查询；`perf_it` 新增 `human_cadence_1s`（≥1s 间隔、全新查询、不命中缓存）作为日常节奏指标；严格同时并发基准保留并如实报告。P-04 按“尽力优化、不作阻塞”处理（单次/并发绝对耗时都远低于 500ms）。

**理由与实测（Windows 11 / i7-13650HX 20 线程 / 31.7GB / release / 便携包）**：
- P-05 空闲 WorkingSet（窗口后静置 20s）**1126.2 MB → 190.1 MB**（≤500MB ✓；private 162.2/peak 258.6）；P-06 **日常启动 4677.4 ms**（≤5s ✓；首启全新 WebView2 目录 7501.4 ms 仅参考，口径按用户确认的日常启动）。
- `Services::new` 装配 3273 → 650ms；图片塔首次按需加载 ≈2321–2642ms（一次性）；热态以文搜图 p50 30.2ms。
- P-01 hybrid p95 52.65ms（p50 33.93）；P-02 ingest 60 docs/14.553s ≈247 文件/分钟（arena 关闭后略慢仍 ≥50 的 4.9×）；P-04 日常节奏 p50 35.68/p95 50.79 → p95/单标签 p50 **1.50×**（边界）；严格同时并发不同查询 p95 73.98ms → 2.18×（p95/p95=1.41×；同查询 1.03×）仍超 1.5× 但按用户口径不作阻塞。
**影响**：
- [x] A：`crates/pipeline/src/onnx.rs`（LazyImageTower、`validate_image_tower_files`、`LazyImageTower::get`、arena off）、`apps/desktop/src-tauri/src/services.rs`（prewarm 去图片预热）、`apps/ui/src/features/tabs/tab-store.ts` + `features/search/use-search.ts`（默认 text）、`apps/desktop/src-tauri/tests/perf_it.rs`（image warmup + human_cadence_1s）、`bench/measure-window.ps1`（首启/日常启动双口径）、`tests/e2e/specs/search.spec.ts`（默认文本断言/选全部）、`bench/README.md`、`docs/w6-acceptance-report.md`、`STATUS.md`。
- [x] 验证：pipeline lib 24、storage 12/settings 6/kb 13/history 5/sync 17 全过；fmt/clippy 通过；UI typecheck/lint/65 tests；E2E 23 passed；5 个校验脚本 PASS；便携包重打（685,908,944 B，sha256 `6b926761…ef40`）+ `-Smoke` exit 0/ok=true。
- [ ] 后续可选：P-04 严格并发优化（查询长度上限/分桶、批目标调整、更多 ORT 线程——会增内存）；图片检索“首次加载慢”可在设置中给可选预热开关；首次运行（全新 WebView2 profile）耗时继续观察。
**回滚**：恢复 `image: Option<ImageTower>` 启动即加载、去掉 `with_arena_allocator(false)`、`typeFilter` 默认恢复 `"all"`、移除 `human_cadence_1s` 基准与首启/暖启双口径（改回单次全新 profile 测量）。无 schema/契约/新依赖变更。

---

### DEC-20261226-62 W5-A3 可选文本/图片嵌入模型：装配层 profile（`PKE_EMBED_MODEL_ID`/`PKE_EMBED_DIM`/`PKE_IMAGE_MODEL_ID`）+ 维度校验 + 设置默认值同步

- 日期：2026-12-26　决策者：A　状态：Accepted　契约版本：—（环境变量/装配层，无契约字段变更）
- 影响：A（`apps/desktop/src-tauri/src/services.rs`、`crates/settings/src/defaults.rs`）、B（`search::ensure_vectors` 的模型/维度不一致自动重建判定）、C（`OnnxEmbedder` 加载约定）　通知：@B @C @D　确认：W5-A3 已列入看板；48h 内无异议视为同意　关联：W5-A3、DEC-20261219-48、DEC-20261221-53、DEC-20261226-61

**决策**：
- 模型文件仍由 `OnnxEmbedder` 加载（目录：`PKE_EMBED_MODEL_DIR`/`PKE_IMAGE_MODEL_DIR` → `<app_data>/models/<name>` → 随包 `resources/models/<name>`）；A 在装配层加 `ConfiguredEmbedder` 包装：`model_id`/`dim` 读 `PKE_EMBED_MODEL_ID`/`PKE_EMBED_DIM`（缺省 = 内层 distiluse 768），`image_model_id` 读 `PKE_IMAGE_MODEL_ID`（缺省 = 内层 CLIP id）。
- **一致性保证**：`ConfiguredEmbedder` 对每次 `embed_chunks`/`embed_query` 校验向量长度 == 声明 `dim`（图片塔固定校验索引 `image` 命名向量维度 512），不一致 → `EMBED_FAILED`（不写坏索引）。`--self-check` 会跑一次真实 `embed_query("perknow self-check")` 并报告 `probe_dim`。
- `default_kb_settings` 的 `embedding.model_id`/`dim` 同样读上述环境变量（缺省不变）：新库 `settings_snapshot`/`kb_meta.vector_model/vector_dim` 与活动嵌入器一致。已有库若 `vector_model`/`vector_dim` 不一致，检索前 `search::ensure_vectors` 自动 `rebuild_vectors`（重建 Qdrant collection 为新维度并重写向量）。
- 适用范围：文本模型可换任意与 `OnnxEmbedder` 输入/输出约定兼容的 ONNX（WordPiece `input_ids/attention_mask`）；图片模型可换同 512 维的 CLIP 视觉/文本塔（维度由索引布局固定）。**设置页仍只读展示当前默认模型**（D 的界面未提供 profile 选择器）；多模型切换目前经环境变量声明（W5-A1 分发目录/自检已支持）。

**理由**：不修改 C 的 `OnnxEmbedder` 常量也能让“可选模型”的元数据、新库默认值与索引维度保持一致；把不匹配挡在写入前（而不是产生混合维度向量）。

**影响**：
- [x] A：`ConfiguredEmbedder`（包装 `Embedder`：delegate + 维度校验 + 覆盖 id/dim）、`build_embedder` 包装、`--self-check` probe、`default_kb_settings` env 覆盖、`.gitignore` 增 `dist/`。
- [x] 本地验证：`--self-check` 设 `PKE_EMBED_MODEL_ID=distiluse-alt-768 PKE_EMBED_DIM=768` → `ok=true`、`model_id=distiluse-alt-768`、`dim=768`、`probe_dim=768`；设 `PKE_EMBED_DIM=1024` → exit 2，`errors=["embedding probe failed: text query embedding dimension mismatch: configured 1024, model produced 768"]`。
- [ ] 后续：设置页/CLI 的 profile 选择器与模型下载目录管理（W6）；不同维度图片塔需同时调整索引层 `image` 命名向量配置（B）。

**回滚**：不设新环境变量时行为与 W4/W5-A1 完全相同；删除 `ConfiguredEmbedder` 包装与 `default_kb_settings` 的 env 读取即可回到固定模型常量。

---

### DEC-20261226-61 W5-A1 Windows 便携包与资源分发：随包 ORT/Qdrant/模型 + `--self-check` + 打包脚本

- 日期：2026-12-26　决策者：A　状态：Accepted　契约版本：—（打包/分发，无契约变更）
- 影响：A（`apps/desktop`、`scripts/`、`LICENSES`）、B（Qdrant 进程探测位置 `<app_data>/qdrant/bin`）、C（native 解析无需 MinerU）、D（无需前端改动）　通知：@B @C @D　确认：W5-A1 已列入看板；48h 内无异议视为同意　关联：W5-A1/W5-A2、`AGENTS.md` §11、DEC-20261213-38、DEC-20261221-52/53、`LICENSES/THIRD-PARTY.md` §4

**决策**：
- 交付形态：**Windows x64 便携包** `dist/PerKnowBase-<version>-win-x64.zip`（`scripts/package-windows.ps1` 生成；免安装、解压即用；NSIS/MSI 安装器留 W6/可选 `tauri-cli`）。
- 包布局：`PerKnowBase.exe`（release，内嵌前端 dist）；`onnxruntime.dll` 1.17.3 放 **exe 同目录**（`ort` 的 `runtime_dylib` 本来就查 exe 目录；装配前 `ensure_bundled_ort` 也把它写成 `ORT_DYLIB_PATH`）；`resources/qdrant/bin/qdrant.exe` 1.20.4；`resources/models/{distiluse-base-multilingual-cased-v2,multilingual-clip-vit-b32}/**`；`resources/manifest.json`（version/每个文件 size+sha256）；`self-check.cmd`；`README.txt`。`-NoModels` 可打瘦包（模型按需下载/放置，属受控下载路径）。
- 应用侧解析（`services.rs`）：模型目录 `PKE_*_MODEL_DIR` → `<app_data>/models/<name>`（存在模型文件时）→ 随包 `resources/models/<name>`；`qdrant.exe` 首次启动由 `seed_qdrant` 复制到 `<app_data>/qdrant/bin/`（`IndexStore::with_qdrant_if_installed` 的固定探测位置，90MB 一次性）；ORT 优先用户环境变量，其次 exe 同目录/resources。
- 自检模式：`PerKnowBase.exe --self-check [--self-check-out <file>]` 不启动 Tauri 窗口，检查随包资源可发现性并真正构建嵌入器（ORT+文本+图片模型），写 JSON 报告（`ok`/`embedder.model_id`/`dim`/`supports_images`/`probe_dim` 等），退出码 0/2。`package-windows.ps1 -Smoke` 解压 zip → 全新 app_data → 运行自检 → 断言 exit=0 且 `ok=true`。
- 资源不入库：打包脚本从本机缓存（`.tmp/ort-win`、`.tmp/qdrant-dist`、`.tmp/appdata/models`）或环境变量指定路径取；许可复核见 `LICENSES/THIRD-PARTY.md` §4 的 W5-A1 注记（Qdrant 1.20.4 Apache-2.0、ORT 1.17.3 MIT、文本/图片模型许可与哈希沿用原条目）。

**理由**：便携包 + 显式资源探测不依赖安装器权限/管理员，也不把 737MB 模型塞进仓库；`--self-check` 提供可自动化的“装完能用”证据（真实加载 ORT/模型而非只看文件存在）。

**影响**：
- [x] A：`apps/desktop/src-tauri/src/services.rs`（`bundled_resources_dir`/模型回退/`ensure_bundled_ort`/`seed_qdrant`/`self_check`）、`lib.rs`（`--self-check`）、`scripts/package-windows.ps1`、`scripts/README.md`、`LICENSES/THIRD-PARTY.md`。
- [x] 本地冒烟：完整便携包（含模型）解压到临时目录，使用全新 `PERKNOW_APP_DATA` 跑 `--self-check`（不继承 ORT/模型环境变量）通过：`ok=true`、`embedder.model_id=distiluse-base-multilingual-cased-v2-int8`、`dim=768`、`supports_images=true`、`image_model_id=multilingual-clip-vit-b32-int8`、`qdrant_present=true`。
- [ ] W6：可选的 Tauri NSIS/MSI 安装器（需 `tauri-cli`/NSIS 工具链与签名）；模型随安装包或首次下载的产品化文案。

**回滚**：删除 `scripts/package-windows.ps1` 与 `--self-check` 入口即可回到“开发者自行 `cargo run` + `scripts/fetch-embedding-model.ps1`”；应用侧资源探测是向后兼容的增量（无随包资源时行为与 W4 相同）。

---

### DEC-20261226-60 W5-C 同步质量收敛：任务取消/恢复与幂等补测；大文件解析性能与失败隔离（CSV 上限/PDF 单页 PARTIAL）

- 日期：2026-12-26　决策者：C　状态：Accepted　契约版本：0.1.7（不改契约字段/命令/表；`kb_cancel_op` 行为扩展由 A 确认）
- 影响：C（`crates/sync`、`python/parsers`）、A（`apps/desktop/src-tauri/src/commands/kb.rs` 的 `kb_cancel_op` 转发）、B/D（取消终态语义与 status）　通知：@A @B @D　确认：C 已实现并测试；**A 2026-12-26 确认**：`apps/desktop/src-tauri/src/commands/kb.rs::kb_cancel_op` 已追加 `services.sync.cancel_task(&payload.op_id)`（未知 id 幂等），不改 DTO/契约/命令表；接受取消不写 `last_error`、节点回退 pending/pending 的语义　关联：W5-C1、W5-C2、NFR-01/F-06/P-03、DEC-20261221-51、DEC-20261221-56/57、interface-contracts §1.2/§3.0（取消）

**决策**：
① **同步任务取消（W5-C1）**：`SyncServiceImpl` 新增固有方法 `cancel_task(task_id: &str) -> bool`（**不改 §3.6 trait 签名/命令表/DTO**）。每个任务（手动 trigger、事件批次 watch/active、周期 watch）在领取时登记独立 `CancelToken`（`Shared.cancels: Mutex<HashMap<task_id, CancelToken>>`，终态移除）。`apps/desktop/src-tauri/src/commands/kb.rs::kb_cancel_op` 在 `kb.cancel(op_id)?` 后追加 `services.sync.cancel_task(&op_id)`（未知/已完成返回 false，命令仍 Ok 幂等）。`fs_refresh` 的 `OperationHandle.op_id` 就是 `SyncTask.task_id`，既有“取消长任务”即可取消刷新/对账；`sync_trigger` 返回的 task_id 也可经 `kb_cancel_op` 取消。取消是协作式的安全点：parser.parse 传入该 token（`SidecarParser` 发 cancel/杀进程后返回 CANCELLED）；`execute_scope`/`apply_event`/`event_delete` 每个条目/事件前检查；`process_file` 在开始时、parse 后、chunk 后、embed 后、**开始改索引前**检查。一旦进入“index.delete(旧) → index.upsert(新) → chunk_replace_file → node indexed”，不再响应取消（避免半截索引/半截块）。取消期间尚未进入索引写：节点回退为 `parse_status=pending,index_status=pending,error=null`（`mark_cancelled`，不算失败），旧 chunks/旧索引点保持；取消发生在 index 替换后则该文件正常完成后再以任务取消停止。
② **取消终态与恢复**：任务状态 `cancelled` 落 `sync_task`（`finished_at` 写入），发 `sync://progress phase=done` 终态帧（同一 task_id，done/total 为已计数项）；`status.last_error` **不写**（取消不是错误，UI 不弹失败）；`running_task_id` 释放。取消后**不自动调用 maybe_start_next**：事件批次中被取消的“当前事件（可能部分完成，重放幂等）+ 后续未处理事件”按原顺序放回队首（`requeue_events`），`pending_events` 保留，等下一次外部触发/周期 tick/手动 `sync_trigger` 消费；手动/All/fs_refresh 取消后剩余文件/目录同样由下一次对账（周期/手动刷新/事件）恢复（no-op 条件不满足 → 重新解析）。取消幂等：完成后再 cancel 返回 false。
③ **失败重试与幂等补测（W5-C1）**：保留 `index_write_with_retry`（retryable `INDEX_UNAVAILABLE` 最多 3 次 ×50ms），并**推广到所有同步索引写入口**：`delete_node` 的 `index.delete`、`move_node` 的 `index.update_path`、不支持类型的清理 `index.delete`（此前只有 `process_file` 的 delete/upsert 有重试）。实测线索：全 workspace 测试并发运行时 `fs_active_events_drive_create_move_modify_delete` 曾出现 delete 索引点瞬时失败 → `delete_node` 吞错后已删元数据、旧索引点残留（raw BM25 仍命中）；加统一重试后通过，并在 FlakyIndex 用例中验证 delete 前两次失败→第 3 次成功、元数据与索引点都清空。修正 `mark_index_stale`：解析/分块/嵌入已成功但索引写失败时置 `parse_status=parsed` + `index_status=stale` + `error.code=INDEX_UNAVAILABLE`（此前 parse_status 停在 parsing，与 §5.2 “indexed/stale 基于 parse 成功”不符）。再次对账因 no-op 要求 parsed+indexed 不满足而重试；重试前旧 chunks 仍在 DB（不写半截新块）。补测：主动/被动 create/modify 重放（parser 只调一次、chunk id 不变）、delete 重放（第二次 no-op 不报错）、move 重放（不重解析）、删除后重建（新 file_id、一个块、旧索引不命中）；临时索引抖动 2 次 → 第 3 次成功且不重解析；持续 5 次失败 → partial_failed + stale + 旧块保留，下一次 All 恢复 indexed 且新内容可检索；失败文件不阻塞其它文件（既有）。
④ **W5-C2 大文件解析鲁棒性（python native sidecar）**：`parse_csv` 解析期间把 `csv.field_size_limit` 临时提高到 ≥16 MiB（解析后恢复），大单元格不再被标准库默认 128 KiB 误判 invalid_csv；`_pdf` 单页 `extract_text()` 抛异常时该页记 **PARTIAL** 警告（含 `source_location.pdf(page)`）并继续其余页（整份坏/加密仍是 `PARSE_FAILED`）；XLSX/CSV 大表不引入截断上限（仍全量输出，W5 预算内）。新增大文件测试（`python/parsers/tests/test_w5_quality.py`）：CSV 20001×8 行/300KB 单元格、XLSX 多 sheet 3000+500 行、PDF 80 页文本层（80 个 pdf 定位块）、DOCX 600 段+120×4 表、HTML 4000 块、2 MiB 伪 PNG（仅元数据 IMAGE 块，不解码像素）；本地实测指示性耗时：CSV ~92ms、XLSX ~605ms、PDF ~102ms、DOCX ~1756ms、HTML ~128ms、image ~0.1ms（预算宽松防数量级回归，CI 机器差异容忍）；坏的大 xlsx/pdf/docx 在同一 server 依次返回 `PARSE_FAILED` 且不影响随后好文件解析（无 inflight/缓存污染）。
⑤ **Rust 端到端性能/NFR-01（W5-C2）**：新增 `sync_service.rs::large_csv_and_image_sync_through_real_sidecar_within_budget`：真实 Python sidecar → ParsedDocument → RecursiveChunker → BM25，5001 行 CSV（~300KB）+ 约 1MB 伪 PNG；本机单次全量同步 ~2.36s（≤30s NFR-01 预算），第二次对账 hash 未变 → no-op ~75ms 且 chunk id 不变（不重解析/不重写块）；依赖缺失时按既有 sidecar 测试规则 skip（CI rust 作业有 python3；CSV/图片路径仅用标准库，无 W4 依赖也可跑）。
⑥ **长路径/缓存回归保持（W5-C2）**：新增 `test_cache.py::test_write_assets_supports_long_paths_and_replaces_atomically`（`cache.write_assets` 走 `_long_path`、长路径可写/覆盖/无 tmp 残留）；`sidecar_roundtrip` 2 条本机已通过；`multiformat_fixtures` 12 样例回归保持；`python -m unittest discover ...` 现 112 条全绿。**无新增第三方依赖**（标准库 csv/PDF 既有 pypdf 行为调整），无需 LICENSES 变更。

**理由**：W5-C1 要求“被动/主动事件重复、失败文件重试、长任务取消/恢复路径补测；进度/终态稳定”；§1.2 规定 `sync_*` 必须支持取消，但 §3.6 trait 无 cancel 方法/命令（`sync_cancel` 不在 §4 命令表），最小不破契约的做法是固有 `cancel_task` + 复用既有 `kb_cancel_op`（fs_refresh 的 op_id 即 task_id）。W5-C2 要求大文件解析耗时/失败恢复与缓存/长路径回归；原 CSV 字段上限、PDF 单页异常会拖垮整份文档是真实质量风险，按上述最小改动收敛。

**影响**：
- [x] C：`crates/sync/src/{service.rs,worker.rs,lib.rs}`（cancels 注册/回调/检查点/requeue/mark_cancelled/mark_index_stale parse_status/取消不写 last_error）、`crates/sync/tests/sync_service.rs`（+5 集成：幂等重放、手动取消+恢复+终态帧、事件批次取消重入队、flaky index upsert/delete 重试→stale→恢复、大 CSV+图片真实 sidecar 性能/缓存 no-op；共 17 集成）
- [x] C：`apps/desktop/src-tauri/src/commands/kb.rs`（`kb_cancel_op` 转发 `sync.cancel_task`；幂等）
- [x] C：`python/parsers/src/perknow_parsers/native_formats.py`（CSV field_size_limit、PDF 单页 PARTIAL）、`tests/test_w5_quality.py`（新 9 条）、`tests/test_cache.py`（长路径 assets）；`crates/sync/README.md`、`python/parsers/README.md`
- [x] A：已确认并核对 `kb_cancel_op` 追加 `sync.cancel_task` 的接线与 DEC；知悉 `status.last_error` 对取消不写、`parse_status=parsed+stale` 修正
- [ ] D：如需在 UI 提供“取消同步/刷新”，把 `sync_trigger`/fs_refresh 返回的任务 id（或 OperationHandle.op_id）传给现有 `kb_cancel_op` 即可（无需新命令/类型）；取消后状态栏按 `sync://progress phase=done` 结束

**回滚**：去掉 `Shared.cancels`/`cancel_task`、取消参数与检查点（恢复旧签名）、恢复 `kb_cancel_op` 仅调用 `kb.cancel`、撤回 `mark_index_stale` 的 parse_status 与 `mark_cancelled`；Python 撤回 CSV 字段上限临时提高与 PDF 单页 PARTIAL（回到整份失败）。无 schema/契约字段/生成物依赖。

---

### DEC-20261226-59 W4 验收续修：历史完整回答快照、统一预览保护/操作、自动同步常开与旧 DOCX 重解析

- 日期：2026-12-26　决策者：A/B/C/D（第二轮验收反馈收敛）　状态：Accepted　契约版本：**0.1.6 → 0.1.7（MINOR）**；`SCHEMA_VERSION` 2→3
- 影响：A（contracts/storage/settings/kb_open 接线）、B（search 历史记录）、C（sync 主动事件常开、解析器版本/旧 DOCX 修复）、D（历史/检索/预览 UI）　通知：@A @B @C @D　确认：用户 W4 验收反馈；关联：DEC-20261225-58、DEC-20261221-51/56/58、FR-08/F-06/F-07/FR-03、数据模型 §2.13/§4

**决定**：
1. **历史完整回答快照（0.1.7 MINOR）**：`HistoryRecord` 新增可选 `summary: SummaryResponse | null` 与 `prompt: PromptPackage | null`（`#[serde(default)]` 兼容旧记录）。`search` 写历史时：总结模式保存完整 `SummaryResponse`（答案全文、引用、降级/模型/用量等），测试模式保存完整 `PromptPackage`；极简模式两者为 `null`。`history_list` 仍返回轻量记录（`summary/prompt=null`），`history_get` 返回完整字段；UI 点击“复现”才按需 `history_get`，总结模式用 `SummaryAnswer`、测试模式用 `PromptPackageView` 展示当时完整回答/提示词包。旧记录 `summary/prompt=null` 时回退摘要/命中快照并提示“旧版本未保存完整回答”。历史快照仍不可变，不重新检索/不调用 LLM。
2. **数据库迁移 0003**：新增 `kb/0003_history_snapshots.sql`：`history.summary_json TEXT NULL`、`history.prompt_json TEXT NULL`；`history_insert`/`history_get` 序列化/读取，`history_trim` 的字节估算计入两个新列。旧库打开自动迁移；`SCHEMA_VERSION=3`，导出/导入按既有 schema_version 校验。**无新增命令/事件**（40/7 不变）。
3. **历史与检索命中预览统一**：历史命中点击不再直接 `fs_open`；alive 的文本类（text/markdown/html/csv/json/notebook/code）用 `fs_read_text` + `TextPreviewModal`，非文本先进入统一保护/操作弹层；`SearchHitCard` 非文本点击也进入同一弹层，不再系统应用直开。弹层保留“用系统应用打开 / 打开所在位置 / 手动更新 / 删除 / 强制显示 / 关闭”，与浏览器页一致；按契约 `alive=false` 的历史命中仍置灰禁跳，原摘要/预览继续显示。
4. **自动同步常开**：`watch.active_sync` 保留为兼容字段，固定 `true`（`SettingsServiceImpl::load_app/update_app/import_json` 归一化；后端 `submit_event` 不再检查它），前端删除该开关；应用内 `fs_*` 主动事件始终入队。`kb_open`/`kb_switch` 成功后 best-effort 立即触发一次 `sync_trigger(All)`，拾取关闭期间的外部变化并让迁移标记的 `index_status=stale` 文件重解析；随后仍由 watcher 即时监听 + 周期兜底。设置页保留“周期兜底对账间隔（秒）”并加说明：`notify` 约 500ms 去抖即时响应外部操作；周期 tick 只在 watcher 漏事件/离线等场景兜底，不是正常同步的等待间隔，所以改周期不会改变常规 Explorer 操作的即时性。
5. **旧 DOCX 行号→页号修复**：`ParserConfig.native_parser_version` 升为 `native-2`（新缓存键，避免命中旧 DOCX 逻辑行号缓存）；migration 0003 把所有旧 `docx` 且 `parsed+indexed` 的 `file_node` 标记为 `parse_status=pending`、`index_status=stale`（`parse_status` 枚举无 stale，必须保持合法枚举值），打开库触发增量对账后按当前流程重解析并更新 chunk/索引。前端 `formatSourceLocation(loc, fileType)` 对旧数据兜底：`file_type=docx` 且 `loc.kind=text` 显示 `P1`（近似页），重解析完成后显示实际近似页 `SourceLocation.pdf(page)`；其余类型不变。单页 fixture manifest 仍期望 `page_count=1`。
6. **首次检索较慢的说明**（仅文档说明，无行为回退）：首次打开旧库/升级后的第一次检索可能触发 `ensure_index_matches_model`（旧 collection 缺 `image` 命名向量或模型维度变化 → `rebuild_vectors` 逐块重新嵌入，CLIP/ORT 模型首次加载与预热、Qdrant collection/索引加载、磁盘缓存冷启动、并可能叠加打开时的初始同步/旧 DOCX 重解析）；后续检索复用已加载模型、已重建索引与 OS 文件缓存，故明显更快。W5 性能项继续优化预热/指标。

**理由**：第二轮验收要求历史“复现”真正给出当时完整结果；非文本入口统一保留应用内操作，消除系统应用直开的不一致；开关隐藏且行为常开更符合用户预期；旧 DOCX 行号是历史数据+解析缓存残留，必须迁移标记+版本升级+打开时重解析才能根治。

**影响**：
- [x] 契约：`contracts/data-model.md` §2.13/§4、`contracts/interface-contracts.md` §3.8、`contracts/CHANGELOG.md`、`contracts/README.md`、`architecture-boundaries.md`；`crates/contracts/src/{history.rs,settings.rs,version.rs}`；生成 `HistoryRecord.ts`/`WatchSettings.ts`/`version.ts`
- [x] A：`crates/storage/migrations/kb/0003_history_snapshots.sql`、`storage/kb_repo.rs`、`storage/migrations.rs`、`settings/service.rs`、`apps/desktop/.../commands/kb.rs`
- [x] B：`crates/search/src/service.rs`、`crates/search/tests/w2_search_it.rs`
- [x] C：`crates/sync/src/{service.rs,lib.rs,watcher.rs}`、`crates/pipeline/src/parser.rs`
- [x] D：`HistoryRecordCard.tsx`、`SearchHitCard.tsx`、`UnsupportedPreviewModal.tsx`、`KnowledgeBrowserPage.tsx`、`SettingsPage.tsx`/`use-app-settings.ts`、`format.ts` 及测试
- [x] 测试：history service 5 项（含完整快照仅 get 返回）、search 8 项（含 summary/prompt 快照断言）、migration 校验、UI typecheck/lint/65 测试

**回滚**：恢复到 DEC-20261225-58 的代码并保留 0003 的新列（可空不伤旧逻辑）或删除新列；`SCHEMA_VERSION` 回退须同步迁移链。无不可逆数据改写（DOCX 仅置 pending/stale 后可重解析）。

### DEC-20261225-58 W4 验收修复：历史页内快照复现、active_sync 边界、设置生效与多格式/图片体验收敛

- 日期：2026-12-25　决策者：A/B/C/D（验收反馈收敛）　状态：Accepted　契约版本：0.1.6（不改 wire 字段/命令/枚举；更新说明与生成 TS 注释类型）
- 影响：A（设置/检索接线、KB 高级配置、目录选择）、B（历史快照呈现、检索默认值、类型筛选）、C（watcher 语义、图片改名块定位、DOCX 分页定位）、D（历史/设置/搜索/浏览器 UI）　通知：@A @B @C @D　关联：W4 验收问题与建议，DEC-20261221-51/56、FR-03/FR-08/FR-12

**决定**：
1. **历史复现改为页内快照**：`HistoryRecord.result_summary` 与 `hits`（含 `preview`/`rel_path`/`source_location`）保持记录时快照不变；总结模式的 `result_summary` 保存当时 LLM 答案截断的纯文本摘要（≤200 字，不存 LLM 全文），极简/测试模式保持前三条预览摘要。历史页“复现”只展开本页保存的快照，不调用检索命令、不调用 `openReproduceTab`、不导航/不占检索标签。`alive=false` 仅禁止跳转，仍显示原摘要与预览；`history` 表/契约字段不新增。
2. **`watch.active_sync` 边界**：该开关只决定应用内 `fs_*` 写操作发出的 `SyncSource::Active` 事件是否主动入队（false 时丢弃 active 事件）；`notify` watcher 的 passive 事件与周期兜底 tick **始终运行**，不再受 `active_sync` 控制。设置页标签与悬浮说明写明“外部文件监听始终生效”。本条覆盖 DEC-20261221-51 ⑤ 中“false 丢弃 passive/tick”的旧实现，索引/历史/API 不变。
3. **设置页完整可见与生效**：高级组暴露 `storage.storage_root`、`storage.history_limit.{max_items,max_bytes}`、`search.default_hybrid`（通道/权重）、`search.rrf_k`、`search.top_k`、`display.preview_chars`、`display.top_k_options`、`watch.{interval_secs,active_sync}`；保存沿用 `settings_update_app`。检索请求每次读取最新 `AppSettings`：`top_k`/`preview_chars`/混合通道与权重/RRF 来自设置，支持每标签 `topK` 覆盖（候选档位来自 `top_k_options`）。历史存储字节在 UI 以 MB 编辑；`HistoryLimit.max_bytes` 的 ts-rs 输出仅标注为 `number`（u64 线上仍为整数，无契约字段改变），避免前端 BigInt 序列化问题。设置导入后同时重载 LLM 与 AppSettings 状态并重置表单，无需手动刷新。
4. **设置项说明**：设置页为 RRF 常数添加悬浮/可见说明（`Σ 权重/(k+名次)`，k 默认 60，越大越平滑）；为 `display.top_k_options` 添加说明（检索页返回条数下拉候选档位），并新增档位编辑。
5. **高级配置**：设置页增加“当前知识库高级配置”，读写 `settings_get_kb`/`settings_update_kb`：分块策略/`max_chars`/`overlap_chars`/`code_aware` 可编辑，`requires_rebuild=true` 时确认后调用 `kb_rebuild`；Embedding 当前运行时固定为 `distiluse-base-multilingual-cased-v2-int8`（768 维）+ CLIP 图片模型，页面展示模型/维度/图片开关为只读并说明多模型切换留待 W5 分发支持（不写入与运行时不一致的 model_id）。
6. **检索粗粒度类型筛选**：所有模式共用请求过滤器；`all` 不加过滤，`image` 传 `file_types=["image"]`，`text` 传全部可解析文本格式（text/markdown/pdf/docx/html/csv/xlsx/json/notebook/code，不含 image/other）。每标签独立保存 `topK` 与 `typeFilter`。
7. **无法文本预览的文件**：知识依据浏览页点击 image/pdf/docx/xlsx/other 等二进制/文档文件时，不调用 `fs_read_text`，先显示“不支持直接预览”提示；仅点击“强制显示”才读取文本，避免默认显示乱码/二进制；检索命中卡的非文本类型直接走系统应用打开。
8. **图片改名后的快照一致性**：`move_node` 对独立图片块调用存储新增的 `chunk_update_image_path`，同步更新 `chunk.content`（搜索摘要）、`content_hash`、`source_location.file`（跳转目标），并继续更新索引路径；不再出现可打开新文件但显示旧路径/旧图片定位。历史记录仍按契约保留旧快照，不随之改写。
9. **DOCX 页级定位**：DOCX 不再使用文档顺序逻辑行号；按显式分页符与 `w:lastRenderedPageBreak` 近似分页，`SourceLocation.pdf(page)`，`page_count` 为近似页数（至少 1）；单页 fixture `summary.docx` 期望 `page_count=1`。PDF 继续真实页级定位；HTML 保持源码行号。
10. **目录选择图形化**：知识库管理页“从目录建库”的源目录与设置页数据存储地址增加系统目录选择对话框（`@tauri-apps/plugin-dialog`，已有依赖），仍允许手工校正输入。

**理由**：验收反馈直指 W4 的交互/语义偏差：历史“复现”名不副实、监督开关误伤外部 watcher、设置只写不生效、二进制预览与图片改名定位不一致。修复在既有契约/命令内完成，不需改 schema、无需新增依赖或 bump 契约版本。

**影响**：
- [x] A：`use-app-settings`/`SettingsPage`/`KbAdvancedSettings`、`HistoryLimit.max_bytes` ts 类型标注、`SearchedRequest` 读取设置、KB 目录选择
- [x] B：检索过滤器/默认值接线由 D 完成；历史快照字段未变；`perknow-search` 无后端字段改动
- [x] C：`watcher.rs`/`service.rs` 主动事件门控、`worker.rs` 图片改名块更新、`python/parsers/native_formats.py` DOCX 页级定位、manifest 期望
- [x] D：历史卡片/页面、搜索筛选/返回条数、设置可见/导入刷新/悬浮说明、知识库浏览强制预览
- [x] 契约：`contracts/data-model.md` §5.2 DOCX 定位说明；`apps/ui/src/lib/tauri-api` 生成物仅 `HistoryLimit.ts` 数值类型标注；DEC 索引/后续

**回滚**：恢复旧前端提交与 `worker.rs` 的 `chunk_update_image_path` 调用、恢复 watcher `auto_sync_enabled` 检查、恢复 DOCX 文本行号及 manifest `page_count=null` 即可；无 schema 迁移。

### DEC-20261221-57 W4-C2 本机 sidecar round-trip 长路径失败：根因（Windows MAX_PATH 缓存临时文件名）与 `\\?\` 修复

- 日期：2026-12-21　决策者：C　状态：Accepted　契约版本：0.1.6（无契约改动）
- 影响：C（`python/parsers/cache.py`、fixtures 回归）、A（CI 保持必过）、B（解析缓存）　通知：@A @B　确认：C 已修复并在本机验证　关联：W4-C2、STATUS §5、DEC-20261221-56、data-model.md §7

**根因**：`cargo test -p perknow-pipeline --test sidecar_roundtrip` 在 Windows 本机失败 `INTERNAL: sidecar 内部异常`，并非 Rust 传参/临时路径整体不可用，而是解析缓存写入时 `cache.write` 的原子临时文件名 `parsed.json.tmp-<pid>` 超过 Windows MAX_PATH(260)：测试缓存目录 `<repo>/target/tmp/sidecar-roundtrip/<kb_uuid>/cache/<file_uuid>/native-1-<16hex>/<64hex>` 长 240 字符，`parsed.json`(251) 能写，`parsed.json.tmp-<pid>`(≈263) 抛 `FileNotFoundError`，被 server `handle()` 的兜底 except 转成 `SIDECAR_INTERNAL` → Rust `INTERNAL: sidecar 内部异常`。直接调用同一参数若目录更短（或不用原子临时名）能成功，故之前误判为“长临时路径/权限”。已用最小 Python 复现脚本验证（240 字符目录 mkdir/直写 parsed.json OK，带 .tmp-12345 失败）。

**修复**：`cache.py` 新增 `_long_path(path)`：仅当 `os.name == 'nt'` 且路径 `>= 240` 字符时，对真实文件操作使用 `\\?\` 扩展长度前缀（UNC 用 `\\?\UNC\...`）；`write` 的 mkdir、`_atomic_write`（tmp+os.replace）、`read_meta` 与新增 `write_assets` 都走该包装；返回给调用方/写入 `ParsedDocument.cache_path` 的仍是原始路径（不带前缀），契约缓存布局 `<cache>/<file_id>/<parser_version>-<options_hash>/<content_hash>/` 不变。非 Windows/短路径行为不变。加回归单测 `test_write_supports_windows_long_cache_paths`（目录+临时名 >260 仍可写/读/无残留）。

**验证**：本机 `cargo test -p perknow-pipeline --test sidecar_roundtrip` 两条（`markdown_parse_writes_cache_and_hits_it`、`notebook_cells_keep_cell_locations`）现均通过（修复前均 INTERNAL）；`python -m unittest discover -s python/parsers/tests -t python/parsers` 全过；CI Linux 本来就未触发（路径长度<260/无盘符规则），修复不改变 Linux 行为，保持必过。

**影响**：
- [x] C：`python/parsers/src/perknow_parsers/cache.py`（`_long_path`/`write`/`_atomic_write`/`read_meta`/`write_assets`）、`tests/test_cache.py` 新测试
- [x] C：STATUS §5 该阻塞项删除/更新（见 C 的 STATUS 收尾）
- [x] A：知悉根因与修复；本机以 `sidecar_roundtrip` 通过为准，CI 保持必过（2026-12-22 W4 收尾复测本机 2 项通过）

**回滚**：撤回 `cache._long_path` 包装回到直接 Path 操作（Windows 上长缓存路径会再现 W4-C2 失败）。无数据格式变化。

---

### DEC-20261221-56 W4-C1 多格式解析：sidecar native 扩展 PDF/docx/html/csv/xlsx/图片（pypdf + python-docx + openpyxl）

- 日期：2026-12-21　决策者：C　状态：Accepted　契约版本：0.1.6（不改字段/枚举/命令；仅实现 §5.2 的格式解析路径）
- 影响：C（`python/parsers`、`crates/pipeline`、fixtures 回归）、A（契约 §5.2 路径措辞/CI python 作业/许可）、B（图片嵌入以文搜图端到端）、D（多格式结果 UI/fixtures manifest）　通知：@A @B @D　确认：C 已实现并测试，待 A 确认依赖与路径措辞　关联：W4-C1、DEC-20261221-53、DEC-20261221-51、FR-12/F-12/F-11/FR-04、data-model.md §5.2/§2.4、BAN-20

**决策**：
① **实现路径**：W4-C1 在 sidecar 的 `--mode native` 里直接实现 PDF/docx/html/csv/xlsx/图片 解析（`native_parser.py` 扩展；二进制类走 `parse_native_bytes`），**不依赖 MinerU 安装**（MinerU 适配器仍留作后续可选增强）。data-model §5.2“解析路径”一列写的是 MinerU；本 DEC 记录实际落地为 native 解析，输出契约（`ParsedDocument`/`Block`/`SourceLocation`/`warnings`）不变，请 A 后续把该列措辞调整为 “native（pdf/docx/html/csv/xlsx/image）”。`initialize.supported_formats` 上报全部 11 个 FileKind（不再有 W4 待建告警）；`mineru_version` 仍如实报 `unavailable`。
② **新增 Python 依赖（BAN-20；仅 sidecar 进程，不进 Rust 二进制）**：`pypdf==7.4.2`（BSD-3-Clause，PDF 文本层抽取/页数）、`python-docx==1.2.0`（MIT，DOCX 段落/表格/图片）、`openpyxl==3.1.5`（MIT，XLSX 按 sheet 读取）；传递依赖 `lxml==5.3.0`（BSD-3-Clause）、`typing_extensions==4.16.0`（PSF-2.0）、`et-xmlfile==2.0.0`（MIT）。写入 `python/parsers/pyproject.toml dependencies`（精确 pin），并在 `LICENSES/THIRD-PARTY.md` 新增 Python sidecar 表（§1b）。CI `python (sidecar)` 作业本就走 `pip install -e python/parsers`，会自动装这些依赖；Rust `rust` 作业的既有 sidecar_roundtrip 只用 text/md/ipynb，不触发新依赖导入（在函数内惰性 import）。
③ **PDF（pypdf）**：逐页 `extract_text()`，每个有文本的页一个 TEXT 块（页内空行分段可保留为同块）；`SourceLocation.pdf(page=1-based, bbox=None)`；`page_count`=总页数；`options.page_range{start,end}`（1-based 含端点）只取该范围页但仍报总页数；加密 PDF → `PARSE_FAILED`（reason=encrypted_pdf，retryable）；损坏/不可解析 → `PARSE_FAILED`（reason=invalid_pdf）；扫描件无文本 → `blocks=[] + EMPTY_TEXT`（OCR 为扩展）。PDF 内嵌图（`page.images` 中 png/jpeg）尽力抽取为 `assets/pdf-<page>-<n>.<ext>` 的 IMAGE 块（见 ⑥；取不到/不支持的格式静默跳过，不使整篇失败）。
④ **DOCX（python-docx）**：按 `document.iter_inner_content()` 的正文顺序：段落 `style.name` 为 `Heading 1..6`/`Title` → TITLE（level=1..6／Title=1），`List Bullet`/`List Number`（含 Localized 不带）→ LIST，其余非空段落 → TEXT；空段落跳过。表格 → `TABLE` 块（`TableData(sheet="table-<n>", rows)`，行文本按单元格 `cell.text`、空为 ""）。**定位**：docx 无页码；用文档顺序的“逻辑行号” `SourceLocation.text(line_start, line_end)`（每个段落/表格占连续逻辑行，表格每行按渲染行计）——写入本 DEC 向 A/B/D 说明（fixtures notes 允许文件级或行号）。内嵌图（`word/media/*` 中 png/jpg/jpeg，按条目名排序）→ IMAGE 块（`assets/docx-<n>.<ext>`）追加在正文块之后；其它格式跳过。
⑤ **XLSX（openpyxl read_only+data_only）**：每个 sheet 一个 `TABLE` 块：`TableData(sheet=sheet 名, rows=所有非空行)`，单元格值转字符串（`None`→""、整数不带 `.0`、浮点用 repr、日期 isoformat）；`SourceLocation.table(sheet)`（row/col=None）；空 sheet 也产出空 TABLE 块（chunker 不会产块）。`.xls` 旧格式 best-effort：openpyxl 打不开 → `PARSE_FAILED`（reason=invalid_xlsx），不冒充支持。损坏/加密 → `PARSE_FAILED`。
⑥ **CSV（stdlib csv）**：一个 TABLE 块，`sheet = rel_path 文件名（basename）`，rows 为全部记录（行宽不足补 ""，末尾全空行丢弃），`SourceLocation.table(sheet, row=0)`；空文件 → EMPTY_TEXT。
⑦ **HTML（stdlib html.parser）**：`h1..h6`→TITLE(level)、`p`→TEXT、`li`→LIST、`pre`→CODE、`tr`→TEXT（单元格以 " | " 连接）、其余正文文本忽略；`script/style/noscript/template` 内容丢弃；`<title>` 只在正文没有任何块时作为 TITLE 兜底（避免与 `<h1>` 重复）；文本空白折叠为单空格；`SourceLocation.text` 用原文真实行号（HTMLParser.getpos 的起止标签行）。`<table>` 的行按 TEXT 输出（不造 table sheet 语义；table 块仅 csv/xlsx/docx）。
⑧ **图片（独立文件）**：`jpg/jpeg/png` → 单个 IMAGE 块：`text=None`、`image=ImageRefData(rel_path=rel_path)`、`SourceLocation.image(rel_path)`、`page_count=None`、`warnings=[]`（不产 OCR 文本、不读像素；B 的 CLIP 嵌入按 `files/<rel_path>` 取像素）。**抽取图**：解析结果同时返回 `assets`（相对缓存目录的 `assets/<safe name>` → bytes）；server 仅在 `cache_enabled 且 cache_dir 非空` 时写入 `<cache_dir>/assets/`（用 cache 的 Windows 长路径保护），此时文档带抽取图 IMAGE 块；cache 关闭/无 cache_dir 时不产出抽取图块（避免引用不存在的资产）。独立图片不受此开关影响。chunker 对 IMAGE 块沿用 B 的实现（content=image.rel_path、chunk_type=image、token_count=0）。
⑨ **Rust 侧**：`crates/pipeline/src/kinds.rs::supports_native` 扩为除 `Other` 外的全部 11 个 kind；`SidecarParser::parse` 的不支持提示改为 native 不支持；`ParserConfig.native_parser_version` 保持 `native-1`（W1-W3 的文本格式输出未变；新格式此前不会解析成功，无旧缓存可失效）；`parse_file` 请求/响应字段不变。`fs`/`sync` 的 kind 映射（`tree.rs`）本就覆盖这些扩展名，无需改。
⑩ **fixtures 回归**：新增 `python/parsers/tests/test_integration_fixtures.py`，读取 `tests/integration/fixtures/manifest.json` 对 12 个 fixture 逐个调用 native 解析并断言 `block_types`(exact 或包含)/`text_contains`/`page_count`/`warnings`/`table`(csv rows/cols/sheet、xlsx sheets)/`images`；`manifest.json` 中 pdf/docx/html/csv/xlsx 的 `parser` 标签由 `mineru` 改为 `native`（与实现一致，字节/hash 不变）。Rust 侧新增 `crates/pipeline/tests/multiformat_fixtures.rs` 可选（依赖安装时跑：真实 sidecar）不强制——本 DEC 先用 Python 回归（CI python 作业装依赖）；如 A 愿意在 rust 作业加 pip install，可再补 Rust 端到端 fixtures。旧 sidecar golden/协议测试不变（golden 的 `parse_file` 回放只在 format 属于 native kinds 时改 kind，期望样例用 text 类）。**实现时核实**：`docx/summary.docx` 字节中并不含 manifest 原列的 `椭偏仪`（那是 xlsx `Params` 的内容；生成脚本与解包核实），已从 docx 的 `expect.text_contains` 移除并更新 `manifest.updated_at=2026-12-21`，样例字节/hash 不变、`check_fixtures.py` 通过。

**理由**：W4-C1 判据“PDF/docx/html/xlsx/csv/图片：sidecar/native 解析、错误映射、缓存与 fixtures 回归”；MinerU 安装体积/渠道未定且当前环境没有，轻量 pure-Python/成熟库足以覆盖 W4 验收样例与常见文档；把解析放 sidecar native 模式可直接复用既有缓存/协议/错误映射。新依赖均为宽松许可（MIT/BSD/PSF），仅 sidecar 进程使用。

**后续（2026-12-25，W4 验收）**：④ 中 DOCX “逻辑行号”定位被验收反馈改为页级定位：按显式分页符与 `w:lastRenderedPageBreak` 近似分页，输出 `SourceLocation.pdf(page)` 并上报近似 `page_count`（至少为 1）；`contracts/data-model.md` §5.2 与 `tests/integration/fixtures/manifest.json`（`docx/summary.docx` 期望 `page_count=1`）已同步，HTML 仍为源码行号。其余 ⑥–⑩ 不变（DEC-20261225-58）。

**影响**：
- [x] C：`python/parsers/src/perknow_parsers/native_parser.py`（+formats）、`server.py`（binary 分支/资产写）、`cache.py`（write_assets）、`pyproject.toml` 依赖；`python/parsers/README.md`
- [x] C：`crates/pipeline/src/kinds.rs`、`parser.rs`（提示/文档/单测）；`crates/pipeline/README.md`
- [x] C：`python/parsers/tests/test_integration_fixtures.py`、`test_native_formats.py`、`test_native_parser.py` 等新单测；`tests/integration/fixtures/manifest.json` parser 标签（mineru→native）+ docx 错误期望修正；`crates/pipeline/tests/multiformat_fixtures.rs`（真实 sidecar+chunker，缺 Python 依赖时 skip）；`tests/integration/fixtures/README.md`
- [x] C：`crates/sync/src/worker.rs` 补图片块嵌入分流（`chunk_type=image` → `embed_image_chunks`，独立图/抽取图 abs_path 解析同 kb::ingest；`IndexItem.model_id` 使用 image_model_id）+ sync 集成测试
- [x] C：`LICENSES/THIRD-PARTY.md` §1b Python sidecar 表（6 个包）与 DEC-20261221-56/57
- [x] A：确认依赖/许可（LICENSES §1b 已登记、`check-licenses` 通过）；`contracts/data-model.md` §5.2 解析路径已更新为 native；知悉 CI python 作业会 pip 安装 pyproject 依赖
- [x] A/D：知悉 docx 用逻辑行号定位、HTML 用源码真实行号、xlsx/csv 用 table(sheet,row)；`manifest.json` parser 标签已改 native
- [x] B：图片嵌入端到端（独立图片 IMAGE 块已产出；抽取图在 cache 打开时写 `cache_path/assets`）；D：W4-D3 多格式展示

**回滚**：删除 `native_parser` 的 W4 分支/资产写与 pyproject 依赖、`supports_native` 退回 5 个 kind、manifest parser 标签回 mineru、撤回 LICENSES §1b；无表/契约字段/生成物改动。

---


### DEC-20261221-55 W4-A2 `kb_rebuild` 初版编排：整库重建 + `rebuild_state` 断点 + 设置快照对齐

- 日期：2026-12-21　决策者：A　状态：Accepted　契约版本：0.1.6（实现，无新字段）
- 影响：A（`crates/kb/src/rebuild.rs`、`kb_rebuild` 命令、storage 助手）、B（索引按 chunk id 删除复用 `IndexService::delete`）、C（重建期间同步应被 `KB_BUSY` 挡住）　通知：@B @C @D　确认：W4-A2 已列入看板，48h 无异议视为同意　关联：DEC-20261220-48、`interface-contracts.md` §3.1/§4/§7.4、`data-model.md` §5.5

**决策**：
- `KnowledgeBaseService::rebuild(plan)` 在后台线程执行：`ClearCache`（删 `<kb>/cache`）→ 按旧 `chunk_id` 调 `IndexService::delete` 清索引项 → `repo.reset_files()` → `ingest_files` 用**当前设置**整库重新解析/分块/嵌入/索引 → `Verify`（`stats_refresh` + `metadata.settings_snapshot` 对齐 + `vector_model`/`vector_dim` 同步）。
- 每步写 `rebuild_state`（`rebuild_state_put`）；成功 `rebuild_state_clear`，失败/取消保留断点。初版“续跑”= 重跑整库重建（幂等）；按步骤断点续跑留 W5。
- 命令 `kb_rebuild {kb_id}` 的 payload 只有 `kb_id`：服务新增 inherent `rebuild_for_kb(kb_id)`，用 `perknow_settings::patch::collect_rebuild_reasons(meta.settings_snapshot, settings)` 生成 `RebuildPlan`（reason 按差异字段归类，steps 固定六步）再调 trait `rebuild(plan)`。`rebuild(plan)` 直接调用时使用 plan.op_id。
- 重建前若该库在当前进程打开，先关闭（同 delete/merge）；期间注册表状态 `busy`、`in_flight_op` 可见；结束恢复。索引旧项删除失败只记 `warnings`（元数据库是权威，未知 chunk 命中会被检索层丢弃），有 warning 时 op-done 为 `partial_failed`。
- 冲突/回滚边界补测（W4-A2 判据）：merge 新增 `skip`/`overwrite` 策略测试与“取消后目标不变”测试；`overwrite` 备份恢复路径已由 W3 的失败回滚测试覆盖。
**理由**：设置变更（chunk/embedding/parse）后必须让元数据、索引、`settings_snapshot` 一起回到一致状态；复用 `ingest_files` 与 `IndexService::delete` 不扩 trait。
**影响**：
- [x] A：`crates/kb/src/rebuild.rs`、`service.rs`（`rebuild`、`rebuild_for_kb`）、`storage`（`all_chunk_ids`/`rebuild_state_clear`/`rebuild_state_get`/`meta_update_settings_snapshot`）、桌面 `kb_rebuild` 注册（`table.rs` → Implemented）、单测 `rebuild_for_kb_rebuilds_index_and_aligns_snapshot`。
- [ ] B（W5）：嵌入维度变化时 Qdrant collection 需重建（`IndexStore::recreate_collection` 未进 trait；当前 rebuild 假定维度不变，维度变更会由 `ensure_collection` 报 `INDEX_VERSION_MISMATCH`）。
- [ ] C：重建期间被动 watcher 事件应被 `busy` 拒绝/排队（沿用 W2 `KB_BUSY`）。
**回滚**：把 `rebuild` 恢复为返回 `INTERNAL` 并移除 `kb_rebuild` 注册即可；`rebuild_state` 表与存储方法保留。

### DEC-20261221-54 W4-A1 导出/导入接入索引快照：`kb/index/**`、`manifest.index.tantivy`、恢复失败回退整库重建

- 日期：2026-12-21　决策者：A　状态：Accepted　契约版本：0.1.6（实现，字段已在 0.1.5 存在）
- 影响：A（`crates/kb/src/archive.rs`、`service.rs`）、B（`IndexService::snapshot/restore`，DEC-20261221-52）　通知：@B @C @D　确认：DEC-20261221-52 已由 A 确认；48h 无异议视为同意　关联：DEC-20261221-52、DEC-20261213-37、`data-model.md` §2.12/§6

**决策**：
- 导出（`include_index=true` 默认）：对当前打开库调 `IndexService::snapshot(kb_id, <storage_root>/.export-tmp/<op_id>)`；成功后 `archive::export_kb` 把快照目录打进 `kb/index/**`（`tantivy/**` + 可选 `qdrant.snapshot`），`manifest.index.tantivy=true`；op-done result 增 `index_included`。
- **快照失败不阻断导出**：`snapshot` 报错（如 Qdrant 未就绪）时清理临时目录、按“不含索引”导出（`tantivy=false`），result 带 `index_warning`；导入时按无快照路径重建。
- 导入：`manifest.index.tantivy=true` 时校验必须存在 `kb/index/tantivy/meta.json`（否则 `EXPORT_INVALID`）；解压/重命名后先 `IndexService::restore(new_kb_id, <kb根>/index)`（索引层负责 kb_id rekey）。成功则**不** reset 元数据、不重建索引，保留快照里的 file/chunk 行与统计。
- `restore` 失败（或未装配索引管线）：先把文件节点标 `index_status=stale`（`mark_index_stale`），再 `reset_files()` + `ingest_files` 整库重建（等价于 W2 无快照路径）；result 带 `index_restored=false`、`rebuilt=true` 与 `index_restore_error`。
- 无快照（`tantivy=false`）包：保持 W2 行为（reset + 重建）。
**理由**：导出/导入是跨进程的“可回导”契约；快照带来的是可选的加速/保真，不能让 Qdrant 暂时不可用把导出也堵死。恢复失败必须收敛到可检索的整库重建。
**影响**：
- [x] A：`archive.rs`（`export_kb(..., index_snapshot: Option<&Path>, ...)`、`ExportOutcome.index_included`、导入校验索引目录）；`service.rs` 导出/导入 worker；`storage.mark_index_stale`；测试 `export_import_restores_index_snapshot`（导出 zip 含 `kb/index/tantivy/meta.json`、manifest.true、导入后对新 kb 检索有命中）。
- [ ] W5：Qdrant 快照体积/耗时（约 386–430MB）与 `.export-tmp` 磁盘峰值在性能验收中验证。
**回滚**：`include_index=false` 或让 `export_kb` 固定不传快照即可回退 W2 行为；导入的 restore 失败已自动回退重建。

### DEC-20261221-53 W4-B2 图片向量化 + `SearchFilters` 全链路（多语种 CLIP 512 维 + image 依赖）

- 日期：2026-12-21　决策者：B　状态：Accepted　契约版本：**0.1.6**（W4-X1 落版）
- 影响：B（`crates/pipeline`、`crates/index`、`crates/search`、`apps/desktop`、`crates/contracts`）、C（解析图片块/缓存资产）、A（契约/许可/集合重建）、D（图片结果 UI）、CI（依赖/模型分发）　通知：@A @C @D　确认：**A 2026-12-21 确认**（接受 `ImageRef`/`Embedder` 新方法/命名向量 `image` 进 0.1.6；`image` 依赖已登记 LICENSES）→ **W4-X1 落版**；C 待确认　关联：W4-B2、W4-X1、FR-04/F-11、DEC-20261219-48、BAN-20

**决策**：
① **图片模型（真实多语种 CLIP，512 维共享空间）**：文本塔用 `sentence-transformers/clip-ViT-B-32-multilingual-v1`（Apache-2.0；ONNX 导出 `canavar/clip-ViT-B-32-multilingual-v1-ONNX`，`text_model.onnx` + `vocab.txt`，distilbert 多语种 WordPiece 复用 `BertWordPiece`）；视觉塔用 OpenAI CLIP ViT-B/32（MIT；`Xenova/clip-vit-base-patch32` 的 `vision_model_quantized.onnx`）。两者输出同一 512 维空间（L2 归一化），`IMAGE_MODEL_ID = multilingual-clip-vit-b32-int8`；模型文件不入库，由 `scripts/fetch-embedding-model.ps1` 下载到 `<app_data>/models/multilingual-clip-vit-b32/`（可用 `PKE_IMAGE_MODEL_DIR` 覆盖）。预处理按 CLIPFeatureExtractor（RGB、短边 224 双三次、中心裁剪 224、mean/std 归一化、CHW）。
② **新增依赖**：`crates/pipeline` 引入 `image = 0.25`（`default-features=false, features=["png","jpeg"]`，MIT OR Apache-2.0）；已登记 `LICENSES/THIRD-PARTY.md` §1/§4（含 CLIP 模型许可与文件哈希）。
③ **契约（0.1.6 候选，内部类型）**：`ImageRef` 增 `chunk_id`/`content_hash`（`EmbeddedChunk.record` 需要 id）；`Embedder` 增 `embed_image_query(text)`（CLIP 文本塔）、`supports_images()`、`image_model_id()`；`image_chunk` 向量写在 Qdrant 同名 collection 的第二个命名向量 `image`（512，Cosine），文本块仍在 `content`（`KbSettings.embedding.dim`，当前 768）；`IndexItem` 结构不变（按 `chunk_type=image` 选择命名向量）。`data-model.md` §3.1/§2.16 与 `interface-contracts.md` §3.5/§3.7 同步。**旧 collection 无 `image` 向量** → `ensure_collection` 返回 `INDEX_VERSION_MISMATCH`；桌面 `ensure_index_matches_model` 自动调用 `rebuild_vectors` 重建（重建同时重算文本与图片块）。
④ **图片块链路**：`RecursiveChunker` 对 `BlockType::Image` 产出 `chunk_type=image` 的块（`content = image.rel_path`，`source_location = SourceLocation::Image{file}`，`token_count=0`，仅作预览/定位，语义由像素向量承担）；`kb::ingest` 按块类型分流：文本块 `embed_chunks`、图片块 `embed_image_chunks`（独立图片 `files/<rel_path>`；文档抽取图按 `ParsedDocument.cache_path/assets/...`）；`rebuild_vectors` 同样分流。桌面 `build_embedder` 改用 `OnnxEmbedder::semantic_model_with_vision`，缺图片模型/ORT 直接启动失败（**不降级为纯文本**）。**前置依赖**：C 的 W4-C1 需把 native 图片解析（`image/diagram.png` 夹具）从 `_DEFERRED_KINDS` 接入并输出 `IMAGE` 块；否则建库时图片文件仍标 `unsupported`（本 DEC 的嵌入/索引/检索链路已在单测与检索集成测试中真实跑通）。
⑤ **`SearchFilters` 全链路**：`file_types` 与 `rel_path_prefix` 下推到 Tantivy（FILTER/Must 子句，前缀用转义后的 `RegexQuery`）；`file_types`/`chunk_types` 下推到 Qdrant `filter.must`（`match.any`）；`chunk_types`（BM25 无该字段）与 `mtime_after`（元数据库 `file_node.mtime` 为权威）在融合前按元数据库补过滤，并采用分批放大候选（50→2000）直到凑够 50 条过滤后命中或索引耗尽；`mtime_after` 含下界、非法时间戳返回 `SEARCH_INVALID_REQUEST`；删除 `FILTER_MTIME_UNSUPPORTED` 警告。向量通道同时查文本（`content`）与图片（`image`）两个命名向量，按 RRF 秩合并为单一向量列表（各自空间 cosine 分数不可比）。
⑥ **测试**：`pipeline/tests/image_embed.rs`（真实 CLIP：`diagram.png` 512 维 + 中文 `折线图`/`图表` 相似度高于 `身份证`/`苹果` + 纯文本嵌入器拒绝图片）；`index/tests/filter_image_it.rs`（Tantivy 前缀/类型过滤、Qdrant 图片命名向量与 payload 过滤）；`search/tests/w4_filter_image_it.rs`（过滤全链路含 60 块压满 top50 的 `chunk_types`/`mtime_after` 过采样、真实 CLIP + Qdrant 以文搜图命中 `pics/diagram.png`）；E2E 断言 `supports_images()`。

**影响**：
- [x] `crates/contracts/src/parse.rs`（`ImageRef`）、`crates/pipeline`（`onnx.rs`/`ports.rs`/`embedding.rs`/`chunker.rs`/`lib.rs`/`Cargo.toml`/`README.md`）、`crates/kb/src/ingest.rs`、`crates/index`（`qdrant.rs`/`bm25.rs`/`service.rs`/`README.md`）、`crates/search`（`service.rs`/`rebuild.rs`/`README.md`）
- [x] `apps/desktop/src-tauri/src/{services.rs,commands/search.rs}`、`tests/e2e_local_it.rs`；`scripts/fetch-embedding-model.ps1`、`LICENSES/THIRD-PARTY.md`
- [x] C（W4-C1）：native 图片解析输出 `IMAGE` 块（`source_location=image`），抽取图走 `cache_path/assets`，并在 fixtures 回归通过（DEC-20261221-56）
- [x] A（W4-X1）：契约 0.1.6 版本号与 CHANGELOG/TS 生成物落版；`kb_export/import` 接 W4-A1 快照
- [x] D（W4-D3）：图片结果 `file_type=image`/`chunk_type=image` 展示与跳转
- [ ] W5：图片模型（约 602 MiB）随安装包分发或保留下载脚本

**回滚**：把 `OnnxEmbedder` 装配退回 `semantic_model`、去掉 `image` 向量与 `embed_image_query` 调用即可回到纯文本 W3 行为；collection 重建会恢复单 `content` 向量（注意 0.1.6 字段保留需同步回退）。

---

### DEC-20261221-52 W4-B1 `IndexService::snapshot/restore`：Tantivy + Qdrant 组合快照

- 日期：2026-12-21　决策者：B　状态：Accepted　契约版本：0.1.6（随 W4-X1 落版；快照实现）
- 影响：B（`crates/index`）、A（W4-A1 `archive.rs`）、C（同步/重建协调）　通知：@A @C　确认：**A 2026-12-21 确认**：W4-A1 已按该布局接入（`kb/index/tantivy/**` + `kb/index/qdrant.snapshot`，`restore` 失败回退整库重建并标 stale）；C 待确认　关联：W4-B1、W4-A1（承接 W3-A3）、DEC-20261213-37、`data-model.md` §6

**决策**：
① **快照目录布局（`snapshot(kb_id, out)`，`out` 必须不存在或为空目录；非空 → `PATH_CONFLICT`）**：直接对齐 `data-model.md` §6 的 `kb/index/**`：
   - `out/tantivy/`：该库 Tantivy 索引目录文件副本（持写锁复制；跳过 `*.lock`；`meta.json` 最后复制）；
   - `out/qdrant.snapshot`：Qdrant collection 快照（仅当向量通道启用且 collection 存在；BM25-only/无点时不生成）。
   不新增元数据文件。Qdrant 侧走 REST：`POST /collections/{c}/snapshots?wait=true` → 流式下载 `GET /collections/{c}/snapshots/{name}` 到 `qdrant.snapshot.part` → 校验大小与服务端 `checksum`（sha256）→ 原子改名 → `DELETE` 清理服务端临时快照。下载/上传均为流式（不把 300+MB 快照读进内存）。导出不改动现有索引。
② **恢复（`restore(kb_id, snapshot)`，调用方保证无并发写）**：
   - 校验：目录不存在 → `PATH_NOT_FOUND`；缺 `tantivy/meta.json`/schema 缺字段/空 `qdrant.snapshot`/损坏 tar（不满足 `ustar` 头）→ `INDEX_VERSION_MISMATCH`；快照带 Qdrant 但当前装配无向量通道 → `INDEX_UNAVAILABLE`；
   - 先暂存 Tantivy（复制到 `<tantivy_root>/.restore-<kb_id>-*`、校验 schema，并在 `kb_id` 不同时重写文档 `kb_id` 字段以支持导入 rekey）；
   - Qdrant：删除目标 collection（404 忽略）→ 流式 multipart 上传快照到 `POST /collections/{c}/snapshots/upload?priority=snapshot` → `scroll`+`set payload` 将全部点 `kb_id` 对齐目标库（导入 rekey）；无 `qdrant.snapshot` 时也会清理目标库旧 collection；
   - 最后交换 Tantivy 目录（释放缓存句柄→删旧目录→rename）；任一步失败由上层按契约标 `index_status=stale` 并触发重建。
③ **与导入导出（W4-A1）的接口**：A 导出时对每个库调用 `snapshot(kb_id, <kb临时根>/index)` 后打包 `kb/index/**`（`manifest.index.tantivy=true`）；导入解压后对**新 kb_id** 调用 `restore(new_kb_id, <kb根>/index)`，索引层负责 rekey。`snapshot` 仅导出单个库的 Tantivy 目录（不是整个 `<app_data>/tantivy`），因此 A 无需知道内部路径。
④ **测试**：`crates/index/tests/snapshot_it.rs`（BM25-only 快照/恢复 + rekey + 空/非空目标 + 缺快照 + 损坏快照；真实 Qdrant 快照→覆盖目标旧数据→payload/Tantivy kb_id 对齐→损坏 qdrant 快照显式失败）。真实 Qdrant 用例需 `PKE_QDRANT_BIN`，否则 `[skip]`。

**影响**：
- [x] `crates/index/src/{qdrant.rs,bm25.rs,service.rs,README.md}`、`tests/snapshot_it.rs`
- [x] A（W4-A1）：`crates/kb/src/archive.rs` 打包/恢复 `kb/index/**`，`manifest.index.tantivy` 反映是否含快照；导入失败保留整库重建路径
- [x] 备注：Qdrant collection 快照按 `on_disk=true` 页文件大小约 386–430MB（空/小库也占这么多，deflate 可压缩零页）；导出/导入耗时与磁盘峰值需在 W5 性能/打包验证

**回滚**：撤掉 `snapshot/restore` 实现恢复占位（`EXPORT_INVALID`/`not_implemented`），A 退回 W2-A1 重建路径；`data-model.md` §6 布局不变。

---

### DEC-20261221-51 W3-C 自动监听：引入 `notify` 8.2.0（BAN-20）+ 被动事件去抖/周期兜底 + 外壳起停接线

- 日期：2026-12-21　决策者：C　状态：Accepted　契约版本：0.1.5（无契约字段/命令/事件改动）
- 影响：C（`crates/sync`）、A（`apps/desktop/src-tauri/src/commands/kb.rs` 起停接线、LICENSES）、D（自动同步无需改前端类型）　通知：@A @D　确认：C 已实现并测试；**A 于 2026-12-21 W3 收尾确认** notify 8.2.0→lock 8.2.2 依赖与 CC0-1.0 登记、`commands/kb.rs` 起停接线及 watcher 冒烟；D 无需改前端（`sync-status-store` 已用 `phase==="done"`）　关联：W3-C1/C2/C3、DEC-20261026-04、BAN-20、interface-contracts.md §3.6/§7.2、data-model.md §2.10/§5.4、立项报告 FR-08/F-06

**决策**：
① **依赖**：`crates/sync` 新增 `notify = "8.2.0"`（caret 解析到 lock 的 **8.2.2**；crates.io 最新 9.x 未采用；MSRV 1.77、许可 **CC0-1.0**，纯 Rust 跨平台文件监听）。`LICENSES/THIRD-PARTY.md` 的 Rust 表补 notify 行并从“计划引入”移除；lock 级传递依赖（未直接使用）：notify-types 2.3.1（MIT OR Apache-2.0）、walkdir 2.5.1（Unlicense/MIT）、bitflags（MIT OR Apache-2.0）、mio（MIT）、log（MIT OR Apache-2.0）、libc（MIT OR Apache-2.0）、windows-sys 0.61.2（MIT OR Apache-2.0）；Linux inotify/inotify-sys（ISC）；macOS kqueue/kqueue-sys（MIT）、objc2-core-foundation/core-services 0.3.2（Zlib OR Apache-2.0 OR MIT）。sync 依赖矩阵本就允许 `notify`（architecture-boundaries §2），`scripts/check-deps.ps1` 白名单无需改；无前端/契约/表结构改动。
② **监听器**（`crates/sync/src/watcher.rs`）：每个 KB 一个后台 watcher 任务（`tokio::spawn`），`notify::recommended_watcher` 递归 watch `<root>/files`；回调把 `notify::Event` 送入 tokio unbounded channel；`SyncServiceImpl::start` 幂等挂 watcher（`KbRuntime.watcher = Some(AbortHandle)`，`status.watched=true`），`stop` 幂等 abort 并置 false（已入队/运行中任务继续到完成，不取消）。start 只挂 watcher **不触发扫描**（§3.6）。
③ **去抖与事件映射（passive）**：同路径的原始事件按到达顺序进 `Debouncer`，最后一次事件后静默 **500ms** 合并输出（§7.2）：Create/Modify(数据/元数据) → upsert（`SyncEventKind::Create|Modify`，文件已存在则交给同一个 `process_file` 按 content_hash 判 no-op/modify）；Remove → Delete；`Modify(Name(From/To))|Name(Both)` 配对成 **Move**（`old_rel_path=from`，不解析不嵌入；跨 500ms 只到 From 的残留按 Delete；只到 To 无 From 按 upsert）。目录事件 `is_dir=true`（Create 目录在 worker 里递归列文件，Delete 目录递归 DB 子树）；**目录的纯 Modify 事件忽略**（Windows 子项变化会顺手报父目录元数据变化，避免整目录重扫）；Create+Delete 同路径在窗口内抵消；删除后同类 upsert/子路径 upsert 被丢弃。忽略：Access/Other、`files/` 之外、空路径、非法 rel_path、常见临时文件名（每段以 `.~`/`~$` 开头、以 `~`/`.swp`/`.swx`/`.tmp`/`.part`/`.partial`/`.crdownload` 结尾）。paths 用 `strip_prefix(files_root)`（含 canonical 回退）转 POSIX 相对路径。
④ **同一执行器**：passive 事件与 fs 的 active 事件进同一个 `KbRuntime.queue`，空闲时由 `maybe_start_next` 领取为批量 `SyncTrigger::Watch`（队列里有 passive）或 `Active`（纯 active）任务，逐条走 `route_event` → `apply_event`（create/modify/delete/move 同一套）。重复事件幂等：第二次处理见 `content_hash` 未变且 `parsed+indexed` 直接 no-op、不调用 parser；move 后再收到同路径 upsert 也是 no-op。自写（fs_* active）与 watcher 的重复通知允许重复入队，靠幂等兜底。
⑤ **周期兜底**：watcher 任务内有 `tokio::time::interval(interval_secs)` 定时器；每个 tick 仅当该库空闲时起一个 `trigger=watch`、`scope=All` 的对账任务（复用 `run_manual_task`/reconcile_all；忙则跳过本次 tick）。`set_interval` 校验 10..=3600 → 写 `AppSettings.watch.interval_secs` → 若 watcher 在跑则 **abort 旧任务并重挂**（“重排 watcher”）；未运行只写设置。`AppSettings.watch.active_sync=false` 时 watcher 仍挂（`watched` 真实为 true）但**丢弃 passive 事件且跳过周期 tick**（不自动同步）；true（默认）才自动。
⑥ **失败恢复**：保留 A 的 `index_write_with_retry`（对 retryable 的 `INDEX_UNAVAILABLE` 最多 3 次 ×50ms）；单文件失败写 `file_node.error` + `parse_status/index_status=failed|stale`，事件任务 `partial_failed`；失败/悬空文件在后续被动事件、周期 All 对账或手动触发时因 no-op 条件不满足会自动重试（因而不设单独死信队列）。取消（token）仍不在 W3-C 范围。
⑦ **外壳接线（跨 owner，小改 A 的 `commands/kb.rs`）**：`kb_open` 成功后 best-effort `services.sync.start(kb_id)`；`kb_switch` 成功后停旧库 watcher 并 start 新库；`kb_close` → stop；`kb_delete` → 先 stop 再删除；start 失败只记日志不影响 open（§3.1 不因索引/监听取证失败）。不改 kb crate 本身（kb 仍不依赖 sync）。
⑧ **进度/终态收尾（W3-C3）**：阶段 `scanning`（开始）→ `indexing`（逐项，≥200ms 节流合并）→ `done`（强制终态帧，`done=total`；空任务 `0/0`）。调整收尾顺序：先 `persist_task` + `record_finish`（清 `running_task_id`、写 `last_success_at/last_error`）→ 发 `done` 帧 → `maybe_start_next`，保证订阅方收到终态帧后立刻查 `sync_status` 不再看到已完成任务为 running。缓存：不变量“hash 未变且已入库 → 不调 parser；hash 变化才 parse（`SidecarParser` 按 file_id+parser_version+options_hash+content_hash 自行缓存，命中不启 sidecar），改回旧内容时可命中缓存”；补测试验证。

**理由**：FR-08/F-06 要求文件增删改后手动或自动更新索引（默认监听周期 1 分钟、可配置）；立项报告“被动监听：系统定时同步”，DEC-20261026-04 定 Rust `notify`。W3-C1/C2 要求在 W2 active 增量执行器之上补被动发现与四类事件；`notify` 是矩阵允许但未登记的依赖，故先 DEC + LICENSES。起停需在 open/close 生命周期触发，而 kbcrate 不依赖 sync，最小改动是外壳命令层。

**后续（2026-12-25，W4 验收）**：⑤ 中“`active_sync=false` 丢弃 passive 事件并跳过周期 tick”的做法被验收反馈否定（关闭“写操作后自动同步”会误伤资源管理器中的外部文件变化）。按 DEC-20261225-58 改为：`active_sync` 只门控 `SyncSource::Active`（应用内 `fs_*` 写操作主动事件）；`notify` passive 事件与周期 tick 始终执行。`watcher.rs` 移除 `auto_sync_enabled` 检查，`service.rs::submit_event` 对 Active 事件读取设置；更新同步集成测试 `set_interval_restarts_watcher_and_external_changes_ignore_active_sync_toggle`。

**影响**：
- [x] C：`crates/sync/Cargo.toml`（+notify 8.2.0）、`src/watcher.rs`（分类/去抖/监听任务/周期 tick + 单测）、`src/service.rs`（start/stop/set_interval、passive 入队、Watch 触发、周期任务）、`src/worker.rs`（终态帧顺序/注释）、`src/lib.rs` 文档、`README.md`；`Cargo.lock`
- [x] C：`apps/desktop/src-tauri/src/commands/kb.rs`（kb_open/switch/close/delete 接 sync.start/stop，best-effort）
- [x] C：`LICENSES/THIRD-PARTY.md` 登记 notify 8.2.0（CC0-1.0）及 lock 级传递依赖
- [x] C：`crates/sync/tests/` 补 watcher 集成（真实 notify：create/modify/delete/move、start/stop 幂等、重复事件幂等、失败后重扫恢复、缓存命中）与去抖/分类单测
- [x] A：确认 notify 8.2.0 依赖与 license 行；知悉 `commands/kb.rs` 的起停接线（W3 收尾已确认，行为不变）
- [x] D：无需改前端；状态栏会因新任务收到 `watch` 任务产生的 `sync://progress`（已有 `phase==="done"` 判定可直接用）

**回滚**：删除 `crates/sync` 的 `notify` 依赖与 `watcher.rs`、`start/stop/set_interval` 回退 W2 语义、撤回 `commands/kb.rs` 的 start/stop 调用；无 schema/契约/生成物变更。

---

### DEC-20261220-50 W3-B1 接线：外壳适配 `SecretProvider` 注入 `LlmGateway` + `AppSettings.llm` 动态配置

- 日期：2026-12-20　决策者：B　状态：Accepted　契约版本：0.1.5（实现 DEC-20261220-49）
- 影响：B（`crates/llm`、`apps/desktop`）、A（`SecretProvider` 端口）、D（设置面板更改配置/密钥后无需重启）　通知：@A @D　确认：B 已落地并测试　关联：W3-B1、DEC-20261219-47、DEC-20261220-49

**决策**：
① `crates/llm` 新增 `SecretProvider` 只读端口（与 0.1.5 契约同签名；因依赖矩阵 `llm` 不依赖 `settings`，由外壳把 `perknow_settings::SecretProvider` 适配后注入）；`OpenAiCompatGateway::with_secret_provider(cfg, provider)` 每次 `complete/probe` 实时取密钥，支持运行期更换/清除；脱敏按本次实际密钥替换 `[redacted]`。未注入时保留原构造参数密钥（测试/环境兜底）。
② 桌面 `services::resolve_llm(&settings)` 每次检索/`llm_probe` 调用时解析：`AppSettings.llm.enabled=true` → 用 `AppSettings.llm.cfg`（`base_url`/`model`/`timeout_ms`/`max_tokens`）+ 经 `SecretProvider` 读取系统凭据库密钥；缺密钥/缺 base_url/model → 不配置（总结按契约 `LLM_NOT_CONFIGURED` 降级，不再偷偷读 env）；`enabled=false`（默认）→ 开发兜底环境变量 `PKE_LLM_*`（本机 `E:/dev/llm.env`，不入库）。移除 `Services` 启动期固定的 `llm/llm_cfg` 字段与 `llm_probe` 的启动期网关，配置/密钥变更即时生效（D3 面板可用）。
③ 测试：`crates/llm/tests/llm_it.rs` 新增 `secret_provider_is_queried_per_call_and_rotates`（mock 验证每次调用取新密钥、清除后 `LLM_NOT_CONFIGURED` 不回显旧 key）；原有真实 DeepSeek（env 兜底）与 mock 测试全部通过；`apps/desktop/tests/llm_wiring_it.rs` 验证 `AppSettings.llm` + 内存凭据库路径；本地 E2E 通过 `resolve_llm` 走 env 兜底真实总结通过。

**影响**：
- [x] `crates/llm/src/{gateway.rs,openai.rs,lib.rs}`、`tests/llm_it.rs`
- [x] `apps/desktop/src-tauri/src/{services.rs,commands/search.rs,commands/llm.rs}`、`tests/e2e_local_it.rs`、`tests/llm_wiring_it.rs`（设置+内存凭据库接线：无密钥不配置、写入后 probe 携带密钥、清除后失效）
- [x] `LICENSES/THIRD-PARTY.md`（reqwest 行确认 MIT OR Apache-2.0）
- [x] D：W3-D3 设置面板写入 `settings_set_llm_secret` / `AppSettings.llm` 后直接生效（W3 收尾已确认 provider 字面值为 `openai_compat`）

**后续（2026-12-21，W3 收尾）**：`LlmProvider::OpenAiCompat` 重命名为 `OpenaiCompat`，使 `serde(rename_all="snake_case")` 与契约/TS 统一输出 `openai_compat`；删除前端临时映射 `secretProviderSlug`，`settings_update_app` 与 `settings_set_llm_secret` 使用同一 provider 键（`W3-D3` 已实测生效）。

**后续（2026-12-21，W3 验收修复）**：`LlmCfg.timeout_ms`（及 `LlmRequest.timeout_ms`、`LlmResponse.elapsed_ms`、`LlmProbeResult.latency_ms`）的 TS 生成类型改为 `number`（`#[ts(type = "number")]`）；前端不再用 `BigInt` 构造 `settings_update_app` payload，避免 Tauri JSON 序列化抛错被 `toAppError` 包装成 `INTERNAL`。设置页对 `INTERNAL` 同时展示底层 message；保存配置、保存/清除密钥均实测通过。

**回滚**：`resolve_llm` 退回启动期 env 构造网关即可；`SecretProvider` 端口与适配保留无害。

---

### DEC-20261220-49 契约 0.1.5：密钥只读端口 `SecretProvider` 与 `settings_set_llm_secret` 语义

- 日期：2026-12-20　决策者：A　状态：Accepted　契约版本：**0.1.4 → 0.1.5（MINOR）**
- 影响：A（contracts/settings/CRATE 导出）、B（`LlmGateway` 注入取密钥端口）、D（设置面板调用命令）　通知：@B @C @D　确认：W3-X1 已列入看板；48h 无异议视为同意　关联：DEC-20261220-47、`interface-contracts.md` §3.2/§4

**决策**：`interface-contracts.md` §3.2 新增 Rust-only 端口 `SecretProvider { get_llm_secret(provider) -> Result<String>; has_llm_secret(provider) -> Result<bool> }`；由 `perknow-settings` 实现，外壳把 `Arc<dyn SecretProvider>` 注入 B 的 `LlmGateway`（`llm` crate 仍不依赖 `settings`，不禁令）。同时明确：`settings_set_llm_secret.provider` 取 `LlmProvider` 字面值（`openai_compat|ollama|llama_cpp|custom`），否则 `SETTINGS_INVALID`；`secret=""` 清除并回写 `has_key=false`；不发事件、不写日志；前端不可调用 `SecretProvider`。

**理由**：契约原先只规定「密钥存起来」与 `has_key`，未规定 B 的 `LlmGateway` 如何取密钥；不给只读端口，B 只能自建存储或绕过 `settings`。

**影响**：
- [x] A：`contracts/*.md`、`CHANGELOG.md`、`crates/contracts/src/version.rs`、生成 `version.ts` 同步到 0.1.5。
- [x] A：`perknow-settings` 导出 `SecretProvider`、`SecretStore`、`KeyringSecretStore`、`MemorySecretStore`；`SettingsServiceImpl: SecretProvider`。
- [x] B（W3-B1）：`LlmGateway` 通过注入的 `SecretProvider` 取密钥；未配置 → `LLM_NOT_CONFIGURED`（DEC-20261220-50）。
- [ ] D（W3-D3）：只调 `settings_set_llm_secret` / `settings_get_app`，不保存明文密钥。

**回滚**：删除 §3.2 的端口小节并把版本回退到 0.1.4；已导出的 Rust 类型可保留（不新增 DTO/命令）。

### DEC-20261220-48 `kb_merge` 初版：复制/移动 + `merge_op`/`merge_journal` + 失败回滚

- 日期：2026-12-20　决策者：A　状态：Accepted　契约版本：0.1.2（实现，无契约字段变化）
- 影响：A（storage/kb/shell）、B（索引重建复用 `ingest_paths`）、C（`ingest` 目录节点约定）　通知：@B @C @D　确认：W3-A1 已列入看板；48h 无异议视为同意　关联：`interface-contracts.md` §3.1/§7.5、`data-model.md` §5.5、STATUS W3-A1

**决策**：
- journal 与 `merge_op` 写在**目标库** `kb.sqlite3`；`journal_append` 从同 `op_id` 的 `merge_op` 行取 `kb_id_src`/`kb_id_dst` 填 NOT NULL 列；`entry_id = <op_id>-<seq 4 位>`。
- 融合期间两库注册表状态置 `busy`（`kb_list.in_flight_op` 可见）；若其中一库正处于「已打开」，先关闭（与 `delete` 同口径），合并完成后由用户重新打开。
- 计划阶段一次算好冲突：`skip` 不入计划；`rename` 追加 ` (2)`…；`overwrite` 先把目标文件备份到 `<target>/.merge-backup/<op_id>/<seq>.bin`。
- 每个落盘文件在目标库调用 `ingest_paths`（与建库同口径：解析/分块/嵌入/索引）；再次入库同一 `rel_path` 会替换旧节点/块/索引项（顺带修复导入重建的重复节点风险）。
- 状态只走 `planned → copying → committed`（中间态 `meta_updating/indexing` 初版不落，W4 完善）；失败/取消 → `rolling_back → rolled_back | failed`。回滚逆序处理已开始条目：删新建文件（含元数据/索引）、恢复覆盖文件并重建其索引；未开始条目保持 `planned`。
- `move` 在 `committed` **之后**删除源库（目录 + 注册表行）；删源失败不回滚已提交的融合（`source_deleted=false` 写入结果）。
- 本版要求已装配解析/索引管线（`KbServiceImpl.with_ingest`）；未装配时 `kb_merge` 返回 `INTERNAL`。

**理由**：先交付可回滚、可审计的最小闭环；索引 payload 更新复用同一入库口径，避免另造一套写索引路径。

**影响**：
- [x] A：storage `journal_append`/`merge_op_put`/`rebuild_state_put`（+ `merge_op_get`/`journal_entries` 读助手）；`crates/kb/src/merge.rs`；命令 `kb_merge` 注册；测试 3 个（重命名冲突、move 删源、失败回滚）。
- [ ] B（W4 融合完善）：`upsert_index` 独立 journal 动作、`meta_updating/indexing` 状态、断点续跑（`rebuild_state` 已可写）。
- [ ] D（后续）：设置/知识库页的融合入口与结果展示（当前仅命令可用）。

**回滚**：删除 `kb_merge` 命令注册并恢复 `merge()` 返回 `INTERNAL`；已写 journal 行保留可审计。

### DEC-20261220-47 引入 `keyring` 3.6 存 LLM 密钥；`SecretStore` / `SecretProvider` 端口

- 日期：2026-12-20　决策者：A　状态：Accepted　契约版本：—（配套文档见 DEC-20261220-49）
- 影响：A（`crates/settings`、shell）、CI（Linux 编译依赖）、许可清单　通知：@B @C @D　确认：A 自决（依赖归属 A）；48h 无异议视为同意　关联：BAN-20、`LICENSES/THIRD-PARTY.md` §1、STATUS W3-A2

**决策**：workspace 增加 `keyring = { version = "3.6", default-features = false, features = ["windows-native", "apple-native", "linux-native"] }`；`perknow-settings::secrets` 定义 `SecretStore`（set/get/delete）与只读 `SecretProvider`；`SettingsServiceImpl::new` 默认 `KeyringSecretStore`，`with_secret_store` 供测试注入 `MemorySecretStore`。凭据库 service=`PerKnowBase.llm`，user=`llm:<provider>`。许可 MIT OR Apache-2.0。

**理由**：Windows/macOS/Linux 都用系统凭据库，密钥不落设置 JSON/SQLite；Linux 选 `linux-native`（内核 keyutils）避免 CI 依赖 dbus/secret-service；不引入 Openssl。

**影响**：
- [x] A：services 默认使用系统凭据库；`settings_set_llm_secret` 命令已注册（`table.rs` → Implemented）。
- [x] `LICENSES/THIRD-PARTY.md` §1 登记 `keyring` 3.6.3；`crates/settings/Cargo.toml` dev-dependency `tokio`（测试）。
- [ ] B（W3-B1）：通过注入的 `SecretProvider` 读取明文。

**回滚**：改用 `aes-gcm` 文件加密（需另写 DEC）或移除密钥功能；接口不变。

---

### DEC-20261219-49 W3-B2 历史服务落地：`HistoryService` + storage `history_*` + 四命令

- 日期：2026-12-19　决策者：B　状态：Accepted　契约版本：0.1.4（不改字段；实现契约既有 `HistoryService`/`history_*`）
- 影响：B（`crates/history`、`crates/search`、`apps/desktop`）、A（`crates/storage` 的 `MetadataRepo` 内部端口/README）、D（W4 历史 UI 可直接用四命令）　通知：@A @C @D　确认：B 已落地并测试　关联：W3-B2、`interface-contracts.md` §3.8/§4、`data-model.md` §2.13/§4.2、BAN-03

**决策**：
① 补齐 `crates/storage` 的 `MetadataRepo`：`history_insert`（单事务写 `history` + `history_hit`，快照 >20 条拒绝）、`history_list`（SQL 过滤 query/mode/from/to + `created_at DESC, history_id DESC` 分页，`total`/`has_more`）、`history_delete`（按 id、幂等，命中快照外键级联）、`history_trim`（从旧到新，先按条数再按字节数；字节口径为文本列 UTF-8 字节和）、新增 `history_get`（按 id）与 `kb_meta_set_vector`（重建后回写 `vector_model/vector_dim`）。storage README 按“随调用方落地”约定更新。
② **软引用 `alive`**：读取时按当前 `chunk` 表现算（`EXISTS(SELECT 1 FROM chunk WHERE kb_id=? AND chunk_id=快照 chunk_id)`）。文件删除/改内容都会重建块且 `chunk_id` 每次重解析变化，因此等价于“文件仍存在且内容未变”；快照字段（`rel_path`/`chunk_id` 等）永不改写；`history_get` 对悬空快照不报错，返回 `alive=false`。
③ `crates/history` 实现 `HistoryService`：`record`（校验非空/快照上限；可配 `HistoryLimit` 自动裁剪）、`list`（`limit` 0→200、上限 200）、`get`（不存在→`PATH_NOT_FOUND`）、`delete`、`trim`；命令层额外 `clear(before?)`（严格早于 `before`，缺省清空全部；按毫秒边界转闭区间分页枚举后复用 `delete`）。
④ **检索写历史解耦**：依赖矩阵不允许 `search` 与 `history` 相互依赖，在 `crates/search::ports` 定义 `HistoryRecorder` 端口，`SearchServiceImpl::with_history` 在 minimal/summary/test 成功后写入（`history_id` UUIDv7；`result_summary` ≤200 字、`hits` ≤20、`preview` ≤240 字；`degraded` 取检索或总结降级）；写入失败只 `eprintln` 错误码（不含正文/查询），不影响检索结果。外壳 `apps/desktop/commands/search.rs` 用适配器接到 `HistoryServiceImpl`，并从 `SettingsService::get_app().storage.history_limit` 注入裁剪上限。
⑤ 新增桌面命令 `history_list/delete/clear/get`（DTO `deny_unknown_fields`、载荷键 `payload`；`history_delete/clear` 返回 `{deleted}`），注册到 `commands/mod.rs`、`dto/mod.rs`、`lib.rs`，`commands/table.rs` 四条置 `Implemented`。
⑥ 测试：`crates/history/tests/history_service.rs`（落库/排序/分页/过滤/get/delete/clear/trim/自动上限/alive 随文件修改与删除变化）；`crates/search/tests/w2_search_it.rs` 新增 `search_records_history_for_all_modes_and_ignores_failures`（三模式写历史、失败不影响结果）；本地 E2E 断言 minimal/summary 各写一条且快照 `alive=true`。

**影响**：
- [x] `crates/storage/src/{ports.rs,kb_repo.rs}`、`README.md`
- [x] `crates/history/src/{lib.rs,service.rs}`、`Cargo.toml`、`tests/history_service.rs`
- [x] `crates/search/src/{ports.rs,service.rs,lib.rs}`、`tests/w2_search_it.rs`
- [x] `apps/desktop/src-tauri/src/{commands/history.rs,dto/history.rs,commands/search.rs,commands/mod.rs,dto/mod.rs,lib.rs,commands/table.rs}`、`tests/e2e_local_it.rs`
- [ ] D：W4 历史 UI 调 `history_*`（命令已可用；`alive=false` 置灰禁跳）

**回滚**：`history_*` 命令从 `lib.rs` 摘除、`search` 去掉 `with_history` 接线即可回到“检索不写历史”；storage 表结构未变，无需迁移回滚。

---

### DEC-20261219-48 W3-B5 接入真实多语种语义嵌入模型并重建索引

- 日期：2026-12-19　决策者：B　状态：Accepted　契约版本：0.1.4（仅示例默认值同步，无字段/类型变化）
- 影响：B（`crates/pipeline`、`crates/search`、`apps/desktop`、`crates/settings` 默认值）、A（`contracts/schemas/examples/kb-settings.default.json`、`LICENSES/` 模型行、`AGENTS.md` §11）、C（sync/ingest 用同款嵌入器）、D（检索语义化，UI 无需改）　通知：@A @C @D　确认：B 已落地并实测　关联：W3-B5、BAN-20、DEC-20261219-44（旧兜底）、DEC-20261211-34

**选型评估（本机 Python onnxruntime 1.31 + tokenizers 0.23 实测，CPU）**：

| 候选（Xenova ONNX int8） | 许可 | 大小 | 维度 | 分词 | doctors→doctor | apple→中文“苹果” | 结论 |
|---|---|---|---|---|---|---|---|
| `distiluse-base-multilingual-cased-v2` | Apache-2.0（sentence-transformers） | 135.3 MB | 768 | BERT WordPiece（vocab 1 MB） | 0.968 vs apple 0.239 | 0.790 vs banana 0.617 | **采用** |
| `paraphrase-multilingual-MiniLM-L12-v2` | Apache-2.0 | 118.3 MB | 384 | XLM-R SentencePiece（需 `tokenizers`，17 MB json） | 0.950 vs apple 0.136 | 0.763 vs banana 0.332 | 备选：需新依赖、维度变化 |
| `multilingual-e5-small` | MIT | 118.3 MB | 384 | XLM-R SentencePiece（需前缀 query:/passage:） | 0.903 vs apple 0.791 | 0.850 vs banana 0.781 | 备选：区分度窄、需新依赖 |

选择 `distiluse` 的理由：768 维与既有契约示例/默认配置一致（不引入维度迁移）、BERT WordPiece 可用纯 Rust 实现（**不新增任何 Rust 依赖**，无需 `tokenizers` crate）、跨语种与词形变化区分度好。

**决策**：
① 模型：`distiluse-base-multilingual-cased-v2` int8 量化 ONNX（`model_quantized.onnx` 135,317,281 B / `vocab.txt` 995,526 B，模型 id `distiluse-base-multilingual-cased-v2-int8`，L2 归一化后 768 维）；**文件不入库**（仓库禁止 >1MB 文件），由 `scripts/fetch-embedding-model.ps1` 从 `hf-mirror.com/Xenova/distiluse-base-multilingual-cased-v2` 下载并校验 SHA-256（onnx `1724c10b…72bf`、vocab `fe0fda7c…310c`）。
② `crates/pipeline`：新 `src/wordpiece.rs`（BERT normalizer + 预分词 + 贪心 WordPiece，max 512，特殊 token 由词表校验）；`OnnxEmbedder::semantic_model(dir)` 使用 `input_ids`/`attention_mask`（int64 `[batch, seq]`）推理，输出 `last_hidden_state` 做 attention-mask 加权 mean pooling + L2 归一化（批大小 8）。分词结果与 HuggingFace `tokenizers` 对同一 `tokenizer.json` 的输出逐 token/id 对齐（测试覆盖中英混合/标点/emoji/长文截断）。`OnnxEmbedder::interim` 与 `HashingEmbedder` 仅保留给测试/兼容，不再是生产装配。
③ 装配：`apps/desktop::build_embedder` 只接受语义模型（`PKE_EMBED_MODEL_DIR` 或 `<app_data>/models/distiluse-base-multilingual-cased-v2`），缺失/ORT 不可用/模型损坏 → **启动失败并明确报错（no fallback）**；模型默认值 `crates/settings` 与 `contracts/schemas/examples/kb-settings.default.json` 改为 `distiluse-base-multilingual-cased-v2-int8`（768 维不变）。
④ 检索：删除 `crates/search/src/expand.rs` 小词表查询扩展（`doctors↔doctor`/`apple↔苹果` 改由语义向量召回）；BM25/向量各自单查询，语义变体不再依赖词表。
⑤ **重建索引**：`search::rebuild_vectors(repo, index, embedder, kb_id)` —— 重建 Qdrant collection（支持维度变更）、按元数据块重新嵌入并 upsert（Tantivy 同 id 覆盖）、回写 `kb_meta.vector_model/vector_dim`、`index_version+1`；桌面检索命令在 `vector_model/vector_dim` 与当前嵌入器不一致时自动重建一次（互斥锁串行，`INDEX_UNAVAILABLE` 不静默）。`IndexStore::recreate_collection` 新增 `DELETE /collections/{name}` 端点。
⑥ 测试：`crates/pipeline/tests/semantic_embed.rs`（真实模型：维度/归一化/确定性；`苹果`→中文水果文档、`apple`→中文苹果文档、`doctors`→`doctor`、`硅的折射率`→对应段落；缺模型目录显式 `MODEL_NOT_READY`）；`crates/search/tests/w3_rebuild_it.rs`（真实 Qdrant：旧模型/512 维 collection → 重建为 768 维、元数据对齐、检索命中、幂等、无向量通道显式失败）；`crates/search/tests/w3_semantic_search_it.rs`（真实模型 + Qdrant：`apple`→中文苹果文档/`doctors`→`doctor`/混合跨语种召回）；本地 E2E 使用真实语义模型 + Qdrant + DeepSeek 全链路通过（`degraded=false`，历史 2 条、`citations=1`）。
⑦ CI：模型不入库；无 `PKE_EMBED_MODEL_DIR` 时语义/分词集成测试打印 `[skip]`，CI 的 `onnx` 作业仍跑占位推理；新增模型下载步骤未纳入 CI（见 STATUS §5 阻塞项）。

**影响**：
- [x] `crates/pipeline/src/{wordpiece.rs,onnx.rs,lib.rs}`、`tests/semantic_embed.rs`
- [x] `crates/search/src/{service.rs,rebuild.rs,lib.rs}`（删除 `expand.rs`）、`crates/index/src/qdrant.rs`、`crates/index/src/service.rs`、`crates/search/tests/w3_rebuild_it.rs`
- [x] `crates/settings/src/defaults.rs`、`contracts/schemas/examples/kb-settings.default.json`
- [x] `apps/desktop/src-tauri/src/{services.rs,commands/search.rs}`、`Cargo.toml`、`tests/e2e_local_it.rs`、`scripts/fetch-embedding-model.ps1`
- [x] `LICENSES/THIRD-PARTY.md`、`AGENTS.md` §11、`crates/{pipeline,search,storage}/README.md`
- [ ] A：确认 `contracts/schemas/examples/kb-settings.default.json` 默认 model_id 更新（结构不变，无 0.1.5 字段变更）；W5 打包需随安装包分发模型或保留下载脚本
- [ ] C：如需在 `W4` 图片嵌入复用同一 `OnnxEmbedder` 装配约定，按模型目录约定扩展

**回滚**：把 `build_embedder` 临时切回 `OnnxEmbedder::interim`/`HashingEmbedder` 并恢复默认 `model_id` 即可回到 W2 占位行为；Qdrant collection 维度变更通过再次 `rebuild_vectors` 复原。模型文件与脚本可保留。

---

### DEC-20261219-47 W3-B 引入 `reqwest`（rustls）实现 OpenAI 兼容 `LlmGateway`，总结模式接真实 LLM（DeepSeek 实测）

- 日期：2026-12-19　决策者：B　状态：Accepted　契约版本：0.1.2（不改字段）
- 影响：B（`crates/llm`、`crates/search`）、A（`LICENSES/` 的 reqwest 行、`settings_set_llm_secret` 凭据库、desktop 装配）、CI（新增 reqwest/rustls 依赖树）　通知：@A @C @D　确认：B 已提出并实现；**A 于 2026-12-21 W3 收尾确认** reqwest（0.12 rustls-tls，MIT/Apache-2.0）已登记、LLM 网关/凭据库装配已接通、`llm_it`/`llm_wiring_it` 通过　关联：W3-B LLM 网关、`interface-contracts.md` §3.8、BAN-20、BAN-16、DEC-20261219-39

**决策**：
① `crates/llm` 引入 `reqwest = "0.12"`（`default-features=false, features=["json","rustls-tls"]`，不依赖系统 OpenSSL），**直接声明在 crate 内**，未改根 `Cargo.toml`；其余新增依赖仅 `tokio`/`serde_json`/`async-trait`。`LICENSES/THIRD-PARTY.md` §3 的 `reqwest` 行由 A 从「待确认」改为已确认（MIT/Apache-2.0）。
② 实现 `OpenAiCompatGateway`（`LlmGateway`）：`POST {base_url}/chat/completions`（`stream=false`，请求超时按配置/请求，连接超时 10s）；最多 4 次尝试（1 次首调 + 至多 3 次退避 250/500/1000ms，封顶 2s）；错误映射 401/403→`LLM_AUTH_FAILED`（不重试）、429→`LLM_RATE_LIMITED`（重试）、408/504/超时→`LLM_TIMEOUT`（重试）、其余/解析失败→`LLM_RESPONSE_INVALID`；`probe` 走 `GET {base_url}/models` 不重试。密钥只存于网关私有字段（不实现 `Debug`），错误详情把密钥替换成 `[redacted]` 并截断 160 字，不进日志/事件/错误文本。
③ `SearchServiceImpl::with_llm(gateway, cfg)`：`summarize` 走真实补全（system=`PromptBuilder.instructions`，user=`rendered_prompt` 去掉 instructions 前缀，temperature 0.2）；解析回答里的 `[n]` 并校验全部落在 `context_blocks` 范围内，组装 `citations`（quote ≤200 字）、`usage`、`model`；引用缺失/越界 → 契约降级（`LLM_CITATIONS_INVALID`）；网关失败 → 契约降级（`LLM_CALL_FAILED`，只写错误码）；未挂网关 → 原 `LLM_NOT_CONFIGURED` 降级不变。
④ **开发期密钥注入**：装配层从本机环境变量读 `PKE_LLM_BASE_URL` / `PKE_LLM_MODEL` / `PKE_LLM_API_KEY`（可选 `PKE_LLM_TIMEOUT_MS`）构造网关；**不写库、不进仓库/日志**（本机文件 `E:/dev/llm.env`，已在仓库外）。A 的 `settings_set_llm_secret` + 凭据库落地后，改为从密钥库读密钥、从 `AppSettings.llm` 读配置，环境变量路径退回为开发兜底。
⑤ 新增 `llm_probe` 命令（Owner B）：`{cfg?}` 用当前配置或覆盖项探测；未配置网关 → `LLM_NOT_CONFIGURED`；注册到 `commands/mod.rs`、`lib.rs`、`table.rs`（置 `Implemented`），并为 `perknow-desktop` 补 `perknow-llm` 依赖（白名单已允许）。

**实测（本机真实 DeepSeek API，key 不入库）**：
- `probe` → HTTP 200，latency ≈ 232ms，返回模型 `deepseek-chat`；
- `complete` → `finish=stop`，usage `{16, 8, 24}`，耗时 ≈ 101ms；服务端返回模型名 **`deepseek-flash`**（DeepSeek 侧映射，请求 `deepseek-chat` 仍可用）；
- `search_summary` 端到端（真实检索 + PromptBuilder + DeepSeek）→ `degraded=false`，`citations=1`（`[1]` 对应 `optics/silicon.md`），usage `{135, 12, 147}`，≈387ms，回答「硅的折射率约为 3.5 [1]。」；
- 错误 key → `LLM_AUTH_FAILED`，错误文本不回显 key；
- mock 覆盖：401 不重试、429 重试后成功、超时 4 次尝试后 `LLM_TIMEOUT`、非 JSON→`LLM_RESPONSE_INVALID`、服务端回显 key 被 `[redacted]`；CI 无 `PKE_LLM_*` 时真实用例自动 `[skip]`。

**影响**：
- [x] `crates/llm`（`gateway.rs`/`openai.rs`/`tests/llm_it.rs`）、`crates/search`（`service.rs` 总结 + `Cargo.toml`）、`apps/desktop`（`services.rs`、`commands/llm.rs`、`dto/llm.rs`、`commands/search.rs`、`mod.rs`、`table.rs`、`lib.rs`、`Cargo.toml`）
- [x] A：`LICENSES/THIRD-PARTY.md` §3 的 `reqwest` 行改为已确认（MIT/Apache-2.0）
- [x] A：`settings_set_llm_secret` 与凭据库落地后，装配层改为从密钥库读密钥、从 `AppSettings.llm` 读配置（DEC-20261220-50）
- [x] A：`reqwest` 保持 `crates/llm` 直接声明（根 Cargo.toml 未收拢，行为不变）
- [x] CI：reqwest/rustls 依赖树已在 W3 收尾编译通过；测试不发外网真实请求

**回滚**：移除 `crates/llm` 的 reqwest 实现、`search` 的 `with_llm` 接线与 desktop 网关装配，即回到「无网关 → 总结降级」的 W2 行为；契约字段不变。

---

### DEC-20261219-46 系统打开/定位改为进程内 `ShellExecuteW`（修正 DEC-45）

- 日期：2026-12-19　决策者：A　状态：Accepted　契约版本：—（实现修复）
- 影响：C（`crates/fs::system`、`LICENSES`）、A（验证）　通知：@C　确认：用户反馈 `open::that` 仍返回 `cannot open the file with the system application`　关联：DEC-20261219-45

**根因（2026-12-19 实测确认）**：
- 仓库目录带 `Low Mandatory Level:(OI)(CI)(NW)`，`cargo run` 生成的 `target\debug\perknow-desktop.exe` 继承该标签；以普通终端启动时应用进程完整性为 **Low (RID 4096)**（普通 PowerShell 是 Medium 8192）。低完整性进程调用 `ShellExecuteW` 打开文件/资源管理器被 Windows 以 `ERROR_ACCESS_DENIED (5)` 拒绝，AppData 也不可写而退回 `.tmp/appdata`。管理员终端提升后不再受低完整性限制，所以管理员模式正常；Obsidian 作为 Medium 桌面进程调用 ShellExecute 正常。
- `open = 5.4.5` 默认 Windows 实现（`open::that`）实际派生 `powershell.exe`/`explorer.exe`；启用 `shellexecute-on-windows` 的 `that_detached` 在应用 Tokio 线程上实测阻塞且未打开。`open::that` 返回的泛化错误也掩盖了真实原因。

**决策**：
- Windows 下 `crates/fs::system::system_open` 直接调用 `windows_sys::Win32::UI::Shell::ShellExecuteW`（`lpVerb="open"`、`lpFile=UTF-16 路径`、`lpDirectory=父目录`、`SW_SHOWNORMAL`）；返回值 `>32` 成功，否则转 `io::Error` 并把 Win32 错误文本放进错误消息（不含路径，便于诊断）。不创建任何子进程；非 Windows 继续 `open::that`。
- 应用启动必须保证进程为 **Medium 完整性**：`scripts/run-desktop.ps1` 构建后把 `target\debug\perknow-desktop.exe` 复制到 `%LOCALAPPDATA%\PerKnowBase\PerKnowBase.exe`（普通目录，无低完整性标签），以普通进程启动；默认设 `PERKNOW_APP_DATA=<repo>/.tmp/appdata` 以延续之前普通模式的数据，已显式设置则尊重。直接 `cargo run` 在带低标签的仓库仍会以 Low IL 运行，不能用于普通权限验收。
- 实测：`%LOCALAPPDATA%` 副本进程 Medium；`fs_open`/`fs_reveal` 返回 `OK`，Notepad/Explorer 正常打开；原 `target` exe 低完整性下 `ShellExecuteW` 返回 os error 5。
- 依赖按 BAN-20 登记：`windows-sys 0.59.0`（MIT OR Apache-2.0，Windows 目标限定）；`open` 仅非 Windows。

**回滚**：恢复 `open::that` 并移除 windows-sys 依赖；不影响文件/索引数据。**运维注意**：不要用 `icacls target\debug\perknow-desktop.exe /setintegritylevel Medium`（Medium 进程对低标签文件会 Access denied）；复制到普通目录即可得到 Medium 文件；或由管理员清理仓库/目标的低完整性标签。

---

### DEC-20261219-45 系统打开/定位改用 `open` crate；拖拽目标为文件/空白时归并到同级/根目录

- 日期：2026-12-19　决策者：A　状态：Accepted　契约版本：—（实现/交互修复，无接口变化）
- 影响：C（`crates/fs::system`、`LICENSES`）、D（KnowledgeBrowserPage 拖拽）　通知：@C @D　确认：用户 W2 反馈“普通模式打开/定位仍被拒”与“无法拖回根目录”　关联：DEC-20261219-43/44

**决策**：
① `open_default`/`reveal` 改用 `open = 5.4.5` crate（Windows 走 ShellExecute，与 Electron/Obsidian 的默认打开同一系统入口），不再派生 `cmd.exe`/`explorer.exe` 子进程。根因判断：普通模式若是受限终端，`Command::spawn` 子进程会被拒绝/静默；Obsidian 作为正常桌面应用调用 ShellExecute 可直接经 shell 关联打开。`reveal` 打开文件父目录/文件夹本身。
② `open_default`/`reveal` 仍为尽力而为；`fs_open`/`fs_reveal` 成功/失败都在内置查看器显示。新增依赖按 BAN-20 登记 `LICENSES/THIRD-PARTY.md`（MIT）。
③ 知识依据树拖拽：悬停/拖到**文件夹**→移入该文件夹；拖到**文件**→移到该文件的同级目录（其父目录）；拖到目录树外/页面空白→移动到根目录。使用 HTML5 事件，`dragDropEnabled=false` 配合管理员模式；`moveEntry` 对已位于目标父目录的 no-op 给出“无需移动”提示。

**回滚**：恢复 `system.rs` 旧实现并移除 `open` 依赖；拖拽回退仅影响 UI 目标计算，不改变 `fs_move` 契约。

---

### DEC-20261219-44 W2 验收续修：向量统计、删除级联、查询扩展与系统打开

- 日期：2026-12-19　决策者：A　状态：Accepted　契约版本：—（0.1.4 实现修复，无接口变化）
- 影响：A（`kb_service.list`、SQLite 连接）、B（`search` 查询扩展）、C（`sync::delete_node`、`fs::system`）、D（无 UI 变化）　通知：@B @C @D　确认：用户 W2 新问题清单　关联：`STATUS.md` §3（W3-B5）、`AGENTS.md` §11、`crates/search/src/expand.rs`

**决策**：
① `kb_list` 每次从各库 `kb_meta` 回读 `stats_files/chunks/vectors/failed`（不覆盖注册表缓存），避免同步/入库后界面长期显示“向量 0”。`stats_vectors` 为已解析且已索引文件对应的 chunk 数（无向量通道时是上界，UI 仅展示该估算）。
② SQLite 写连接与只读连接增加 `PRAGMA temp_store=MEMORY`：受限环境下系统 TEMP 不可写，删除 `file_node` 时外键级联排序需要临时 B 树，原先报 `sqlite: unable to open database file`，导致“磁盘已删、目录树仍在”。
③ `sync::delete_node` 先尽力删索引点，无论索引是否失败都执行 `file_delete`（元数据/块/哈希）；索引失败仍计入任务 `partial_failed`，残留点在检索时被 `chunk_get` 过滤。
④ `search` 增加确定性查询变体兜底（`expand.rs`）：英文常见复数双向扩展（doctors↔doctor）、小型双语概念表（apple↔苹果 等）。BM25 与向量两路都按变体召回并按 chunk_id 取最高分合并；原始查询失败仍如实上报。**这是 W2 无真实多语种 embedding 模型时的召回兜底，不是通用语义理解**；真实模型接入登记为 W3 缺口。
⑤ Windows `fs_open`/`fs_reveal` 尝试过 `cmd /C start`，最终由 DEC-20261219-46 修订为进程内 `ShellExecuteW`（并确认根因是 Low Mandatory Level 导致的 Low IL）；结果仍在查看器中反馈。
⑥ 窗口配置 `dragDropEnabled: false`：关闭 Tauri/WebView2 的原生文件拖放拦截，让浏览器 HTML5 `dragstart/dragover/drop` 事件可接收；目录树拖拽移动改由这些事件调用 `fs_move`（管理员模式下原生拦截被 UIPI 拒绝的现象随之消除）。

**回滚**：各修复相互独立；回退 `expand.rs` 只影响查询扩展召回；`temp_store=MEMORY` 仅影响 SQLite 临时存储位置。

---

### DEC-20261219-43 知识依据浏览器图标操作/拖拽/导入：引入 Tauri dialog 插件（BAN-20）

- 日期：2026-12-19　决策者：A　状态：Accepted　契约版本：—（不新增命令/字段）
- 影响：D（KnowledgeBrowserPage/TextPreviewModal）、A（Cargo/权限/许可）、CI（新增 Rust/JS 依赖）　通知：@D　确认：用户 W2 补充验收要求　关联：`LICENSES/THIRD-PARTY.md`、`apps/desktop/src-tauri/capabilities/default.json`、W2 验收修复

**决策**：
① 引入官方 `tauri-plugin-dialog = "2"`（解析到 2.9.0）与 `@tauri-apps/plugin-dialog = 2.9.0`，仅在 capability 增加 `dialog:allow-open`；用于导入文件/文件夹的原生图形选择，不开放任意文件读写插件权限。
② 知识依据浏览页：顶部“刷新”合并同步/对账（唯一刷新入口）+ 打开知识库位置 + 导入文件 + 导入文件夹（根目录）；文件夹行增加图标操作（导入文件/导入文件夹/删除/打开位置/刷新该文件夹），带 `title` 悬浮说明；文件预览增加删除/打开位置/手动更新；文件与文件夹支持 HTML5 拖拽移动到目标目录/根目录。
③ 知识库页“刷新”合并为唯一入口：有当前库时同步并刷新列表，无当前库时仅刷新列表；都显示反馈。
④ 复用既有 `fs_add_files`/`fs_add_folder`/`fs_remove`/`fs_move`/`fs_refresh`/`fs_reveal`，不改契约字段与命令表。
⑤ Windows `open_default` 从直接 `explorer path` 改为 `cmd /C start "" "path"`，避免普通权限下 explorer DDE/上下文导致静默不打开；`fs_open` 结果始终在查看器内给出反馈。

**理由**：原生图形选择需要 Tauri dialog 插件；拖拽/图标操作只编排既有 `FileSystemService` 命令，避免重复实现文件系统逻辑。只给 `dialog:allow-open` 最小权限。

**回滚**：移除插件初始化、capability 权限、两个依赖及 UI 操即可；不影响既有文件/索引数据。

---

### DEC-20261219-42 W2 验收修复：内置文本预览命令 `fs_read_text`（0.1.4）

- 日期：2026-12-19　决策者：A　状态：Accepted　契约版本：**0.1.3 → 0.1.4（MINOR，新增命令/类型）**
- 影响：C（`FileSystemService` 增加 `read_text`）、D（内置查看器定位命中行）、A（命令表/注册/生成物）　通知：@C @D　确认：用户 W2 手动验收要求修复“只能打开文件、不能跳转到行”与普通权限打开失败　关联：`STATUS.md` §5、`interface-contracts.md` §3.4/§4、W2 验收问题

**决策**：
① 新增只读端口 `FileSystemService::read_text(kb_id, rel_path, max_bytes) -> TextPreview` 与命令 `fs_read_text`，不依赖外部默认应用；`max_bytes` 缺省 512 KiB、夹到 1 B..=2 MiB，UTF-8 有损解码，`truncated` 表示截断。
② 前端命中卡片点击先打开内置文本查看器：按 `SourceLocation::Text` 高亮并滚动到命中行；仍提供“用系统应用打开”调用既有 `fs_open`（`at` 仅提示）。
③ 命令表 39→40；`TextPreview{content,size,truncated}` 为契约公开 DTO；版本升 0.1.4，TS 重新生成。
④ 验收问题同时修复：知识库页/检索页发混合检索（BM25+向量+RRF）；知识依据页提供目录树；知识库页“刷新”总有反馈并新增“手动更新”（`sync_trigger` all）；`stats_refresh` 统计已索引块的向量条目数。

**理由**：OS 默认应用没有统一的“打开到第 N 行”协议，且普通权限下 explorer 关联可能静默失败；内置查看器让定位与错误反馈在应用内确定可控。

**影响**：
- [x] `contracts/*` 0.1.4、`CHANGELOG`、`crates/contracts` `TextPreview`
- [x] `crates/fs` `read_text` + `apps/desktop` DTO/命令/注册/命令表
- [x] D：内置文本查看器、知识依据目录树、混合检索请求、手动更新与刷新反馈
- [ ] W3 起可再提供“在编辑器中打开到行”的平台适配（不阻塞）

**回滚**：移除 `fs_read_text` 与查看器即可回到 0.1.3；不影响已有命令/表。

---

### DEC-20261219-41 W2 收尾：`is_dir` 0.1.3、sync_task 持久化、ingest 目录节点与空任务修复

- 日期：2026-12-19　决策者：A　状态：Accepted　契约版本：**0.1.2 → 0.1.3（MINOR）**
- 影响：全员（契约、storage、kb/fs/sync、UI 生成物）　通知：@B @C @D　确认：用户要求 W2 各角色任务收尾　关联：DEC-20261206-31、DEC-20261219-39、DEC-20261219-40、`STATUS.md` W2/W3

**决策**：
① 接受 B 的 DEC-39 与 C 的 DEC-40；W2 剩余跨角色项由 A 在本轮收尾。
② `FileNode.is_dir` 以可选布尔（serde default=false）进入 `0.1.3`；`file_node` 新列由 `kb/0002_file_is_dir.sql` 添加，并按 W2 目录约定回填旧库；`SCHEMA_VERSION` 升 2；`file_children` 按 `is_dir DESC, rel_path` 排序。
③ `MetadataRepo::sync_task_create/update` 落地：create 插入（重复 id → `INTERNAL`），update 更新状态/范围/计数/错误/时间（不存在 → `INTERNAL`）。
④ `kb::ingest` 改用 `perknow_fs::tree::ensure_dir_node` 建目录节点与 parent_id；文件节点 `is_dir=false`；目录节点 `is_dir=true`。
⑤ D 的 `sync-status-store` 以 `phase==="done"` 判定结束（空任务 done=0,total=0 不再卡“同步中”）。
⑥ 版本 0.1.2 → 0.1.3；重新生成 `FileNode.ts`/`version.ts`；`search_summary/test/cancel` 状态已为 Implemented；`data-model.md` §2.16 登记 `VectorSearcher`/`VectorHit`。

**理由**：W2 出口要求混合检索、手动增量同步与多文件树可用；旧的目录启发式与 sync_task 占位会让浏览器、同步历史依赖未定义的约定。`is_dir` 为兼容旧 JSON 的 MINOR 新增，migration 回填保证旧库可读。

**影响**：
- [x] `contracts/*`、`CHANGELOG`、`crates/contracts`、`version.ts`、`FileNode.ts`
- [x] `crates/storage` migration 0002 + storage 读写/排序 + sync_task 持久化
- [x] `crates/fs/src/tree.rs`、`crates/sync/src/worker.rs`、`crates/kb/src/ingest.rs`
- [x] `apps/ui/src/features/sync-status/sync-status-store.ts` + 测试
- [x] `STATUS.md` 切到 W3 看板

**回滚**：删除 migration 0002 与 `is_dir` 字段/排序即可回到 0.1.2 的 W2 行为；已写入新列的库不能降级打开（schema_version=2 → `KB_SCHEMA_TOO_NEW`）。

---

### DEC-20261219-40 W2-C 同步/文件系统落地：目录节点暂用 skipped 约定、fs_refresh 复用 sync 任务、sync_task 持久化待 storage

- 日期：2026-12-19　决策者：C　状态：Accepted　契约版本：0.1.2/0.1.3（W2 收尾）
- 影响：C（`crates/fs`、`crates/sync`）、A（desktop 装配/命令注册、`crates/storage`、`crates/kb` ingest）、D（浏览器目录树、sync-status store）　通知：@A @D　确认：C 提出，**A/D 2026-12-19 W2 收尾确认**（A 已实现 sync_task 与 ingest 目录节点；D 已修空任务终态；`is_dir` 已随 0.1.3 落地）　关联：W2-C1/C2/C3、W2-X2、DEC-20261206-31、interface-contracts.md §3.4/§3.6/§4/§5、data-model.md §2.2/§5.4

**决策**：
① **fs/sync 的外壳注入点（不改依赖方向）**：fs 不依赖 kb/sync；`perknow-fs` 定义 `KbLocator`（按 kb_id 取当前打开库的 root/files_root/共享 `Arc<SqliteKbRepo>`）、`SyncEventSink::submit(SyncEvent)`、`RefreshScheduler::schedule(kb_id, scope) -> SyncTask`。desktop 的 `services.rs` 用 `OpenKbLocator`（`KbServiceImpl::current/current_repo`）与 `SyncRefreshScheduler`（`SyncServiceImpl::trigger`）适配；`SyncServiceImpl` 实现 `SyncEventSink`。desktop `Cargo.toml` 增加 `perknow-fs`/`perknow-sync`/`async-trait`（后者已在 LICENSES）。
② **W2 目录节点表示（`is_dir` 未落地前）**：`file_node` 写目录行：`kind=other, ext=null, size=0, content_hash=null, parse_status=skipped`（`perknow_fs::tree::is_dir_node` 判定）；文件行一律带 `parent_id`。fs 的 add/move 与 sync 的 create/modify/对账经 `tree::ensure_dir_node` 补建目录行并修正 `parent_id`；`fs_list_children` 只读，按 `rel_path` 的父目录分组（不依赖 parent_id 链）。0.1.3 落地后 C 改为写/读 `is_dir=true` 并恢复“目录在前”排序，D 重跑 gen-types。
③ **W1 扁平数据自愈 & A 的 ingest**：W1 `kb::ingest` 给所有文件写 `parent_id=null` 且不建目录行；C 的第一次 `fs_refresh`/`sync_trigger`（All 或目录 Paths）会补目录行并修正父指针。**首次 refresh 之前**只由嵌套文件隐含的目录不出现在根列表（`list_children` 是只读方法，不能自愈写入）。请 A 在 `kb::ingest` 里复用 `perknow_fs::tree::ensure_dir_node` 建目录行与 parent_id（或 create 完成后调度一次 sync 任务），否则 W4 浏览器需先触发 `fs_refresh`。
④ **`fs_refresh` 的句柄与进度**：`fs_refresh(kb_id, rel_dir)` → `RefreshScheduler` → `SyncServiceImpl::trigger`；返回 `OperationHandle{ op_id = SyncTask.task_id, kind=fs_refresh, started_at=task.created_at }`；进度只发 `sync://progress`（`phase=scanning/indexing/done`），**不**发 `kb://op-progress`/`kb://op-done`（§5 规定这两事件发布者是 A 的 kb 操作；fs_refresh 的任务状态用 `sync_status`/`sync://progress` 查）。`kb_cancel_op` 取消 fs_refresh 不在 W2 范围（sync 取消随 W3/W4）。
⑤ **`sync_*` W2 范围**：`trigger` 返回 queued 任务并后台执行；同库运行中再触发 → `SYNC_IN_PROGRESS`；`status` 读内存快照（running_task_id/pending_events/watched/interval_secs/last_success_at/last_error）；`set_interval` 只校验 10..=3600 并写 `AppSettings.watch.interval_secs`（W2 不启定时器）；`start/stop` 只维护期望的 `watched`（真实 `notify` watcher 属 W3，须先走 BAN-20 DEC + LICENSES）。`fs_*` 的 active 事件经 `SyncEventSink::submit` 入队，空闲时起 `trigger=active` 任务消费；运行中到达的排队，当前任务结束后自动消费。
⑥ **增量执行口径**：`content_hash` 未变且 `parsed+indexed` → 不调 parser（no-op，仅修正漂移字段）；否则 `parser.parse`（`SidecarParser` 自带缓存，命中不启 sidecar）→ `RecursiveChunker` → `Option<Embedder>`（None 时 vector=[] 走 BM25-only；Some 则 `embed_chunks` 后整批带向量写）→ 先 `index.delete` 旧 chunk_id 再 `index.upsert` 新点 → `chunk_replace_file` → `file_node`/`file_hash`。move 不解析不嵌入：只改 `rel_path`/`name`/`parent_id`/`file_hash.rel_path` + `index.update_path`；delete：先 `index.delete` 再 `file_delete`（目录按 DB 子树递归、最深优先）。任务开始时先 `ensure_collection`（与 A 的 ingest 同 cfg）。单文件失败写 `file_node.error` + `index_status=failed/stale`，记 `task.errors`（≤100）并继续 → `partial_failed`；`status.last_error` 只放摘要。W2 单文件串行（≤2 并发上限满足）。
⑦ **`sync_task` 持久化待 A**：`MetadataRepo::sync_task_create/update` 现在是 storage 占位（返回 `INTERNAL`）。C 已按契约调用（create → running → 终态 update）但**尽力而为**：失败只 `tracing::debug!`，不阻断同步；当前任务历史只在内存（`status` 快照/`sync://progress`），`sync_task` 表为空。请 A 按 data-model §4.2 的 `sync_task` DDL 实现这两个方法；落地后 C 无需再改代码即自动落库。
⑧ **空任务最终帧**：`finalize` 恒发 `phase=done,done=total`；`total=0`（空库/无事可做）时最终帧是 `done=0,total=0`。D 的 `sync-status-store.applySyncProgress` 目前只按 `total>0 && done>=total` 判定结束 → 空任务会卡在“同步中”，请 D 改为（或同时）按 `phase==="done"` 判结束。

**理由**：W2 要求 `fs_*`/`sync_*` 命令可用、写盘后发 active 事件、增量四类路由且缓存命中不重解析；fs 不能依赖 sync/kb（§2 依赖矩阵），只能由外壳注入。`is_dir` 尚未进 0.1.2（DEC-20261206-31 仍待 A），目录行必须有可判定的 W2 约定；storage 的 sync_task 占位与 `kb::ingest` 的扁平节点属 A 的目录，C 不能直接改，只能按上述口径兜底并留协作项。

**影响**：
- [x] C：`crates/fs`（ports/service/tree/system + tests 7）、`crates/sync`（ports/router/service/worker + tests 5+5）、两个 README
- [x] C：`apps/desktop/src-tauri/src/{commands/fs.rs,commands/sync.rs,dto/fs.rs,dto/sync.rs,services.rs,commands/mod.rs,dto/mod.rs,commands/table.rs,lib.rs,Cargo.toml}`、`Cargo.lock`（注册 8 条 fs_* + 3 条 sync_*、装配 fs/sync）
- [x] A：实现 `MetadataRepo::sync_task_create/update`（crates/storage；已落 INSERT/UPDATE，任务历史可持久化）
- [x] A：`kb::ingest` 补目录行/parent_id（复用 `perknow_fs::tree::ensure_dir_node`；0.1.3 目录节点 `is_dir=true`）
- [x] D：`sync-status-store` 以 `phase==="done"` 判定空任务结束（含 done=0/total=0 用例）
- [x] A/D：确认本 DEC；W2-X2（0.1.3 `is_dir` + migration + 排序 + gen-types）已落地

**回滚**：`services.rs` 不装配 `fs`/`sync` 两个字段并移除 `invoke_handler` 的 11 条命令即可回到 W2 前状态（`perknow-fs`/`perknow-sync` 的依赖与代码可保留）；不改任何表结构/契约字段/生成物。

---

### DEC-20261219-39 W2-B 检索与索引：手写 Qdrant HTTP REST 向量通道 + Hybrid/RRF + PromptBuilder 降级

- 日期：2026-12-19　决策者：B　状态：Accepted　契约版本：0.1.2/0.1.3（W2 收尾）
- 影响：B（`crates/index`、`crates/search`）、A（桌面装配 / 命令注册 / `crates/kb` 入库）、C（建库入库调用方）　通知：@A @C @D　确认：B 已提出，待 A 确认　关联：W2-B1~B4、`data-model.md` §3.1、`interface-contracts.md` §3.7/§3.8/§7.3、DEC-20261208-32、DEC-20261026-08

**决策**：
① **Qdrant 通道继续手写 HTTP REST，不引 `qdrant-client`**（沿用 DEC-20261208-32 ③ 的思路）：只实现本阶段需要的 5 个端点（collection 存在性/创建、points upsert `wait=true` 批 64、points delete、payload 改 `rel_path`、points search `with_payload=true`），复用 W1 的 `TcpStream` 探针方案。因此**不需要新的第三方依赖，也无需改 `LICENSES/`**；collection 快照/恢复（snapshot/restore）仍留 W4。
② **`IndexStore::with_qdrant` 的语义**：`ensure_collection` 建/校验 collection（维度不一致 → `INDEX_VERSION_MISMATCH`）；`upsert` 批内全带向量 → 先 Qdrant 后 Tantivy 双写（任一失败返回 `INDEX_UNAVAILABLE`，由调用方 `kb::ingest` 标 `index_status=stale`）；批内全空向量 → 只写 Tantivy（嵌入不可用的 BM25-only 降级）；混批（部分有向量）→ `INDEX_UNAVAILABLE`，拒绝半写。`delete`/`update_path` 两路同步。
③ **装配降级**：`apps/desktop` 用 `IndexStore::with_qdrant_if_installed(&app_data)` —— 仅当 `<app_data>/qdrant/bin/qdrant(.exe)` 存在才启用向量通道，否则自动退回 BM25-only（队友机器不装 Qdrant 也能跑 W1 流程）。
④ **嵌入器装配**：优先 `OnnxEmbedder::interim()`（需 ORT 运行库），不可用时退回 `HashingEmbedder::default_768()`（确定性、768 维）—— 明确降级，不阻塞建库/检索；`kb::ingest` 在有 `Embedder` 时调用 `embed_chunks` 写 `IndexItem.vector`，`SearchServiceImpl` 用 `embed_query` 生成查询向量。模型调用失败 → 该文件标失败并写错误码（不静默）。
⑤ **融合与降级**（§7.3）：`Hybrid` 取 BM25(top50)+Vector(top50) → 加权 RRF `w/(k+rank)`（rank 1-based，权重和=1±1e-3，`rrf_k` 10..=200，已校验）→ 过滤 → 截断 `top_k`；任一路失败 → 单路返回并置 `degraded=true` + 警告（`VECTOR_CHANNEL_UNAVAILABLE`/`BM25_CHANNEL_UNAVAILABLE`）；`VectorOnly` 且向量不可用 → `INDEX_UNAVAILABLE`（不偷偷用 BM25 顶替）。
⑥ **search → pipeline 的依赖**：按 F1 方案①，`crates/search` 只依赖 `perknow-pipeline` 的 `Embedder` 端口；同步把 `scripts/check-deps.ps1` 的 `perknow-search` 白名单补上 `perknow-pipeline`（脚本此前漏了，与契约 `architecture-boundaries.md` §2 不一致）。
⑦ **W2-B3 三命令**：`search_test` = 检索 + `PromptBuilderImpl`（纯函数，预算 3000 粗略 token，超限截断并 `truncated=true`）→ `PromptPackage`；`search_summary` 在 W3 的 `LlmGateway` 落地前走**契约降级路径**（`degraded=true`、`degrade_reason`、拼接上下文、原样引用、`LLM_NOT_CONFIGURED` 警告）—— 这是契约规定的未配置语义，不是占位实现；`search_cancel` 通过共享 `SearchCancels` 登记表取消在途请求（未知 id 幂等 Ok）。
⑧ **跨模块小改**（W2-B1/B4 必须）：`crates/kb/src/ingest.rs`（`ingest_files` 增 `Option<&dyn Embedder>` 参数、先 `ensure_collection`、索引失败标 `stale` 不标解析失败）、`crates/kb/src/service.rs`（`IngestDeps.embedder` + `with_embedder`）、`apps/desktop/src-tauri/src/services.rs`（装配 embedder/`SearchCancels`/`with_qdrant_if_installed`）、`commands/search.rs`（三命令 + `dto/search.rs`）、`commands/table.rs`、`lib.rs`（注册三命令）。请 A 合并时知悉。

**理由**：W2 的出口判据是「混合检索（BM25+向量+RRF）、手动增量同步、多标签与行号跳转」。B 的 4 项里 B1/B4 是链头（B1/B4 → C1/C2 → A1/A2 → D1/D2）。手写 REST 避免引入 tonic/protobuf 依赖树和许可证审批，且 `with_payload=true` 让向量命中直接带回 `rel_path`/`file_type`/`source_location`，不必新增 `file_get_by_id` 端口（W1 遗留 F2）。

**影响**：
- [x] `crates/index/src/qdrant.rs`（新，HTTP 客户端 + 5 端点）、`service.rs`（`VectorSearcher` 端口 + 双写/降级）、`model.rs`（`VectorHit`）
- [x] `crates/search/src/service.rs`（RRF/降级/取消/三模式）、`prompt.rs`（`PromptBuilderImpl` + 降级总结）、`ports.rs`（`Retriever` 改 async、`PromptBuilder`）、`Cargo.toml`（+pipeline）
- [x] `crates/kb/src/ingest.rs`、`service.rs`；`apps/desktop/src-tauri/src/{services.rs,commands/search.rs,commands/table.rs,lib.rs,dto/search.rs,dto/mod.rs}`；`scripts/check-deps.ps1`
- [x] A：`contracts/data-model.md` §2.16 登记新增的内部端口 `VectorSearcher`/`VectorHit`（与 `Bm25Searcher`/`Bm25Hit` 对称；若 A 认为应并入已有名字可改）
- [x] A：`search_summary`/`search_test`/`search_cancel` 三条命令的 `Status` 改为 `Implemented`（本 PR 已改 `table.rs` 与 `lib.rs`）
- [ ] A：W3 的 `LlmGateway` 落地后，把 `summarize` 的降级分支换成真实调用（契约已写明）

**回滚**：`IndexStore` 退回 `new`（BM25-only）即可断开 Qdrant 通道；search 的 RRF 退化为 `Hybrid → BM25-only` 降级路径（`degraded=true`）。不涉及 schema/字段变化。

---

### DEC-20261213-38 CI 新增 `onnx` 作业：下载并缓存 ONNX Runtime 1.17.3，实跑 `onnx_interim`

- 日期：2026-12-13　决策者：A　状态：Accepted　契约版本：—（CI 基础设施）
- 影响：A（CI）、C（`crates/pipeline` 的 ONNX 通路）　通知：@B @C @D　确认：W2-X1 已列入看板，48h 内无异议视为同意　关联：DEC-20261211-34、STATUS W2-X1

**决策**：新增独立作业 `onnx`（ubuntu-latest）：`actions/cache` 缓存 `.ort/`，首次下载 `onnxruntime-linux-x64-1.17.3.tgz`（与 `ort` 的 `api-17` 对齐），设 `ORT_DYLIB_PATH` 后跑 `cargo test -p perknow-pipeline --test onnx_interim`。运行库只在 CI 作业内出现，不入库、不参与打包。

**理由**：
- `ort` 走 `load-dynamic`，本机/默认 CI 没有运行库时该测试只会 skip，CI 无法发现 ONNX 通路回归。
- 版本 1.17.3 与 `ort` 的 `api-17` 精确对齐，避免运行库 API 版本不匹配导致未定义行为。

**影响**：
- [x] A：`.github/workflows/ci.yml` 新作业；需在 GitHub 分支保护里把 `onnx` 加为 required check。
- [ ] C：后续换语义模型（W2-B4）时同步升级运行库版本与本作业缓存 key。

**回滚**：删除 `onnx` 作业并移除 required check 即可；不影响构建（运行库本身不参与编译）。

### DEC-20261213-37 W2 导入导出骨架：先不打包索引快照，回导后重建 BM25

- 日期：2026-12-13　决策者：A　状态：Accepted　契约版本：0.1.2（不新增字段，仅实现范围）
- 影响：A（导出/导入实现）、B（索引快照接口已留 `snapshot/restore`）、C（同步触发重建）　通知：@B @C @D　确认：W2-A1 明确为“骨架”，48h 内无异议视为同意　关联：DEC-20261213-36、`data-model.md` §6、STATUS W2-A1

**决策**：W2-A1 的导出包包含 `manifest.json`、`checksums.sha256`、`kb/kb.sqlite3` 与 `kb/files/**`（`include_cache=true` 时含 `kb/cache/**`），**暂不含** `kb/index/**`；`manifest.index.tantivy=false` 明确表示“无索引快照”。导入成功后由 `KnowledgeBaseService` 在后台对全部文件重建 BM25（有解析依赖时），并在 `kb://op-done` 结果里给出 `indexed`/`failed` 计数（与建库口径一致）。

**理由**：
- 索引目录由 `crates/index` 私有（Tantivy 路径与 Qdrant 快照生命周期），W2-B1 完成后才能给出稳定的“整库快照”入口；现在硬编码路径会造成跨 crate 依赖违规（BAN-04）。
- 回导后重建索引可保证“导出可回导、可检索”，不把 W2 主线堵在 Qdrant 快照上。

**影响**：
- [x] A：`crates/kb` 导入成功后清空旧 file/chunk 行并调用 `ingest_files` 重建索引；`manifest.index.tantivy` 如实写 `false`。
- [ ] B：W2-B1 提供 `IndexService::snapshot` 的 Tantivy+Qdrant 组合快照后，A 在 W3 把 `kb/index/**` 接入导出并写 `tantivy=true`。
- [x] 文档：`data-model.md` §6 的布局允许“可选索引”，本 DEC 只解释当前阶段缺省值。

**回滚**：删除索引重建步骤即可恢复“只导入不索引”；导出包格式不变（多出的 `kb/index/**` 是向后兼容的可选目录）。

### DEC-20261213-36 引入 `zip` 2.4 作为知识库导入导出打包格式（BAN-20）

- 日期：2026-12-13　决策者：A　状态：Accepted　契约版本：0.1.2（无契约字段变化）
- 影响：A（`crates/kb`）、CI（构建时间）、许可清单　通知：@B @C @D　确认：A 自决（依赖与许可归属 A），48h 内无异议视为同意　关联：DEC-20261213-37、`LICENSES/THIRD-PARTY.md` §1、BAN-20

**决策**：在 workspace 声明 `zip = { version = "2", default-features = false, features = ["deflate"] }`（当前解析 2.6.1），仅 `crates/kb` 使用；导出用 `ZipWriter`，导入用 `ZipArchive`，编码只用 Deflate。许可 MIT。

**理由**：
- 导入导出必须是单文件、可校验、跨平台；ZIP 是 `data-model.md` §6 已定布局。
- 关闭默认特性（bzip2/zstd/aes/lzma/time）可显著缩短 CI 编译，且这些编码器不在契约内。

**影响**：
- [x] A：`Cargo.toml` + `crates/kb/Cargo.toml` 加依赖；`LICENSES/THIRD-PARTY.md` §1 登记。
- [x] CI：随 `cargo test` 一起编译，不需要额外系统包。

**回滚**：改用“目录 + 独立校验和”发布方式时删除本依赖；需同时改 `data-model.md` §6 与 `kb_export/kb_import` 语义。
### DEC-20261212-35 W1 合并收尾：接受 C/B 端口与依赖、接通建库入库与 `search_minimal`

- 日期：2026-12-12　决策者：A　状态：Accepted　契约版本：**0.1.1 → 0.1.2（MINOR）**
- 影响：全员（合并冲突、契约 0.1.2、W1 验收）　通知：@B @C @D　确认：用户要求解决合并冲突并收尾各角色任务　关联：DEC-20261208-32、DEC-20261211-32/33/34、`STATUS.md` W1/W2

**决策**：
① 合并 `dev-b` 到 `ybr`：`Cargo.lock` 用 `cargo generate-lockfile` 取两分支依赖并集；`decisions.md` 的 C/B 条目并存（C 的 12-11 条目在前，B 的 12-08 条目在后）。
② 接受 C 的端口/嵌入方案（`Chunker` 带 `kb_id`；`Embedder` 产出 `EmbeddedChunk`）与 sidecar 字段映射；接受 B 的 `tantivy`/`tantivy-jieba` 依赖、`Bm25Searcher`/`Bm25Hit` 端口、W1 仅 BM25 的临时边界。
③ A 侧补齐 W1 最后两段：`crates/kb/ingest.rs` 在 `create` 中写 `file_node` → 解析/分块 → BM25 索引；`apps/desktop` 装配 `SidecarParser`/`RecursiveChunker`/`IndexStore`，并接通 `search_minimal` 命令。
④ 契约升到 `0.1.2`：§3.5 签名、§6.2/§6.3 字段与错误码、§2.16 内部端口、§3.7 W1 边界；不改 DTO/表/命令/事件。
⑤ MSRV：保留 workspace `rust-version = 1.82`，CI 只使用 stable；`crates/index`/`crates/pipeline` 各自声明 1.86/1.92。

**理由**：两分支分别引入 C 的 ort/端口与 B 的 tantivy/检索，lockfile 不能按行合并；契约文本若停在 0.1.1 会与已合入代码矛盾。A4/B3 不接通，W1 的“建库后能 BM25 检索”出口判据不成立。

**影响**：
- [x] `Cargo.lock`、`decisions.md` 冲突解决；`cargo generate-lockfile` 后 workspace 可解析
- [x] `crates/kb`：`ingest.rs` + `with_ingest`；`create` 编排解析/分块/BM25；新增单测
- [x] `apps/desktop`：装配 parser/chunker/index；`search_minimal` 注册并实现
- [x] `contracts/*` 0.1.2、`CHANGELOG`、`version.rs`/`version.ts`、`LICENSES` 的 tantivy 条目
- [ ] W2 起补向量通道、Qdrant collection、真实 sidecar/ONNX CI（见 STATUS W2）

**回滚**：删除 `ingest` 装配与 `search_minimal` 注册即可退化为“复制/建库/注册”；契约 0.1.2 的文档改动可单独回退，不影响 0.1.0 DTO。

---

### DEC-20261211-34 引入 `ort`（ONNX Runtime）与 W1 占位嵌入模型

- 日期：2026-12-11　决策者：C　状态：Accepted　契约版本：—（不改契约字段；`Embedder` 签名见 DEC-20261211-32）
- 影响：C（`crates/pipeline` 的 `OnnxEmbedder`、`Cargo.toml`、模型资产）、A（`LICENSES/` 复核、W5 打包 ONNX Runtime 动态库）、CI（构建时长与 ORT 运行库）、B（`IndexItem.vector` 来源不变）　通知：@A @B @D　确认：**用户 2026-12-11 指示“自行选择并引入 ort”**（视为批准 BAN-20 引入），A 需在 W5 打包时复核运行库分发　关联：`LICENSES/THIRD-PARTY.md` §1/§4、DEC-20261211-32、W1-C3

**决策**：
① 依赖：`ort = { version = "=2.0.0-rc.15", default-features = false, features = ["std", "load-dynamic", "api-17"] }`；**不用** `download-binaries`/`copy-dylibs`——构建期不联网下载 ONNX Runtime，CI 可复现；`api-17` 兼容 ONNX Runtime ≥1.17。
② 运行期加载：`PERKNOW_ORT_DYLIB` → `ORT_DYLIB_PATH` → 可执行文件目录 → 当前目录 → `PATH`，按平台找 `onnxruntime.dll` / `libonnxruntime.so` / `libonnxruntime.dylib`；找不到 → `MODEL_NOT_READY`（**先探测再调 ort**，避免 ort 在缺库时 panic）；W5 由 A 把动态库随安装包分发并设置环境变量。
③ 模型：W1 用自产占位小模型 `crates/pipeline/models/text-projection-64-768.onnx`（输入 64 维词法特征，输出 768 维投影；固定种子、脚本 `generate_text_projection.py` 可重建，≈190 KB），`model_id = hash-project-64-768-v1`；**不是语义模型**，仅用于跑通真实 ONNX 推理与测试；W2 换 embeddinggemma-2-768 时另写 DEC（体积/许可/分发）。
④ MSRV：`crates/pipeline` 单独声明 `rust-version = "1.92"`（ort 要求），不改 workspace 的 1.82（其它 crate 仍可低版本构建）。
⑤ 许可：`LICENSES/THIRD-PARTY.md` §1 增 `ort`/`ort-sys`/`libloading`，§4 增 ONNX Runtime 运行库与两个模型条目；`ort` 的 lock 级传递依赖在 §1 备注（MIT OR Apache-2.0）。

**理由**：
- 用户要求消除 W1-C3 的“无 ort”阻塞；本机无 cargo 网络（schannel 不可用）且注册表无 ort，故通过 Python 侧 HTTPS 取源、手工构建 rlib 完成类型检查，并用本地稀疏 registry 代理让 `cargo` 只做依赖解析、更新 `Cargo.lock`；
- `load-dynamic` 把“运行库从哪来”变成部署问题（W5 打包）而非构建问题，避免 CI 每次下载 ~50 MB ONNX Runtime 造成红/慢；
- 占位模型让 `chunk → 特征 → ONNX → 768 维向量 → EmbeddingRecord` 的整条数据通路可执行、可回归。

**影响**：
- [x] `crates/pipeline/Cargo.toml`、`Cargo.lock`（ort/ort-sys/libloading 及其 lock 级依赖）
- [x] `crates/pipeline/src/onnx.rs`（`OnnxEmbedder`、运行库探测、`spawn_blocking` 推理、错误映射）
- [x] `crates/pipeline/models/`（`text-projection-64-768.onnx` + 生成脚本 + 说明）
- [x] `crates/pipeline/tests/onnx_interim.rs`（无运行库时打印 skip）
- [ ] A：W5 打包 ONNX Runtime 动态库（版本 ≥1.17，许可 MIT）并设置 `ORT_DYLIB_PATH`/`PERKNOW_ORT_DYLIB`
- [x] CI：`onnx` 作业下载并缓存 ONNX Runtime 1.17.3，实跑 `onnx_interim`（DEC-20261213-38；见 `AGENTS.md` §11）
- [ ] C：W2 换语义模型（embeddinggemma-2-768 或更小模型）前补 DEC（体积、许可、量化方案）

**回滚**：删除 `ort` 依赖与 `src/onnx.rs`（`lib.rs` 的 `mod onnx` 一并删）、模型目录与测试即可；`HashingEmbedder` 保持可用，`Cargo.lock` 回退到不含 ort 的版本。

---

### DEC-20261211-33 sidecar 0.1.2 小项（options 映射 / cancel 参数名 / 标准错误码 / format 取值）

- 日期：2026-12-11　决策者：C　状态：Accepted　契约版本：**target 0.1.2（PATCH/MINOR 混合）**
- 影响：A（进程管理/重启语义、错误映射）、B（读 health/supported_formats 的时机）、C（sidecar 与 `crates/pipeline`）、D（无 UI 字段变化）　通知：@A @B @D　确认：C 提案，**A 2026-12-12 确认并同步契约 0.1.2**（B 无异议，无 UI 字段）　关联：`docs/contract-review-0.1.0.md` §4.5.2 的 C-1/C-4/C-8/C-9、W1-C1、DEC-20261205-29 的 0.1.2 遗留

**决策**：
① §6.2 `parse_file.params.options` 与 §2.16 `ParseOptions` 的字段映射写进契约：线上 `mode`↔Rust `mineru_mode`、`keep_cache`↔`cache_enabled`；Rust 侧禁止直接序列化领域类型（C-1）。
② §6.2 `cancel` 的参数建议改名 `target_id`，并明确“`params.id` 指被取消的 `parse_file` 请求 id，与信封 `id` 无关”；实现期两种都接受（C-4）。
③ §6.3 表尾补一行：标准 JSON-RPC 码（-32600/-32601/-32602/-32603/-32700）→ app_code `INTERNAL`、`data.reason` 区分 `method_not_found`/`invalid_params`/`parse_error`/`internal_error`；-32700/-32600 由 Rust 处理为“重启 sidecar”（C-8）。
④ `format` 取值固定为 `FileKind` 小写字面（与 §5.2 一致），扩展名→kind 的映射在 Rust 侧完成；`ParsedDocument.kind` 由 sidecar 原样回填（C-9）。
⑤ 运行形态记录：W1 sidecar 单进程单飞（`max_parallel` 只上报，排队在 Rust 侧）；空闲回收与多 worker 归 W2；`mineru_version` 在 W4 前上报 `unavailable`，`supported_formats` 上报 native 能实际处理的 FileKind 列表。

**理由**：①③④ 是“实现与文档字面不一致会导致静默错误”的字段级澄清（现已按提案实现，避免长期分叉）；② 是低成本的命名清晰化；⑤ 否则 `initialize` 的返回值会被读成“W1 已支持 PDF”。

**影响**：
- [x] `crates/pipeline` 按 ①②③④⑤ 实现（`sidecar.rs`/`parser.rs`、`kinds.rs`；`python/parsers/server.py` 同时接受 `id`/`target_id`）
- [x] A/B 确认后在 `0.1.2` 改 `contracts/interface-contracts.md` §6.2/§6.3 与 `CHANGELOG`（2026-12-12 已同步）
- [x] 通知 D：契约版本变化不影响前端字段，只需 `gen-types` 重跑（`contract_version` 升到 0.1.2）

**回滚**：仅文档与兼容读法，删除本条第 ①②③④ 项即可；代码同时支持新旧名称，回滚不需要改实现。

---
### DEC-20261211-32 管线端口签名与嵌入数据类型（Chunker 增 kb_id、Embedder 产出向量）

- 日期：2026-12-11　决策者：C　状态：Accepted　契约版本：**target 0.1.2（MINOR）**
- 影响：C（`crates/pipeline`）、B（`crates/search` 用 `Embedder` 端口、`crates/index` 收 `IndexItem.vector`）、A（`crates/kb` 编排与 `sync` 装配）、D（无 UI 影响）　通知：@A @B @D　确认：C 提案，**A 2026-12-12 确认并同步契约 0.1.2**（采用内部 `EmbeddedChunk`，不改 `EmbeddingRecord`）　关联：`interface-contracts.md` §3.5、`data-model.md` §2.5/§2.6/§2.16、W1-C2/W1-C3

**决策**：
① `Chunker::chunk` 增加首参 `kb_id: &str`：`ParsedDocument`（§2.4）不含 `kb_id`，而 `DocumentChunk.kb_id`（§2.5）必填；由编排层传入，避免 Chunker 反查元数据库。
② `Embedder` 端口以 `embed_chunks(&[DocumentChunk]) -> Vec<EmbeddedChunk>` 取代 `embed_texts(&[String]) -> Vec<EmbeddingRecord>`；新增 `embed_query(&str) -> Vec<f32>`（检索侧查询向量）与 `embed_image_chunks(&[ImageRef])`（W4 视觉塔）。`EmbeddedChunk { record: EmbeddingRecord, vector: Vec<f32> }` 是 pipeline 内部类型，不落库、不上线。
③ 若 A 希望把裸向量并入契约类型，可改为 `EmbeddingRecord` 增可选 `vector`（内部类型新增字段，MINOR）；C 按新契约在 0.1.2 调整，W2 联调前完成。

**理由**：
- `chunk(doc, opts)` 无法产出 `DocumentChunk.kb_id`，是实现级死路（W1-C2 开工即撞上）；
- `embed_texts(&[String])` 既拿不到 `chunk_id`（`EmbeddingRecord.chunk_id` 必填），也拿不到裸向量（§2.6 明确“只存引用”），而 `IndexService::upsert` 的 `IndexItem.vector` 必须是裸向量——三处合起来无法同时满足；
- 保持 `EmbeddingRecord` 字段不变、用 pipeline 内部 `EmbeddedChunk` 承载向量，是改动面最小且不破坏“库里不存向量”的口径。

**影响**：
- [x] `crates/pipeline/src/ports.rs`/`chunker.rs`/`embedding.rs` 按 ①② 实现（W1）
- [x] A/B 确认后改 `interface-contracts.md` §3.5 与 `data-model.md` §2.16（选内部 `EmbeddedChunk`，`EmbeddingRecord` 不变）
- [ ] B：`search` 装配 `Arc<dyn Embedder>` 时使用 `embed_query`；`sync`（C）把 `embed_chunks` 的输出交给 `IndexService::upsert`

**回滚**：若维持原签名，则 `Chunker` 无合法实现、`Embedder` 无法给索引供向量；只能等契约修订后再实现，等同阻塞 W1-C2/C3。

**后续更新（2026-12-12）**：契约 0.1.2 已按本条同步 §3.5/§2.16；W1 的 `OnnxEmbedder` 已按 `embed_chunks` + `embed_query` 实现并接入占位模型，`RecursiveChunker` 已产出带 `kb_id` 的块。

---

### DEC-20261208-32 索引/检索引入 `tantivy` 0.26.2 + `tantivy-jieba` 0.21.0（BAN-20）

- 日期：2026-12-08　决策者：B　状态：Accepted　契约版本：**target 0.1.2（MINOR，仅依赖与 MSRV）**
- 影响：B（`crates/index` 依赖与实现）、A（`LICENSES/THIRD-PARTY.md` 状态、workspace `rust-version`）、CI（编译时间）　通知：@A @C @D　确认：B 提出，**A 2026-12-12 接受**：依赖登记完成；MSRV 保留 workspace 1.82、以 CI stable 构建（1.82 工具链不受支持），index/pipeline 各自声明 1.86/1.92　关联：BAN-20、`contracts/data-model.md` §3.2、`LICENSES/THIRD-PARTY.md` §3、W1-B2

**决策**：
① 在 `crates/index` 引入 `tantivy = "0.26"`（实际解析到 **0.26.2**）与 `tantivy-jieba = "0.21"`（**0.21.0**），并补 `serde_json`（已在本树中，用于把 `SourceLocation`/`FileKind` 写成 STORED 字符串）。
② **版本必须成对锁**：`tantivy-jieba 0.21.0` 依赖 `tantivy-tokenizer-api ^0.7`，而 `tantivy 0.26.x` 正是依赖该版本；`tantivy 0.27.0` 已换 API，与之组合编译不过。故不取最新版。
③ `qdrant-client` **W1 不引入**：`ensure_started`/`/readyz`/`/healthz` 用 60 行原生 `TcpStream` HTTP 探针实现，避免为一个探针拉 tonic/protobuf 依赖树；W2 落地向量通道时再按 BAN-20 单独提 DEC。
④ `crates/index` 的 `rust-version` 显式提高到 **1.86**（tantivy 0.26.2 的下限）；workspace 的 `1.82` 已不满足，建议 A 同步把根 `Cargo.toml` 的 `rust-version` 提到 `1.86`，否则 1.82 工具链无法构建本仓库。

**理由**：`data-model.md` §3.2 明确要求 `content` 用 `jieba` 分词且「缺依赖降级 default + ngram fallback」，所以 `tantivy-jieba` 是契约级依赖，不是可选项；版本错配的代价是整条 W1 出口判据（BM25 极简检索）不可用，故把组合写死在 DEC 与 `Cargo.toml` 注释里。

**影响**：
- [x] `crates/index/Cargo.toml`：`tantivy`、`tantivy-jieba`、`serde_json`、`async-trait`、`serde`，`rust-version = 1.86`
- [x] A：`LICENSES/THIRD-PARTY.md` §1 登记 `tantivy`/`tantivy-jieba` 许可（MIT）
- [x] A：根 `Cargo.toml` 保留 `rust-version = 1.82`；确认 CI 只用 stable，index/pipeline 自行声明更高 MSRV
- [ ] CI：`rust` 作业首次编译会新增约 1–2 分钟（tantivy 依赖树），非回归
- [x] A：`contracts/data-model.md` §2.16 登记 `Bm25Searcher`/`Bm25Hit`（index → search，0.1.2 MINOR）

**已知偏离（A 2026-12-12 裁决）**：
1. 契约 §3.2 的 jieba 降级分支：W1 将 `tantivy-jieba` 作为**硬依赖**，降级分支 W2 补；`data-model.md` 已按此更新。
2. W1 的 `ensure_collection` 只建 Tantivy、向量通道 W2；`interface-contracts.md` §3.7 已写明该临时边界。

**流程**：A 已于 2026-12-12 转 `Accepted`；契约与代码可合入 `master`（W1 收尾）。

**回滚**：删掉三项依赖与 `crates/index` 的 tantivy 实现即可（`crates/search` 只依赖 `perknow-index` 的端口，不受影响）；契约无字段变化，无需升 MAJOR。

---

### DEC-20261206-31 `FileNode` 缺 `is_dir`：`file_children` 排序暂按 `rel_path`

- 日期：2026-12-06　决策者：A　状态：Accepted　契约版本：**0.1.3（MINOR，已落地）**
- 影响：C（`fs` 写入文件树）、D（目录树 UI）、B/A（读取方）　通知：@C @D @A @B　确认：A 已提出，待 C/D 确认 → **C 2026-12-11 同意**（fs 写入时置 `is_dir`；目录树按 `is_dir` 分组，W2 落地）→ **D 2026-12-16 同意**（前端目录树按 `is_dir` 分组渲染；`FileNode.is_dir` 为可选布尔，生成类型由 `scripts/gen-types` 重跑、无需手改）　关联：`contracts/interface-contracts.md` §3.3、`contracts/data-model.md` §2.2/§4.2、W1-A2

**决策**：① 契约 §3.3 要求 `file_children` “目录在前、名称排序”，但 `FileNode` 与 `file_node` 表**没有目录标记**（`kind` 是 12 种文件类型，不含目录）；用 `ext IS NULL`/`content_hash IS NULL` 推断不可靠。② `0.1.2` 给 `FileNode` 增可选字段 `is_dir: bool`（默认 `false`）并给 `file_node` 增列（新增 migration）。③ 在此之前，`MetadataRepo::file_children` 按 `rel_path` 升序稳定排序返回；UI/调用方**不得**假设“目录在前”，需要分组时按自身数据判断。④ W1 不阻塞：`create` 阶段还不写 `file_node`，目录树由 `fs` 落地时统一写。

**理由**：排序规则依赖一个契约里不存在的字段，先按稳定序返回能保证快照可复现（§3.0 规则 7），也不会让实现自创一套“目录判定”；补字段属于 MINOR（新增可选 + 新增列），成本低于改 `kind` 枚举（MAJOR）。

**影响**：
- [x] `contracts/data-model.md` §2.2/§4.2 增 `is_dir`，`CHANGELOG` 记 0.1.3
- [x] `crates/contracts` `FileNode.is_dir`（默认 false；ts-rs 重新生成）
- [x] `crates/storage` 新增 migration `0002_file_is_dir.sql` + 查询/写入列 + 目录优先排序
- [x] C：`fs` 写入时置 `is_dir`；D：目录树按 `is_dir` 分组
- [x] W1-A2 以 `rel_path` 排序并在 `ports.rs` 注明偏差（W1 临时口径，0.1.3 已替换）

**后续更新（2026-12-19）**：0.1.3 落地；`SCHEMA_VERSION=2`，旧库 migration 按 legacy 约定回填 `is_dir=1`；`file_children` 改为 `ORDER BY is_dir DESC, rel_path`。D 重跑 `scripts/gen-types` 即可获得 `FileNode.is_dir`。

**回滚**：若 0.1.2 不采纳该字段，保持 `rel_path` 排序即可，调用方不受影响；不要用启发式规则替代。

---
### DEC-20261206-30 接口契约补方法级行为语义（0.1.1）

- 日期：2026-12-06　决策者：A　状态：Accepted　契约版本：**0.1.0 → 0.1.1（MINOR）**
- 影响：全员（实现与测试口径）　通知：@A @B @C @D　确认：用户要求补齐，避免“形式对齐、语义冲突”　关联：`contracts/interface-contracts.md` §3.0–§3.9、`contracts/CHANGELOG.md`

**决策**：① 在 `interface-contracts.md` 新增 §3.0 共通语义（读/写、事务、错误、并发、取消、排序、`kb_id` 缺失默认错误）；② 为全部 service trait 的每个方法补注释，固定说明**前置、行为、错误、并发/幂等、返回值**；③ 仅补语义，**不改签名、DTO、表结构、命令、事件**；④ 版本按 MINOR 升到 `0.1.1`，同步 `README`、`CHANGELOG`、`version.rs`、生成 `version.ts`。

**理由**：原契约只定义“形状”，`get_kb` 等方法无法确定“是否要求已打开、缺行怎么办、错误条件、并发语义”，实现者只能各自猜。补语义后，实现与测试有同一判据；不改签名意味着对现有代码零破坏。

**影响**：
- [x] `contracts/interface-contracts.md`（§3.0 + 全部 trait 方法注释）
- [x] `contracts/CHANGELOG.md`、`contracts/README.md`、`crates/contracts/src/version.rs`、`lib/tauri-api/version.ts`
- [ ] 各模块实现时以注释为准；新增方法必须按同样五维写注释并过评审

**回滚**：删除 §3.0 与注释即可回到 0.1.0；生成物重跑 `scripts/gen-types.ps1`。

---

### DEC-20261205-29 A 对 0.1.0 评审意见的裁决与冻结

- 日期：2026-12-05　决策者：A　状态：Accepted　契约版本：**0.1.0（已冻结）**
- 影响：全员；`contracts/*`、`crates/contracts`、`contracts/schemas/events.schema.json`　通知：@B @C @D　确认：A 收尾（B 2026-11-09、C 2026-12-05、D 2026-12-05 已签）　关联：`docs/contract-review-0.1.0.md` §4.4–§4.6、DEC-20261031-25/26、DEC-20261205-28

**裁决**：
① **冻结前已修**：F4（历史列表分页 + `trim(max_bytes)`）、F5（`update_path` 批量带 `content`）、D-1（载荷键 `payload`）、D-2（`app_info` 补 `parser_protocol_version`）、D-4（`keep_export: boolean`）、D-8（事件名 7 值枚举 + `EventPayloadMap`）、D-10（生成 TS 沿用 `snake_case`）、D-11（模式由命令名决定）、C-2（`health → ParserHealth`，`uptime_ms` 可选、无 `visited`）、C-3（`parse_file` 补 `rel_path`）、C-7（`-32001` 不可重试）、C-5（缓存跟随库、键与目录一一对应）、C-10（抽取图以缓存 `assets/` 为基准）；F1 采用“允许 `search` 依赖 `pipeline` 的 `Embedder` 端口”（仅端口，解析/分块仍禁）；F2 在 `MetadataRepo` 增 `kb_meta_incr_index_version`；D-9 的 4 处 `ts` 派生复核通过。
② **留待 0.1.1 / W1 前**：B 的 F3/F6/F7；C 的 C-1/C-4/C-6/C-8/C-9；D 的 D-3/D-5/D-6/D-7。
③ `contracts/README.md` 标“0.1.0 已冻结”，`CHANGELOG` 记录冻结与上述修订，`STATUS` 将 PA-01~11、PB-01、PC-01~03、PD-01~04、PX-01/02 置完成。

**理由**：冻结前项均为签名附带条件（实现未写、成本≈0），一次改完避免 0.1.0 带病冻结；W1 前项属于实现期细化，先冻结不阻塞开工。

**影响**：
- [x] `contracts/interface-contracts.md`（F4/F5/D-1/2/4/11/C-2/3/7）
- [x] `contracts/data-model.md`（C-2/5/10、`PathUpdate`）
- [x] `contracts/architecture-boundaries.md`（F1）、`contracts/schemas/events.schema.json`（D-8）
- [x] `contracts/README.md`（D-10、冻结状态）、`contracts/CHANGELOG.md`
- [x] `crates/contracts`（`ParserHealth.uptime_ms`、`PathUpdate`）

**回滚**：文档按 git 历史回退；代码字段为可选/新增，无迁移影响。

**后续更新（2026-12-06）**：`0.1.1` 用于“方法级行为语义补充”（DEC-20261206-30）；本条留待的契约增量顺延到 **`0.1.2`**，不并入 0.1.1。

---

### DEC-20261205-28 前端依赖集合与命令 client 生成链（PD-02/PD-03）

- 日期：2026-12-05　决策者：D　状态：Accepted　契约版本：0.1.0（不新增命令/事件/字段）
- 影响：D（`apps/ui`、`lib/tauri-api` 生成物）、A（`LICENSES/` 复核、`crates/contracts` 的 `ts` 派生、CI 的 `ui`/`gen-diff` 作业）、C（`check-boundaries` 的前端扫描开始生效）　通知：@A @B @C　确认：D 提案，**A 2026-12-05 确认**（D-9 派生复核通过、`LICENSES` §2 已复核）　关联：BAN-08、BAN-20、DEC-20261030-22、`docs/contract-review-0.1.0.md` §4.6（D-1/D-8/D-9/D-10）、`docs/project-structure.md` §4.2

**决策**：
① 前端依赖集合固定为：`react 19`、`react-dom 19`、`react-router-dom 7`（hash 路由，Tauri 生产态走 `file://`）、`zustand 5`（按 tab 分域，BAN-21）、`@tauri-apps/api 2`（`invoke`/`listen` 仅在 `lib/tauri-api`）、`vite 6`、`typescript 5.7`、`eslint 9`（flat config）+ `typescript-eslint`/`react-hooks`/`react-refresh`、`vitest 3`，以及 `@types/*`、`@eslint/js`、`globals` 等构建/检查依赖。全部登记在 `LICENSES/THIRD-PARTY.md` §2（版本与 `pnpm-lock.yaml` 一致）。
② 包管理与 CI：根 `pnpm-workspace.yaml` 已声明 `apps/ui`；本轮产出并提交 `pnpm-lock.yaml`，CI 的 `ui` 作业用 `pnpm install --frozen-lockfile` 复现。
③ 生成链：`scripts/gen-types.ps1` 先用 `cargo test -p perknow-contracts --features ts`（`TS_RS_EXPORT_DIR` 指向 `apps/ui/src/lib/tauri-api/types`）导出 DTO 类型，再由 `scripts/gen-types.mjs` 生成 `version.ts`（版本常量）、`commands.ts`（按 `interface-contracts.md` §4 的命令表 + 生成类型）与 `events.ts`（`EventName` → 载荷类型映射）。产物禁止手改；`gen-diff` 以 `git diff --exit-code apps/ui/src/lib/tauri-api` 守门。
④ 命令载荷键统一为 `payload`（评审 D-1 的建议约定）：shell 侧命令签名为 `async fn kb_x(payload: XxxDto)`，无参命令不带第二参数；A 若改用 tauri-specta 或别的键名，只改生成器常量后重生成。
⑤ **前置**：`crates/contracts` 的 `ts` feature 当前缺 4 处派生（`ErrorCode`/`EventName`/`BlockType`/`ParseWarningCode`，评审 D-9），需 A 补齐后生成链才能产出；补齐属 PATCH 级代码补齐，不改字段与取值。
⑥ 选 `vite 6` 而非 7：本机与 CI 使用的 Node 20.17 不满足 Vite 7 的 `≥20.19` 要求；升级 Vite 与 Node 基线另写 DEC。

**理由**：① 前端要跑起来必须引入依赖，而 BAN-20 要求先 DEC 再登记；② 生成物是 BAN-08 的唯一合法来源，命令 client 必须有可重复的生成路径，否则 Phase-1 会出现手写 IPC 类型；③ `payload` 约定让 39 条命令的 client 可机器生成；④ Vite 6 是当前 Node 基线下唯一能通过 `pnpm build` 的大版本。

**影响**：
- [x] `apps/ui`（壳/路由/状态骨架/共享组件/11 项单测）、`apps/ui/package.json`、`pnpm-lock.yaml`
- [x] `tauri.conf.json`：`frontendDist = ../../ui/dist`、`beforeDevCommand`/`beforeBuildCommand`、删除 `placeholder-dist`
- [x] `LICENSES/THIRD-PARTY.md` §2：前端依赖按实际版本登记
- [x] A：`crates/contracts` 4 处 `ts` 派生复核（D-9，已由 D 补齐）
- [x] A：复核 `LICENSES/` §2 与 CI `ui`/`gen-diff` 作业措辞（`apps/ui` 已建立）
- [x] D：`scripts/gen-types.ps1` + `gen-types.mjs` 产出 `lib/tauri-api`（39 命令 / 7 事件 / 156 类型）

**回滚**：删除 `apps/ui`、`pnpm-lock.yaml` 与 `tauri.conf.json` 的改动即回到 Phase-0 前状态；已生成的 `lib/tauri-api` 重跑脚本即可重建。若回退为手写 client，需另写 DEC 说明（不推荐，违反 BAN-08）。

---


### DEC-20261031-27 CI 跳过机制改为 step 级检测（job 级 if 不支持 `hashFiles`）

- 日期：2026-10-31　决策者：A　状态：Accepted　契约版本：—
- 影响：A（CI 编排）、D（ui / gen-diff 作业）、全员（required checks 语义）　通知：@A @B @C @D　确认：A 自查（本地 YAML 解析 + 五个校验脚本全绿）　关联：`.github/workflows/ci.yml`、`scripts/README.md`、DEC-20261030-23（共享模块）

**决策**：① 删除 `jobs.<job>.if` 里的 `hashFiles(...)`：GitHub 在**排队阶段**求值 job 级 `if`，此时还没有工作区，会以 “Unrecognized function: 'hashFiles'” **拒绝整个 workflow**（推送后直接 Run failed）；② 三个条件作业（`ui` / `gen-diff` / `integration-smoke`）改为“第一步检测文件是否存在 → 写 `steps.detect.outputs.exists` → 其余 step 用 `if: steps.detect.outputs.exists == 'true'`”，并打 `::notice::` 说明跳过原因；③ 语义不变：对象不存在时不阻断，存在时全量执行；④ 增加 `workflow_dispatch` 便于手动重跑；⑤ 顺手修正 Ubuntu 24.04 上已移除的 `libappindicator3-dev`（改用 `libayatana-appindicator3-dev`，22.04/24.04 都有）。

**理由**：job 级 `if` 无法做“文件存在性”判断（没有 checkout），`hashFiles` 只在 step 级可用；用 job 级 if 只能“永远红”或“永远跳过”。

**影响**：
- [x] `.github/workflows/ci.yml`：三个作业改写为“检测 + 门控”，补充 Linux 依赖包名与手动触发
- [x] 本地验证：YAML 可解析、无 `hashFiles` 残留、五个校验脚本全绿
- [ ] D：PD-02 / PD-03 落地后对应作业自动开始执行；届时只需删掉 `::notice::` 里的“尚未建立”措辞，不需要改结构

**回滚**：恢复 job 级 `if` + `hashFiles` 会让 workflow 再次无效，禁止；若要改变跳过策略（例如“不存在即红”），另写 DEC。

**后续更新（2026-12-06）**：W1 首跑时 `check-boundaries` 因规则 `\.emit\s*\(` 把服务层的 `EventSink::emit` 误判为违规（`crates/kb`、`crates/settings` 共 7 处）。规则改为`(\bapp\.emit\s*\(|\bapp_handle\.emit\s*\(|\btauri::Emitter)`，仍然只允许外壳出现 Tauri emit；服务层经 `Arc<dyn EventSink>` 发布事件不受影响。改后本地全绿（60 个 Rust 文件 / 185 个 TS 文件）。

**后续更新（2026-12-06，第二次）**：`rust` 作业在 `cargo clippy/test` 前增加“构建前端”两步（pnpm install + `pnpm --dir apps/ui build`），因为 `tauri::generate_context!` 在编译期要求 `frontendDist`（`apps/ui/dist`）存在，而 dist 不入库；`integration-smoke` 作业同样补上。不做这一步，`perknow-desktop` 会在编译期报“frontendDist 路径不存在”。

---
### DEC-20261031-26 `BlockType` 取值大小写：以 §2.4 字面为准（代码型枚举报大写）

- 日期：2026-10-31　决策者：A　状态：Accepted　契约版本：0.1.0（预冻结补齐）
- 影响：C（sidecar 报文）、B（索引 payload 不涉块类型）、A（类型定义）　通知：@C @B @A @D　确认：A 已裁决，**待 C 确认** → **B 2026-11-09 同意**（索引侧只用 `ChunkType` 小写，不涉 `BlockType`，无影响）→ **C 2026-12-05 确认**（大写已落到 `python/parsers` 的 `models.BLOCK_TYPES` 与 `tests/mocks/sidecar/`；见 `docs/contract-review-0.1.0.md` §4.5.1 第 9 项）→ **D 2026-12-05 确认**（前端只按字面值渲染块类型徽标，生成端输出大写联合类型；见 §4.6.1 第 8 项）　关联：`data-model.md` §2.4、`contracts/README.md` §4、`crates/contracts/src/parse.rs`

**决策**：`BlockType` 线上取值按 `data-model.md` §2.4 字面用**大写**：`TEXT|TITLE|TABLE|CODE|IMAGE|LIST`；`ParseWarning.code` 同样大写。判定标准：**代码型枚举**（错误码、警告码、块类型）用大写，**业务状态/类别枚举**（`KbStatus`、`FileKind`、`ChunkType`、`SearchMode` 等）用小写。`contracts/README.md` §4 已补这条例外。

**理由**：§2.4 与 §4 字面冲突，必须选一个。sidecar 报文一旦定下大小写，再改就是 MAJOR 且波及 C 的黄金报文与 Python 实现；选字面（大写）只需在 §4 补一句例外。

**影响**：
- [x] `crates/contracts/src/parse.rs`：`BlockType`/`ParseWarningCode` 按大写实现
- [x] `contracts/README.md` §4 补“代码型枚举报大写”例外
- [x] C：`python/parsers` 输出大写块类型，PC-02 黄金报文同步（2026-12-05，已落地）

**回滚**：改小写需 MAJOR + 迁移 sidecar 报文与索引 payload；成本高，建议本轮确认后不再改。

---
### DEC-20261031-25 Qdrant 进程契约补全（PX-01）

- 日期：2026-10-31　决策者：A（起草）　状态：Accepted　契约版本：0.1.0（预冻结补齐，无字段变更）
- 影响：B（`crates/index` 实现）、A（打包与安装布局）、C（写入联调）　通知：@B @A @C @D　确认：A 已起草，**待 B 确认** → **B 2026-11-09 确认**（七条均在实现范围内，落地时在 PR 逐条勾选；遗留见 `docs/contract-review-0.1.0.md` §4.4）→ **C 2026-12-05 无异议**（C 侧只在写入联调时消费 `runtime.json` 的端口与 `/healthz` 结果，不参与进程管理；见 §4.5.1 第 10 项）→ **D 2026-12-05 无异议**（前端只消费 `index://status.state/failed`，进程细节不进 UI；见 §4.6.1 第 8 项）　关联：DEC-20261026-06、`data-model.md` §3.1/§3.1.1、任务看板 PX-01

**决策**：把原先只有一行“单进程 + 随机端口”的 Qdrant 契约补成可实现的进程契约（新增 §3.1.1），明确七件事：
① 二进制位置 `<app_data>/qdrant/bin/qdrant`、每次启动覆盖写 `config.yaml`、只用 HTTP REST、必须绑回环地址；
② 端口回退 6333 → 6333..6342 → 系统分配；选定端口写 `runtime.json`（唯一运行期来源，不得进 `files/`、事件载荷、日志正文）；
③ 单实例：`lock` 排他锁 + `runtime.json` 探活；取不到锁先复用已有进程，残留锁可接管，绝不双进程共用 `storage`；
④ 就绪 `/readyz`（200ms × 30s）、健康 `/healthz`（10s，连续 3 次失败），失败置 `index_status=stale` 并发 `index://status`；
⑤ 重启退避 1s/2s/4s、5 分钟窗口最多 3 次；期间批次失败置 `partial_failed`，已成功批次不重放；
⑥ 关闭：SIGTERM（Windows `taskkill` 不带 `/F`）等 10s 落盘；空闲 30 分钟回收；
⑦ 数据目录迁移 5 步、旧目录保留 `storage.bak.<yyyymmdd>` 7 天；版本升级按“格式兼容/不兼容”两条路径，不支持降级。

**理由**：B 的索引实现与 C 的写入联调都卡在“端口怎么定、失败怎么退、谁能重启”；不写清只能各写一套。
本次只补齐既有行为，不改字段/命令/事件，属文档明确化；因此不升 MAJOR。

**影响**：
- [x] `contracts/data-model.md`：§3.1 进程行 + 新增 §3.1.1
- [x] `contracts/CHANGELOG.md` 记录本次补齐
- [ ] B：实现 `crates/index` 时按 §3.1.1 落地，并在 PR 里逐条勾选（截止 W2）
- [ ] A：打包流程按“二进制位置 / 版本记录 / 升级快照”三条对齐（截止 W5）

**回滚**：仅文档。若 B 的实现选择不同（例如固定端口、不用 `runtime.json`），改回本节并另写 DEC 说明取舍。

---
### DEC-20261031-24 `migrations` 范围澄清与文档补齐

- 日期：2026-10-31　决策者：A　状态：Accepted　契约版本：—
- 影响：A（storage）、B/C（提需求与读取）、全员文档　通知：@A @B @C @D　确认：用户指出共享清单误导、分工未说明功能　关联：BAN-15、`docs/project-structure.md` §2.1

**决策**：① `crates/storage/migrations/` 只做 **SQLite 表结构升级（DDL）**：`app.sqlite3` 与各 `kb.sqlite3` 两条脚本链；**不搬运业务数据、不涉及 Qdrant**（Qdrant 结构变更=重建 collection）；② A 是唯一作者，B/C 只能提“需要哪张表/哪列”的需求；③ 文档三处补齐：`docs/project-structure.md` 新增 §2.1（定义、两条链、执行时机、账本、需要/不需要迁移的场景、硬规则），`contracts/architecture-boundaries.md` §4.1 修改该行说明并加澄清段，`任务分工建议.md` 在所有权、共有机制、A 职责中写明；④ `STATUS.md` 记录 A 的 Phase-0 剩余项与 S-01（schema 使用说明，待 schema 落地后补），**仅记录不执行**。

**理由**：“全库迁移脚本”易被读成数据迁移；共享模块清单需要说明“为什么共享但只有 A 能写”；分工表此前只有名词没有功能。

**影响**：
- [x] `docs/project-structure.md` §2.1
- [x] `contracts/architecture-boundaries.md` §4.1
- [x] `任务分工建议.md` §一/§二/§三
- [x] `STATUS.md` §2、§3、§3.1、§4、§5
- [ ] 后续若引入 SQLite 外的结构变更（如 Qdrant payload 索引），另写 DEC

**回滚**：仅文档，无运行时代码；回退按 git 历史取回旧表述。

---

### DEC-20261030-23 AGENTS 精简与工程结构变更约束

- 日期：2026-10-30　决策者：A　状态：Accepted　契约版本：—
- 影响：全员（含所有智能体）　通知：@A @B @C @D　确认：用户逐条指出问题后修订　关联：AGENTS §3/§4.2/§4.3/§5

**决策**：① 删除“改动前 6 步”，其可执行部分并入 §3“接到任务后的顺序”、§4.2 契约路径、§7 提交、§8 验证；② §3 改为“你的角色与任务归属”，明确“用户在任务里指定身份（如‘你是 A’）”优先，并给出 A/B/C/D 与典型目录；③ 合并“禁令速查”与“不要做”为一节，完整禁令指向 `contracts/architecture-boundaries.md` §3.2；④ 修正不存在/含糊引用：`LICENSES/THIRD-PARTY.md` 改为“`LICENSES/`（Phase-0 由 A 创建）”，所有“边界文档”“接口 §4”改为完整文件名；⑤ §4.2 解释“生成 TS”并给出 6 步流程，PR 细节只留在 §7；⑥ 新增 §4.3 规则：**新增根目录文件或计划外目录/模块，必须同 PR 更新 `docs/project-structure.md`**；⑦ 章节重编号，相关引用同步。

**理由**：原 §4 无法直接执行；“边界文档”等简称跨文件不可解析；禁令与“不要做”重复；生成 TS 与 PR 流程分散造成误解。

**影响**：
- [x] `AGENTS.md` 重写（10 节）
- [x] `docs/project-structure.md`：目录树加入 `STATUS.md`、写明 `LICENSES/` 为 Phase-0 建、顶部加维护规则
- [x] `contracts/README.md`：引用改为 AGENTS §4.3
- [ ] 全员：引用旧节号的地方按新节号修正（§5.3→§4.3、§8→§7）

**回滚**：保留本节为唯一依据；如需恢复旧节，按 git 历史取回并另写 DEC。

**后续更新（2026-10-30）**：§3 原“接到任务后的顺序”一行展开为 6 步表格，明确第 1–4 步只读、第 5 步开工、第 6 步验收/提交/更新 STATUS；§2 引用同步为 §4.3、§4.4。

---

### DEC-20261030-22 契约撰写分工：A 主笔、B/C/D 审核

- 日期：2026-10-30　决策者：A　状态：Accepted　契约版本：0.1.0
- 影响：全员　通知：@A @B @C @D　确认：用户要求　关联：任务分工建议 §一/§二/§三/§四；contracts/README §1

**决策**：① 契约初稿全部由 **A 主笔**（`contracts/*.md`、`crates/contracts`、schemas），B/C/D 按模块**审核各自段落**并确认；任何修改仍走 PR；② `任务分工建议.md` §三 的契约项统一写“**契约**：…”（A）或“**契约审核**：…”（B/C/D），以句号 + 换行与其余交付物分隔，交付物本身不标时间；③ §四 W0 与 §三 一一对应：A 写全部初稿，B/C/D 分别审核检索索引 / sidecar 解析同步 / 命令事件与生成契约；④ 页面归属修正同步：W1 知识库管理页骨架归 A，D 只做共享组件与搜索骨架；W4 设置导入导出在 D 处注明为“组件”。

**理由**：契约集中撰写避免四套术语；审核保留模块视角；时间只出现在排期，交付物不重复时间。

**影响**：
- [x] `任务分工建议.md` §一（所有者/协作）、§二（契约冻结）、§三、§四 W0
- [x] `contracts/README.md` §1 改为“撰写 / 审核”两列
- [ ] B/C/D：按 §四 W0 的审核项在契约 PR 中给出确认

**回滚**：若恢复分布式撰写，改回 owner 表并删除本节，需重写 DEC。

---

### DEC-20261030-21 引入 `STATUS.md` 作为进度与交接看板

- 日期：2026-10-30　决策者：A　状态：Accepted　契约版本：—
- 影响：全员（含所有智能体）　通知：@A @B @C @D　确认：用户要求　关联：AGENTS §1/§9；docs/project-structure.md

**决策**：根目录新增 `STATUS.md`，只记录“当前状态”（阶段、契约版本、分支、里程碑、契约完成度、任务看板、下一步、阻塞、交接约定）；状态枚举固定为 `未开始/进行中/待审核/完成/阻塞`。读取顺序中置于第 0 位；每个任务结束前由执行者更新。**分工**：`STATUS.md` 记“现在在哪”，`decisions.md` 记“为什么、影响谁”，契约文档记“规则是什么”。

**理由**：新会话/新 Agent 无需复述上下文即可续做；避免把进度写进契约或决策造成污染；状态可审计。

**影响**：
- [x] 新建 `STATUS.md`（含本次契约完成度与 `C-01…C-07` 看板）
- [x] `AGENTS.md` §1 读取顺序、§9 异步纪律
- [x] `docs/project-structure.md` 目录树收录
- [ ] 全员：每次任务结束前更新状态（不做则视为未完成交接）

**回滚**：若与 issue/看板工具冲突，保留 `STATUS.md` 作为“交接摘要”，详细状态迁到外部工具并在本文件留链接。

---

### DEC-20261028-20 PR 的落地方式

- 日期：2026-10-28　决策者：A　状态：Accepted　契约版本：—
- 影响：全员　通知：@A @B @C @D　确认：随本次文档更新采纳　关联：AGENTS §7

**决策**：使用 GitHub Pull Request（仓库 `origin = github.com:YuBoren/PerKnowBase.git`）。流程：开分支 `feat/<owner>-<主题>` → commit（带 `Agent-Task`/`Agent-Decision`）→ `git push -u origin <branch>` → GitHub 网页发起 PR → 填 `Affects:`/`DEC:`/`Contract-Version:`/`How tested:`/`Notify:` → CI 绿 + approve → Squash merge → 删分支。`main` 受保护，禁止直接 push。无远端协作时用 `git format-patch`/`git bundle` + 对方本地合入，等价流程并补 DEC。

**理由**：分支在不同开发机天然隔离，PR 是唯一的异步评审与通知留痕点；squash 保持主线历史干净；契约/共享模块通过 approve 数量与 CI 双闸门。

**影响**：
- [x] AGENTS §7 写明分支与 PR 步骤；`decisions.md` 本条为流程依据
- [ ] A：配置分支保护（`main` 禁止直接 push，必需 CI + 1 review）
- [ ] 全员：PR 描述五项必填

**回滚**：改用 GitLab/Gitee 只换托管平台，流程不变。

---

### DEC-20261028-19 `.xlsx` 纳入本期

- 日期：2026-10-28　决策者：C　状态：Accepted　契约版本：0.1.0
- 影响：C（解析）、B（索引/检索）、D（UI 跳转）、A（验收材料）　通知：@A @B @D　确认：立项报告已更新　关联：FR-03、F-12、DR-02

**决策**：本期解析矩阵包含 `.xlsx`（`FileKind.xlsx`），按 sheet 拆 `table` 块，`SourceLocation.table.sheet` 必填、`row` 可选；`.xls` 仅“尽力支持”，不作为验收项。契约、分工交付物、验收追溯同步更新。

**理由**：立项报告已在目标、FR-03、DR-02、2.4、F-12 中写入 `.xlsx`；Excel 是科研参数查询的核心格式（UC-02）。

**影响**：
- [x] 立项报告（用户已改）+ `contracts/data-model.md` §5.2 格式矩阵
- [x] `任务分工建议.md` C 的交付物与进度 W4
- [ ] C：MinerU 表格解析适配 + fixtures（第 4 周）

**回滚**：若 MinerU 表格定位不稳定，降级为“整表一段文本 + 文件级定位”，并在 F-12 验收记录说明。

---

### DEC-20261028-18 全局搜索移出本期验收；知识库切换改为 F-13

- 日期：2026-10-28　决策者：A　状态：Accepted　契约版本：0.1.0
- 影响：A（FR-11）、B（不再认领全局搜索）、D（UI 开关）　通知：@B @C @D　确认：立项报告已改　关联：FR-11、FR-14、F-13、G-08

**决策**：① 立项报告删除全局搜索的本期验收项，FR-14 改为“可选/扩展需求”；② 原 F-14（多知识库切换）重编号为 **F-13**，原 F-13（全局搜索）不再存在；③ 分工与验收矩阵中 A 的验收项为 F-13（知识库切换），B 不再认领全局搜索；④ 契约保留 `SearchScope.global` 仅作扩展预留，传 `global` 返回 `SEARCH_INVALID_REQUEST`。

**理由**：目标章节与表现层均标【扩展】，且跨库聚合与“库间持久层不互通”冲突；保留最小预留避免二期大改。

**影响**：
- [x] `contracts/data-model.md` §5.3 `SearchScope`、`docs/acceptance-traceability.md`
- [x] `任务分工建议.md`：A 认领 F-13，B 不再含全局搜索
- [ ] 二期若要实现：新增 DEC 定义跨库分组结构与性能预算

**回滚**：立项报告若恢复全局搜索验收，需重新引入 `KbGroup` 与跨库索引方案。

---

### DEC-20261028-17 文档职责收敛与去冗余

- 日期：2026-10-28　决策者：A　状态：Accepted　契约版本：0.1.0
- 影响：全员　通知：@A @B @C @D　确认：用户明确要求　关联：AGENTS §1、任务分工建议

**决策**：① `任务分工建议.md` 只保留分工（所有权、共有机制、个人计划、进度），接口/数据结构/冲突规则移入 `contracts/`；② “事实源层级”只在 `AGENTS.md` 定义，其他文件不重复；③ 契约文档删除重复叙述、合并同类表格（时序压成要点、隐私与日志规则归入禁令）；④ `CHANGELOG` 只记版本与影响面，不复述字段。

**理由**：同一规则多处出现会漂移；读者按 AGENTS 的路由即可找到唯一位置。

**影响**：
- [x] 任务分工建议、contracts/README、CHANGELOG、architecture §7–§8、data-model §2.16/§8 已按此收敛
- [ ] 后续新增文档先问“是否已有归属”，避免平行事实源

**回滚**：不适用。

---

### DEC-20261028-16 协作模型：分支优先，worktree 仅用于单人并行

- 日期：2026-10-28　决策者：A　状态：Accepted　契约版本：—
- 影响：全员　通知：@A @B @C @D　确认：用户明确要求　关联：AGENTS §7

**决策**：多人在各自电脑上 clone 仓库、用各自分支开发，**不使用 worktree**（分支天然隔离，不会互相覆盖）。仅当**同一个人**用多个 Agent 并行开发多个功能时，才在同一机器上用 `git worktree` 隔离工作区。

**理由**：worktree 解决的是“同一工作区/同一 clone 的并发切换”，跨机器无此问题；增加 worktree 只会增加心智负担。

**影响**：
- [x] 删除任务分工与 AGENTS 中的“每人独立 worktree”要求
- [x] 文档改为“分支 + PR”模型

**回滚**：不适用。

---

### DEC-20261028-15 文档只保留最新结果，不保留修订痕迹

- 日期：2026-10-28　决策者：A　状态：Accepted　契约版本：—
- 影响：全员　通知：@A @B @C @D　确认：用户明确要求　关联：全部文档

**决策**：文档不写“v2 修订摘要”“附录：冲突审核表”“（新增）”“更新项”之类差异记录，只保留当前有效结论。差异、原因、迁移写在 `decisions.md` 与对话中。**本次做了一次性压缩**（历史条目正文精简、删除修订附录），此后严格追加、不再回改。

**理由**：差异记录占用篇幅且很快过期；读者要的是当前规则，追溯交给 git 与 DEC。

**影响**：
- [x] 删除 `任务分工建议.md` 的修订摘要与附录 A，去掉“（v2 新增）”等标记
- [x] `CHANGELOG`、`AGENTS`、`contracts/*` 同步

**回滚**：不适用。

---

### DEC-20261026-14 决策日志协议

- 日期：2026-10-26　决策者：A　状态：Accepted　契约版本：0.1.0
- 影响：全员　通知：@A @B @C @D　确认：随分工方案采纳

**决策**：追加式日志 + 异步确认 + 超时默认通过（MAJOR/安全/许可除外）+ 必须写“影响与迁移”。

**理由**：4 人 4 个 Agent 上下文互不可见；需要可检索、可 diff 的共享事实源。

**影响**：[x] AGENTS §4 与本文 §1 已对齐；[ ] PR 模板加 `DEC:` 字段。
**回滚**：降级为“仅第 1/4/6 类必须写”。

---

### DEC-20261026-13 BM25 中文分词用 `tantivy-jieba`

- 日期：2026-10-26　决策者：B　状态：Accepted　契约版本：0.1.0
- 影响：B（`index`）、C（分块）、A（许可）　通知：@A @C　确认：@A 2026-10-26

**决策**：`content` 用 `tantivy-jieba`；不可用时降级 `default` + bigram，并在 `SearchResult.warnings` 标 `tokenizer_fallback`。

**理由**：默认分词按空白切分，中文整段不进词表；降级保证离线/裁剪构建可用。

**影响**：[ ] B 注册 tokenizer；[ ] A 登记 `LICENSES/`；[ ] 分词器可用性冒烟。
**回滚**：切 bigram 需重建全文索引。

---

### DEC-20261026-12 统一命名 `KnowledgeBase`

- 日期：2026-10-26　决策者：A　状态：Accepted　契约版本：0.1.0
- 影响：A、B、D　通知：@B @C @D　确认：@D 2026-10-26　关联：DR-08

**决策**：统一用 `KnowledgeBase`，`KnowledgeBaseMeta` 不再出现。

**理由**：DR-08 是需求侧命名；避免生成类型出现两套近似名。

**影响**：[x] 文档与契约已统一；[ ] Phase-1 `crates/contracts` 不保留旧名。
**回滚**：无。

---

### DEC-20261026-11 F-14/15/16 验收条目缺失（已关闭）

- 日期：2026-10-26　决策者：A　状态：**Superseded(by DEC-20261028-18)**　契约版本：—
- 影响：A、B、D　通知：@A @B @D

**决策（当时）**：先按 FR 描述验收，文档 owner 回填三条验收。
**后续**：立项报告已重排编号（F-14→F-13，全局搜索验收删除，FR-15/16 关联回 F-06/F-04），问题消失，本条关闭。

---

### DEC-20261026-10 全局搜索按【扩展】（已关闭）

- 日期：2026-10-26　决策者：A　状态：**Superseded(by DEC-20261028-18)**　契约版本：—
- 影响：B、D　通知：@B @D

**后续**：用户已改立项报告，删除本期验收并降 FR-14 为可选；新决策见 DEC-20261028-18。

---

### DEC-20261026-09 `chunk` 表内含 `content_hash`

- 日期：2026-10-26　决策者：A　状态：Accepted　契约版本：0.1.0
- 影响：A（migrations）、C（同步）、B（增量）　通知：@C @B　确认：@C 2026-10-26　关联：立项报告 2.4

**决策**：`file_hash` 独立表（文件级），`chunk` 表内含 `content` 与 `content_hash`（块级），不建 `chunk_hash` 表。

**理由**：与立项报告一致；块内容与哈希同表可单事务替换。

**影响**：[x] 数据模型已定义；[ ] A 写 v1 迁移；[ ] C 按 `chunk.content_hash` 比对。
**回滚**：需要时加只读视图，不建表。

---

### DEC-20261026-08 默认 Hybrid(RRF)

- 日期：2026-10-26　决策者：B　状态：Accepted　契约版本：0.1.0
- 影响：B、D、A　通知：@A @D　确认：@A 2026-10-26

**决策**：默认 `hybrid{bm25:0.5, vector:0.5, rrf_k:60}`，可切 `bm25_only`/`vector_only`，设置可覆盖。

**理由**：立项报告 2.2 写“向量检索”，但 2.4 与架构图为混合检索；混合是核心差异点，单路用开关满足。

**影响**：[x] 契约 `HybridSpec`；[ ] D 设置默认值；[ ] B 三档基准。
**回滚**：改设置默认值即可。

---

### DEC-20261026-07 设置分层

- 日期：2026-10-26　决策者：A　状态：Accepted　契约版本：0.1.0
- 影响：A、D、B/C　通知：@D @B @C　确认：@D 2026-10-26

**决策**：`AppSettings` 存 `app.sqlite3`（存储地址、监听间隔、检索默认、显示、LLM、历史上限）；`KbSettings` 存 `kb.sqlite3`（分块、嵌入、解析模式、检索覆盖）；高级项变更返回 `requires_rebuild`。

**理由**：符合“库间持久层不互通”；`storage_root` 属于容器级配置。

**影响**：[x] 契约已拆；[ ] A 建 app 库表；[ ] D 设置页分区。
**回滚**：把 `storage_root` 移入库级需迁移（不推荐）。

---

### DEC-20261026-06 Qdrant 进程与集合

- 日期：2026-10-26　决策者：B　状态：Accepted　契约版本：0.1.0
- 影响：B、A、C　通知：@A @C　确认：@A 2026-10-26

**决策**：单 Qdrant 进程（127.0.0.1 随机端口），每库一个 collection `kb_<kb_id>`，导出用 collection 快照；`index` 管进程，A 管安装集成与端口冲突探测。

**理由**：内存可控（P-05），库隔离落在 collection 层，快照可随包迁移。

**影响**：[ ] B 进程启停/健康/快照；[ ] A 安装包集成；[ ] C 写入带 `kb_id`。
**回滚**：换 LanceDB 需实现新 `IndexService` 并重建索引。

---

### DEC-20261026-05 高级配置变更需人工确认重建

- 日期：2026-10-26　决策者：A　状态：Accepted　契约版本：0.1.0
- 影响：A、C、B、D　通知：@B @C @D　确认：@C @D 2026-10-26　关联：立项报告 2.2

**决策**：`settings_update_kb` 检测重建类字段变更时返回 `requires_rebuild=true` + `RebuildPlan`，不自动执行，并发 `kb://rebuild-required`；用户确认后 `kb_rebuild`（A 编排，C 重解析/嵌入，B 重建索引），`rebuild_state` 支持续跑。

**理由**：重构耗时长，必须显式确认与可见进度；编排归 A 避免跨层调用。

**影响**：[x] 契约与事件；[ ] D 确认弹窗与进度页；[ ] C/B 分批与续跑。
**回滚**：改为保存即重建只需跳过确认，保留 `rebuild_state`。

---

### DEC-20261026-04 监听用 Rust `notify`

- 日期：2026-10-26　决策者：C　状态：Accepted　契约版本：0.1.0
- 影响：C、A　通知：@A　确认：@A 2026-10-26　关联：立项报告 2.4、3.9

**决策**：`crates/sync` 用 `notify`（watchfiles 的 Rust 内核）实现主动/被动监听；sidecar 只做解析。

**理由**：立项报告称“只有解析依赖 Python”；监听独立于解析进程，解析崩溃不丢监听。

**影响**：[x] `SyncEvent` 由 Rust 生成；[ ] C 去抖 500ms 与忽略规则；[ ] A 登记 `notify`。
**回滚**：若必须用 watchfiles，watcher 作为第二进程并新增协议方法。

---

### DEC-20261026-03 Python 解析走 sidecar

- 日期：2026-10-26　决策者：C　状态：Accepted　契约版本：0.1.0
- 影响：C、A　通知：@A @B　确认：@A 2026-10-26　关联：立项报告 二章、3.3

**决策**：对外只暴露 Rust trait `DocumentParser`；实现为 out-of-process sidecar（NDJSON JSON-RPC）；PyO3 仅作性能优化备选，需新 DEC。

**理由**：解析器最易崩溃，需要故障隔离；依赖/许可隔离；独立升级 MinerU；不污染主进程内存。

**影响**：[x] sidecar 协议 v1.0；[ ] A 进程启停/重启/回收；[ ] C `SidecarParser` + native 解析器。
**回滚**：切 PyO3 只换 `DocumentParser` 实现，契约不变。

---

### DEC-20261026-02 进程形态：Tauri 单进程 + sidecar

- 日期：2026-10-26　决策者：A　状态：Accepted　契约版本：0.1.0
- 影响：全员　通知：@B @C @D　确认：@B @C @D 2026-10-26　关联：立项报告 一、系统概述

**决策**：“桌面客户端”= WebView；“本地服务进程”= 同一 Tauri 进程内的 Rust 应用服务层 + Python 解析 sidecar + Qdrant 子进程。不引入常驻 HTTP 服务，前端只经 Tauri IPC。

**理由**：避免无鉴权本地端口；安装包与资源可控（NFR-10、P-05）。

**影响**：[x] commands/events 即 RPC 面；[ ] A 最小化 capabilities；[ ] 全员不新增本地 HTTP 端口。
**回滚**：未来多客户端场景再引入本地服务层，commands 契约可平移。

---

### DEC-20261026-01 事实源层级与契约冻结顺序

- 日期：2026-10-26　决策者：A　状态：Accepted　契约版本：0.1.0
- 影响：全员　通知：@A @B @C @D　确认：随分工方案采纳

**决策**：`立项报告 > contracts/ > decisions.md > 任务分工建议 > 模块 README`；契约变更顺序 `decisions → contracts + CHANGELOG → crates/contracts → 生成 TS → 实现 → tests`。

**理由**：需求是目的、契约是手段；先决策后契约避免“契约记录既成事实”。

**影响**：[x] AGENTS §1 为唯一权威定义处；其余文档只引用。
**回滚**：不适用。

---

## 5. 待决问题

| 编号 | 问题 | 建议 | 截止 |
|---|---|---|---|
| OQ-01 | 历史存储上限默认值（条数/字节） | 500 条 / 50MB，可用户改 | 第 2 周 |
| OQ-02 | 删除文件是否进 24h 回收站 | 直接删 | 第 3 周 |
| OQ-03 | 移动端（C-03）是否只保留“可构建”检查 | 是，立项报告标【扩展】 | 第 5 周 |
| OQ-04 | 图片 OCR 注解是否预留接口 | 已用 `image` 块类型预留，本期不实现 | 已定 |
