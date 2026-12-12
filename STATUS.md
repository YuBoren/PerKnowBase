# STATUS — 项目进度与交接

> **用途**：新会话/新成员的第一站，回答“现在做到哪、下一步做什么、卡在哪”。只写**当前状态**，不写历史与理由。
> **状态**：`未开始` / `进行中` / `待审核` / `完成` / `阻塞`。
> **写法**：列出未开始/进行中/待审核/**完成**；同一阶段内保留“完成”以便对照，**阶段收尾时**按角色汇总完成项、从这里删除并换成下一阶段任务（历史留在 git、PR、`decisions.md`）；任务用可执行短语，不转载契约细节或评审编号。

## 1. 当前状态

| 项 | 值 |
|---|---|
| 阶段 | **Phase-1 / W1：文本 MVP** |
| 契约版本 | `0.1.1` 已冻结（2026-12-06；`0.1.0` 基线 + 方法语义）。后续变更走 `0.1.2`，流程见 `contracts/README.md` §2/§3 |
| 分支 | `ybr`（开发分支；`master` 稳定） |
| 当前里程碑 | W1：打通“建库 → 解析 → 索引 → 极简检索 → UI 展示” |
| 更新日期 | 2026-12-11（W1-C3 补 ort） |

Phase-0（契约冻结 + 工程骨架）已完成，签收记录见 [`docs/contract-review-0.1.0.md`](docs/contract-review-0.1.0.md)、[`contracts/CHANGELOG.md`](contracts/CHANGELOG.md) 与 `DEC-20261205-29`；本文件不再重复列已完成项。

## 2. Phase-1 里程碑

| 周 | 目标 | 出口判据 |
|---|---|---|
| **W1** | 文本 MVP | 从文件夹建库（txt/md/ipynb）；BM25 极简检索返回文件+行号；UI 可建库/开库/搜索 |
| W2 | 极简模式闭环 | 混合检索（BM25+向量+RRF）；手动增量同步；多标签与行号跳转 |
| W3 | 总结/测试 + 自动同步 | LLM 总结带引用跳转；测试模式输出提示词；监听触发四类变更 |
| W4 | 多格式 + 图片 | PDF/docx/html/xlsx/csv/图片可解析检索；历史 UI；设置导入导出 |
| W5 | 质量收敛 | CI/打包/Qdrant 集成；性能与并发达标；E2E 与兼容冒烟 |
| W6 | 验收交付 | 安装包、导出包、性能报告、格式矩阵、验收脚本 |

> 周次与人员职责见 [`任务分工建议.md`](任务分工建议.md) §四；目录与 crate 见 [`docs/project-structure.md`](docs/project-structure.md)。

## 3. W1 任务看板

### A — 平台与知识库

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W1-A1 | `app.sqlite3` 注册表 + `kb_list/kb_create/kb_open/kb_close` 命令贯通 | 完成 | 注册表 + 6 条 `kb_*` 命令 + 知识库管理页；CI 编译通过，单测覆盖“注册→重启后仍在→open 返回 KnowledgeBase” |
| W1-A2 | `crates/storage` 的 `MetadataRepo` 端口与迁移 runner | 完成 | 两条链（账本 + checksum）、`AppRepo`、`MetadataRepo` 的 kb_meta/file_*/chunk_*/tx；单测覆盖 file/chunk/hash 往返与 `kb_meta_incr_index_version`（sync/history/merge 属 W2/W3） |
| W1-A3 | `crates/settings` 应用级/库级设置读写 | 完成 | 默认值、patch 校验、app/kb 读写、导入导出、`requires_rebuild`；`set_llm_secret` 属 W3（本阶段不在范围） |
| W1-A4 | `KnowledgeBaseService::create` 编排 | 进行中 | 已落：后台复制 → 建库 → 注册 → `kb://op-done`（立即返回句柄）；解析/索引编排待 C/B 接入 |
| W1-A5 | Tauri 壳接线：错误映射、事件通道、`app_info` | 完成 | `services` 装配、13 条命令注册、`kb://changed`/`kb://op-done` 通道；CI 编译通过（事件订阅在 D 的 W1-D3） |

