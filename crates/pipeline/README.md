# perknow-pipeline（L2）

> owner：C　|　状态：W5 完成（sidecar 解析客户端 + 确定性分块 + 文本语义 ONNX + 多语种 CLIP 图片塔 + 查询缓存/合批 + 占位兼容）　|　契约：见下

## 职责

- `SidecarParser`：实现 `DocumentParser`，spawn `python -m perknow_parsers --mode native`，
  按 `interface-contracts.md` §6 走 NDJSON JSON-RPC（initialize/health/parse_file/cancel/shutdown）。
- `RecursiveChunker`：实现 `Chunker`，纯函数、确定性分块，块带 `source_location`。
- `OnnxEmbedder`：实现 `Embedder`，用 `ort` 加载 ONNX 模型做批量推理。**生产装配用 `OnnxEmbedder::semantic_model_with_vision(text_dir, image_dir)`**：文本 `distiluse-base-multilingual-cased-v2` int8（768 维，DEC-20261219-48）+ 多语种 CLIP 图片塔（文本塔 distilbert + CLIP ViT-B/32 视觉塔，512 维，DEC-20261221-53）；`semantic_model(dir)` 仅文本（测试/纯文本场景，`supports_images=false`）。
- `BertWordPiece`：纯 Rust BERT WordPiece 分词（`distiluse` 模型用；无额外依赖）。
- `HashingEmbedder` / `OnnxEmbedder::interim`：W1 占位（确定性词法哈希 / 线性投影），仅保留给测试与兼容，**不再用于生产装配**（DEC-20261211-32）。
- **W4-C1 多格式（DEC-20261221-56）**：sidecar native 现支持除 `other` 外全部 FileKind——text/md/json/code/ipynb + PDF(pypdf)/docx(python-docx)/html/csv/xlsx/图片；`supports_native(kind)` 仅 `other` 为 false（`kinds.rs`）。定位：PDF=`pdf(page 1-based)`；CSV/XLSX=`table(sheet[,row])`；DOCX=文档顺序逻辑行号 `text`；HTML=源码真实行号；图片=`image(file)`（独立图=rel_path；抽取图=`assets/...`，写 `<cache_dir>/assets/`，仅 cache 打开时）。Python 依赖与许可见 DEC-20261221-56、LICENSES §1b、`python/parsers/pyproject.toml`。
- `RecursiveChunker`：W4-B2 起 `BlockType::Image` 产出单个 `chunk_type=image` 块（`content=image.rel_path`、`SourceLocation::Image`），语义向量由 `embed_image_chunks` 从像素计算；`kb::ingest` 与 `sync` 的 worker 都按 `chunk_type` 分流文本/图片嵌入（W4-C1 补 sync）。
- 解析缓存：按 `data-model.md` §7 计算目录并读取 `parsed.json`（写入由 sidecar 完成，§6.4.7）。

## 用法（由外壳/编排层装配）

```rust
use perknow_pipeline::{
    Chunker, DocumentParser, ParserConfig, RecursiveChunker, SidecarConfig, SidecarParser,
};

// 开发态：PYTHONPATH 指向 python/parsers/src；生产换成打包后的 sidecar 可执行文件。
let mut sidecar = SidecarConfig::development(Some(python_src.clone()));
sidecar.program = "python".to_owned(); // Windows；Linux 用 "python3"
let parser = SidecarParser::new(ParserConfig::new(sidecar, storage_root.clone()));

let document = parser.parse(file_ref, parse_options, cancel_token).await?;
let chunks = RecursiveChunker.chunk(&kb_id, &document, &chunk_options)?;
let embedded = embedder.embed_chunks(&chunks).await?;
parser.shutdown().await?;
```

- `SidecarConfig` 的 `program/args/python_path` 全部由调用方注入，库内不硬编码路径（BAN-19）。
- `ParserConfig.storage_root` 是 `AppSettings.storage_root`；缓存根优先从 `abs_path` 反推
  （`<kb_root>/files/<rel_path>`），建库暂存目录 `<kb_id>.tmp/` 也成立。
- 解析取消：`parse` 期间检查 `CancelToken`，向 sidecar 发 `cancel`，2s 未完成则杀进程并返回 `CANCELLED`。

