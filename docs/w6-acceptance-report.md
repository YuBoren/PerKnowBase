# W6 验收报告（Phase-1 验收交付）

> 说明：非功能需求（NFR-01..NFR-10）的重整版——简化概览、逐项复现与最新便携包复核——见 [docs/nfr-acceptance.md](nfr-acceptance.md)（可直接嵌入报告）。
> 依据：`立项报告草稿.md`「需求分析：验收目标（功能需求及非功能需求）」「目标达成判定」。
> 日期：2026-12-27（含当日晚间 P-04/P-05/P-06 优化复测）　执行：A（W6 全部任务）　代码基线：`ybr`（W6 优化提交见 git log；基线 075e8f4 + W6 性能优化）。
> 环境：Windows 11 家庭版 10.0.26300 x64；Intel i7-13650HX（20 逻辑核）；31.7 GB RAM；无 GPU 依赖；本地 LLM `http://localhost:8080`（llama.cpp，`qwen3-5-4B-Q4_K_M.gguf`）。
> 结论：**P-05、P-06 优化后达标**；**P-01/P-02/P-03 达标**；**P-04 日常节奏 ≈1.50×（边界），严格同时并发按 p95/p50 口径 2.18× 未达标**（按用户口径“单次查询远低于预算、用户查询间隔>1s → 尽力优化即可”记录，不作阻塞）；**NFR-02 规模未验证**；其余 NFR 由设计与已有测试证据支持或部分验证。

---

## 1. 验收范围与判定口径

| 项 | 说明 |
|---|---|
| 功能需求（FR-01..FR-17） | 以既有自动化测试（cargo/pnpm/python/E2E mock）与 `E:\test\测试数据` 实测为证据；真实桌面 UI 人工逐项走查（W6-A2/A6）由用户手动完成。 |
| 非功能需求（NFR-01..NFR-10） | 逐项给出：指标 / 方法 / 实测或证据 / 判定（达标 / 部分 / 未达标 / 未验证）。 |
| P-01..P-06 | 实测命令：`bench/run-perf.ps1`（release）、`bench/measure-window.ps1`（便携包 release exe）。 |
| P-06 口径 | **日常启动（同一 WebView2 用户数据目录的第二次启动）到主窗口出现**；首次运行（全新 profile 初始化）单独记录为参考，不计入 P-06 判定（用户 2026-12-27 确认口径）。 |
| P-04 口径 | 按用户 2026-12-27 确认：用户打开新标签并输入查询的间隔 >1s，日常不存在同时并发的查询；`perf_it` 新增 `human_cadence_1s`（≥1s 间隔、全新查询无缓存）；严格同时并发数字继续保留并如实报告。 |

---

## 2. 非功能需求结果总表（优化后）

