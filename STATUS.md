# STATUS — 项目进度与交接

> **用途**：新会话/新成员的第一站，回答“现在做到哪、下一步做什么、卡在哪”。只写**当前状态**，不写历史与理由。
> **状态**：`未开始` / `进行中` / `待审核` / `完成` / `阻塞`。
> **写法**：只列未完成与进行中；完成项直接删除（记录留在 git、PR、`decisions.md`）；任务用可执行短语，不转载契约细节或评审编号。

## 1. 当前状态

| 项 | 值 |
|---|---|
| 阶段 | **Phase-1 / W1：文本 MVP** |
| 契约版本 | `0.1.1` 已冻结（2026-12-06；`0.1.0` 基线 + 方法语义）。后续变更走 `0.1.2`，流程见 `contracts/README.md` §2/§3 |
| 分支 | `ybr`（开发分支；`master` 稳定） |
| 当前里程碑 | W1：打通“建库 → 解析 → 索引 → 极简检索 → UI 展示” |
| 更新日期 | 2026-12-06 |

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
| W1-A1 | `app.sqlite3` 注册表 + `kb_list/kb_create/kb_open/kb_close` 命令贯通 | 未开始 | 新建库可注册、重启后可列出/打开；命令载荷键 `payload` |
| W1-A2 | `crates/storage` 的 `MetadataRepo` 端口与迁移 runner | 未开始 | app/kb 两条链可执行；含 `kb_meta_incr_index_version` |
| W1-A3 | `crates/settings` 应用级/库级设置读写 | 未开始 | 默认值可读、可改、可持久化 |
| W1-A4 | `KnowledgeBaseService::create` 编排 | 未开始 | 复制副本 → C 解析/嵌入 → B 索引 → 状态可查 |
| W1-A5 | Tauri 壳接线：错误映射、事件通道、`app_info` | 未开始 | 前端能收到 `AppError` 与进度事件 |

### B — 检索与索引

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W1-B1 | Qdrant 进程管理与 collection 生命周期 | 未开始 | 启动/端口回退/健康/关闭可跑；端口经 `runtime.json` |
| W1-B2 | Tantivy 索引骨架（建库/写入/删除/查询） | 未开始 | 空索引可建；`chunk.content` 可写入并召回 |
| W1-B3 | 最小检索：BM25 → `SearchResult` | 未开始 | 给定查询返回带 `rel_path/source_location` 的命中 |

### C — 数据管线与同步

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W1-C1 | sidecar 联调：txt/md/ipynb `parse_file` | 未开始 | 真实文件可解析为 `ParsedDocument`；失败有错误码 |
| W1-C2 | `Chunker`（确定性） | 未开始 | 同输入同输出；块带 `source_location` |
| W1-C3 | `Embedder` 文本嵌入（ONNX） | 未开始 | 可批量产出 `EmbeddingRecord`（允许先用小模型） |

### D — 前端

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W1-D1 | `app_info` 版本闸门 + 统一 `invoke` 封装（在现有 client 上接线） | 未开始 | 启动校验契约版本；命令统一经 `lib/tauri-api` |
| W1-D2 | 搜索工作区接极简检索结果（单标签） | 未开始 | 输入查询 → 结果卡片 → 行/页跳转（替换空壳） |
| W1-D3 | 状态栏与事件订阅接真实数据 | 未开始 | `sync://progress`、`index://status` 实时展示 |

### 跨角色

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W1-X1 | CI `python` 作业（sidecar 单测 + fixtures 自检） | 未开始 | 与现有五作业同为 required check |
| W1-X2 | `0.1.2` 契约增量（遗留项，按需先 DEC/PR） | 未开始 | 不阻塞 W1；见 `DEC-20261205-29` 与 `contracts/CHANGELOG.md` |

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

- **本机 cargo 限制**：`cargo clippy/test --workspace` 受 `libsqlite3-sys` 的 `cl.exe`/`c1.dll` 影响未跑通；CI 为最终闸门。W1 首次推送后确认 `rust`/`contracts`/`guards`/`ui`/`gen-diff` 全绿。
- **E2E 未实跑**：本机无 Chromium；W5 前由 D 安装并跑通。
- **CI 缺 python 作业**：W1-X1 补齐；在此之前 sidecar 单测与 fixtures 自检只能本地跑。
- **Phase-1 依赖许可**：qdrant-client / tantivy / ort / notify / reqwest / zip / keyring 等引入前，按 BAN-20 写 DEC 并登记 `LICENSES/`；MinerU 保持独立进程 + JSON-RPC（AGPL 边界不变）。
- **`0.1.2` 契约增量**：`0.1.0` 冻结时的遗留项已登记在 `DEC-20261205-29`（`0.1.1` 只做方法语义）；W1 内需要时先改契约再实现，不另行在 STATUS 展开。

## 6. 交接约定

**新会话阅读顺序**：`AGENTS.md` §1 → 本文件 → `decisions.md` §3 索引 → 与任务相关的契约/代码。

**更新规则**：

1. 只写未完成/进行中；完成的条目删除，不在此保留历史。
2. 每条任务一行，写“做什么 + 完成判据”，不转载契约或评审编号。
3. 影响他人的取舍写 `decisions.md`，本文件只留一句“见 DEC-xxx”。
4. 阻塞写清“缺什么、谁解、下一步”；新增根文件/目录同步更新 `docs/project-structure.md`（`AGENTS.md` §4.3）。