## ONNX 嵌入（OnnxEmbedder）

```rust
use perknow_pipeline::{Embedder, OnnxEmbedder};

// 模型目录：model_quantized.onnx + vocab.txt（见 scripts/fetch-embedding-model.ps1）
let embedder = OnnxEmbedder::semantic_model("/path/to/distiluse-base-multilingual-cased-v2")?;
let embedded = embedder.embed_chunks(&chunks).await?;
let query_vector = embedder.embed_query("苹果").await?;
```

- **运行库**：ONNX Runtime ≥1.17 的动态库（`onnxruntime.dll` / `libonnxruntime.so` / `libonnxruntime.dylib`）。
  探测顺序：`PERKNOW_ORT_DYLIB` → `ORT_DYLIB_PATH` → 可执行文件目录 → 当前目录 → `PATH`；
  找不到时返回 `MODEL_NOT_READY`（先探测再调 ort，避免缺库 panic）。
- **W3 语义模型**：`distiluse-base-multilingual-cased-v2-int8`（768 维，Apache-2.0，135 MB）。模型文件**不入库**，
  由 `scripts/fetch-embedding-model.ps1` 下载到本地目录（默认 `<app_data>/models/distiluse-base-multilingual-cased-v2/`，
  或 `PKE_EMBED_MODEL_DIR`）；推理接口 `input_ids` + `attention_mask` → `last_hidden_state` →
  attention-mask 加权 mean pooling → L2 归一化（每批 8 条，最长 512 token）。
- **W5-B1 查询缓存与动态合批**：`OnnxEmbedder` 对文本/图片查询文本各维护 64 槽 LRU 缓存（同实例重复查询直接返回同一向量）；并发 `embed_query`/`embed_image_query` 请求由后台线程合并成一次 ONNX 推理（`Session` 需 `&mut` 串行）：目标 5 个并发立即发车、8ms 上限窗口、0.25ms 短睡轮询（避开 Windows `Condvar` 约 15.6ms 时钟粒度）、同批相同查询去重；查询塔会话固定 `intra_op_threads=clamp(logical/2,2,8)`、关闭 memory pattern 与线程自旋，结果与单条推理同向（`tests/query_batch.rs`）。文档批量嵌入仍走 `embed_chunks` 的 8 条/批。
- **W1 占位模型（兼容/测试）**：`OnnxEmbedder::interim()` 加载 `models/text-projection-64-768.onnx`
  （64 维词法特征 → 768 维投影；**不是语义模型**，生产装配不再使用）。
- **构建期不下载**：`ort` 采用 `load-dynamic`（DEC-20261211-34）；运行库由 W5 安装包分发并设置环境变量。
- 推理在 `spawn_blocking` 执行，`Session::run` 由 `Mutex` 串行；`EmbeddingRecord` 只存引用（§2.6），
  裸向量随 `EmbeddedChunk.vector` 交给索引（DEC-20261211-32）。

## 边界

- 允许依赖：`perknow-contracts`、`perknow-core`、`perknow-storage`（仅端口）
- 禁止：`tauri`、`qdrant-client`、`tantivy`、任一 L3；不得调用 `perknow-index`（BAN-13）
- 依赖方向与禁令：`contracts/architecture-boundaries.md` §2/§3.2；违规由 `scripts/check-deps.ps1`、`scripts/check-boundaries.ps1` 拦截。

## 契约指针

- `contracts/interface-contracts.md` §3.5（端口）、§6（sidecar 协议）、§3.0（方法语义）
- `contracts/data-model.md` §2.4（ParsedDocument/Block）、§2.5（DocumentChunk）、§2.6（EmbeddingRecord）、§7（缓存）
- 评审/遗留：`decisions.md` DEC-20261211-32（端口签名与嵌入数据类型）、DEC-20261211-33（sidecar 0.1.2 小项）、DEC-20261211-34（ort 与占位模型）
- 许可：`LICENSES/THIRD-PARTY.md` §1（ort/ort-sys/libloading、image 0.25）、§4（ONNX Runtime 运行库、文本语义模型 `distiluse-base-multilingual-cased-v2`、图片模型 `multilingual-clip-vit-b32`（文本塔 Apache-2.0 + CLIP ViT-B/32 MIT））

