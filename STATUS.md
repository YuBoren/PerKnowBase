# STATUS — 项目进度与交接

> **用途**：新会话/新成员的第一站，回答“现在做到哪、下一步做什么、卡在哪”。只写**当前状态**，不写历史与理由。
> **状态**：`未开始` / `进行中` / `待审核` / `完成` / `阻塞`。
> **写法**：只列未完成与进行中；完成项直接删除（记录留在 git、PR、`decisions.md`）；任务用可执行短语，不转载契约细节或评审编号。

## 1. 当前状态

| 项 | 值 |
|---|---|
| 阶段 | **Phase-1 / W2：极简模式闭环** |
| 契约版本 | `0.1.2` 已冻结（2026-12-12，W1 收尾）；下一增量走 `0.1.3`，流程见 `contracts/README.md` §2/§3 |
| 分支 | `dev-b`（B 当前开发分支；`master` 稳定） |
| 当前里程碑 | W2：混合检索（BM25+向量+RRF）、手动增量同步、多标签/预览/跳转 |
| 更新日期 | 2026-12-19 |

W1（建库 → 解析/分块 → BM25 → UI 极简检索）已完成：建库会自动解析 native 文本并建 BM25 索引；`search_minimal` 已由外壳接通。完成记录在 git、PR 与 `DEC-20261208-32`/`DEC-20261211-32`/`DEC-20261211-33`；本文件只列 W2 未完成项。

## 2. Phase-1 里程碑

| 周 | 目标 | 出口判据 |
|---|---|---|
| W1 | 文本 MVP（已完成） | 从文件夹建库（txt/md/ipynb）；BM25 极简检索返回文件+行号；UI 可建库/开库/搜索 |
| **W2** | 极简模式闭环 | 混合检索（BM25+向量+RRF）；手动增量同步；多标签与行号跳转 |
| W3 | 总结/测试 + 自动同步 | LLM 总结带引用跳转；测试模式输出提示词；监听触发四类变更 |
| W4 | 多格式 + 图片 | PDF/docx/html/xlsx/csv/图片可解析检索；历史 UI；设置导入导出 |
| W5 | 质量收敛 | CI/打包/Qdrant 集成；性能与并发达标；E2E 与兼容冒烟 |
| W6 | 验收交付 | 安装包、导出包、性能报告、格式矩阵、验收脚本 |

> 周次与人员职责见 [`任务分工建议.md`](任务分工建议.md) §四；目录与 crate 见 [`docs/project-structure.md`](docs/project-structure.md)。

## 3. W2 任务看板

### A — 平台与知识库

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W2-A1 | `kb_export` / `kb_import` 骨架（ZIP + manifest + 版本/校验和） | 完成 | `archive.rs`：导出当前打开库（WAL checkpoint + manifest + checksums），导入按 format→format_version→contract_version→schema_version→checksums→文件数 校验，成功后重写主键/注册/重建 BM25；单测 `export_then_import_roundtrip` 通过；索引快照留 W3（DEC-20261213-37） |
| W2-A2 | `kb_cancel_op` + 长任务进度/取消 | 完成 | 在途任务表（`kb_list.in_flight_op`）+ `kb://op-progress`（copying/indexing/extracting/packing）+ create/import/export 取消清理 + `kb_cancel_op` 注册；前端 `useKbOpProgress` 展示进度 |
| W2-A3 | 错误模型完善（`user_message_key`/`retryable` 全链路） | 完成 | `locales/zh-CN` 补齐 30 条 `error.*` 文案，`lib/errors.errorText()` 统一取文案，知识库页显示本地化提示 + `retryable` 时的“重试”按钮 |

