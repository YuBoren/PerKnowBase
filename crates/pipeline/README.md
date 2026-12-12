# perknow-pipeline（L2）

> owner：C　|　状态：W1 已实现（sidecar 解析客户端 + 确定性分块 + 嵌入数据通路 + ONNX 推理）　|　契约：见下

## 职责

- `SidecarParser`：实现 `DocumentParser`，spawn `python -m perknow_parsers --mode native`，
  按 `interface-contracts.md` §6 走 NDJSON JSON-RPC（initialize/health/parse_file/cancel/shutdown）。
- `RecursiveChunker`：实现 `Chunker`，纯函数、确定性分块，块带 `source_location`。
- `HashingEmbedder`：实现 `Embedder`，批量产出 `EmbeddedChunk { record, vector }`（确定性占位实现，见 DEC-20261211-32）。
- `OnnxEmbedder`：实现 `Embedder`，用 `ort` 加载 ONNX 模型做批量推理（W1 占位小模型；W2 换语义模型，见 DEC-20261211-34）。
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

let embedder = OnnxEmbedder::from_model_path(
    "/path/to/model.onnx",
    "embeddinggemma-2-768", // 写入 EmbeddingRecord.model_id
    768,
)?;
let embedded = embedder.embed_chunks(&chunks).await?;
```

- **运行库**：ONNX Runtime ≥1.17 的动态库（`onnxruntime.dll` / `libonnxruntime.so` / `libonnxruntime.dylib`）。
  探测顺序：`PERKNOW_ORT_DYLIB` → `ORT_DYLIB_PATH` → 可执行文件目录 → 当前目录 → `PATH`；
  找不到时返回 `MODEL_NOT_READY`（先探测再调 ort，避免缺库 panic）。
- **W1 占位模型**：`OnnxEmbedder::interim()` 加载 `models/text-projection-64-768.onnx`
  （64 维词法特征 → 768 维投影；**不是语义模型**，仅跑通推理通路；W2 换 semantic 模型）。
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
- 许可：`LICENSES/THIRD-PARTY.md` §1（ort/ort-sys/libloading）、§4（ONNX Runtime 运行库与模型）

## 模块

| 文件 | 作用 |
|---|---|
| `src/ports.rs` | `DocumentParser` / `Chunker` / `Embedder` 端口（§3.5，两处偏差见 DEC-32） |
| `src/parser.rs` | `SidecarParser`：解析编排、缓存命中、参数映射、错误转 `AppError` |
| `src/sidecar.rs` | 进程启动、单飞请求、取消、超时、崩溃重启、stderr 转发（§6） |
| `src/chunker.rs` | 确定性分块（段落→换行→硬切，代码块按行）、`source_location`、heading_path |
| `src/embedding.rs` | `HashingEmbedder`、`EmbeddedChunk`、词法特征/归一化/记录构造（ONNX 复用） |
| `src/onnx.rs` | `OnnxEmbedder`：运行库探测、`ort` 会话、`spawn_blocking` 批量推理、错误映射 |
| `models/` | W1 占位模型 `text-projection-64-768.onnx` + 生成脚本（固定种子、可重建，见 `models/README.md`） |
| `src/kinds.rs` | `FileKind` ↔ wire 取值 / 扩展名映射 |

## 测试

```bash
# 单测：kinds / chunker / embedding / cache 目录与选项哈希
cargo test -p perknow-pipeline
# 集成：真实 Python sidecar（md/ipynb → ParsedDocument → 缓存命中 → 分块）
cargo test -p perknow-pipeline --test sidecar_roundtrip
# 集成：ONNX 占位模型推理（缺 ORT 动态库时打印 skip）
cargo test -p perknow-pipeline --test onnx_interim
```

- 集成测试依赖 `python`/`python3` 能 import `perknow_parsers`（测试自动设 `PYTHONPATH=python/parsers/src`）；
  找不到解释器或 sidecar 起不来时打印 `skip` 并跳过（其余错误一律失败）。
- 本机沙箱禁止链接器（`link.exe`/`rust-lld` 均被拒），Rust 侧只能做 `rustc --emit=metadata` 与
  `clippy-driver` 静态检查；**测试以 CI 为准**（见 `STATUS.md` §5）。

## 约定

- 公共 API 只从 `src/lib.rs` `pub use` 导出，禁止外部访问私有模块（BAN-09）。
- 错误一律返回 `perknow_contracts::AppError`，不在库里 `unwrap`/`expect`（测试除外）。
- 日志不含正文、密钥、绝对路径（BAN-16）；sidecar stderr 只按行转发到 `tracing`。
- 新增依赖必须先 DEC + 登记 `LICENSES/`（BAN-20）；`ort` 已按 DEC-20261211-34 引入，`image` 仍待 W4。