| 编号 | 指标（摘要） | 结果 | 判定 |
|---|---|---|---|
| NFR-01 性能 | 极简 p95 ≤ 500ms；嵌入 ≥ 50 页/分钟；单文件增量 ≤ 30s；5 并发 ≤ 1.5× 单标签 | P-01 **52.65ms p95** ✓；P-02 **≈247 文件/分钟** ✓；P-03 ≤30s ✓（既有 2.36s 实测）；P-04 日常节奏 **1.50×**（边界）／严格同时并发 p95/p50 **2.18×** ✗（同查询 1.03×；p95/p95 1.41×） | **基本达标（P-04 口径见 `3.5）** |
| NFR-02 规模 | ≥1 万文件/库；≥10 个本地库 | 本次仅 60 文件基准与 2 库单测；**万文件/10 库未实测** | **未验证** |
| NFR-03 可用性 | 崩溃不损坏；RTO≤10min、RPO=最近成功同步/导出 | 事务/WAL/校验和账本、merge 回滚、取消清理、快照恢复测试通过；**未做 kill -9 / 断电演练与 RTO/RPO 计时** | **部分验证** |
| NFR-04 一致性 | 单机最终一致、同步幂等、检索用最近成功索引、SQLite 事务 | sync 17 集成全过（幂等重放/取消重入队/失败重试）；merge 5 测试（回滚）；storage/kb/settings/history 单测 36 项全过 | **达标（自动化证据）** |
| NFR-05 扩展性 | 解析器/嵌入模型/向量库/LLM API 可替换；插件化格式 | 端口化（DocumentParser/Embedder/IndexService/LlmGateway/SecretProvider）；模型经环境变量 profile 切换（W5-A3）；**插件化仅扩展点，无外部插件 SDK** | **设计满足 / 插件化有限** |
| NFR-06 安全隐私 | 本地存储；密钥加密；默认不外传；启用外部 API 前提醒 | keyring 系统凭据库（仅 has_key 回写）；export_json/import_json 测试：不含明文密钥、手写 api_key 被拒；外部 LLM 默认 enabled=false，需设置页显式启用 | **达标（自动化证据）** |
| NFR-07 可观测性 | 本地日志、任务进度、索引状态、错误提示 | 本地 logs/、kb://op-progress/op-done、sync://progress、index status、AppError user_message_key+重试；UI 展示项由人工走查确认 | **达标（机制）/ UI 人工确认** |
| NFR-08 兼容性 | Win10 21H2+/11；Ubuntu22.04+/Fedora38+；PC 优先 | Windows 11 实测（自检/启动）；Ubuntu 仅 CI 编译与测试通过；**Win10、Ubuntu 桌面、Fedora 未实机验证**；E2E mock 23 通过 | **部分验证** |
| NFR-09 可维护性 | 成熟工具链、模块边界、许可证记录、商业友好许可 | fmt/clippy 全 workspace 通过；5 个校验脚本 PASS；LICENSES 已复核（W5-A2）；纯 MIT/Apache/BSD 等 | **达标** |
| NFR-10 部署与离线 | 桌面安装包；除 LLM API 外断网可用 | **便携包**（非 MSI/NSIS）：`dist/PerKnowBase-0.1.0-win-x64.zip` 685,908,944 B SHA-256 `6b926761…ef40`（W6 优化后重打），解压自检 exit 0/ok=true；除 LLM 外均为本机进程/文件；**未做物理断网实测**；本地 LLM `localhost:8080` 探活 200 | **基本达标（未断网实测；无安装器）** |

---

## 3. 性能验收（NFR-01 / P-01..P-06）

### 3.1 实测命令与环境

```powershell
# 先设置四个环境变量（ORT 1.17.3 / distiluse / CLIP / qdrant.exe），再运行：
powershell -ExecutionPolicy Bypass -File bench/run-perf.ps1        # 默认 60 docs / 40 queries / 5 并发 / 3 轮
powershell -ExecutionPolicy Bypass -File bench/measure-window.ps1  # 便携包日常启动 + 空闲内存（首启/暖启）
```

- 便携包：`dist/PerKnowBase-0.1.0-win-x64/`（release exe 29,979,136 B；ORT 1.17.3 + Qdrant 1.20.4 + distiluse int8 + CLIP int8）。
- 机器：见文首；`bench/run-perf.ps1` 退出码 0，最终日志 `.tmp/w6-bench4.log`；窗口/内存 `bench/artifacts/window-perf.json`。

### 3.1.1 W6 性能优化（DEC-20261227-65）

| 措施 | 内容 | 预期 |
|---|---|---|
| **图片塔延迟加载** | `OnnxEmbedder` 启动只校验图片模型文件存在（缺文件仍启动失败），CLIP 视觉塔 + 文本塔 ONNX 会话（约 600MB）在首次 `embed_image_chunks` / `embed_image_query` 才创建（`LazyImageTower`，互斥锁内只加载一份）；`prewarm` 不再预热图片塔。 | 空闲内存、启动时间大幅下降；首次图片操作一次加载成本 ≈2.3s |
| **ORT CPU arena 关闭** | 全部会话创建时用 `ort::ep::CPU::default().with_arena_allocator(false).build()`（仅 CPU EP），不再保留大块推理 arena 内存。 | 进一步压 WorkingSet；推理可能略慢（实测查询延迟无回退） |
| **默认检索类型 = 文本** | 新标签默认 `typeFilter="text"`（`tab-store.ts` + `use-search.ts` 兜底）；用户可切“全部”/“图片”→ 打开图片塔。E2E 补默认值断言。 | 文本习惯用户完全感知不到图片塔加载；需要时手动切换 |
| **P-04 口径与测量** | `perf_it` 新增 `human_cadence_1s`：≥1s 间隔依次检索 5 个新标签（全新查询，不命中缓存）。保留严格同时并发基准。 | 以真实使用节奏评价 P-04 |

**前后对比（本机，release）**

| 指标 | 优化前（W6 首测） | 优化后（最终复测） |
|---|---|---|
| P-05 空闲 WorkingSet（窗口后静置 20s） | 1126.2 MB ✗ | **190.1 MB ✓**（私有 162.2 MB，峰值 258.6 MB，线程 42） |
| P-06 到主窗口出现 | 6864.3 ms（全新 WebView2 目录）✗ | **4677.4 ms ✓（日常启动）**；首启/全新 profile 7501.4 ms（参考） |
| `Services::new` 装配（含模型加载） | 3273.0 ms | **650.4 ms** |
| 图片塔首次加载（按需一次） | 启动即加载 | **≈2.32–2.64 s**（仅首次图片查询/图片向量化时） |
| 首次以文搜图之后的热态 p50 | ≈45.8ms | ≈30.2ms（p95 35.17ms） |
| P-01 hybrid p50 / p95 | 33.28 / 36.92 ms | 33.93 / 52.65 ms（多次运行 p50 33.3–35.6；环境波动） |
| P-02 ingest 60 docs | 10164 ms（≈354/min） | 14553 ms（≈247/min，arena 关闭后略慢；仍 ≥50 的 4.9×） |
| P-04 严格同时并发不同查询 p95/single_p50 | 2.24× | 2.18×（绝对 p95 73.98ms） |
| P-04 同查询 p95/single_p50 | 1.05× | 1.03× |
| P-04 日常节奏（1s 间隔，新增） | 未测 | **1.50×**（p50 35.68ms，p95 50.79ms） |

> 说明：arena 关闭后基准前两轮偶发更快（一次 p50 17.29ms），最终以 `w6-bench4` 为准；不同轮次有 ±波动，但均远低于 500ms 预算。

### 3.2 P-01 极简检索延迟（≤500ms）——达标

| 路径 | n | p50 | p95 | max |
|---|---|---|---|---|
| hybrid 命令路径（含服务耗时） | 40 | 33.93ms | **52.65ms** | 55.92ms |
| hybrid service 返回 | 40 | 33.00ms | 50.00ms | 53.00ms |
| bm25_only 命令路径 | 10 | 3.55ms | 5.95ms | 5.95ms |
| vector_only 命令路径 | 10 | 4.51ms | 5.66ms | 5.66ms |
| 冷首次检索（构建检索服务 + 首次查询） | — | — | 35.1ms | — |
| 服务装配 `Services::new`（仅文本模型+DB） | — | — | 650.4ms | — |

**判定：达标（p95 52.65ms ≪ 500ms）。**

### 3.3 P-02 文本嵌入吞吐（≥50 页/分钟）——达标

`[perf] ingest docs=60 files=60 chunks=240 elapsed=14553ms` → **60 文件 / 14.553 s = 4.12 文件/秒 ≈ 247 文件(页)/分钟**（完整建库路径：sidecar 解析+分块+嵌入+索引写入；按每文件≈1 页保守计）。
**判定：达标（约 4.9× 余量）。** 说明：合成小文档基准（60 docs/240 chunks），不等价于万页真实 PDF；真实多格式见 W5-C2（5001 行 CSV + 1MB 图片全量同步 2.36s）。

### 3.4 P-03 单文件增量同步 ≤30s ——达标

- W5-C2 实测（`crates/sync/tests/sync_service.rs` 大 CSV+图片）：全量同步约 **2.36s**；单文件增量远小于此。
- 本次复跑 `cargo test -p perknow-sync --test sync_service`：**17 passed**。
- **判定：达标（既有实测 2.36s，测试保持通过）。**

### 3.5 P-04 5 标签并发检索（≤单标签 1.5×）

| 场景 | n | p50 | p95 | 相对单标签 p50（33.93ms） |
|---|---|---|---|---|
| **日常节奏（≥1s 间隔、全新查询）** | 5 | 35.68ms | 50.79ms | **1.50×**（边界） |
| 5 并发同查询（同时） | 15 | 14.72ms | 35.05ms | 1.03× ✓ |
| 5 并发不同查询（严格同时，命令路径） | 15 | 66.95ms | **73.98ms** | **2.18× ✗**（p95/p95 = 1.41×） |
| 5 并发 retrieve_only（不同查询） | 15 | 85.23ms | 99.14ms | 2.51× |

- **日常节奏**：用户打开新标签并输入查询的间隔 >1s，不存在同时在飞的查询；每次都是单查询延迟（`human_cadence_1s`：p50 35.68ms、p95 50.79ms，相对单标签 p50 **1.50×**，位于 1.5× 边界；与单标签自身 p95/p50 分布一致，属于噪声范围）。
- **严格同时（自动化人造场景）**：5 条不同查询在 8ms 合批窗口内合成一次 batch=5 推理，p95 73.98ms → 相对单标签 p50 2.18×，**按该口径仍超出 1.5×**；同分位 p95/p95 = 73.98/52.65 = **1.41×**；绝对 p95 73.98ms 远低于单次 500ms 预算。同查询因缓存/去重 1.03× 达标。
- **判定（按用户 2026-12-27 口径）**：日常使用节奏 ≈1.50×（边界）、绝对耗时很小 → **不作为阻塞项**；严格同时并发在 p95/p50 口径仍 >1.5×，如实保留。后续可选改进：查询长度上限/按长度分桶、调小合批目标、增加 ORT 线程（会推高内存，与 P-05 反向）。

### 3.6 P-05 空闲内存（≤500MB）与 P-06 日常启动（≤5s）——优化后达标

`bench/measure-window.ps1`（全新 `PERKNOW_APP_DATA` + 随包资源自动发现 + 全新 `WEBVIEW2_USER_DATA_FOLDER`；启动便携包内 release exe；先首启一次，再用同一 profile 测日常启动）：

| 指标 | 优化后实测 | 预算 | 判定 |
|---|---|---|---|
| **P-06 日常启动到主窗口出现（第二次启动，同 profile）** | **4677.4 ms** | ≤5000ms | **达标 ✓** |
| 首启（全新 WebView2 目录，仅参考） | 7501.4 ms | — | 参考（不计入 P-06） |
| **P-05 空闲 WorkingSet（窗口后静置 20s）** | **190.1 MB**（private 162.2 MB，peak 258.6 MB） | ≤500MB | **达标 ✓** |
| 窗口出现瞬间 WorkingSet | 76.8 MB | — | — |
| 线程 / 句柄 | 42 / 360 | — | — |
| 图片塔首次加载（按需，一次） | 2321.3 ms（`[perf] image_tower_lazy_load_ms`） | — | 不影响日常文本使用 |
| 同一进程随后以文搜图热态 p50 | 30.22ms（p95 35.17ms） | — | — |

**说明**：P-05 从 1126.2MB 降到 190.1MB 的原因是启动不再加载 CLIP 视觉+文本塔（约 600MB）且关闭 ORT arena；P-06 的 4.68s 为日常启动（WebView2 用户数据目录已存在），其中 `Services::new` 从 3273ms 降到 650ms。**首次运行**（全新 WebView2 目录初始化）约 7.5s，属于一次性成本，P-06 口径按用户确认的“日常启动”判定。
**环境备注**：若默认 WebView2 用户数据目录不可用（如本自动化环境），从命令行启动便携包可能报 `WebView2 error 0x8000FFFF`；设置可写的 `WEBVIEW2_USER_DATA_FOLDER` 即可。测量脚本已显式设置全新目录。

---

## 4. 其余非功能需求证据

### 4.1 本次实际运行的测试/校验（2026-12-27，优化后复跑）

| 检查 | 结果 |
|---|---|
| `cargo test -p perknow-storage` / `-p perknow-settings` / `-p perknow-kb` / `-p perknow-history` | 12 / 6 / 13 / 5 passed，0 failed |
| `cargo test -p perknow-sync --test sync_service` | 17 passed |
| `cargo test -p perknow-pipeline --lib` / `-p perknow-desktop --lib` | 24 passed / 0（无 lib 单测） |
| `cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings` | 通过 |
| `validate-contracts / check-deps / check-boundaries / check-migrations / check-licenses` | 全部 PASS |
| UI：`pnpm --dir apps/ui typecheck` / `lint` / `test` | 通过；10 文件 65 tests passed |
| E2E（mock）：`pnpm --dir apps/ui test:e2e` | **23 passed**（含新增“类型筛选默认文本”用例） |
| 便携包自检 `PerKnowBase.exe --self-check`（优化后重打 + -Smoke） | exit 0；ok=true；model=distiluse-base-multilingual-cased-v2-int8；dim=768；supports_images=true；image_model_id=multilingual-clip-vit-b32-int8；probe_dim=768；qdrant_present=true |

> 便携包（W6 优化后）：`dist/PerKnowBase-0.1.0-win-x64.zip` 685,908,944 B，SHA-256 `6b9267618c0b7b20a069c7c0790ff4425abad9f92fd739ca0db5a30193c5ef40`；`resources/manifest.json` 8 文件 size+sha256；models_included=true。旧候选（2bd8b073…）已被本次优化构建替换。

### 4.2 NFR-03/04 一致性与故障恢复（自动化证据）

- 存储：迁移账本 + SHA-256 checksum 校验（篡改→`KB_CORRUPTED`）、WAL、事务；`kb_meta`/`file_node`/`chunk` 事务写入。
- 同步：幂等键 `(kb_id, rel_path, content_hash)`；重复/重放事件不重复解析、不产生重复块（17 集成测试）。
- 融合：`merge_journal` 计划/完成/回滚持久化；索引失败逆序回滚已复制文件与元数据（失败/取消回滚测试）。
- 取消：create/import/export/rebuild/sync 任务取消清理半成品并回到一致状态（含 sync 取消重入队恢复测试）。
- 未做：进程被强杀/断电的 RTO、RPO 计时演练（见 `6 手动清单）。

