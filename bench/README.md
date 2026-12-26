# bench — 性能基准（W5-B1 / W5-B2）

> owner：B　|　状态：已实现（2026-12-26，DEC-20261226-63）　|　测试入口：`apps/desktop/src-tauri/tests/perf_it.rs`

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
> 口径仍由 D 确认；详见 `decisions.md` DEC-20261226-64 与 STATUS §5。
