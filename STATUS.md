# STATUS — 项目进度与交接

> **用途**：新会话/新成员的第一站，回答“现在做到哪、下一步做什么、卡在哪”。只写**当前状态**，不写历史与理由。
> **状态**：`未开始` / `进行中` / `待审核` / `完成` / `阻塞`。
> **写法**：只列未完成与进行中；完成项直接删除（记录留在 git、PR、`decisions.md`）；任务用可执行短语，不转载契约细节或评审编号。

## 1. 当前状态

| 项 | 值 |
|---|---|
| 阶段 | **Phase-1 / W3：总结、测试与自动同步** |
| 契约版本 | `0.1.4` 已冻结（2026-12-19，W2 验收修复：内置文本预览 `fs_read_text`）；下一增量走 `0.1.5`，流程见 `contracts/README.md` §2/§3 |
| 分支 | `ybr`（开发分支；`master` 稳定） |
| 当前里程碑 | W3：LLM 总结/测试模式、历史服务、自动监听与引用跳转 |
| 更新日期 | 2026-12-19 |

W2（BM25+向量+RRF 混合检索、手动增量同步、文件系统命令、多标签/预览/跳转）已完成并收尾：0.1.3 落地 `FileNode.is_dir`、`sync_task` 持久化、`kb::ingest` 目录节点与空任务终态修复；混合检索实测 `degraded=false`（`bm25_candidates=1`、`vector_candidates=2`）。**2026-12-19 验收修复（0.1.4）**：知识依据页目录树、默认混合检索请求、知识库页手动更新/刷新反馈、内置文本查看器按命中行高亮（不依赖管理员或系统默认应用）；`fs_read_text` 新增。**2026-12-19 浏览器操作补齐（DEC-20261219-43）**：文件夹行图标（导入文件/文件夹、删除、打开位置、刷新该文件夹）、拖拽移动、顶部“刷新”合并对账/打开知识库位置/导入；文件预览增加删除/打开位置/手动更新；引入 Tauri dialog 插件（仅 `dialog:allow-open`）；Windows 系统应用打开/定位改用 `open` crate（ShellExecute，无 cmd/explorer 子进程）并在查看器内反馈结果；窗口 `dragDropEnabled=false` 让目录树 HTML5 拖拽在管理员模式也可用；拖到文件=同级目录、拖到页面空白/边缘=根目录。

## 2. Phase-1 里程碑

| 周 | 目标 | 出口判据 |
|---|---|---|
| W1 | 文本 MVP（已完成） | 建库（txt/md/ipynb）、BM25 检索、UI 极简检索 |
| W2 | 极简模式闭环（已完成） | 混合检索（BM25+向量+RRF）、手动增量同步、多标签与行号跳转 |
| **W3** | 总结/测试 + 自动同步 | LLM 总结带引用跳转；测试模式输出提示词；监听触发四类变更 |
| W4 | 多格式 + 图片 | PDF/docx/html/xlsx/csv/图片可解析检索；历史 UI；设置导入导出 |
| W5 | 质量收敛 | CI/打包/Qdrant 集成；性能与并发达标；E2E 与兼容冒烟 |
| W6 | 验收交付 | 安装包、导出包、性能报告、格式矩阵、验收脚本 |

> 周次与人员职责见 [`任务分工建议.md`](任务分工建议.md) §四；目录与 crate 见 [`docs/project-structure.md`](docs/project-structure.md)。

## 3. W3 任务看板

### A — 平台与知识库

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W3-A1 | `kb_merge` 初版（复制/移动 + merge journal） | 未开始 | 两库可融合；失败可按 journal 回滚；先写 DEC |
| W3-A2 | `set_llm_secret` + 密钥存储后端 | 未开始 | 密钥走系统凭据库/加密存储；不落日志/事件；先写 DEC/许可 |
| W3-A3 | 导出接入索引快照（B 提供 snapshot 后） | 未开始 | 导出包含 `kb/index/**` 并可回导；`manifest.index.tantivy=true` |

### B — 检索与 AI

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W3-B1 | `LlmGateway` 真实调用 + `llm_probe` | 未开始 | 配置可用时完成补全/探活；超时/重试/错误码按契约；先写 DEC/许可 |
| W3-B2 | `HistoryService` 实现 + `history_*` 命令 | 未开始 | 历史落库/分页/删除/快照悬空语义可用；W2 的 history 占位替换 |
| W3-B3 | `search_summary` 接真实 LLM 与引用校验 | 未开始 | 有配置时输出总结 + `[n]` 引用；越界降级；无配置保持契约降级 |
| W3-B4 | `search_test` 提示词包收尾 | 未开始 | 预算截断、`truncated`、引用与模式校验通过 |

### C — 数据管线与同步

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W3-C1 | `notify` 监听器 + `SyncService::start/stop` | 未开始 | 自动发现变更并去抖；引入前写 DEC + 许可 |
| W3-C2 | 自动同步四类事件（create/modify/delete/move） | 未开始 | 被动事件走同一增量执行器；幂等/缓存复用/失败恢复 |
| W3-C3 | 解析缓存与同步进度收尾 | 未开始 | 命中缓存不重解析；`sync://progress` 阶段/终态正确 |