### 4.3 NFR-06 安全隐私（自动化证据）

- `set_llm_secret` 走系统凭据库（keyring 3.6.3），只回写 `has_key` 位；`export_json` 不含明文密钥（`export_import_roundtrip_never_carries_secret` 通过）；导入拒绝手写 `api_key` 等未知字段（`SETTINGS_INVALID`）。
- 外部 LLM 默认 `AppSettings.llm.enabled=false`；须在设置页显式启用并保存 base_url/model/密钥才会出站。
- 便携包/模型/数据均本地文件；本轮唯一外部探测是本机回环 `localhost:8080`。

### 4.4 NFR-08 / NFR-10：本机 LLM 与平台

- `GET http://localhost:8080/v1/models` → 200；模型 id `D:/Applications/AI_launcher/model/qwen3-5-4B-Q4_K_M.gguf`（llama.cpp server，OpenAI 兼容）。
- `POST /v1/chat/completions`（max_tokens=16）→ 200，7.1s；该模型输出 `reasoning_content` 思考内容，**16 token 限额下 content 为空**（finish_reason=length）→ 应用中配置总结模式时建议 `max_tokens≥512`（或关闭思考模式）；应用侧配置：设置 → LLM → provider `openai_compat`、base_url `http://localhost:8080/v1`、model 上述 id、启用并保存密钥（本地服务无鉴权时可填任意非空占位；应用要求先保存密钥才会出站）。**本次未在真实 UI 内完成总结调用**（人工步骤，见 `6）。
- 平台：本机 Windows 11 x64 实测通过自检与真实窗口启动；Ubuntu 仅通过 CI（rust/onnx 作业编译+测试）；Win10/Fedora/Ubuntu 桌面未实机验证。

---

## 5. 功能需求（FR）证据摘要（用户手动验收用）

| FR | 结论/证据 |
|---|---|
| FR-01 建库与副本隔离 | `kb` 单测：创建→注册→重启后重开→删除；失败清理、root_dir 写最终目录；E2E kb-manage（mock）。手动：真实 UI 点一遍。 |
| FR-03/04 多格式 + 图片 | **本次用 `E:\test\测试数据` 实测 native 解析：22/22 文件成功、861 块、0 警告、0 失败**（txt×2、md×5、docx×3、pdf×2、xlsx、csv、html、json、cpp、h、jpg×2、png×2）；另有 Python 112 测试 + 12 fixtures + 真实 sidecar 集成。**W6 起图片塔延迟加载、检索类型默认“文本”**：以文搜图需把类型筛选切到“全部”/“图片”（首次会多等约 2.3s 加载 CLIP）。 |
| FR-05/06/07 三模式 | Rust 集成 + E2E mock；真实 LLM 见 4.4；引用/降级/历史快照由 W4 验收与单测覆盖。 |
| FR-08 增量同步 | sync 17 集成通过（本次复跑）。 |
| FR-09 导入导出 | **bench 实测（含索引快照，优化后）**：导出 zip 1.92MiB（430 entries/108.13MiB raw）1056ms、快照 107.06MiB/1510ms、峰值 109.25MiB；导入 2256ms（解压 518ms + restore 1739ms）。 |
| FR-10 融合 | 后端 5 测试（复制/移动/冲突/回滚/取消）通过；UI 无融合入口（手动/命令行跳过）。 |
| FR-11 多库切换、FR-12 多标签、FR-13 历史、FR-15 设置、FR-16 LLM 网关 | E2E mock 23 通过（W6 复跑）；设置密钥单测；真实桌面 UI 由用户手动。 |

---

## 6. 仍需人工完成的验收项（清单）

1. **真实桌面 UI 走查**（`docs/w4-manual-acceptance.md`、`tests/e2e/compat-checklist.md`）：建库→三模式检索/引用跳转→多格式/图片弹层→历史完整复现→设置导入导出→导出回导→自动监听。注意：检索类型默认“文本”，看图片/全部命中请切到“全部”或“图片”；首次图片操作会加载 CLIP（约 2.3s）。普通模式启动用 `scripts\run-desktop.ps1`（或运行便携包 `dist\PerKnowBase-0.1.0-win-x64\PerKnowBase.exe`）。
2. **管理员 UAC（兼容清单 B1–B4）**：A1–A5/B1–B4 逐项勾选回填 `compat-checklist.md`。
3. **测试数据在真实应用中的搜索/总结**：用 `E:\test\测试数据` 建库后用本地 LLM（localhost:8080）验证总结模式（建议 max_tokens≥512）。
4. **物理断网**：关闭网络后验证除 LLM 外可用（本机 127.0.0.1 服务不受影响）。
5. **NFR-02 规模**：万文件库 / 10 库的真实压力测试（本次未验证）。
6. **跨平台**：Win10、Ubuntu 桌面、Fedora 实机（本次仅 Windows 11 + CI Ubuntu 编译测试）。

---

## 7. 可复现命令

```powershell
# 性能（release，需 ORT_DYLIB_PATH / PKE_EMBED_MODEL_DIR / PKE_IMAGE_MODEL_DIR / PKE_QDRANT_BIN）
powershell -ExecutionPolicy Bypass -File bench/run-perf.ps1
# 日常启动（P-06）+ 空闲内存（P-05）：首启一次建 profile，再用同一 profile 测日常启动
powershell -ExecutionPolicy Bypass -File bench/measure-window.ps1 -OutFile bench/artifacts/window-perf.json
# 便携包 + 自检
powershell -ExecutionPolicy Bypass -File scripts/package-windows.ps1 -SkipBuild -Smoke
```

本次测试数据解析（22/22）为一次性脚本（`.tmp/w6_parse_testdata.py`，未入库）：按扩展名分派 `perknow_parsers.native_parser.parse_native` / `parse_native_bytes`，统计 `blocks`/`warnings`/异常。

---

## 8. 结论

- **优化后达标**：**P-05 空闲内存 190.1MB（≤500MB）**；**P-06 日常启动 4677.4ms（≤5s）**；P-01 p95 52.65ms（≤500ms）；P-02 ≈247 文件/分钟（≥50）；P-03 ≤30s（既有 2.36s 实测）。W6 措施：图片塔延迟加载（+ORT CPU arena 关闭，默认检索类型改为“文本”），见 DEC-20261227-65。
- **P-04**：按用户确认的日常节奏（查询间隔 >1s）≈**1.50×**（边界）；严格同时并发不同查询按 p95/p50 口径 **2.18×** 仍 >1.5×（同分位 p95/p95=1.41×；同查询 1.03×；绝对 p95 73.98ms 远低于 500ms）。按用户指示“尽力优化即可、不作阻塞”记录。
- **未验证/部分**：NFR-02 规模（万文件/10 库）；NFR-03 的 RTO/RPO 断电演练；NFR-08 Win10/Ubuntu 桌面/Fedora 实机；物理断网；真实桌面 UI 人工验收（用户手动）。
- 本报告不修改需求/验收标准；未达标/未验证项给出实测数值、复现命令与可选改进方向，供验收裁决。

---

## 9. 验收反馈修复（2026-12-27 下午，DEC-20261227-66）

用户实测反馈的 5 个问题及修复（真实 sidecar + distiluse + Qdrant 诊断复测）：

| # | 反馈 | 根因 | 修复 | 复测 |
|---|---|---|---|---|
| 1 | “文本”筛选仍出现 assets/pdf-xxxx.png 等抽取图，且无关 PDF 图片干扰结果 | 抽取图挂在 pdf/docx 父文件下，file_types=文本放行；且只要有 image 块就查询 CLIP 图片向量通道并 RRF 混入 | UI text 过滤增加 chunk_types=[text,heading,table,code]；后端 vector_hits 在过滤器不含 Image 时跳过图片通道（文本检索不再加载 CLIP） | 文本筛选 image_hits=0；“高斯过程的定义？”前 6 全为 md 命中 |
| 2 | 中文自然语言查询匹配差（“高斯过程的定义？”） | BM25 QueryParser 默认合取且连续词成 PhraseQuery → 命中 0 | BM25 改为 jieba 逐词 TermQuery(Should) 析取 + 标点清洗 | hybrid #1 = “高斯过程定义”段（bm25 11.66） |
| 3 | “群论”找不到 Discrete…pdf 而“group theory”可以 | 548 页 PDF 开启图片抽取解析 ~113s > sidecar 60s 超时 → 文件 parse=Failed、0 块（完全未入索引） | sidecar request_timeout 60s→300s | 该 PDF parsed/indexed；“群论” vector #1 = 该 PDF；“group theory”命中其 group theory 段落 |
| 4 | 搜索“硅的折射率”找不到 CSV、“选课表”找不到 XLSX | BM25 AND 0 命中；文件名/rel_path（raw 分词）不可检索；向量对长表格块区分弱 | 同 #2；新增 rel_path 子串正则（jieba CJK 词、boost 3.0）参与 BM25 | “硅的折射率” hybrid #2/#3 = CSV；“选课表” 前 5 全为 XLSX；“折射率” #1 = CSV |
| 5 | 建库等待时可再点“从目录建库” | pollList 最长 10s 超时后 busy=false，但建库仍在进行 → 再点会创建第二个 kb_id/副本（重复复制/嵌入） | UI creatingOpId 保持锁定到 kb://op-done + 同 tick 双击 ref 锁；后端 create 串行（KB_BUSY） | E2E 23 passed（新增建库按钮禁用断言） |

附带：状态栏文案改为中文——索引：就绪/索引中/索引需重建（来自 index://status）；同步：空闲/同步中（来自 sync://progress）。“就绪/空闲”=当前没有进行中的索引/同步任务，不代表未建索引。

**命名说明**：`assets/pdf-<page>-<index>.<ext>` = 该 PDF 第 <page> 页第 <index> 张抽取图（1-based）；`assets/docx-<n>.<ext>` 为 DOCX 第 n 张内嵌图。图片块 content 仅是资产相对路径（用于展示/定位）；SourceLocation 为 Image{file}，当前不显式携带页码（页码可从文件名读出；如需在命中卡明示“第 N 页第 M 张图”需后续契约增强）。

**修复后验证**：index（含新增 bm25_query_it 2 条）、kb 13、search lib 7、UI 65 tests、E2E 23 passed、fmt/clippy 通过；便携包重打：685,715,824 B，SHA-256 `cec516d4…4439`，解压后 `--self-check` exit 0 / ok=true。

**观察**：548 页 PDF 图片抽取解析约 113s；含大量长块（2256 chunks）时 CPU int8 入库嵌入需数分钟（超出 P-02 合成基准口径，不影响小/中型库；如需加速可后续优化 CLIP/文本嵌入批处理或图片抽取）。

---

## 10. 验收反馈修复（二轮，2026-12-27 晚，DEC-20261227-67）

| # | 反馈 | 根因 | 修复 |
|---|---|---|---|
| 1 | 找不到导入/导出知识库、融合知识库按钮 | 后端有 kb_export/kb_import/kb_merge 命令但没有 UI 入口 | KbManagePage 新增「导入知识库（ZIP）」、每条知识的「导出」、融合表单（源/目标/目标目录/copy|move/冲突策略）；操作经既有 op-done 事件刷新与提示 |
| 2 | PDF 图片只能在“全部”看到，“图片”看不到 | “图片”筛选只设 file_types=["image"]（仅独立图片文件），PDF 抽取图的父文件是 pdf | “图片”= file_types 不限 + chunk_types=["image"] → 独立图 + PDF/DOCX 抽取图都能搜到；文本/全部不变 |
| 3 | “图论”找不到 Topics in Graph Theory、“爱丽丝”找不到 character.json | 跨语言语义匹配弱：图论↔graph theory cos 0.439、与无关中文词 0.497；“Alice↔character.json 内容”仅 0.172，“Alice”命中靠 BM25 字面；中文查询无字面命中 | 新增中英术语/人名别名表（17 条）做 **BM25 查询扩展**（中文词→英文别名原样/小写/Title case；英文→中文）；向量仍用原查询；索引/模型不变，旧库无需重建 |

- 实测/测试：search lib 9 passed（含 glossary 2）；bm25_query_it 3 passed（新增双语别名命中：图论→Graph Theory 段、爱丽丝→character.json）；UI 65 tests、E2E 24 passed（含新入口可见用例）、fmt/clippy 通过。
- 限制：别名表为经验集合、可扩展；不是通用翻译器。更泛化的跨语言召回需更强多语言嵌入模型或翻译层。
- 便携包：本轮修复后重打：685,717,316 B，SHA-256 `36b59400…9b84`，`-Smoke` exit 0 / ok=true。

---

## 11. 验收反馈修复（三轮，2026-12-27 晚，DEC-20261227-68）

| # | 反馈 | 根因 | 修复 |
|---|---|---|---|
| 1 | 改分块方式后无提示、底部仍“索引：就绪/空闲”；随后浏览/知识库页报 `KB_NOT_FOUND: no knowledge base is currently open`（仍显示当前/可用），须重新打开 | rebuild/merge 开始前后端 `take_opened()` 关闭当前库且从不恢复；全仓库无人 emit `index://status` | providers 新增全局 hook：`kb://op-done`(kb_rebuild/kb_merge) 后自动 `kb_switch` 恢复打开态（原库不存在则清空 kbId）；`settings.update_kb(requires_rebuild)` → emit IndexStatus Stale；rebuild worker emit Indexing→Idle/Stale；高级配置改页内常驻“待重建”提示 + [立即重建索引]/[稍后再说] |
| 2 | 融合完成后须再点“打开知识库” | 同上（merge take_opened） | 同上自动重开：copy 模式恢复当前；move 删除了当前源库则清空当前指针 |
| 3 | 高级配置缺注释（尤其块切分方式） | 只有 title 属性、无说明；且 semantic/parent_child/ast 实际与 recursive 等价未告知 | 策略逐项说明 + 标注“当前仅 recursive 实际生效，其余等价仅记录偏好（改会重建但结果不变）”；max_chars/overlap/code_aware 加说明；提示需重建 |
| 4 | 无切换 Embedding 模型按钮 | W5-A3 只有环境变量 profile，没有 UI | 高级配置加“更换 Embedding 模型…”按钮与操作说明（放模型到 <app_data>/models/<新目录>；设 PKE_EMBED_MODEL_DIR/ID/DIM 等后重启；--self-check 校验维度；旧库自动重建）。**限制：运行期热切换未实现** |
| 5 | 点“导出”毫无作用 | capabilities 仅 `dialog:allow-open`，`save()` 无权限抛错且在 try/catch 外 → 无任何反馈 | capability 增 `dialog:allow-save`；KbManagePage 的 save()/open() 包 try/catch → 可见错误 |

