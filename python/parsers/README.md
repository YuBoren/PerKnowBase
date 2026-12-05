# python/parsers — MinerU sidecar（C）

> Phase-0 只做**协议骨架**：NDJSON JSON-RPC 编解码、方法分发、错误码映射、黄金报文回放。
> **不做真实解析**（MinerU 在 Phase-1 接入，见 docs/project-structure.md §8 步骤 4 与 任务分工建议.md §四 W1）。
> 契约指针：contracts/interface-contracts.md §6、contracts/data-model.md §2.4/§7、contracts/schemas/sidecar.schema.json。

## 1. 职责与边界

| 做 | 不做 |
|---|---|
| 收 Rust 的 NDJSON 帧，返回 ParsedDocument（§2.4） | 不写 kb.sqlite3、不连 Qdrant、不改 files/ 下原文件（BAN-10） |
| 协议版本协商、health 探活、cancel、shutdown（§6.2–§6.4） | 不做端口/进程管理（A 的 Rust 侧负责） |
| 只写 cache_dir（Phase-1 起，布局见 data-model §7） | 不校验路径（BAN-12：canonicalize + 前缀校验在 Rust 侧） |
| stdout 只输出协议帧，日志走 stderr | 不在 stdout 打任何调试信息（BAN-10 的传输侧） |

## 2. 模块

| 文件 | 作用 |
|---|---|
| src/perknow_parsers/protocol.py | NDJSON 帧编解码、信封校验、§6.3 错误码 ↔ app_code 映射、32 MiB 单行上限 |
| src/perknow_parsers/models.py | 契约报文的 dataclass（ParsedDocument/Block/ParseWarning/SourceLocation/ParseOptions 等），枚举大小写与 §2.4/§5.2 一致 |
| src/perknow_parsers/server.py | 方法分发、initialize 守卫、cancel、shutdown、golden 回放 |
| src/perknow_parsers/__main__.py | stdio 入口（`python -m perknow_parsers`） |
| tests/ | 协议/模型/分发/黄金报文单测（stdlib unittest） |

Phase-1 待建（同一目录，见 docs/project-structure.md §4.3）：`mineru_adapter.py`、`native_parser.py`、`cache.py`。

## 3. 怎么跑

无第三方运行时依赖（pyproject.toml 的 `dependencies = []`），两种方式：

```bash
# A. 不安装，直接用源码
PYTHONPATH=python/parsers/src python -m perknow_parsers --log-level info

# B. 可编辑安装（会生成 perknow-parsers 命令）
python -m pip install -e python/parsers
perknow-parsers --mode echo
```

stdin 每行一帧请求，stdout 每行一帧响应；退出码 `0`（正常/EOF/shutdown）、`2`（帧级协议错误，Rust 侧应重启）。

模式：

| 模式 | 行为 | 用途 |
|---|---|---|
| `--mode echo`（默认） | initialize/health/cancel/shutdown 按契约回固定值；parse_file 返回 `blocks=[]` + `FALLBACK` 警告（明确表示“没解析”） | 打通 stdio 与错误码 |
| `--mode golden` | 回放 tests/mocks/sidecar 下的契约样例（`<method>.response.json`），并按请求替换 file_id/rel_path/kind | 给 Rust/D 做协议级 mock，避免 mock 与真实协议漂移 |

## 4. 怎么测

```bash
cd python/parsers
python -m unittest discover -s tests -t . -v
```

- 装了 `jsonschema` 时，tests/test_golden.py 会用 contracts/schemas/sidecar.schema.json 做深度校验；没装则按内置结构检查跑并 **skip** 深度校验（不把降级当已通过）。
- CI 目前没有 python 作业（.github/workflows/ci.yml 只覆盖 Rust/前端/契约/guards），**A 待补**；在补齐前，本目录的单测靠人工在 PR 的 `How tested:` 里贴结果。

## 5. 黄金报文与 fixtures

- 报文样例：`tests/mocks/sidecar/`（唯一来源，见该目录 README）。改样例必须同 PR 改 `tests/test_golden.py` 的覆盖断言。
- 输入样例文件：`tests/integration/fixtures/`（PC-03），不是报文。

## 6. Phase-0 明确不做

真实 PDF/docx/xlsx 解析、OCR、缓存读写、并发线程池（`max_parallel` 只上报不排队；排队在 Rust 侧，§6.4）。

## 7. 契约评审项（C 提出的缺口）

见 docs/contract-review-0.1.0.md §4.5。与实现直接相关的三条：

- **C-1**：`ParseOptions` 线上字段是 `mode`/`keep_cache`（§6.2），Rust 类型是 `mineru_mode`/`cache_enabled`（§2.16）。映射只写在 `models.ParseOptions.from_wire/to_wire` 一处。
- **C-3**：§6.2 的 parse_file 参数缺 `rel_path`，而 ParsedDocument.rel_path 必填。本骨架按“补入 rel_path”实现；A 若驳回，删 models.ParseFileParams.rel_path 与样例里该字段即可。
- **C-7**：-32001 在 §6.3 映射到 `PARSER_UNAVAILABLE`（retryable=true），但 §6.5 说 MAJOR 不匹配应“拒绝启动”，重试无意义。本骨架在 `data.retryable` 显式给 `false`，等 A 在契约里定稿。

## 8. 禁令自检

BAN-10（不写库/不连 Qdrant/不改原文件）、BAN-12（路径校验在 Rust）、BAN-16（日志不含正文/绝对路径）、BAN-19（代码与样例不含本机绝对路径）、BAN-20（无新增依赖）。
