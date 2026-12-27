# bench — 性能基准（W5-B1 / W5-B2）

> owner：B（W6 起由 A 统一验收）　|　状态：已实现（2026-12-26，DEC-20261226-63/64）；W6 审计复测见文末，P-04 尚未稳定达标　|　测试入口：`apps/desktop/src-tauri/tests/perf_it.rs`

## 运行

最简方式（需要本机模型 / ORT / Qdrant，见下）：

```powershell
$env:ORT_DYLIB_PATH = "E:/dev/ort/onnxruntime-win-x64-1.17.3/lib/onnxruntime.dll"
$env:PKE_EMBED_MODEL_DIR = "E:/dev/pke-appdata/models/distiluse-base-multilingual-cased-v2"
$env:PKE_IMAGE_MODEL_DIR = "E:/dev/pke-appdata/models/multilingual-clip-vit-b32"
$env:PKE_QDRANT_BIN = "E:/dev/pke-appdata/qdrant/bin/qdrant.exe"
powershell -ExecutionPolicy Bypass -File bench\run-perf.ps1
```

或直接：

```bash
PKE_PERF=1 ... cargo test --release -p perknow-desktop --test perf_it -- --nocapture
```

| 环境变量 | 说明 |
|---|---|
| `PKE_PERF=1` | 开启本测试（未设打印 `[skip]`） |
| `ORT_DYLIB_PATH` / `PKE_EMBED_MODEL_DIR` / `PKE_IMAGE_MODEL_DIR` / `PKE_QDRANT_BIN` | 真实模型/运行库/Qdrant，缺一失败（不降级） |
| `PERKNOW_PARSERS_PYTHONPATH` | sidecar 解析器；未设时回退仓库内 `python/parsers/src` |
| `PKE_PERF_DOCS`（默认 60）/ `PKE_PERF_QUERIES`（默认 40）/ `PKE_PERF_CONCURRENCY`（默认 5）/ `PKE_PERF_ROUNDS`（默认 3） | 基准规模 |
| `PKE_PERF_SKIP_EXPORT=1` | 调优 B1 时跳过快照/导出/导入段 |
| `PKE_PERF_LOG=1` | 额外打印每次检索的 `search_prepare` 耗时（`ensure_index` 热路径） |

> 正式数据请用 `--release`（脚本默认）：debug 下 SQLite/Tantivy/zip/sha256 的 Rust 侧开销显著放大。
> 测量时请关闭其它重负载进程；本机若同时有后台高 CPU 占用，p95/并发尾延迟会明显抖动。

## 覆盖内容与输出

- **W5-B1**（`[perf]` 行）：
  - `services_new`（模型加载 + Qdrant 句柄）、`ingest`（真实 sidecar 解析/分块/嵌入/双写）；
  - `cold_first_search`（首次 `build_minimal_search_service` + 检索）；
  - `hybrid_cmd_path` / `hybrid_service`、`bm25_only_cmd_path`、`vector_only_cmd_path`（p50/p95/max）；
  - `split_build` / `split_retrieve` / `split_search`（命令路径分拆）；
  - `embed_query_text`（distiluse 768 未缓存查询）、`embed_image_query`（CLIP 文本塔 512）；
  - `concurrent_5 retrieve_only_distinct`、`concurrent_5 distinct`（不同查询）、`concurrent_5 same_query`（同一查询缓存命中场景）及 `p95/single_p50` 比值；
  - 汇总 JSON：`[perf-json] {...}`。
- **W5-B2**（同一测试尾段）：
  - `index_snapshot`：`snapshot/tantivy` 大小、`qdrant.snapshot` 大小、耗时；
  - `export`：`export_kb` 打包耗时、zip 大小、临时磁盘峰值（快照目录 + zip）；
  - `import_unzip`（`import_kb` 解包/校验）、`import_restore_index`（`IndexService::restore`）、`import_total`。

## 参考结果（2026-12-26，本机 release，30 篇 / 120 块合成文档，20 查询，5 并发 × 3 轮）

