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
| 首次检索（冷） | `build=0.1ms`，`total=12ms`（启动后 `prewarm` 会进一步隐藏首次推理） |
| 极简混合（命令路径） | p50 ≈ 12–17ms，p95 ≈ 16–22ms（**P-01 预算 500ms**，余量充足） |
| 仅 BM25 / 仅向量 | p50 ≈ 1.5ms / 3.3ms |
| 文本查询嵌入（未缓存） | p50 ≈ 5–7ms；图片查询（CLIP 文本塔）p50 ≈ 10–20ms |
| 5 并发 · 同一查询（缓存命中） | p50 ≈ 9–15ms（与单标签同量级，p50 比值 ≈ 0.8–1.1×） |
| 5 并发 · 不同查询（唯一一次） | p50 ≈ 32–40ms，p95 ≈ 100ms 级（单会话 ONNX 串行推理 + 机器后台负载导致尾延迟抖动） |
| Qdrant 快照（2 命名向量 on_disk） | `qdrant.snapshot` ≈ **856 MiB**（`content` 768 + `image` 512 各约 428 MiB 页文件；小库同样大小，绝大多数是零页） |
| Tantivy 快照 | ≈ 0.14 MiB |
| 导出 zip | 打包 ≈ 3.9s，zip ≈ **1.8 MiB**（Deflate 压掉零页），`.export-tmp` 临时峰值 ≈ 858 MiB（另 Qdrant 服务端快照短暂约 856 MiB） |
| 导入 | 解包 ≈ 2.4s + 恢复索引 ≈ 9.5s（Qdrant 上传/还原为主）= ≈ 12s |

> 注意：测量期间本机曾存在其它高 CPU 后台负载，尾延迟（p95）波动较大；p50 与功能结论稳定。
> **P-04 说明**：同一查询的 5 标签并发 p50 与单标签同量级；不同查询时因单进程 ONNX `Session` 需串行
> 推理（已加查询缓存 + 1ms 动态合批），p50 比值约 2–3×，未稳定达到「≤ 单标签 1.5×」的字面要求，
> 但绝对延迟仍远低于 P-01 预算；详见 `decisions.md` DEC-20261226-63 与 STATUS §5。
