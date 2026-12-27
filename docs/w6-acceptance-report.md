# W6 验收报告（Phase-1 验收交付）

> 依据：`立项报告草稿.md`「需求分析：验收目标（功能需求及非功能需求）」「目标达成判定」。
> 日期：2026-12-27　执行：A（W6 全部任务）　代码基线：`075e8f4`（ybr；W6 验收脚本/文档改动见 git log）
> 环境：Windows 11 家庭版 10.0.26300 x64；Intel i7-13650HX（20 逻辑核）；31.7 GB RAM；无 GPU 依赖；本地 LLM `http://localhost:8080`（llama.cpp，`qwen3-5-4B-Q4_K_M.gguf`）。
> 结论先行：**NFR-01 部分达标（P-01/P-02/P-03 通过；P-04 并发比未达标）**；**P-05 空闲内存、P-06 冷启动未达标**（实测值见下）；**NFR-02 规模未验证**；其余 NFR 由设计与已有测试证据支持或部分验证。未达标项如实记录，未用历史参考值替代。

---

## 1. 验收范围与判定口径

| 项 | 说明 |
|---|---|
| 功能需求（FR-01..FR-17） | 以既有自动化测试（cargo/pnpm/python/E2E mock）与本次 `E:\test\测试数据` 实测为证据；真实桌面 UI 人工逐项走查（W6-A2/A6）由用户手动完成，报告列出状态与手动清单。 |
| 非功能需求（NFR-01..NFR-10） | 逐项给出：指标 / 方法 / 实测或证据 / 判定（达标 / 部分 / 未达标 / 未验证）。 |
| P-01..P-06 | 本次实测命令：`bench/run-perf.ps1`（release）、`bench/measure-window.ps1`（便携包 release exe）。 |

**本次实测环境为当前机器（可能有后台进程/电源策略影响）**；CPU 为 20 逻辑核移动端 i7，非固定电源计划；复现命令见各节。

---

## 2. 非功能需求结果总表

| 编号 | 指标（摘要） | 结果 | 判定 |
|---|---|---|---|
| NFR-01 性能 | 极简 p95 ≤ 500ms；嵌入 ≥ 50 页/分钟；单文件增量 ≤ 30s；5 并发 ≤ 1.5× 单标签 | P-01 **36.92ms p95** ✓；P-02 **≈354 文件/分钟** ✓；P-03 ≤30s ✓（既有 2.36s 实测，含 5001 行 CSV+1MB 图片）；P-04 不同查询 **2.24×** ✗（同查询 1.05× ✓） | **部分达标** |
| NFR-02 规模 | ≥1 万文件/库；≥10 个本地库 | 本次仅 60 文件基准与 2 库单测；**万文件/10 库未实测** | **未验证** |
| NFR-03 可用性 | 崩溃不损坏；RTO≤10min、RPO=最近成功同步/导出 | 事务/WAL/校验和账本、merge 回滚、取消清理、快照恢复测试通过；**未做 kill -9 / 断电演练与 RTO/RPO 计时** | **部分验证** |
| NFR-04 一致性 | 单机最终一致、同步幂等、检索用最近成功索引、SQLite 事务 | sync 17 集成全过（幂等重放/取消重入队/失败重试）；merge 5 测试（回滚）；storage/kb/settings/history 单测 36 项全过 | **达标（自动化证据）** |
| NFR-05 扩展性 | 解析器/嵌入模型/向量库/LLM API 可替换；插件化格式 | 端口化（DocumentParser/Embedder/IndexService/LlmGateway/SecretProvider）；模型经环境变量 profile 切换（W5-A3）；**插件化仅扩展点，无外部插件 SDK** | **设计满足 / 插件化有限** |
| NFR-06 安全隐私 | 本地存储；密钥加密；默认不外传；启用外部 API 前提醒 | keyring 系统凭据库（仅 has_key 回写）；export_json/import_json 测试：不含明文密钥、手写 api_key 被拒；外部 LLM 默认 enabled=false，需设置页显式启用 | **达标（自动化证据）** |
| NFR-07 可观测性 | 本地日志、任务进度、索引状态、错误提示 | 本地 logs/、kb://op-progress/op-done、sync://progress、index status、AppError user_message_key+重试；UI 展示项由人工走查确认 | **达标（机制）/ UI 人工确认** |
| NFR-08 兼容性 | Win10 21H2+/11；Ubuntu22.04+/Fedora38+；PC 优先 | Windows 11 实测（自检/启动）；Ubuntu 仅 CI 编译与测试通过；**Win10、Ubuntu 桌面、Fedora 未实机验证**；E2E 为 mock 22 通过（历史证据） | **部分验证** |
| NFR-09 可维护性 | 成熟工具链、模块边界、许可证记录、商业友好许可 | fmt/clippy 全 workspace 通过；5 个校验脚本 PASS；LICENSES 已复核（W5-A2，含 ORT/Qdrant/模型/Python/前端）；纯 MIT/Apache/BSD 等 | **达标** |
| NFR-10 部署与离线 | 桌面安装包；除 LLM API 外断网可用 | **便携包**（非 MSI/NSIS）：`dist/PerKnowBase-0.1.0-win-x64.zip` 685,885,716 B SHA-256 `2bd8b073…f5a7`，解压自检 exit 0/ok=true；除 LLM 外均为本机进程/文件；**未做物理断网实测**；本地 LLM `localhost:8080` 探活 200 | **基本达标（未断网实测；无安装器）** |