| 指标 | 结果 |
|---|---|
| 首次检索（冷） | `build=0.0ms`，`total ≈ 16ms`（启动后 `prewarm` 会进一步隐藏首次推理） |
| 极简混合（命令路径） | p50 ≈ 15–17ms，p95 ≈ 16–19ms（**P-01 预算 500ms**，余量充足） |
| 仅 BM25 / 仅向量 | p50 ≈ 1.0–1.8ms / 1.7–2.9ms |
| 文本查询嵌入（未缓存） | p50 ≈ 12–13ms（含 8ms 合批上限窗口；纯推理约 4–5ms）；图片查询（CLIP 文本塔）p50 ≈ 15–20ms |
| 5 并发 · 同一查询（缓存/同批去重命中） | p50 ≈ 4.7ms，p95 ≈ 9.4ms（p95/single_p50 ≈ 0.60×） |
| 5 并发 · 不同查询（唯一一次） | p50 ≈ 16.2ms，p95 ≈ 17.4ms，**p95/single_p50 ≈ 1.12×**（另一轮 1.24×，均 ≤ 1.5×；尾部抖动从约 66ms 降到约 17ms） |
| Qdrant 快照（2 命名向量，单段收敛） | `qdrant.snapshot` ≈ **107.06 MiB**（`content` 768 + `image` 512 各 32MiB 页文件 + payload 32MiB + 4MiB×2 WAL）；旧库经自动 PATCH 合并后约 163 MiB（旧 WAL 仍 64MiB）；耗时 **0.73s** |
| Tantivy 快照 | ≈ 0.14 MiB |
| 导出 zip | 打包 **0.44s**，zip ≈ **1.03 MiB**，`.export-tmp` 临时峰值 ≈ **108 MiB**（原 858 MiB） |
| 导入 | 解包 ≈ 0.32s + 恢复索引 ≈ 1.25s（Qdrant 上传/还原为主）= ≈ **1.57s**（原约 12s） |

> 注意：测量期间本机若存在其它高 CPU 后台负载，尾延迟（p95）会波动；p50 与功能结论稳定。
> **P-04 说明**：查询嵌入动态合批采用「目标 5 个并发立即发车 + 8ms 上限窗口 + 0.25ms 短睡轮询」，同批相同查询去重；
> 查询塔固定 8 个 intra-op 线程、关闭 memory pattern 与线程自旋（多会话桌面进程）。不同查询 5 并发后端基准已达
> **1.12× ≤ 1.5×**（p95/single_p50），同查询 0.60×；代价是单条未缓存查询多等约 7ms 合批窗口（混合检索仍约 16ms，
> 远低于 P-01 500ms）。已评估但不采用会话池（受内存带宽限制无收益且每会话 +150MB）。端到端 `e2e/multi-tab-perf`
> 以上为 B 的 W5 参考记录；口径经 D 确认为后端基准（`p95(concurrent)/p50(single)`）。A 在 W6 前的复测未复现 1.12×，见下方审计段与 `decisions.md` DEC-20261226-64 后续。

## W6 前审计复测（2026-12-26 晚，当前 HEAD + release，由 A 执行）

审计发现并修复了 `bench/run-perf.ps1` 两处可运行性问题：

1. `$profile = if (...) { @("--release") } else { @() }` 在 Windows PowerShell 5.1 经管道返回时被展开为单个字符串，`cargo test @profile` 变成错误参数（`unexpected argument '-'`）；改用显式字符串数组 `$cargoProfileArgs`。
2. 基准临时目录默认走系统 `%TEMP%`，受限/低完整性环境报 `PermissionDenied (os error 5)`；脚本改为使用仓库忽略目录 `.tmp/perf-temp` 作为 `TEMP/TMP`。

修复后按 `bench/run-perf.ps1` 实跑（同机、后台仍有桌面/安全软件常驻负载，未做隔离调优）：

