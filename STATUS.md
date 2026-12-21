# STATUS — 项目进度与交接

> **用途**：新会话/新成员的第一站，回答“现在做到哪、下一步做什么、卡在哪”。只写**当前状态**，不写历史与理由。
> **状态**：`未开始` / `进行中` / `待审核` / `完成` / `阻塞`。
> **写法**：只列未完成与进行中；完成项直接删除（记录留在 git、PR、`decisions.md`）；任务用可执行短语，不转载契约细节或评审编号。

## 1. 当前状态

| 项 | 值 |
|---|---|
| 阶段 | **Phase-1 / W3：总结、测试与自动同步** |
| 契约版本 | `0.1.5` 已冻结（2026-12-20，密钥只读端口 `SecretProvider` + `settings_set_llm_secret` 语义，DEC-20261220-49） |
| 分支 | `ybr`（开发分支；`master` 稳定） |
| 当前里程碑 | W3：LLM 总结/测试模式、历史服务、自动监听与引用跳转 |
| 本地启动 | 普通模式用 `powershell -ExecutionPolicy Bypass -File scripts/run-desktop.ps1`；约定见 [`AGENTS.md`](AGENTS.md) §11，执行要点见 §6 |
| 更新日期 | 2026-12-21 |

W2（BM25+向量+RRF 混合检索、手动增量同步、文件系统命令、多标签/预览/跳转）已完成并收尾：0.1.3 落地 `FileNode.is_dir`、`sync_task` 持久化、`kb::ingest` 目录节点与空任务终态修复；混合检索实测 `degraded=false`（`bm25_candidates=1`、`vector_candidates=2`）。**2026-12-19 验收修复（0.1.4）**：知识依据页目录树、默认混合检索请求、知识库页手动更新/刷新反馈、内置文本查看器按命中行高亮（不依赖管理员或系统默认应用）；`fs_read_text` 新增。**2026-12-19 浏览器操作补齐（DEC-20261219-43）**：文件夹行图标（导入文件/文件夹、删除、打开位置、刷新该文件夹）、拖拽移动、顶部“刷新”合并对账/打开知识库位置/导入；文件预览增加删除/打开位置/手动更新；引入 Tauri dialog 插件（仅 `dialog:allow-open`）；Windows 系统应用打开/定位改为进程内 `ShellExecuteW`（`windows-sys`；`open` 仅非 Windows），普通模式需以 Medium 完整性启动（见 [`AGENTS.md`](AGENTS.md) §11）；窗口 `dragDropEnabled=false` 让目录树 HTML5 拖拽在管理员模式也可用；拖到文件=同级目录、拖到页面空白/边缘=根目录。

**W3-B 已完成（2026-12-19）**：B1/B3 `LlmGateway` + 真实总结（DeepSeek 实测）；B2 历史服务 + `history_list/delete/clear/get` 四命令；B4 提示词包收尾与单测；B5 真实多语种语义嵌入（`distiluse-base-multilingual-cased-v2-int8`）+ WordPiece 分词 + 旧库自动重建索引。运行前置：`scripts/fetch-embedding-model.ps1` + `ORT_DYLIB_PATH`（见 §5/§6）。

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
| W3-A1 | `kb_merge` 初版（复制/移动 + merge journal） | 完成 | `merge.rs`：`copy`/`move`、冲突 `skip`/`overwrite`/`rename`、`merge_op`+`merge_journal` 写入目标库、失败/取消逆序回滚；`kb_merge` 命令已注册；测试 3 个（重命名冲突、move 删源、失败回滚）；DEC-20261220-48 |
| W3-A2 | `set_llm_secret` + 密钥存储后端 | 完成 | `keyring` 3.6 系统凭据库（DEC-20261220-47）+ `MemorySecretStore` 测试注入；空串清除、只回写 `has_key`、不落 JSON/日志/事件；`settings_set_llm_secret` 已注册；`SecretProvider` 只读端口（DEC-20261220-49） |
| W3-A3 | 导出接入索引快照（B 提供 snapshot 后） | 阻塞 | 等 B 实现 `IndexService::snapshot/restore`（`crates/index/src/service.rs` 仍是 `not_implemented("index snapshot (W4)")` 占位）；B 交付后 A 在 `archive.rs` 打包 `kb/index/**` 并恢复索引 |

### B — 检索与 AI

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W3-B1 | `LlmGateway` 真实调用 + `llm_probe` | 完成 | 配置可用时完成补全/探活；超时/重试/错误码按契约；DEC-20261219-47；0.1.5 起经外壳适配 `SecretProvider` 从系统凭据库实时取密钥、配置读 `AppSettings.llm`（DEC-20261220-50） |
| W3-B2 | `HistoryService` 实现 + `history_*` 命令 | 完成 | 历史落库/分页/删除/clear/get/裁剪可用；快照 `alive` 读取时按块表复算；检索经 `HistoryRecorder` 端口写历史（DEC-20261219-49） |
| W3-B3 | `search_summary` 接真实 LLM 与引用校验 | 完成 | 有配置时真实 DeepSeek 输出总结 + `[n]` 引用（`citations`/`usage`/`model`）；越界/失败降级；无配置保持契约降级 |
| W3-B4 | `search_test` 提示词包收尾 | 完成 | 预算截断（字符边界安全）、`truncated`、`hit_refs` 对齐、模式校验通过；单测覆盖见 `crates/search/src/prompt.rs` |
| W3-B5 | 接入真实多语种语义嵌入模型并重建索引 | 完成 | `distiluse-base-multilingual-cased-v2-int8`（768 维，Apache-2.0，135 MB 不入库）+ 纯 Rust WordPiece；生产装配不回退 Hashing；已删 `expand` 小词表；`rebuild_vectors` 自动重建旧库；DEC-20261219-48 |