---

## 3. 性能验收（NFR-01 / P-01..P-06）

### 3.1 实测命令与环境

```powershell
# 先设置四个环境变量（ORT 1.17.3 / distiluse / CLIP / qdrant.exe），再运行：
powershell -ExecutionPolicy Bypass -File bench/run-perf.ps1        # 默认 60 docs / 40 queries / 5 并发 / 3 轮
powershell -ExecutionPolicy Bypass -File bench/measure-window.ps1  # 便携包真实窗口冷启动 + 空闲内存
```

- 便携包：`dist/PerKnowBase-0.1.0-win-x64/`（release exe 29,883,392 B；ORT 1.17.3 + Qdrant 1.20.4 + distiluse int8 + CLIP int8）。
- 机器：见文首；本次 `bench/run-perf.ps1` 退出码 0，日志 `.tmp/w6-bench.log`；结构化结果 `bench/artifacts/window-perf.json`（窗口/内存）。

### 3.2 P-01 极简检索延迟（≤500ms）

| 路径 | n | p50 | p95 | max |
|---|---|---|---|---|
| hybrid 命令路径（含服务耗时） | 40 | 33.28ms | **36.92ms** | 40.78ms |
| hybrid service 返回 | 40 | 33.00ms | 36.00ms | 40.00ms |
| bm25_only 命令路径 | 10 | 3.31ms | 4.13ms | 4.13ms |
| vector_only 命令路径 | 10 | 3.86ms | 4.49ms | 4.49ms |
| 冷首次检索（构建检索服务 + 首次查询） | — | — | 30.6ms | — |
| 服务装配 `Services::new`（含模型加载） | — | — | 3273.0ms | — |

**判定：P-01 达标（p95 36.92ms ≪ 500ms）。** 首启装配/冷启动不计入单次查询 p95；冷首次检索 30.6ms 远低于预算。

### 3.3 P-02 文本嵌入吞吐（≥50 页/分钟）

`[perf] ingest docs=60 files=60 chunks=240 elapsed=10164ms` → **60 文件 / 10.164 s = 5.90 文件/秒 ≈ 354 文件(页)/分钟**（含 sidecar 解析+分块+嵌入+索引写入的完整建库路径，按每文件≈1 页保守计）。
**判定：达标（约 7× 余量）。** 说明：基准文档为合成小文档（60 docs/240 chunks），不等价于万页真实 PDF；真实多格式解析性能见 W5-C2（5001 行 CSV + 1MB 图片全量同步 2.36s）。

### 3.4 P-03 单文件增量同步 ≤30s

- W5-C2 实测（`crates/sync/tests/sync_service.rs` 大 CSV+图片）：全量同步约 **2.36s**（≤30s），单文件增量远小于此。
- 本次复跑 `cargo test -p perknow-sync --test sync_service`：**17 passed**（主动/被动增删改移、幂等重放、取消重入队恢复、flaky index 重试→stale→恢复、真实 sidecar 大文件）。
- **判定：达标（既有实测 2.36s，测试保持通过）。**

### 3.5 P-04 5 标签并发检索（≤单标签 1.5×）

| 场景 | n | p50 | p95 | 相对单标签 p50（33.28ms） |
|---|---|---|---|---|
| 5 并发不同查询（命令路径） | 15 | 69.74ms | **74.63ms** | **2.24× ✗** |
| 5 并发同查询 | 15 | 12.42ms | 35.11ms | 1.05× ✓ |
| 5 并发 retrieve_only（不同查询） | 15 | 76.95ms | 84.26ms | 2.31× ✗ |