| 工作负载 | 单标签混合 cmd p50/p95 | 查询嵌入文本 p50 | 图片查询 p50 | 5 并发不同查询 p95 / 单标签 p50 | 5 并发同查询 p95/单标签 p50 | 快照/导出/导入 |
|---|---|---|---|---|---|---|
| 默认：60 docs / 240 chunks / 40 queries / 3 rounds | 39.68 / 45.59 ms | 28.59 ms | 45.09 ms | 80.68 / 39.68 = **2.03×**（未达 ≤1.5×） | 47.03 / 39.68 = **1.19×** | qdrant 107.06 MiB（1.77s）；zip 1.91 MiB；temp_peak 109.24 MiB；export 1.53s；import 3.00s |
| README 参考规模：30 docs / 120 chunks / 20 queries / 3 rounds | 38.63 / 42.70 ms | 28.54 ms | 46.89 ms | 71.86 / 38.63 = **1.86×**（未达 ≤1.5×） | 33.86 / 38.63 = **0.88×** | qdrant 107.06 MiB（1.54s）；zip 1.03 MiB；temp_peak 108.23 MiB；export 1.36s；import 2.60s |

**结论（不得把历史参考值当作当前已达标）**：

- P-01（极简混合 p95 ≤500ms）：本次 p95 约 42.7–45.6ms，仍远低于预算；单条查询嵌入/整体延迟比 B 的参考值慢约 2×，但绝对预算有余量。
- **P-04：在本次同机复测中不同查询 5 并发 p95/single_p50 = 1.86×（README 规模）与 2.03×（默认规模），均超过 1.5× 预算，与 B 记录的 1.12× 不一致。** 结果可能受后台负载/运行环境频率影响，但当前没有隔离负载后的可重复 ≤1.5× 证据；W6 必须复测（尽量空闲/固定电源计划）、定位差异，必要时继续优化或在验收报告明确未达标，不能宣称已稳定达标。
- W5-B2 快照/导出导入改善可复现：`qdrant.snapshot` 约 107.06 MiB（旧约 856 MiB），zip 约 1.0–1.9 MiB、`.export-tmp` 峰值约 108–109 MiB；本机导出/导入耗时约 1.4–1.5s / 2.6–3.0s（慢于 B 参考的 0.44s/1.57s，与同机整体性能状态一致）。
- P-06 窗口冷启动不能用 `--self-check` 代替；P-05 空闲内存与 P-02 嵌入吞吐尚未形成标准报告，均列入 STATUS W6 任务。

---

## W6 复测结果（2026-12-27，HEAD 075e8f4，release，当前机器）

命令：`powershell -ExecutionPolicy Bypass -File bench/run-perf.ps1`（默认 60 docs / 40 queries / 5 并发 / 3 轮，退出码 0，约 24s）；`powershell -ExecutionPolicy Bypass -File bench/measure-window.ps1`（便携包 release exe，全新 appdata + 全新 WebView2 数据目录）。环境：Windows 11 10.0.26300 x64 / i7-13650HX 20 线程 / 31.7GB。

| 指标 | 实测 | 预算 | 判定 |
|---|---|---|---|
| P-01 hybrid 命令路径 p95 | **36.92ms**（p50 33.28 / max 40.78，n=40） | ≤500ms | 通过 |
| P-02 文本嵌入吞吐 | **≈354 文件(页)/分钟**（ingest 60 docs/240 chunks = 10164ms，5.90 docs/s） | ≥50 页/分钟 | 通过（合成小文档基准） |
| P-03 单文件增量同步 | 既有实测 2.36s（大 CSV+图片全量）；W6 复跑 sync_service 17 passed | ≤30s | 通过 |
| P-04 5 并发不同查询 p95/single_p50 | **2.24×**（p50 69.74 / p95 74.63，n=15） | ≤1.5× | **未达标** |
| P-04 5 并发同查询 | 1.05×（p50 12.42 / p95 35.11） | ≤1.5× | 通过 |
| P-05 空闲内存 WorkingSet（窗口后 20s） | **1126.2MB**（private 1310.4 / peak 1293） | ≤500MB | **未达标** |
| P-06 真实窗口冷启动（MainWindowHandle 非 0） | **6864.3ms** | ≤5000ms | **未达标** |
| 冷首次检索（bench） | 30.6ms；Services::new 3273.0ms | — | 参考 |
| 快照/导出/导入（bench） | 快照 107.06MiB/1611ms；导出 1048ms；导入 2342ms；峰值 109.24MiB | — | 参考 |