### D — 前端

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W3-D1 | 总结/测试模式 UI | 未开始 | 可切换 minimal/summary/test；渲染总结、降级提示、PromptPackage |
| W3-D2 | 引用跳转 | 未开始 | `[n]` 引用可点击定位；悬空快照有提示 |
| W3-D3 | 设置面板（LLM 配置/密钥） | 未开始 | 配置校验、密钥只写不回显、探活入口可用 |

### 跨角色

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W3-X1 | `0.1.4` 契约增量（LLM/History/密钥相关） | 未开始 | 先 DEC 再改契约/类型/生成物；不阻塞 W3 主线 |
| W3-X2 | GitHub 分支保护勾选 `onnx` required check | 未开始 | 人工在仓库设置确认；代码侧 CI 作业已存在 |

**W3 联调顺序**：B1/B2 → B3 → D1/D2；C1/C2 独立并行；A2 → D3；A1/A3 在 B2/B1 稳定后接入。

## 4. 后续里程碑任务提纲

| 周 | A | B | C | D |
|---|---|---|---|---|
| W4 | 融合完善；重构编排；许可证清单 | 图片向量索引；过滤条件 | PDF/docx/html/xlsx/csv/图片解析 | 历史 UI；设置导入导出组件；浏览器联调 |
| W5 | CI/打包；Qdrant 安装集成 | 检索性能；并发；降级 | 同步幂等；解析失败恢复 | E2E；兼容冒烟；性能指标 |
| W6 | 安装包；导出包；交付文档 | 性能报告；检索验收 | 格式矩阵；同步验收 | 验收脚本；演示；缺陷收敛 |

## 5. 阻塞与待决

- **Qdrant 二进制**：W2 已支持手写 HTTP REST 向量通道；仅当 `<app_data>/qdrant/bin/qdrant(.exe)` 存在时启用，否则自动 BM25-only。二进制不随仓库分发，安装/打包留 W5。
- **ONNX Runtime**：本机缺运行库时 `OnnxEmbedder` 自动退回 `HashingEmbedder`（仍可跑通真实向量通道）；CI 的 `onnx` 作业提供 1.17.3 实跑，GitHub 分支保护需人工勾选（W3-X2）。
- **本机 MSVC/AppData/低完整性/前端加载**：dev profile 关闭第三方调试信息解决 cl D8050。**仓库目录带 Low Mandatory Level**，直接 `cargo run` 的普通进程为 Low IL：AppData 不可写而退回 `<cwd>/.tmp/appdata`，`ShellExecuteW` 打开/定位被拒（os error 5），仅管理员可用；**普通模式验收请用 `powershell -ExecutionPolicy Bypass -File scripts/run-desktop.ps1`**（构建后复制 exe 到 `%LOCALAPPDATA%\PerKnowBase\PerKnowBase.exe` 以 Medium IL 启动，默认沿用 `.tmp\appdata` 数据）。`cargo run` 直接加载 `apps/ui/dist`（改前端后先 build），但仍受低完整性影响。
- **sidecar round-trip 本机失败**：长临时路径下 `parse_file` 返回 `INTERNAL`（sidecar 直接调用同参数可成功）；CI Linux 保持该集成测试为必过项。
- **真实语义检索模型未接入**：W2 当前 `EmbeddingGemma` 仅占位；本机无 ONNX Runtime 时用 `HashingEmbedder`（词面哈希），不是语义模型。已加 `search::expand` 词形/小型双语概念表兜底（doctors↔doctor、apple↔苹果），**不是通用语义理解**；W3 需接入真实多语种 embedding 模型并重建索引（见 DEC-20261219-44）。
- **E2E 未实跑**：本机无 Chromium；W5 前由 D 安装并跑通。
- **W3 新依赖许可**：`reqwest`（B 的 LLM 网关）、`notify`（C 的 watcher）、`keyring`/加密库（A/D 密钥）等引入前按 BAN-20 写 DEC 并登记 `LICENSES/`；MinerU 保持独立进程 + JSON-RPC（AGPL 边界不变）。
- **W2 导出包暂不含索引**：`kb_export` 仍只含 `kb.sqlite3` + `files/**`（+可选 cache），回导后重建 BM25；索引快照留 W3（DEC-20261213-37）。

## 6. 交接约定

**新会话阅读顺序**：`AGENTS.md` §1 → 本文件 → `decisions.md` §3 索引 → 与任务相关的契约/代码。

**更新规则**：

1. 只写未完成/进行中；完成的条目删除，不在此保留历史。
2. 每条任务一行，写“做什么 + 完成判据”，不转载契约或评审编号。
3. 影响他人的取舍写 `decisions.md`，本文件只留一句“见 DEC-xxx”。
4. 阻塞写清“缺什么、谁解、下一步”；新增根文件/目录同步更新 `docs/project-structure.md`（`AGENTS.md` §4.3）。