`concurrent_p95_over_single_p50 = 2.24`、`concurrent_same_query_p95_over_single_p50 = 1.05`。
**判定：未达标（不同查询 5 并发 p95 为单标签 p50 的 2.24 倍 > 1.5 倍）。** 同查询因嵌入缓存去重达标。
W5 审计曾测 1.86×/2.03×，本次复测 2.24×（同查询 1.05×）：**不同查询的并发嵌入+检索竞争是真实瓶颈**（文本查询嵌入单次 p50≈28.6ms，5 路并行共享 ORT 会话/线程池无法线性加速）；B 的 W5-B1 优化（查询缓存/动态合批）主要惠及相同查询。该指标在 W6 未做代码级优化（如实记录未达标，保留复现命令）。建议后续：跨查询查询嵌入批处理/多线程 ORT session，或由评审确认并发目标口径。

### 3.6 P-05 空闲内存（≤500MB）与 P-06 冷启动（≤5s）

`bench/measure-window.ps1`（全新 `PERKNOW_APP_DATA` + 随包资源自动发现 + 全新 `WEBVIEW2_USER_DATA_FOLDER`；启动便携包内 release exe）：

| 指标 | 实测 | 预算 | 判定 |
|---|---|---|---|
| 冷启动到主窗口出现（MainWindowHandle 非 0） | **6864.3 ms** | ≤5000ms | **未达标** ✗ |
| 空闲内存 WorkingSet（窗口出现后静置 20s） | **1126.2 MB**（私有内存 1310.4 MB，峰值 1293 MB） | ≤500MB | **未达标** ✗ |
| 窗口出现瞬间 WorkingSet | 11.2 MB | — | 窗口出现时模型尚未加载 |
| prewarm 日志 | text=14.2ms、image=22.5ms、qdrant=4165.0ms、total=4201.7ms | — | — |

**说明**：P-05 的 1126MB 主要来自常驻的 ONNX 文本(135MB)+CLIP 图片塔(~600MB) 权重与 ORT 运行时内存（WebView2 子进程另计）；在“启动即加载两套模型、支持图片向量”的既定设计下必然超过 500MB。P-06 的 6.86s 包含 WebView2 首次创建全新用户数据目录 + 进程启动 + 服务装配（3273ms）+ 窗口创建，未达 5s。**这两项 W6 未做优化，如实判定未达标**；若需达标需产品取舍：延迟加载图片塔/更激进的量化、先出窗口后装配等，或由评审放宽预算。
**环境备注**：若未显式设置 `WEBVIEW2_USER_DATA_FOLDER` 且默认 WebView2 用户数据目录不可用，从命令行启动便携包可能报 `WebView2 error 0x8000FFFF（灾难性故障）`（本次自动化环境遇到；测量脚本已显式指定全新可写目录）。如遇启动失败可设 `WEBVIEW2_USER_DATA_FOLDER=<可写目录>`。

---

## 4. 其余非功能需求证据

### 4.1 本次实际运行的测试/校验（2026-12-27）

| 检查 | 结果 |
|---|---|
| `cargo test -p perknow-storage` / `-p perknow-settings` / `-p perknow-kb` / `-p perknow-history` | 分别 12 / 6 / 13 / 5 passed，0 failed |
| `cargo test -p perknow-sync --test sync_service` | 17 passed（幂等重放/取消恢复/失败重试/真实 sidecar 大文件） |
| `cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings` | 通过 |
| `validate-contracts / check-deps / check-boundaries / check-migrations / check-licenses` | 全部 PASS |
| 便携包自检 `PerKnowBase.exe --self-check`（解压包 + 全新 appdata） | exit 0；ok=true；model=distiluse-base-multilingual-cased-v2-int8；dim=768；supports_images=true；image_model_id=multilingual-clip-vit-b32-int8；probe_dim=768；qdrant_present=true（W5 收口与本次复核） |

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
- 平台：本机 Windows 11 x64 实测通过自检与真实窗口启动（设置 WebView2 目录后）；Ubuntu 仅通过 CI（rust/onnx 作业编译+测试）；Win10/Fedora/Ubuntu 桌面未实机验证。

---

## 5. 功能需求（FR）证据摘要（用户手动验收用）