### B — 检索与索引

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W1-B1 | Qdrant 进程管理与 collection 生命周期 | 未开始 | 启动/端口回退/健康/关闭可跑；端口经 `runtime.json` |
| W1-B2 | Tantivy 索引骨架（建库/写入/删除/查询） | 未开始 | 空索引可建；`chunk.content` 可写入并召回 |
| W1-B3 | 最小检索：BM25 → `SearchResult` | 未开始 | 给定查询返回带 `rel_path/source_location` 的命中 |

### C — 数据管线与同步

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W1-C1 | sidecar 联调：txt/md/ipynb `parse_file` | 完成 | `python/parsers` native 模式（txt/md/json/code/ipynb）+ `crates/pipeline::SidecarParser`（spawn/initialize/health/cancel/shutdown、超时、重启、缓存命中）；集成测试 `crates/pipeline/tests/sidecar_roundtrip.rs`；Python 89 项单测 |
| W1-C2 | `Chunker`（确定性） | 完成 | `RecursiveChunker`：同输入同输出（`chunk_id` 除外）、块带 `source_location` 与 `heading_path`、代码块按行；单测覆盖 max_chars/重叠/确定性 |
| W1-C3 | `Embedder` 文本嵌入（ONNX） | 完成 | `ort` 已引入（DEC-20261211-34，load-dynamic）+`OnnxEmbedder`（`spawn_blocking` 批量推理、运行库探测、W1 占位模型 `hash-project-64-768-v1` → 768 维）；`HashingEmbedder` 保留为确定性占位；ONNX 用例在缺运行库时 skip（见 §5） |

### D — 前端

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W1-D1 | `app_info` 版本闸门 + 统一 `invoke` 封装（在现有 client 上接线） | 完成 | 启动经 `app/VersionGate` 比对 `contract_version`，不一致阻断；`lib/errors.toAppError` 统一错误规整；命令统一经 `lib/tauri-api` client |
| W1-D2 | 搜索工作区接极简检索结果（单标签） | 完成 | 查询提交 → `search_minimal`（BM25 单路）→ `components/SearchHitCard` 结果卡片 → `features/search/use-open-at` 走 `fs_open` 行/页跳转；结果按 tab 隔离 |
| W1-D3 | 状态栏与事件订阅接真实数据 | 完成 | `features/sync-status/use-sync-events` 订阅 `sync://progress`/`index://status` 写入 store，`StatusBar` 实时展示 |

### 跨角色

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W1-X1 | CI `python` 作业（sidecar 单测 + fixtures 自检） | 完成 | 作业已加入 `.github/workflows/ci.yml`（unittest + `check_fixtures.py`），CI 首跑通过 |
| W1-X2 | `0.1.2` 契约增量（遗留项，按需先 DEC/PR） | 进行中 | C 已提 `DEC-20261211-32`（端口签名/嵌入类型）与 `DEC-20261211-33`（sidecar options/cancel/标准错误码/format）；待 A/B 确认后改契约；不阻塞 W1 |

**W1 联调顺序**：A1/A2 → C1/C2 → B2/B3 → A4 → D2；B1 与 A1 并行；D1/D3 跟随 A5。

## 4. 后续里程碑任务提纲

| 周 | A | B | C | D |
|---|---|---|---|---|
| W2 | 导入导出骨架；错误模型完善 | 混合检索 + RRF；三模式编排 | 手动增量同步；解析缓存 | 多标签；结果预览；行号跳转 |
| W3 | 融合初版；设置面板（密钥加密） | PromptBuilder；LLM 网关；历史服务 | 自动监听；四类变更路由 | 总结/测试 UI；引用跳转 |
| W4 | 融合完善；重构编排；许可证清单 | 图片向量索引；过滤条件 | PDF/docx/html/xlsx/csv/图片解析 | 历史 UI；设置导入导出组件；浏览器联调 |
| W5 | CI/打包；Qdrant 安装集成 | 检索性能；并发；降级 | 同步幂等；解析失败恢复 | E2E；兼容冒烟；性能指标 |
| W6 | 安装包；导出包；交付文档 | 性能报告；检索验收 | 格式矩阵；同步验收 | 验收脚本；演示；缺陷收敛 |

## 5. 阻塞与待决