- 验证：UI typecheck/lint、65 tests、E2E 24 passed；kb 13 / settings 6；fmt/clippy；便携包重打：685,722,755 B，SHA-256 `7ed02d88…8062`，`-Smoke` exit 0 / ok=true。
- 未做/限制：Embedding 运行期热切换（仍环境变量+重启）；`index://status` 仅 settings 与 rebuild 发送（sync 状态仍走 sync://progress）；chunk strategy 仅 recursive 实际生效。

---

## 12. 便携包完善（2026-12-27 晚，DEC-20261227-69）

- **内嵌 Python 3.12 解析运行时**：此前便携包不含 Python，换机后 sidecar 解析（所有文件）会失败。新增 `scripts/prepare-python-runtime.ps1` → 打包进 `resources/python/`（embedded 3.12.1 + pypdf/python-docx/openpyxl/lxml 等 + perknow_parsers）；`services.rs::sidecar_config` 优先使用随包 Python（其次 env 覆盖，最后开发态仓库路径）。解包 `resources\python\python.exe -c "import perknow_parsers, pypdf, docx, openpyxl, lxml"` 通过；LICENSES §1c 增 PSF-2.0 Python 运行时。
- **便携包 README 重写**（`docs/portable-readme.txt` 模板）：明确 `<app_data>` = `%APPDATA%\com.perknowbase.desktop`（Roaming，不是 %LOCALAPPDATA%；可用 PERKNOW_APP_DATA 覆盖）；给出模型目录的文件名/ONNX 输入输出/维度/环境变量格式；补环境变量、自检、排错、许可；删除 W4/MinerU 腔调，改为用户表述（本机子进程 Python 解析组件；不含 MinerU）。
- **SmartScreen**：README 说明未代码签名（需受信任证书）；给出 Unblock-File zip → 解压 → 双击；或“更多信息 → 仍要运行”；并给出 SHA-256 校验命令；脚本无法绕过。
- 新便携包：`dist/PerKnowBase-0.1.0-win-x64.zip` **704,641,727 B，SHA-256 `36ea30ac…8949`**（含 Python runtime，比上一版 +18.9MB）；`-Smoke` exit 0 / ok=true；manifest `python_runtime: true`。