### B — 检索与索引

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W2-B1 | Qdrant 进程 + collection/向量 upsert | 完成 | `IndexStore::with_qdrant` 建/校验 collection（HTTP REST，批 64 `wait=true`）；双写失败 → `INDEX_UNAVAILABLE`，入库标 `index_status=stale` |
| W2-B2 | Hybrid：BM25 + Vector + RRF | 完成 | 两路各 top50 → 加权 RRF(k) → 过滤/截断；单路失败降级并置 `degraded`；`retrieval` 统计正确 |
| W2-B3 | `search_summary` / `search_test` / `search_cancel` 命令 | 完成 | 三命令已注册；`search_test` 返回 `PromptPackage`；`search_summary` 无 LLM 网关时走契约降级（`degraded=true` + 拼接上下文 + `LLM_NOT_CONFIGURED`；W3 接 `LlmGateway`） |
| W2-B4 | `Embedder` 接入建库与检索 | 完成 | `kb::ingest` 接入 `Embedder`（有则建库写向量，无则 BM25-only）；查询用 `embed_query`；ONNX 不可用退回 `HashingEmbedder`，Qdrant 未装退回 BM25-only |

### C — 数据管线与同步

W2-C1/C2/C3 已完成：`sync_trigger/status/set_interval`、8 条 `fs_*` 命令（已注册）、`SyncEvent{active}` 驱动与四类事件增量执行（实现/测试见 `crates/fs/README.md`、`crates/sync/README.md`；跨模块取舍见 DEC-20261219-40）。本角色 W2 无未完成项；待协作项见“跨角色”与 §5。

### D — 前端

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W2-D1 | 多标签与搜索状态隔离完善 | 完成 | 每标签独立查询/结果/滚动位置；切换不串数据 |
| W2-D2 | 结果预览与行/页跳转完善 | 完成 | 高亮（字节→码元换算）、预览截断、`fs_open` 定位失败有提示（区分 `PATH_NOT_FOUND`） |
| W2-D3 | W2 错误/空态/加载态与 0.1.3 client 重生成 | 进行中 | 错误/空态/加载态已完善（`errorText` + `retryable` 重试）；0.1.3 client 重生成待 X2（A 落地 `is_dir`）后重跑 `scripts/gen-types` |

### 跨角色

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W2-X1 | CI 增加 sidecar/ONNX Runtime 实跑 | 完成 | 新增 `onnx` 作业（缓存并下载 ONNX Runtime 1.17.3，设 `ORT_DYLIB_PATH` 后跑 `onnx_interim`）；sidecar 集成测试随 `rust` 作业在 Linux 执行。**需在分支保护把 `onnx` 加为 required check** |
| W2-X2 | `0.1.3` 契约增量（`FileNode.is_dir` 等） | 阻塞 | C/D 已确认 `DEC-20261206-31`；待 A 改契约 0.1.3 + `0002_file_is_dir.sql` + 存储/排序，D 随后重跑 `scripts/gen-types` |
| W2-X3 | C 的 W2 交接项（DEC-20261219-40） | 阻塞 | A：storage 实现 `sync_task_create/update`（否则任务历史仅内存）；A：`kb::ingest` 建目录行/parent_id（或 create 后调度一次 sync）；D：`sync-status-store` 按 `phase==="done"` 判定空任务结束；A/D 确认 DEC-20261219-40 |

**W2 联调顺序**：B1/B4 → C1/C2 → A1/A2 → D1/D2；B2/B3 在 B1 后并行；X1 随首个 PR 落地。

## 4. 后续里程碑任务提纲

| 周 | A | B | C | D |
|---|---|---|---|---|
| W3 | 融合初版；设置面板（密钥加密） | PromptBuilder；LLM 网关；历史服务 | 自动监听；四类变更路由 | 总结/测试 UI；引用跳转 |
| W4 | 融合完善；重构编排；许可证清单 | 图片向量索引；过滤条件 | PDF/docx/html/xlsx/csv/图片解析 | 历史 UI；设置导入导出组件；浏览器联调 |
| W5 | CI/打包；Qdrant 安装集成 | 检索性能；并发；降级 | 同步幂等；解析失败恢复 | E2E；兼容冒烟；性能指标 |
| W6 | 安装包；导出包；交付文档 | 性能报告；检索验收 | 格式矩阵；同步验收 | 验收脚本；演示；缺陷收敛 |

## 5. 阻塞与待决