- **本机 Rust 编译受限**：沙箱阻止 `cargo → rustc` 的子进程；且 `rusqlite`(bundled) 在本机 MSVC 上因 `cl.exe` 的 D8050（无法执行 `c1.dll`）失败。结论：本机可跑 `rustfmt`、五个校验脚本、UI 的 `tsc/eslint`；Rust 编译与测试**以 CI 为准**（CI Ubuntu 无 MSVC 问题）。
- **E2E 未实跑**：本机无 Chromium；W5 前由 D 安装并跑通。
- **MetadataRepo 未实现方法**：`sync_task_*`、`history_*`、`journal_append`、`merge_op_put`、`rebuild_state_put` 在 W1 返回 `INTERNAL`，随 W2/W3 的调用方一起落地。
- **W1-A4 可接线（等 A）**：C 的 `SidecarParser`/`RecursiveChunker`/`HashingEmbedder|OnnxEmbedder` 已可用（`crates/pipeline` README 有装配示例）；A 可把 `create` 的“复制→建库→注册”接到解析/分块/嵌入，B 的 `IndexService` 落地后再接索引与 `partial_failed` 汇总。
- **A 侧其余缺口（非 W1）**：`locks/kb.lock` 文件锁（待 `fs` 的 flock 能力）、`exclude_globs`、`keep_export=true`、`set_llm_secret`（W3）。
- **契约缺口（0.1.2 候选）**：`FileNode` 缺 `is_dir`，`file_children` 暂按 `rel_path` 排序，见 `DEC-20261206-31`。
- **Phase-1 依赖许可**：`ort` 已按 DEC-20261211-34 引入（`LICENSES/` §1/§4 已登记）；qdrant-client / tantivy / notify / reqwest / zip / keyring / image 引入前仍按 BAN-20 写 DEC 并登记 `LICENSES/`；MinerU 保持独立进程 + JSON-RPC（AGPL 边界不变）。
- **ONNX 运行库未进 CI**：`ort` 走 `load-dynamic`（构建期不下载），CI 未提供 `onnxruntime` 动态库，因此 `crates/pipeline/tests/onnx_interim.rs` 会打印 skip；需 A 在 `ci.yml` 增加一步（下载 ONNX Runtime ≥1.17 并设 `ORT_DYLIB_PATH`），或在 W5 打包后由本地/安装包验证。
- **W2 语义模型待定**：W1 的 `hash-project-64-768-v1` 只是跑通推理通路的占位模型（非语义）；换 embeddinggemma-2-768（或更小模型）前需写 DEC（体积、许可、量化、分发），并按 BAN-20 更新 `LICENSES/`。
- **0.1.2 待确认**：`DEC-20261211-32`（Chunker kb_id / Embedder 产出向量）、`DEC-20261211-33`（sidecar options 映射 / cancel 参数名 / 标准错误码 / format 取值）为 C 提案；确认前契约文本保持 0.1.1，代码按提案实现并兼容旧名称。
- **本机 Rust 无法链接**：除沙箱阻止 `cargo→rustc` 外，`link.exe` 与 `rust-lld` 也被拒（os error 5）；W1 的 Rust 验证用 `rustc --emit=metadata` + `clippy-driver -D warnings`（lib 与 tests 均通过），**测试以 CI 为准**。
- **`0.1.2` 契约增量**：`0.1.0` 冻结时的遗留项已登记在 `DEC-20261205-29`（`0.1.1` 只做方法语义）；W1 内需要时先改契约再实现，不另行在 STATUS 展开。

## 6. 交接约定

**新会话阅读顺序**：`AGENTS.md` §1 → 本文件 → `decisions.md` §3 索引 → 与任务相关的契约/代码。

**更新规则**：

1. 同一阶段内保留 `完成` 状态（便于对照进度）；**阶段收尾时**把本阶段完成项汇总后删除，替换为下一阶段任务，保证同一阶段看板分工一致。
2. 每条任务一行，写“做什么 + 完成判据”，不转载契约或评审编号。
3. 影响他人的取舍写 `decisions.md`，本文件只留一句“见 DEC-xxx”。
4. 阻塞写清“缺什么、谁解、下一步”；新增根文件/目录同步更新 `docs/project-structure.md`（`AGENTS.md` §4.3）。
