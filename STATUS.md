# STATUS — 项目进度与交接

> **用途**：新会话/新成员的第一站，回答“现在做到哪、下一步做什么、卡在哪”。只写**当前状态**，不写历史与理由。
> **状态**：`未开始` / `进行中` / `待审核` / `完成` / `阻塞`。
> **写法**：只列未完成与进行中；完成项直接删除（记录留在 git、PR、`decisions.md`）；任务用可执行短语，不转载契约细节或评审编号。

## 1. 当前状态

| 项 | 值 |
|---|---|
| 阶段 | **Phase-1 / W4：多格式、历史与设置** |
| 契约版本 | `0.1.5` 已冻结（2026-12-20，密钥只读端口 `SecretProvider`）；下一增量走 `0.1.6`，流程见 `contracts/README.md` §2/§3 |
| 分支 | `ybr`（开发分支；`master` 稳定） |
| 当前里程碑 | W4：多格式与图片、历史 UI、设置导入导出；索引快照接入与融合/重构完善 |
| 本地启动 | 普通模式用 `powershell -ExecutionPolicy Bypass -File scripts/run-desktop.ps1`；约定见 [`AGENTS.md`](AGENTS.md) §11，执行要点见 §6 |
| 更新日期 | 2026-12-21 |

W3（总结/测试 + 自动同步）已完成并收尾：A 完成 `kb_merge` 初版、keyring 系统凭据库密钥与 0.1.5 `SecretProvider`；B 完成 `LlmGateway`/`llm_probe`、`HistoryService` + `history_*`、真实引用总结与真实多语种语义嵌入（`distiluse-base-multilingual-cased-v2-int8` + WordPiece + 旧库 `rebuild_vectors`），并统一 `LlmProvider` 字面值为 `openai_compat`；C 完成 `notify` watcher、`start/stop`、四类被动事件去抖/周期兜底与缓存/进度收尾（DEC-20261221-51 Accepted）；D 完成三模式检索 UI、引用跳转与 LLM 设置面板。W3-A3（导出索引快照）因 B 的 `snapshot/restore` 尚未实现，顺延 W4-A1/W4-B1。

**W3 验收修复（2026-12-21）**：修复 LLM 设置保存返回 `INTERNAL`（`LlmCfg.timeout_ms` 等大整数 TS 类型改为 `number`，前端不再发送 `BigInt`）；设置页 `INTERNAL` 附加底层 message；保存配置、保存/清除系统凭据库密钥均已实测通过。

## 2. Phase-1 里程碑

| 周 | 目标 | 出口判据 |
|---|---|---|
| W1 | 文本 MVP（已完成） | 建库（txt/md/ipynb）、BM25 检索、UI 极简检索 |
| W2 | 极简模式闭环（已完成） | 混合检索（BM25+向量+RRF）、手动增量同步、多标签与行号跳转 |
| W3 | 总结/测试 + 自动同步（已完成） | LLM 总结带引用跳转；测试模式输出提示词；监听触发四类变更 |
| **W4** | 多格式 + 图片 | PDF/docx/html/xlsx/csv/图片可解析检索；历史 UI；设置导入导出 |
| W5 | 质量收敛 | CI/打包/Qdrant/ORT/模型分发；性能与并发达标；E2E 与兼容冒烟 |
| W6 | 验收交付 | 安装包、导出包、性能报告、格式矩阵、验收脚本 |

> 周次与人员职责见 [`任务分工建议.md`](任务分工建议.md) §四；目录与 crate 见 [`docs/project-structure.md`](docs/project-structure.md)。

## 3. W4 任务看板

### A — 平台与知识库

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W4-A1 | 导出/导入索引快照（承接 W3-A3） | 阻塞 | 等 W4-B1 的 `IndexService::snapshot/restore`；在 `archive.rs` 打包 `kb/index/**`、`manifest.index.tantivy=true`，导入可恢复/失败标记 stale |
| W4-A2 | `kb_merge` / `kb_rebuild` 编排完善 | 未开始 | 融合冲突/回滚边界补测；`RebuildPlan` 与重构编排贯通；先写 DEC（如需契约） |
| W4-A3 | 设置导入导出（不含密钥） | 未开始 | 应用设置导出/导入（schema 校验、密钥不随文件导出），设置面板组件由 D 接入 |

### B — 检索与 AI

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W4-B1 | `IndexService::snapshot/restore`（Tantivy+Qdrant 组合快照） | 未开始 | 先交付快照/恢复一致性、损坏/版本失败语义与测试；解除 W4-A1 阻塞（DEC-20261213-37/39） |
| W4-B2 | 图片向量索引与过滤条件 | 未开始 | 图片嵌入/索引元数据、`SearchFilters` 全链路与测试 |

### C — 数据管线与同步

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W4-C1 | 多格式解析：PDF/docx/html/xlsx/csv/图片 | 未开始 | sidecar/native 解析、错误映射、缓存与 fixtures 回归 |
| W4-C2 | 本机 sidecar round-trip 长路径失败 | 阻塞 | 见 §5；C 复现并修复，保持 CI Linux 必过 |

