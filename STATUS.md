# STATUS — 项目进度与交接

> **用途**：新会话/新成员的第一站，回答“现在做到哪、下一步做什么、卡在哪”。只写**当前状态**，不写历史与理由。
> **状态**：`未开始` / `进行中` / `待审核` / `完成` / `阻塞`。
> **写法**：只列未完成与进行中；完成项直接删除（记录留在 git、PR、`decisions.md`）；任务用可执行短语，不转载契约细节或评审编号。

## 1. 当前状态

| 项 | 值 |
|---|---|
| 阶段 | **Phase-1 / W4：多格式、历史与设置** |
| 契约版本 | `0.1.6` 已冻结（2026-12-21，W4 增量：图片向量化/过滤/索引快照）；下一增量走 `0.1.7`，流程见 `contracts/README.md` §2/§3 |
| 分支 | `ybr`（开发分支；`master` 稳定） |
| 当前里程碑 | W4：多格式与图片、历史 UI、设置导入导出；A 已接索引快照（W4-A1）、重建编排（W4-A2）、设置导入导出（W4-A3） |
| 本地启动 | 普通模式用 `powershell -ExecutionPolicy Bypass -File scripts/run-desktop.ps1`；约定见 [`AGENTS.md`](AGENTS.md) §11，执行要点见 §6 |
| 更新日期 | 2026-12-22 |

**2026-12-21 W4-B 已交付**：B 完成 `IndexService::snapshot/restore`（Tantivy + Qdrant 组合快照，`kb/index/{tantivy,qdrant.snapshot}`，DEC-20261221-52）与图片向量化 + `SearchFilters` 全链路（多语种 CLIP 512 维 `image` 命名向量、`image` 0.25、过滤下推/过采样，DEC-20261221-53）；真实模型 + Qdrant 的以文搜图与过滤集成测试、全工作区测试通过。W3（总结/测试 + 自动同步）已完成并收尾：A 完成 `kb_merge` 初版、keyring 系统凭据库密钥与 0.1.5 `SecretProvider`；B 完成 `LlmGateway`/`llm_probe`、`HistoryService` + `history_*`、真实引用总结与真实多语种语义嵌入（`distiluse-base-multilingual-cased-v2-int8` + WordPiece + 旧库 `rebuild_vectors`），并统一 `LlmProvider` 字面值为 `openai_compat`；C 完成 `notify` watcher、`start/stop`、四类被动事件去抖/周期兜底与缓存/进度收尾（DEC-20261221-51 Accepted）；D 完成三模式检索 UI、引用跳转与 LLM 设置面板。W3-A3（导出索引快照）因 B 的 `snapshot/restore` 尚未实现，顺延 W4-A1/W4-B1。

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
| W4-A1 | 导出/导入索引快照（承接 W3-A3） | 完成 | 导出调 `IndexService::snapshot` → 打包 `kb/index/**` + `manifest.index.tantivy=true`（快照失败降级为不含索引并带 `index_warning`）；导入 `restore(new_kb_id)` 成功则不重建，失败/无快照先标 `stale` 再整库重建；单测 `export_import_restores_index_snapshot`；DEC-20261221-54 |
| W4-A2 | `kb_merge` / `kb_rebuild` 编排完善 | 完成 | `kb_rebuild {kb_id}` 注册 + `rebuild_for_kb` 生成 `RebuildPlan` + `rebuild.rs` 整库重建（ClearCache→删旧索引项→reset→ingest→Verify，写/清 `rebuild_state`，对齐 `settings_snapshot`）；merge 补 `skip`/`overwrite` 与取消测试；DEC-20261221-55 |
| W4-A3 | 设置导入导出（不含密钥） | 完成 | `settings_export/import` 服务与命令（W1 起已有）：导出脱敏不含密钥、导入拒绝未知字段且 `has_key` 以现有状态为准、坏 JSON → `SETTINGS_INVALID`；补测 `export_import_roundtrip_never_carries_secret`；设置面板交互由 D（W4-D2）接入 |

### B — 检索与 AI

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W4-B1 | `IndexService::snapshot/restore`（Tantivy+Qdrant 组合快照） | 完成 | `out/{tantivy,qdrant.snapshot}`；流式下载/上传 + sha256/tar 校验；损坏/版本 → `INDEX_VERSION_MISMATCH`、缺快照 → `PATH_NOT_FOUND`；导入 rekey；测试见 `crates/index/tests/snapshot_it.rs`（DEC-20261221-52）；A 可接 W4-A1 |
| W4-B2 | 图片向量索引与过滤条件 | 完成 | 多语种 CLIP（文本塔 + ViT-B/32 视觉塔，512 维 `image` 命名向量）+ `ImageRef`/`Embedder` 图片方法；`SearchFilters` 下推（Tantivy/Qdrant）+ `chunk_types`/`mtime_after` 融合前过采样过滤；测试见 `crates/pipeline/tests/image_embed.rs`、`crates/index/tests/filter_image_it.rs`、`crates/search/tests/w4_filter_image_it.rs`（DEC-20261221-53）；图片文件建库解析由 C 的 W4-C1 接入（DEC-20261221-56） |