---

## 13. 便携包双击无反应修复（2026-12-27 晚，DEC-20261227-70）

- **根因**：解压目录带 Low Mandatory Level（仓库/受限目录；`icacls` 确认 `PerKnowBase.exe` 继承 Low 标签）→ exe 以低完整性运行 → 无法在 `%LOCALAPPDATA%` 创建 WebView2 数据目录 → `WebView2 error 0x8000FFFF` 进程退出（“点了仍要运行没反应”）；管理员 High IL 可启动。不是 SmartScreen。
- **修复**：包内新增 **`启动 PerKnowBase.cmd`**：复制 `PerKnowBase.exe`+`onnxruntime.dll` 到 `%LOCALAPPDATA%\PerKnowBase\`（普通完整性）启动，`PERKNOW_RESOURCES_DIR=<解压目录>\resources` 复用本包模型/Qdrant/Python，`WEBVIEW2_USER_DATA_FOLDER` 指向 LocalAppData（未设置时）。
- README 第二节拆为情况 A（SmartScreen：Unblock-File/更多信息→仍要运行/SHA-256）与情况 B（Low IL：用启动 cmd / 解压到普通目录 / 临时管理员，附 `icacls` 检查方法）。
- **验证（本机 Low IL 仓库内、非管理员）**：运行 launcher → PerKnowBase 进程存活、窗口标题 PerKnowBase、MainWindowHandle≠0、WorkingSet≈193MB。
- 新便携包：**704,642,711 B，SHA-256 `873e805d…6493`**；`-Smoke` exit 0 / ok=true。

---

## 14. 便携包反馈修复（2026-12-27 晚，DEC-20261227-71）

- **python.exe 黑窗**：`crates/pipeline/src/sidecar.rs` 的 spawn 未设 Windows `CREATE_NO_WINDOW` → GUI 进程启动 sidecar 每次弹 python.exe 控制台；关闭窗口=杀解析进程 → 解析失败并再弹窗。修复：`CommandExt::creation_flags(0x0800_0000)`。
- **建库底栏一直“就绪”**：create worker 增发 `index://status`：入库中 Indexing(done,total)、开始 Indexing(0,copied_files)、结束 Idle（成功）/Stale（有失败）/Idle（取消）。
- **E:\\test\\测试数据 建库失败/0 块 0 向量**：根因＝① 用户关闭 python 黑窗杀掉 sidecar → 全部 parse 失败。修后无窗口可关；随包 Python sidecar 实测：initialize OK；md 210ms/2 块、xlsx 829ms/1 块、548 页 PDF 106.9s/548 块（<300s）。大型 PDF 全量建库仍需数分钟（解析 ~107s + 嵌入）。
- 验证：fmt、clippy workspace、kb 13 / pipeline 24 lib tests；新便携包 **704643271 B，SHA-256 `95d8f5e5…6ee8`**，`-Smoke` exit 0 / ok=true。