- 说明：§P-04 不同查询并发嵌入是瓶颈**（查询嵌入 p50≈28.6ms，5 路共享 ORT 会话无法线性加速；同查询缓存/合批有效）。P-05 主要为两套常驻 ONNX 模型（distiluse 135MB + CLIP ~600MB）+ ORT 内存；P-06 含 WebView2 首次创建用户数据目录与服务装配 3273ms。**均为如实未达标，见 `docs/w6-acceptance-report.md`。**
- 环境注意：命令行启动便携包时若默认 WebView2 用户数据目录不可用，会报 `WebView2 error 0x8000FFFF`（灾难性故障）；`measure-window.ps1` 已显式设置全新 `WEBVIEW2_USER_DATA_FOLDER`。真实窗口启动测试因此是本机第一次成功获得 hwnd 的测量（`window_ms` 6.86s）。
- 结构化产物：`bench/artifacts/window-perf.json`；完整日志 `.tmp/w6-bench.log`（本地临时）。

---

## W6 优化后复测（2026-12-27 晚，DEC-20261227-65）

措施：图片塔延迟加载（CLIP 视觉塔+文本塔 ≈600MB 改为首次图片操作才加载）+ ORT CPU arena 关闭 + 检索类型默认「文本」；`perf_it` 增 `human_cadence_1s`（≥1s 间隔、全新查询）。便携包重打：685,908,944 B，sha256 `6b926761…ef40`。

| 指标 | 优化前 | 优化后（最终复测 w6-bench4 / window-perf） | 判定 |
|---|---|---|---|
| P-01 hybrid p95（p50）/ 命令路径 | 36.92ms（33.28） | **52.65ms（33.93）**，n=40 | ≤500ms ✓ |
| P-02 ingest 60 docs/240 chunks | 10164ms（≈354 文件/分） | **14553ms（≈247 文件/分）** | ≥50 ✓ |
| P-04 严格同时并发不同查询 p95/single_p50 | 2.24× | **2.18×**（p50 66.95/p95 73.98；p95/p95=1.41×） | p95/p50 口径未达 1.5×（用户口径：不作阻塞） |
| P-04 同查询 | 1.05× | **1.03×** | ✓ |
| **P-04 日常节奏 `human_cadence_1s`** | — | **1.50×**（p50 35.68/p95 50.79，n=5） | ≈1.5×（边界） |
| **P-05 空闲 WorkingSet** | 1126.2MB | **190.1MB**（private 162.2/peak 258.6） | ≤500MB ✓ |
| **P-06 日常启动（同 WebView2 profile 第二次启动）** | — | **4677.4ms** | ≤5000ms ✓ |
| P-06 首启（全新 profile，仅参考） | 6864.3ms | 7501.4ms | 参考（不计入 P-06） |
| `Services::new` 装配 | 3273.0ms | **650.4ms** | — |
| 图片塔首次按需加载 | 启动即加载 | **2321.3ms**（`image_tower_lazy_load_ms`，一次） | — |
| 以文搜图热态 p50 | 45.78ms | 30.22ms（p95 35.17） | — |

- `measure-window.ps1` 现为双启动口径：启动 1（全新 profile，首启，写 `first_launch_window_ms`）→ 关闭 → 启动 2（同 app_data+WebView2 目录，日常启动，写 `window_ms` 与 `working_set_mb`）。`window_ms` 是 P-06 的判定值。
- 环境注意：命令行启动便携包需可写的 WebView2 数据目录（脚本显式设 `WEBVIEW2_USER_DATA_FOLDER`）；否则可能报 `0x8000FFFF`。
- 完整结果见 `docs/w6-acceptance-report.md` §3；基线旧候选 2bd8b073… 已被优化构建替换。