| FR | 结论/证据 |
|---|---|
| FR-01 建库与副本隔离 | `kb` 单测：创建→注册→重启后重开→删除；失败清理、root_dir 写最终目录；E2E kb-manage（mock）。手动：真实 UI 点一遍。 |
| FR-03/04 多格式 + 图片 | **本次用 `E:\test\测试数据` 实测 native 解析：22/22 文件成功、861 块、0 警告、0 失败**（txt×2、md×5、docx×3、pdf×2、xlsx、csv、html、json、cpp、h、jpg×2、png×2）；另有 Python 112 测试 + 12 fixtures + 真实 sidecar 集成。图片语义检索由 CLIP 向量化（需 Qdrant），真实 UI 搜图人工走查。 |
| FR-05/06/07 三模式 | Rust 集成 + E2E mock；真实 LLM 见 4.4；引用/降级/历史快照由 W4 验收与单测覆盖。 |
| FR-08 增量同步 | sync 17 集成通过（本次复跑）。 |
| FR-09 导入导出 | **本次 bench 实测（含索引快照）**：导出 zip 1.92MiB（424 entries/108.1MiB raw）耗时 1048ms、快照 107.06MiB 耗时 1611ms、临时峰值 109.24MiB；导入 2342ms（解压 558ms + restore 1783ms）。完整导出包（便携包/真实库）人工步骤见 `6。 |
| FR-10 融合 | 后端 5 测试（复制/移动/冲突/回滚/取消）通过；UI 无融合入口（手动/命令行跳过）。 |
| FR-11 多库切换、FR-12 多标签、FR-13 历史、FR-15 设置、FR-16 LLM 网关 | 既有 E2E mock 22 通过（W5）；设置密钥单测；真实桌面 UI 由用户手动。 |

---

## 6. 仍需人工完成的验收项（清单）

1. **真实桌面 UI 走查**（`docs/w4-manual-acceptance.md`、`tests/e2e/compat-checklist.md`）：建库→三模式检索/引用跳转→多格式/图片弹层→历史完整复现→设置导入导出→导出回导→自动监听。普通模式启动用 `scripts\run-desktop.ps1`（便携包可直接运行 `dist\PerKnowBase-0.1.0-win-x64\PerKnowBase.exe`）。
2. **管理员 UAC（兼容清单 B1–B4）**：A1–A5/B1–B4 逐项勾选回填 `compat-checklist.md`。
3. **P-04 决策**：是否接受“不同查询 5 并发 2.24×”未达标（建议如实记录或安排下一轮优化）；同查询 1.05× 达标。
4. **P-05/P-06 决策或优化**：空闲内存 ~1.1GB、冷启动 ~6.9s 超预算，需产品取舍；可在用户会话复测：`powershell -File bench/measure-window.ps1`。
5. **测试数据在真实应用中的搜索/总结**：用 `E:\test\测试数据` 建库后用本地 LLM（localhost:8080）验证总结模式（建议 max_tokens≥512）。
6. **物理断网**：关闭网络后验证除 LLM 外可用（本机 127.0.0.1 服务不受影响）。
7. **NFR-02 规模**：万文件库 / 10 库的真实压力测试（本次未验证）。
8. **跨平台**：Win10、Ubuntu 桌面、Fedora 实机（本次仅 Windows 11 + CI Ubuntu 编译测试）。

---

## 7. 可复现命令

```powershell
# 性能（release，需 ORT_DYLIB_PATH / PKE_EMBED_MODEL_DIR / PKE_IMAGE_MODEL_DIR / PKE_QDRANT_BIN）
powershell -ExecutionPolicy Bypass -File bench/run-perf.ps1
# 真实窗口冷启动/空闲内存（便携包 release exe）
powershell -ExecutionPolicy Bypass -File bench/measure-window.ps1 -OutFile bench/artifacts/window-perf.json
# 便携包+自检
powershell -ExecutionPolicy Bypass -File scripts/package-windows.ps1 -SkipBuild -Smoke
```

本次测试数据解析（22/22）为一次性脚本（`.tmp/w6_parse_testdata.py`，未入库），公式：按扩展名分派 `perknow_parsers.native_parser.parse_native` / `parse_native_bytes`，对 `E:\test\测试数据` 下全部 22 个文件解析并统计 `blocks`/`warnings`/异常。

---

## 8. 结论

- **通过**：NFR-01 的 P-01（p95 36.92ms）、P-02（≈354 文件/分钟）、P-03（≤30s，既有 2.36s 实测）；NFR-04/06/09 自动化证据充分；NFR-10 便携包自检通过；NFR-05/07 机制具备。
- **未达标（如实）**：**P-04 不同查询 5 并发 2.24× > 1.5×**；**P-05 空闲内存 1126MB > 500MB**；**P-06 冷启动 6.86s > 5s**。
- **未验证/部分**：NFR-02 规模（万文件/10 库）；NFR-03 的 RTO/RPO 断电演练；NFR-08 Win10/Ubuntu 桌面/Fedora 实机；物理断网；真实桌面 UI 人工验收（用户手动）。
- 本报告不修改需求/验收标准；未达标项给出实测数值、复现命令与可选改进方向，供验收裁决。