---

## 15. 便携包建库 4/4 失败修复（2026-12-27 晚，DEC-20261227-72）

- **现象**：4 个纯 md 建库 “4 item(s) failed”，刷新无用；KB DB：`parse_status=failed, error=sidecar 内部异常 (INTERNAL)`、无 cache。
- **根因**：随包 `resources\python\python.exe` 继承解压目录 Low Mandatory Level → 低完整性进程，无法在普通完整性的 `%APPDATA%\…\kbs\…\files\cache` 创建解析缓存 → Python `PermissionError [WinError 5]` → sidecar 把未预期异常包成 `-32099 sidecar 内部异常` → 全部 parse 失败（0 块 0 向量）。上一轮 launcher 只复制了 exe+ort，没复制 python runtime。
- **修复**：`services.rs::bundled_python_exe` 在 sidecar 启动前把 `<resources>/python`（38MB/961 文件）复制到 `<app_data>/python-runtime`（由普通完整性应用进程创建 → Medium），带 `.source-stamp` 源未变不重复复制；`sidecar_config` 优先用复制后的 python.exe（env 覆盖仍优先）。
- **验证**：Medium 副本 sidecar 对用户 KB 实际文件 parse → OK 45 blocks，AppData cache 写入成功；Low 标签原副本 → PermissionError（复现根因）；新包 launcher 启动 → `%APPDATA%\com.perknowbase.desktop\python-runtime` 已生成（962 文件）、窗口正常。
- **新版**：704649184 B，SHA-256 `bde864162a33cee0b6ef0055d93527f2f97953ccd066c5001449ef74623215a2`；`-Smoke` exit 0 / ok=true。旧失败库需删除后重建（或重建索引）；刷新不会自动重试 failed 文件。