### C — 数据管线与同步

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W3-C1 | `notify` 监听器 + `SyncService::start/stop` | 完成 | `crates/sync/src/watcher.rs`：`notify::recommended_watcher` 递归监听 `<root>/files`，500ms 去抖合并，周期兜底 tick（`interval_secs`）；`start` 幂等挂 watcher、`stop` 幂等 abort（已入队/运行中任务继续到完成）、`set_interval` 重排 watcher；`active_sync=false` 丢弃 passive/跳过 tick；desktop `kb_open/kb_switch/kb_close/kb_delete` 接线；DEC-20261221-51（notify 8.2.0→8.2.2，CC0-1.0，LICENSES 已登记） |
| W3-C2 | 自动同步四类事件（create/modify/delete/move） | 完成 | watcher 原始事件 → create/modify/delete/move（rename From/To 配对；目录递归 create/delete/move；纯目录 Modify 忽略；临时文件忽略）→ passive 进同一队列/执行器（`trigger=watch`）；重复事件幂等（hash 未变 no-op、不调 parser）；失败文件由后续事件/周期 All/手动 All 自动重试；测试：真实 watcher 集成（文件/目录四类）、失败恢复、幂等 |
| W3-C3 | 解析缓存与同步进度收尾 | 完成 | 进度帧 `scanning → indexing → done`（终态强制，空任务 `0/0`），收尾顺序改为 `record_finish` 先于 `done` 帧；`SidecarParser` 缓存命中不启 sidecar（A→B→A 测试 sidecar_calls 不增、仍重新分块）；`index_write_with_retry` 保留；`sync_task` 落库 |

### D — 前端

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W3-D1 | 总结/测试模式 UI | 完成 | tab 三态（mode/summary/prompt）；`useSearch` 按模式分发三命令；`SummaryAnswer`（answer+引用列表+降级提示）、`PromptPackageView`（复制 `rendered_prompt`）；单测覆盖 tab-store/`parseAnswerSegments` |
| W3-D2 | 引用跳转 | 完成 | `[n]` 经 `parseAnswerSegments` 切为可点击引用，点击走 `fs_read_text` 内置查看器定位；`PATH_NOT_FOUND` 提示“原文件已变更” |
| W3-D3 | 设置面板（LLM 配置/密钥） | 完成 | `SettingsPage` 落地 LLM 分组；配置校验（timeout>0、启用时 base_url/model 非空）；密钥只写不回显（写后 `settings_get_app` 刷新 `has_key`）；`llm_probe` 探活入口 |

### 跨角色

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W3-X1 | `0.1.5` 契约增量（LLM/History/密钥相关） | 完成 | 0.1.5 已冻结：§3.2 新增 `SecretProvider` 只读端口 + `settings_set_llm_secret` 语义（DEC-20261220-49）；`version.rs`/CHANGELOG/TS `version.ts` 同步；History 相关无缺口（B 可直接用现有 trait/命令） |
| W3-X2 | GitHub 分支保护勾选 `onnx` required check | 阻塞 | 需要仓库管理员在 GitHub 分支保护里勾选（代码侧 CI 作业已存在）；Agent 无仓库设置权限 |

**W3 联调顺序**：B1/B2 → B3 → D1/D2；B5 独立并行（先 DEC/许可）；C1/C2 独立并行；A2 → D3；A1/A3 在 B2/B1 稳定后接入。

## 4. 后续里程碑任务提纲

| 周 | A | B | C | D |
|---|---|---|---|---|
| W4 | 融合完善；重构编排；许可证清单 | 图片向量索引；过滤条件 | PDF/docx/html/xlsx/csv/图片解析 | 历史 UI；设置导入导出组件；浏览器联调 |
| W5 | CI/打包；Qdrant 安装集成 | 检索性能；并发；降级 | 同步幂等；解析失败恢复 | E2E；兼容冒烟；性能指标 |
| W6 | 安装包；导出包；交付文档 | 性能报告；检索验收 | 格式矩阵；同步验收 | 验收脚本；演示；缺陷收敛 |

## 5. 阻塞与待决

> 已实现或已形成约定的运行事项统一见 [`AGENTS.md`](AGENTS.md) §11，执行要点摘要见 §6。