### D — 前端

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W4-D1 | 历史 UI | 未开始 | 列表/筛选/分页/删除/清空/get，快照 `alive` 跳转提示；接 W3 `history_*` 命令 |
| W4-D2 | 设置导入导出与通用/高级设置组件 | 未开始 | 设置导入导出交互、校验与错误提示；与 W4-A3 对接 |
| W4-D3 | 多格式/图片结果与浏览器联调 | 未开始 | 新文件类型展示、预览/降级提示、浏览器联调 |

### 跨角色

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W4-X1 | `0.1.6` 契约增量 | 未开始 | 先 DEC 再改契约/类型/生成物；按 W4 多格式/过滤/设置需求评估 |
| W4-X2 | GitHub 分支保护勾选 `onnx` required check | 阻塞 | 承接 W3-X2；需仓库管理员人工确认（代码侧 CI 作业已存在） |

**W4 联调顺序**：B1 → A1；A3 ↔ D2；C1 ↔ D3；B2 与 D1 独立并行。

## 4. 后续里程碑任务提纲

| 周 | A | B | C | D |
|---|---|---|---|---|
| W5 | CI/打包；Qdrant/ORT/模型分发集成 | 检索性能；并发；降级 | 同步幂等；解析失败恢复 | E2E；兼容冒烟；性能指标 |
| W6 | 安装包；导出包；交付文档 | 性能报告；检索验收 | 格式矩阵；同步验收 | 验收脚本；演示；缺陷收敛 |

## 5. 阻塞与待决

> 已实现或已形成约定的运行事项统一见 [`AGENTS.md`](AGENTS.md) §11，执行要点摘要见 §6。本节只保留真正未解决的阻塞。

- **索引快照依赖（W4-A1 等 W4-B1）**：`IndexService::snapshot/restore` 仍是占位（`crates/index/src/service.rs` 返回 `not_implemented("index snapshot (W4)")`）；B 先交付 Tantivy+Qdrant 组合快照/恢复与测试，A 再接 `kb_export`/`kb_import`（DEC-20261213-37/39）。在此之前导出继续不含索引快照。
- **sidecar round-trip 本机失败**：Windows 下 `cargo test -p perknow-pipeline --test sidecar_roundtrip` 仍失败（2026-12-21 复测：`parse failed: INTERNAL: sidecar 内部异常`；sidecar 直接调用同参数可成功）；CI Linux 该集成测试为必过项。需 C 复现并判断是缩短临时路径还是调整 sidecar 参数/工作目录传递；修复前本机以 CI 结果为准。
- **GitHub 分支保护勾选 `onnx` required check**：需仓库管理员在 GitHub 分支保护中手动确认；Agent 无仓库设置权限（W4-X2）。

## 6. 交接约定

**接手执行要点**（完整约定见 [`AGENTS.md`](AGENTS.md) §11）：

- 普通模式启动用 `powershell -ExecutionPolicy Bypass -File scripts/run-desktop.ps1`；不要直接 `cargo run`（仓库低完整性标签使进程为 Low IL，AppData 与 `ShellExecuteW` 会被拒）。
- 启动前确保语义模型与 ORT：首次运行执行 `powershell -ExecutionPolicy Bypass -File scripts/fetch-embedding-model.ps1`（默认落到 `<app_data>/models/distiluse-base-multilingual-cased-v2/`，也可设 `PKE_EMBED_MODEL_DIR`）；ORT 1.17.3 动态库由 `ORT_DYLIB_PATH`/`PERKNOW_ORT_DYLIB` 提供（`run-desktop.ps1` 会探测 `%LOCALAPPDATA%\PerKnowBase\onnxruntime.dll` 与仓库 `.tmp\ort-win`）。模型或运行库缺失会直接启动失败，不回退 Hashing。
- 完整混合检索需确认 `<app_data>/qdrant/bin/qdrant(.exe)` 存在；缺失时自动 BM25-only 属预期降级。旧库首次检索会按语义模型自动重建向量索引（`rebuild_vectors`，首次可能较慢）。
- LLM：设置页启用后使用 `AppSettings.llm` + 系统凭据库密钥（`settings_set_llm_secret`）；默认 `enabled=false` 可用开发兜底环境变量 `PKE_LLM_*`；无配置时总结模式降级为拼接上下文。
- W4 索引快照等 W4-B1（见 §5）；新依赖按 BAN-20 先 DEC + `LICENSES/`；模型与 ORT 的分发/打包归 W5。

**新会话阅读顺序**：`AGENTS.md` §1 → 本文件 → `decisions.md` §3 索引 → 与任务相关的契约/代码。

**更新规则**：

1. 同一阶段内保留 完成 状态（便于对照进度）；阶段收尾时把本阶段完成项汇总后删除，替换为下一阶段任务，保证同一阶段看板分工一致。
2. 每条任务一行，写“做什么 + 完成判据”，不转载契约或评审编号。
3. 影响他人的取舍写 `decisions.md`，本文件只留一句“见 DEC-xxx”。
4. 阻塞写清“缺什么、谁解、下一步”；新增根文件/目录同步更新 `docs/project-structure.md`（`AGENTS.md` §4.3）。