- **Qdrant 二进制/collection**：W2-B1 已落（手写 HTTP REST，无新增依赖）；二进制仍走 `<app_data>/qdrant/bin/qdrant(.exe)`（未安装时自动 BM25-only），安装/分发打包留 W5。
- **ONNX Runtime**：CI 已有 `onnx` 作业（下载/缓存 1.17.3 + `ORT_DYLIB_PATH` 实跑 `onnx_interim`）；本机无运行库时仍按“环境缺失”跳过，属预期。
- **本机 MSVC 已修复**：dev profile 已关闭第三方依赖的调试信息（`[profile.dev.package."*"] debug = 0`），`cargo run -p perknow-desktop` 直接编译不再触发 cl D8050；CI 仍为最终闸门。
- **AppData 不可写**：若执行环境限制写 `%APPDATA%`，debug 构建自动退回 `<cwd>/.tmp/appdata`；也可显式设 `PERKNOW_APP_DATA`。WebView2 数据目录固定在应用数据目录下，避免再落到 AppData。
- **前端加载方式**：`cargo run` 直接加载 `apps/ui/dist`（`tauri.conf.json` 不配 `devUrl`）；改前端后先 `pnpm --dir apps/ui build`。
- **sidecar round-trip 本机失败**：本机长临时路径下 `parse_file` 返回 `INTERNAL`（sidecar 直接调用同一参数可成功，疑似路径长度/权限）；CI Linux 需保持该集成测试为必过项。（2026-12-19 复测：本机仅 `cargo test -p perknow-pipeline --test sidecar_roundtrip` 的 2 条失败，workspace 其余测试全绿。）
- **E2E 未实跑**：本机无 Chromium；W5 前由 D 安装并跑通。
- **`0.1.3` 契约增量**：`FileNode.is_dir`、`file_children` 目录优先排序等，见 `DEC-20261206-31`（C/D 已确认，待 A 改契约 + `0002_file_is_dir.sql` + storage/排序，D 重跑 gen-types）；未完成前按 `rel_path` 稳定排序，目录节点用 `parse_status=skipped && ext=null` 判定（DEC-20261219-40 ②）。
- **`sync_task` 持久化待 A**：`crates/storage` 的 `MetadataRepo::sync_task_create/update` 仍是占位（返回 `INTERNAL`）；C 的 SyncService 已按契约调用并“尽力而为”忽略失败 → 同步任务历史目前只在内存（`sync_status`/`sync://progress`），`sync_task` 表为空；A 实现后自动落库（DEC-20261219-40 ⑦）。
- **目录节点补齐待 A 的 ingest**：W1 `kb::ingest` 给所有文件写 `parent_id=null`、不建目录行；C 的 `fs_refresh`/`sync_trigger`（All 或目录 Paths）会补目录行并修 parent_id 自愈。首次 refresh 前，只由嵌套文件隐含的目录不在根列表（`list_children` 只读）。请 A 在 `kb::ingest` 复用 `perknow_fs::tree::ensure_dir_node` 或 create 后调度一次 sync（DEC-20261219-40 ③）。
- **D 的 sync-status 空任务判定**：`sync-status-store.applySyncProgress` 只按 `total>0 && done>=total` 结束；空任务最终帧为 `phase=done,done=0,total=0` → 会卡在“同步中”。请 D 按 `phase==="done"` 判定（DEC-20261219-40 ⑧）。
- **导出包暂不含索引**：W2 骨架只打包 `kb.sqlite3` + `kb/files/**`（可选 cache），导入后重建 BM25；索引快照随 W3/W4 补（DEC-20261213-37）。
- **Phase-1 依赖许可**：notify / reqwest / zip / keyring / image 等引入前按 BAN-20 写 DEC 并登记 `LICENSES/`；MinerU 保持独立进程 + JSON-RPC（AGPL 边界不变）。

## 6. 交接约定

**新会话阅读顺序**：`AGENTS.md` §1 → 本文件 → `decisions.md` §3 索引 → 与任务相关的契约/代码。

**更新规则**：

1. 只写未完成/进行中；完成的条目删除，不在此保留历史。
2. 每条任务一行，写“做什么 + 完成判据”，不转载契约或评审编号。
3. 影响他人的取舍写 `decisions.md`，本文件只留一句“见 DEC-xxx”。
4. 阻塞写清“缺什么、谁解、下一步”；新增根文件/目录同步更新 `docs/project-structure.md`（`AGENTS.md` §4.3）。