## 模块

| 文件 | 作用 |
|---|---|
| `src/ports.rs` | `DocumentParser` / `Chunker` / `Embedder` 端口（§3.5，两处偏差见 DEC-32） |
| `src/parser.rs` | `SidecarParser`：解析编排、缓存命中、参数映射、错误转 `AppError` |
| `src/sidecar.rs` | 进程启动、单飞请求、取消、超时、崩溃重启、stderr 转发（§6） |
| `src/chunker.rs` | 确定性分块（段落→换行→硬切，代码块按行）、`source_location`、heading_path |
| `src/embedding.rs` | `HashingEmbedder`、`EmbeddedChunk`、词法特征/归一化/记录构造（ONNX 复用） |
| `src/onnx.rs` | `OnnxEmbedder`：文本语义模型（WordPiece + mean pooling）+ 多语种 CLIP 图片塔（视觉塔预处理/推理 + 文本塔）、查询 LRU 缓存与 8ms/目标 5 动态合批（同批去重）、查询塔会话调优、占位模型、运行库探测、`ort` 会话、`spawn_blocking` 批量推理、错误映射 |
| `src/wordpiece.rs` | `BertWordPiece`：BERT normalizer + 预分词 + WordPiece（512 截断、特殊 token 校验） |
| `models/` | W1 占位模型 `text-projection-64-768.onnx` + 生成脚本（固定种子、可重建，见 `models/README.md`）；W3 语义模型不入库，由 `scripts/fetch-embedding-model.ps1` 获取 |
| `src/kinds.rs` | `FileKind` ↔ wire 取值 / 扩展名映射 |

## 测试

```bash
# 单测：kinds / chunker / embedding / cache 目录与选项哈希
cargo test -p perknow-pipeline
# 集成：真实 Python sidecar（md/ipynb → ParsedDocument → 缓存命中 → 分块）
cargo test -p perknow-pipeline --test sidecar_roundtrip
# 集成：W4-C1 多格式 fixtures 回归（真实 sidecar → ParsedDocument → RecursiveChunker → 缓存命中）
#   需要 python/parsers 的 W4 依赖（pip install -e python/parsers）；缺依赖时打印 skip（CI python 作业有 Python 版回归）
cargo test -p perknow-pipeline --test multiformat_fixtures -- --nocapture
# 集成：ONNX 占位模型推理（缺 ORT 动态库时打印 skip）
cargo test -p perknow-pipeline --test onnx_interim
# 集成：真实语义模型（需要 ORT_DYLIB_PATH + PKE_EMBED_MODEL_DIR；否则打印 skip）
cargo test -p perknow-pipeline --test semantic_embed -- --nocapture
# 集成：真实图片塔 + 以文搜图（需要 ORT_DYLIB_PATH + PKE_EMBED_MODEL_DIR + PKE_IMAGE_MODEL_DIR；否则 skip）
cargo test -p perknow-pipeline --test image_embed -- --nocapture
# 集成：查询缓存/动态合批一致性（真实模型；缺环境 skip）
cargo test -p perknow-pipeline --test query_batch -- --nocapture
```

- 集成测试依赖 `python`/`python3` 能 import `perknow_parsers`（测试自动设 `PYTHONPATH=python/parsers/src`）；
  找不到解释器或 sidecar 起不来时打印 `skip` 并跳过（其余错误一律失败）。
- 本机沙箱禁止链接器（`link.exe`/`rust-lld` 均被拒），Rust 侧只能做 `rustc --emit=metadata` 与
  `clippy-driver` 静态检查；**测试以 CI 为准**（见 `STATUS.md` §5）。

## 约定

- 公共 API 只从 `src/lib.rs` `pub use` 导出，禁止外部访问私有模块（BAN-09）。
- 错误一律返回 `perknow_contracts::AppError`，不在库里 `unwrap`/`expect`（测试除外）。
- 日志不含正文、密钥、绝对路径（BAN-16）；sidecar stderr 只按行转发到 `tracing`。
- 新增依赖必须先 DEC + 登记 `LICENSES/`（BAN-20）；`ort` 已按 DEC-20261211-34 引入，`image` 已按 DEC-20261221-53 引入（Python sidecar 依赖见 LICENSES §1b）。