- **语义模型分发（W3 运行前置）**：W3-B5 起桌面端启动必须提供真实语义模型与 ORT 动态库（不再回退 Hashing）：先运行 `scripts/fetch-embedding-model.ps1`（或设 `PKE_EMBED_MODEL_DIR`）并设 `ORT_DYLIB_PATH`；模型 135 MB 不入库，W5 打包需随安装包分发或保留脚本。CI 的 `onnx` 作业只跑占位推理，真实语义模型测试在缺少 `PKE_EMBED_MODEL_DIR` 时 `[skip]`。
- **W3-A1/A2 已完成**：融合初版与系统凭据库密钥；`W3-A3` 等 B 的索引快照实现，`W3-X2` 等管理员勾选 required check（见 §3 状态）。
- **W3-C 自动监听交接（待 A 确认 DEC-20261221-51）**：`crates/sync` 新增 `notify 8.2.0`（lock 8.2.2，CC0-1.0，LICENSES 已登记 + 传递依赖说明）；`apps/desktop/src-tauri/src/commands/kb.rs` 已接 `sync.start/stop`（open/switch 起、close/delete 停；start 失败仅记日志不影响打开）并给 desktop 加 `tracing` 依赖；`AppSettings.watch.active_sync=false` 语义为“watcher 仍挂但不自动处理 passive 事件/跳过周期 tick”。待 A 确认依赖与接线（如需挪进 kb::service 可后续重构）。
- **W3 sync 测试修复（已完成，2026-12-21）**：`crates/sync/tests/sync_service.rs` 目录优先断言过时已改（根子节点顺序 `["notes","b.txt"]`）；并修复 `worker.rs` 并发下 Tantivy `commit` 瞬时失败的竞态——`index_write_with_retry` 对 retryable 的 `INDEX_UNAVAILABLE` 重试 3 次（50ms 退避），`cargo test --workspace` 全绿。
- **sidecar round-trip 本机失败**：Windows 长临时路径下 `cargo test -p perknow-pipeline --test sidecar_roundtrip` 仍失败（2026-12-19 复测：`parse failed: INTERNAL: sidecar 内部异常`；sidecar 直接调用同参数可成功）；CI Linux 该集成测试为必过项。需 C 复现并判断是缩短临时路径还是调整 sidecar 参数/工作目录传递；修复前本机以 CI 结果为准。
- **`LlmProvider` 字面值不一致（待 A 确认）**：`crates/contracts/llm.rs` 的 `LlmProvider::OpenAiCompat` 经 `serde(rename_all="snake_case")` 序列化为 `open_ai_compat`（TS 生成类型同），但 `crates/settings/secrets.rs::validate_provider` 与 `crates/llm::provider_slug` 用 `openai_compat`（契约文档 §3.2 亦写 `openai_compat`）。D3 前端已在 `apps/ui/src/features/settings/llm-provider.ts` 做映射（`open_ai_compat`→`openai_compat`）绕过；请 A 统一为同一侧（改枚举变体名或 `validate_provider`/`provider_slug`），否则 `settings_update_app`（cfg.provider）与 `settings_set_llm_secret`（密钥键）会落到不同 provider，导致密钥取不到。

## 6. 交接约定

**接手执行要点**（完整约定见 [`AGENTS.md`](AGENTS.md) §11）：

- 普通模式启动用 `powershell -ExecutionPolicy Bypass -File scripts/run-desktop.ps1`；不要直接 `cargo run`（仓库低完整性标签使进程为 Low IL，AppData 与 `ShellExecuteW` 会被拒）。
- 完整混合检索需确认 `<app_data>/qdrant/bin/qdrant(.exe)` 存在；缺失时自动 BM25-only 属预期降级。
- 语义嵌入模型：首次运行前执行 `scripts/fetch-embedding-model.ps1`（默认 `<app_data>/models/distiluse-base-multilingual-cased-v2/`；或设 `PKE_EMBED_MODEL_DIR`），并提供 `ORT_DYLIB_PATH`；模型/运行库缺失会直接启动失败（不回退占位）。旧库首次检索自动重建向量索引。
- LLM：`AppSettings.llm.enabled=true` 时用设置配置 + 系统凭据库密钥（`settings_set_llm_secret`，Rust 侧经 `SecretProvider` 注入网关）；默认 `enabled=false` 时开发兜底读环境变量 `PKE_LLM_*`（本机 `E:/dev/llm.env`，不入库）。
- W2 导出包不含索引快照（W3-A3 阻塞等 B 快照）；新依赖按 BAN-20 先 DEC + `LICENSES/`。

**新会话阅读顺序**：`AGENTS.md` §1 → 本文件 → `decisions.md` §3 索引 → 与任务相关的契约/代码。

**更新规则**：

1. 同一阶段内保留 完成 状态（便于对照进度）；阶段收尾时把本阶段完成项汇总后删除，替换为下一阶段任务，保证同一阶段看板分工一致。
2. 每条任务一行，写“做什么 + 完成判据”，不转载契约或评审编号。
3. 影响他人的取舍写 `decisions.md`，本文件只留一句“见 DEC-xxx”。
4. 阻塞写清“缺什么、谁解、下一步”；新增根文件/目录同步更新 `docs/project-structure.md`（`AGENTS.md` §4.3）。