### C — 数据管线与同步

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W4-C1 | 多格式解析：PDF/docx/html/xlsx/csv/图片 | 完成 | `python/parsers/native_formats.py`：PDF（pypdf 7.4.2，逐页 pdf 定位/总页数/page_range/加密→PARSE_FAILED）、DOCX（python-docx 1.2.0：标题层级/段落/列表/表格 + 内嵌 png/jpg 抽到 `cache_path/assets`）、XLSX（openpyxl 3.1.5：按 sheet 拆 TABLE 块）、CSV（单 TABLE，sheet=文件名）、HTML（html.parser 抽正文，script/style 丢弃，title 仅兜底）、图片（IMAGE 块，source_location=image）；`parse_native_bytes` + 二进制 server 分支 + `cache.write_assets`；`pipeline::kinds::supports_native` 扩为除 other 外全部 kind；sync worker 按 chunk_type 分流 `embed_image_chunks`；DEC-20261221-56（pypdf/python-docx/openpyxl + lxml/typing_extensions/et-xmlfile 已登记 LICENSES §1b）；fixtures 回归 `test_integration_fixtures.py`（12 样例）+ `multiformat_fixtures.rs`（真实 sidecar+chunker+cache）；manifest parser 标签 mineru→native 并修正 docx 错误期望（椭偏仪不在 docx） |
| W4-C2 | 本机 sidecar round-trip 长路径失败 | 完成 | 根因：`cache._atomic_write` 写 `parsed.json.tmp-<pid>` 时目录+临时名超过 Windows MAX_PATH(260) → FileNotFoundError → sidecar INTERNAL（非 Rust 传参/权限）；修复 `cache._long_path` 对 `>=240` 字符的 Windows 路径加 `\\?\` 前缀（mkdir/atomic write/read_meta/write_assets；对外 cache_path 不变）；回归 `test_write_supports_windows_long_cache_paths`；本机 `cargo test -p perknow-pipeline --test sidecar_roundtrip` 2 条现通过；DEC-20261221-57 |

### D — 前端

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W4-D1 | 历史 UI | 完成 | 列表/筛选（查询/模式/起止时间）/分页；展开命中快照；复现自动检索；删除/清空；`alive=false` 置灰禁跳 |
| W4-D2 | 设置导入导出与通用/高级设置组件 | 完成 | 设置导入导出（剪贴板导出/粘贴导入）+ 通用（theme/locale，跨重启生效）+ 高级（preview_chars/top_k/rrf_k/interval_secs/active_sync）；`default_hybrid`/`storage_root`/`history_limit`/`top_k_options` 暂缓 |
| W4-D3 | 多格式/图片结果与浏览器联调 | 完成 | 文本命中走内联查看器；pdf/docx/xlsx/csv/image 命中走 `fs_open` 系统应用（图片仅定位到文件）；前端级 typecheck/lint/vitest/build 全绿 |

### 跨角色

| ID | 任务 | 状态 | 完成判据 / 交付物 |
|---|---|---|---|
| W4-X1 | `0.1.6` 契约增量 | 完成 | 0.1.6 已冻结：`Embedder` 新方法、`ImageRef` 字段、`image` 命名向量、索引快照布局、`SearchFilters` 全链路、LLM u64 TS 数值修正；DEC-20261221-52/53 已由 A 确认；CHANGELOG/`version.rs`/`version.ts` 同步；`validate-contracts` 通过 |
| W4-X2 | GitHub 分支保护勾选 `onnx` required check | 完成 | `onnx runtime` 已设为 required check 并生效；PR #2（W4-D）已通过全部 required check 合入 master |

**W4 联调顺序**：A1（B1 已就绪）；A3 ↔ D2；C1 ↔ D3（图片文件端到端需 C 先输出 IMAGE 块）；D1 独立并行。

## 4. 后续里程碑任务提纲

| 周 | A | B | C | D |
|---|---|---|---|---|
| W5 | CI/打包；Qdrant/ORT/模型分发集成 | 检索性能；并发；降级 | 同步幂等；解析失败恢复 | E2E；兼容冒烟；性能指标 |
| W6 | 安装包；导出包；交付文档 | 性能报告；检索验收 | 格式矩阵；同步验收 | 验收脚本；演示；缺陷收敛 |

## 5. 阻塞与待决

> 已实现或已形成约定的运行事项统一见 [`AGENTS.md`](AGENTS.md) §11，执行要点摘要见 §6。本节只保留真正未解决的阻塞。

- **索引快照的真 Qdrant 用例**：`crates/index/tests/snapshot_it.rs` 的 Qdrant 快照/覆盖恢复用例需 `PKE_QDRANT_BIN`，CI 默认 `[skip]`；W5 打包/性能阶段补实跑。
- **W4-C 交接（待 A 确认 DEC-20261221-56 / DEC-20261221-57，均 Proposed）**：W4-C1 用 sidecar native（pypdf/python-docx/openpyxl）落地 PDF/docx/html/csv/xlsx/图片解析，依赖已按 BAN-20 登记 LICENSES §1b + `python/parsers/pyproject.toml` 精确 pin；请 A 把 `contracts/data-model.md` §5.2 解析路径列措辞改为 native（并知悉 CI `python` 作业会 pip 安装这些依赖）；manifest 原 docx `text_contains` 的“椭偏仪”实际不在 docx 样例里（是 xlsx 内容），已从 manifest 移除该 needle（字节/hash 未变）。W4-C2 根因是 Windows MAX_PATH 下缓存临时文件名超长，已修并本机复测 `sidecar_roundtrip` 通过；CI Linux 仍为必过项。新依赖/许可/定位约定详见 DEC。
- **CI `ci.yml` 的 `push: branches: [main]` 与默认分支 `master` 不一致（A 的 CI 配置）**：直推 master 不触发 CI（目前靠 PR 流程已够用）；建议 A 顺手把 `main` 改为 `master`，或确认保留现状。

## 6. 交接约定

**接手执行要点**（完整约定见 [`AGENTS.md`](AGENTS.md) §11）：

- 普通模式启动用 `powershell -ExecutionPolicy Bypass -File scripts/run-desktop.ps1`；不要直接 `cargo run`（仓库低完整性标签使进程为 Low IL，AppData 与 `ShellExecuteW` 会被拒）。
- 启动前确保文本与图片模型及 ORT：首次运行执行 `scripts/fetch-embedding-model.ps1`（下载 distiluse 文本模型到 `<app_data>/models/distiluse-base-multilingual-cased-v2/`，以及多语种 CLIP 图片模型到 `<app_data>/models/multilingual-clip-vit-b32/`；可用 `PKE_EMBED_MODEL_DIR`/`PKE_IMAGE_MODEL_DIR` 覆盖，图片模型约 602 MiB）；ORT 1.17.3 动态库由 `ORT_DYLIB_PATH`/`PERKNOW_ORT_DYLIB` 提供（`run-desktop.ps1` 会探测 `%LOCALAPPDATA%\PerKnowBase\onnxruntime.dll` 与仓库 `.tmp\ort-win`）。任一模型或运行库缺失会直接启动失败，不回退纯文本/占位。
- 完整混合检索需确认 `<app_data>/qdrant/bin/qdrant(.exe)` 存在；缺失时自动 BM25-only 属预期降级。旧库首次检索会按语义模型自动重建向量索引（`rebuild_vectors`，首次可能较慢；旧 collection 无 `image` 命名向量时也会自动重建）。
- LLM：设置页启用后使用 `AppSettings.llm` + 系统凭据库密钥（`settings_set_llm_secret`）；默认 `enabled=false` 可用开发兜底环境变量 `PKE_LLM_*`；无配置时总结模式降级为拼接上下文。
- 新依赖按 BAN-20 先 DEC + `LICENSES/`（W4-C1 Python sidecar 依赖已登记 §1b）；模型与 ORT 的分发/打包归 W5。sidecar 集成测试（`sidecar_roundtrip`、`multiformat_fixtures`）需 Python 能 import `perknow_parsers` 且 W4 依赖已安装（`pip install -e python/parsers`；本机已装）。

**新会话阅读顺序**：`AGENTS.md` §1 → 本文件 → `decisions.md` §3 索引 → 与任务相关的契约/代码。

**更新规则**：

1. 同一阶段内保留 完成 状态（便于对照进度）；阶段收尾时把本阶段完成项汇总后删除，替换为下一阶段任务，保证同一阶段看板分工一致。
2. 每条任务一行，写“做什么 + 完成判据”，不转载契约或评审编号。
3. 影响他人的取舍写 `decisions.md`，本文件只留一句“见 DEC-xxx”。
4. 阻塞写清“缺什么、谁解、下一步”；新增根文件/目录同步更新 `docs/project-structure.md`（`AGENTS.md` §4.3）。
