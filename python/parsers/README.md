# python/parsers — 解析 sidecar（C）

> W1 状态：**真实解析 txt / md / json / code / ipynb**（native 直读）+ 解析缓存写入；PDF/docx/html/csv/xlsx/图片在 W4 由 MinerU 适配器接入。
> 协议：NDJSON JSON-RPC（契约 §6）；产物：`ParsedDocument`（data-model §2.4）；缓存：§7。
> 契约指针：contracts/interface-contracts.md §6、contracts/data-model.md §2.4/§5.2/§7、contracts/schemas/sidecar.schema.json。

## 1. 职责与边界

| 做 | 不做 |
|---|---|
| 收 Rust 的 NDJSON 帧，返回 `ParsedDocument`（§2.4） | 不写 kb.sqlite3、不连 Qdrant、不改 files/ 下原文件（BAN-10） |
| 协议版本协商、health 探活、cancel、shutdown（§6.2–§6.4） | 不做端口/进程管理（Rust 侧 `crates/pipeline` 负责） |
| native 直读：txt/md/json/code/ipynb | 不解析 PDF/Office/图片（W4 MinerU；当前显式回 `PARSE_UNSUPPORTED`） |
| 只写调用方给的 `cache_dir`（§7：`parsed.json` + `meta.json`，原子替换） | 不校验路径（BAN-12：canonicalize + 前缀校验在 Rust 侧） |
| stdout 只输出协议帧，日志走 stderr（UTF-8） | 不在 stdout 打任何调试信息（BAN-10 的传输侧） |

## 2. 模块

| 文件 | 作用 |
|---|---|
| `src/perknow_parsers/protocol.py` | NDJSON 帧编解码、信封校验、§6.3 错误码 ↔ app_code 映射、32 MiB 单行上限 |
| `src/perknow_parsers/models.py` | 契约报文的 dataclass（ParsedDocument/Block/ParseWarning/SourceLocation/ParseOptions 等），枚举大小写与 §2.4/§5.2 一致 |
| `src/perknow_parsers/native_parser.py` | txt/md/json/code/ipynb 的纯函数解析（块类型、`source_location`、warnings） |
| `src/perknow_parsers/cache.py` | 缓存目录/选项哈希、`parsed.json` + `meta.json` 原子写入（§7） |
| `src/perknow_parsers/server.py` | 方法分发、initialize 守卫、cancel、shutdown、native/echo/golden 三种模式 |
| `src/perknow_parsers/__main__.py` | stdio 入口（`python -m perknow_parsers`） |
| `tests/` | 协议/模型/解析/缓存/分发/黄金报文单测（stdlib unittest） |

W4 待建（同一目录，见 docs/project-structure.md §4.3）：`mineru_adapter.py`（四档模式 + 定位符）。

## 3. 怎么跑

无第三方运行时依赖（pyproject.toml 的 `dependencies = []`）：

```bash
# A. 不安装，直接用源码
PYTHONPATH=python/parsers/src python -m perknow_parsers --log-level info

# B. 可编辑安装（生成 perknow-parsers 命令）
python -m pip install -e python/parsers
perknow-parsers --mode native
```

stdin 每行一帧请求，stdout 每行一帧响应；退出码 `0`（正常/EOF/shutdown）、`2`（帧级协议错误，Rust 侧应重启）。

模式：

| 模式 | 行为 | 用途 |
|---|---|---|
| `--mode native`（默认） | 真实解析 txt/md/json/code/ipynb 并写 `cache_dir`；其它格式回 `-32011` | 生产/Rust 联调 |
| `--mode echo` | initialize/health/cancel/shutdown 按契约回固定值；parse_file 返回 `blocks=[]` + `FALLBACK` | 只验证 stdio 与错误码 |
| `--mode golden` | 回放 `tests/mocks/sidecar/` 的契约样例（替换 file_id/rel_path/kind） | 给 Rust/D 做协议级 mock |

- `initialize` 的 `supported_formats` 上报的是 **FileKind 取值**（`text/markdown/json/notebook/code`）；`mineru_version` 在 W4 前为 `unavailable`（不假装有 PDF/Office 能力）。
- `parse_file` 的 `format` 接受 FileKind 或常见扩展名（`md/txt/ipynb/py/...`）；扩展名→kind 的映射也在 Rust 侧 `kinds.rs` 保留一份（评审项 C-9 待 0.1.2 定稿）。
- 编码：UTF-8（含 BOM）优先，失败退 GB18030 并加 `FALLBACK` 警告，再不成功用有损 UTF-8。

## 4. 怎么测

```bash
# 从仓库根跑（CI 同命令）
python -m unittest discover -s python/parsers/tests -t python/parsers -v
```

- 89 项单测覆盖：帧编解码/错误映射、native 解析（段落/标题/围栏/列表/ipynb cell/json/代码）、缓存写入、server native 端到端（缓存命中、缺文件 -32012、格式不支持 -32011、坏 ipynb -32010）。
- 装了 `jsonschema` 时 `test_golden.py` 按 schema 校验黄金报文；没装则用仓库内置校验器（不把降级当已通过）。
- CI 作业 `python (sidecar)` 已跑同一命令（`.github/workflows/ci.yml`）。

## 5. 黄金报文与 fixtures

- 报文样例：`tests/mocks/sidecar/`（唯一来源，见该目录 README）。改样例必须同 PR 改 `tests/test_golden.py` 的覆盖断言。
- 输入样例文件：`tests/integration/fixtures/`（PC-03）；`native` 解析器对它们的输出已与 manifest 期望对齐。

## 6. 明确不做（W1）

PDF/docx/html/csv/xlsx/图片解析、OCR、MinerU 四档模式、并发 worker（`max_parallel` 只上报，排队在 Rust 侧，§6.4）、cancel 中断正在跑的 native 解析（同步短任务，到达时通常已完成；Rust 侧按 `CANCELLED` 处理）。

## 7. 待定契约（0.1.2，见 DEC-20261211-33）

- `options` 的 `mode/keep_cache` 与 Rust `mineru_mode/cache_enabled` 的映射（C-1）。
- `cancel.params.id` 与信封 `id` 同名 → 建议 `target_id`（C-4）。
- 标准 JSON-RPC 错误码（-326xx）缺 app_code 映射（C-8）。
- `format` 取值集（FileKind vs 扩展名）（C-9）。
- 本实现同时接受 `id`/`target_id`，并在 `data.reason` 带 `reason` 字段，便于契约定稿后只改文档。

## 8. 禁令自检

BAN-10（不写库/不连 Qdrant/不改原文件）、BAN-12（路径校验在 Rust）、BAN-16（日志不含正文/绝对路径）、BAN-19（代码与样例不含本机绝对路径）、BAN-20（无新增依赖）。