---

## 16. 融合与同步并发 / SYNC_IN_PROGRESS 修复（2026-12-27 晚，DEC-20261227-73）

- **现象**：融合“验收-其他类型”到“验收1”一度 0/10、切页后忙碌；很久后融合成功，但刷新目录页报 `SYNC_IN_PROGRESS`。
- **现场证据**：merge_op 20:07:30→20:14:08（6m38s）；**融合进行中** 20:10:38 的 manual sync_task 一直 `running`（total=0,done=0,finished_at=NULL）→ 内存 running_task_id 被占用 → 之后所有刷新 SYNC_IN_PROGRESS。根因：kb_merge 未停 watcher、运行中 sync 任务不受控；sync_trigger 在 KB Busy（融合/重建）时仍会启动同步 → 并行用同一索引/嵌入资源 → 同步卡死。
- **修复**：`sync_trigger` 检查 `kb.list()` 的 `KbStatus::Busy` → `KB_BUSY`；`kb_merge`/`kb_rebuild` 前 `ensure_sync_idle`（有同步任务 → KB_BUSY）并 `sync.stop` 停 watcher；UI 两处刷新遇 `SYNC_IN_PROGRESS` 改为“等待已有同步任务完成后再刷新”。
- **速度说明**：4 md 建库 ~18s（首次模型加载）；融合 6m38s 主要来自 548 页 PDF（~5m18s：解析 ~107s + 2256 块嵌入）与 xlsx ~51s —— 属 CPU 嵌入耗时，非卡死。
- **限制**：旧卡住状态需重启应用清除（内存态）；融合/重建期间刷新会提示 KB_BUSY；性能未优化（可后续复用源库索引/并行嵌入）。
- 验证：fmt/clippy、UI 65、E2E 24、typecheck/lint；新包 **704656354 B，SHA-256 `c3704c24fa3f831e023411a9f06f0ce42fa873d93299e28f62f6532ff7c052e2`**，`-Smoke` exit 0 / ok=true。