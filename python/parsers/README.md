# python/parsers — 解析 sidecar（owner：C）

> W5 状态：**native 模式解析除 `other` 外的全部 FileKind**——txt/md/json/code/ipynb（W1）+ PDF/docx/HTML/CSV/XLSX/图片（W4-C1，DEC-20261221-56）+ 大文件质量/性能收敛（W5-C2，DEC-20261226-60）；
> 解析缓存写入按 data-model §7（含 Windows 长路径保护，DEC-20261221-57）；抽取图写 `<cache_dir>/assets/`。
> 协议：NDJSON JSON-RPC（契约 §6）；产物：`ParsedDocument`（data-model §2.4）。
> 契约指针：`contracts/interface-contracts.md` §6、`contracts/data-model.md` §2.4/§5.2/§7、`contracts/schemas/sidecar.schema.json`。

## 1. 职责与边界

| 做 | 不做 |
|---|---|
| 收 Rust 的 NDJSON 帧，返回 `ParsedDocument`（§2.4） | 不写 kb.sqlite3、不连 Qdrant、不改 files/ 下原文件（BAN-10） |
| 协议版本协商、health 探活、cancel、shutdown（§6.2–§6.4） | 不做端口/进程管理（Rust 侧 `crates/pipeline` 负责） |
| native 解析全部格式（见 §3）；写出 `parsed.json`/`meta.json` + 抽取图 assets | 不集成 MinerU（后续可选增强）；OCR 为【扩展】 |
| 只写调用方给的 `cache_dir`（§7 缓存 + `assets/`） | 不校验路径（BAN-12：canonicalize + 前缀校验在 Rust 侧） |
| stdout 只输出协议帧，日志走 stderr（UTF-8） | 不在 stdout 打任何调试信息 |

## 2. 模块

| 文件 | 作用 |
|---|---|
| `src/perknow_parsers/protocol.py` | NDJSON 帧编解码、信封校验、错误码映射、32 MiB 单行上限 |
| `src/perknow_parsers/models.py` | 契约报文 dataclass（ParsedDocument/Block/ParseWarning/SourceLocation/…） |
| `src/perknow_parsers/errors.py` | `NativeParseError`（native_parser / native_formats 共用，避免循环导入） |
| `src/perknow_parsers/native_parser.py` | 文本类格式（txt/md/json/code/ipynb）+ 入口 `parse_native` / `parse_native_bytes`、kind 解析与 `EMPTY_TEXT` 兜底 |
| `src/perknow_parsers/native_formats.py` | W4-C1：PDF（pypdf）/DOCX（python-docx）/XLSX（openpyxl）/HTML（html.parser）/CSV（csv）/图片（IMAGE 块）与内嵌图抽取 |
| `src/perknow_parsers/cache.py` | 缓存目录/选项哈希、原子写 `parsed.json`+`meta.json`、`write_assets`、Windows `\\?\` 长路径保护 |
| `src/perknow_parsers/server.py` | 方法分发、initialize 守卫、native/echo/golden 三模式；binary/文本分支、assets 写 cache_dir |
| `src/perknow_parsers/__main__.py` | stdio 入口（`python -m perknow_parsers`） |

## 3. 支持的格式（native）

| kind | 解析 | 输出/定位 |
|---|---|---|
| text / markdown / json / code / notebook | W1 规则（段落/标题/围栏/列表/JSON 校验/ipynb cell） | `SourceLocation.text` / `notebook` |
| PDF | pypdf 逐页 `extract_text()`；`options.page_range` 1-based 闭区间 | 每页一个有文本的 TEXT 块，`SourceLocation.pdf(page=1-based)`；`page_count`=总页数；**W5：单页抽取异常 → 该页 `PARTIAL` 警告（带 page 定位）并继续其余页**；加密→`PARSE_FAILED(encrypted_pdf)`，坏文件→`invalid_pdf`；无文本→`EMPTY_TEXT` |
| DOCX | python-docx `iter_inner_content()`（正文顺序）：Heading 1..6/Title→TITLE(level)，List Bullet/Number/Paragraph→LIST，其余→TEXT；表格→TABLE(`sheet="table-N"`)；空段落跳过 | **逻辑行号** `SourceLocation.text`（每段落/表格行占连续逻辑行；docx 无页码）；内嵌 `word/media/*.{png,jpg,jpeg}`→IMAGE(`assets/docx-N.ext`，仅 cache 打开时) |
| XLSX | openpyxl `read_only=True, data_only=True` | 每 sheet 一个 TABLE 块（`TableData.sheet=sheet 名`、rows 字符串化：None→""、整数不带 .0、日期 isoformat）；`SourceLocation.table(sheet)`（row/col=None）；空 sheet 也给空 TABLE 块（chunker 不产块）；坏文件/旧 `.xls`→`PARSE_FAILED(invalid_xlsx)` |
| CSV | stdlib csv | 一个 TABLE 块，`sheet=rel_path 文件名`，rows=全部记录（行宽不足补 ""、末尾全空行丢弃）；`SourceLocation.table(sheet,row=0)`；空→EMPTY_TEXT；**W5：解析期间字段上限临时 ≥16 MiB（解析后恢复），大单元格不再报 invalid_csv** |
| HTML | stdlib html.parser：h1-6→TITLE(level)、p/blockquote→TEXT、li→LIST、pre→CODE、tr→TEXT（单元格 " | "）；script/style/noscript/template 丢弃 | 源码真实行号 `SourceLocation.text`；`<title>` 只在正文无块时兜底（避免与 `<h1>` 重复）；`<table>` 行按 TEXT |
| image（jpg/jpeg/png） | 不读像素、不 OCR | 单个 IMAGE 块：`text=None`、`image.rel_path=rel_path`、`SourceLocation.image(rel_path)`、无警告 |
| other | 不支持 | `PARSE_UNSUPPORTED`（reason=format_not_supported） |

- **抽取图资产**：`parse_native_bytes` 返回 `assets`（`assets/<name>` → bytes）；server 仅当 `cache_enabled 且 cache_dir 非空` 时写 `<cache_dir>/assets/` 并让文档带抽取图 IMAGE 块（`SourceLocation.image(file="assets/...")`）；cache 关闭/无 cache_dir 时不产出抽取图块。PDF 内嵌图只抽 png/jpg（pypdf `page.images`；其它编码静默跳过）。
- **定位约定**：`SourceLocation` 的变体与契约 §2.3 一致；DOCX 的逻辑行号/HTML 的行号是“可回指到文档行”的最佳努力（由 DEC-20261221-56 记录）。
- 错误：`PARSE_FAILED`（-32010）、`PARSE_UNSUPPORTED`（-32011）、`PATH_NOT_FOUND`（-32012）；依赖缺失 → `PARSE_FAILED` reason=`parser_dependency_missing`（懒 import，缺依赖不影响文本格式）。

## 4. 依赖（BAN-20，见 DEC-20261221-56 / LICENSES §1b）

```toml
pypdf==7.4.2            # BSD-3-Clause  PDF 文本层抽取/页数
python-docx==1.2.0      # MIT            DOCX
openpyxl==3.1.5         # MIT            XLSX
lxml==5.3.0             # BSD-3-Clause   python-docx 的 XML 解析（传递）
typing_extensions==4.16.0  # PSF-2.0     python-docx 传递
et-xmlfile==2.0.0       # MIT            openpyxl 传递
```

这些只在独立 Python sidecar 进程里使用（stdio JSON-RPC），不链接进 Rust 二进制。CI 的 `python (sidecar)` 作业用 `pip install -e python/parsers` 自动安装；Rust 的 `rust` 作业若未安装，`multiformat_fixtures` 会打印 skip（W4 解析回归以 python 作业为准）。HTML/CSV 用标准库。

## 5. 怎么跑 / 怎么测

```bash
# 不安装直接跑源码（文本格式无需第三方依赖；PDF/docx/xlsx 需先 pip install -e python/parsers）
PYTHONPATH=python/parsers/src python -m perknow_parsers --log-level info

# 测试（仓库根；CI 同命令）
python -m unittest discover -s python/parsers/tests -t python/parsers -v
python tests/integration/fixtures/check_fixtures.py
```

- **112 单测**：协议/模型/缓存/分发/黄金报文 + native 文本 + W4 格式（`test_native_formats.py`：CSV 行宽/sheet、HTML script 丢弃与 title 兜底、PDF page_range/加密、DOCX 抽取图/with_assets、server 写 assets、cache 长路径/资产路径守卫）+ **fixtures 回归**（`test_integration_fixtures.py` 按 manifest 断言 12 个样例的 block_types/text_contains/page_count/warnings/table/images）。
- **W5-C2 大文件测试**（`test_w5_quality.py`，9 条）：CSV 20001×8 行（~1.4MB 文本）/30 万字符单元格；XLSX 多 sheet 3000+500 行；PDF 80 页（80 个 pdf 定位块）；DOCX 600 段+120×4 表；HTML 4000 块；2 MiB 伪 PNG 仅元数据 IMAGE 块（不解码像素）；坏的大 xlsx/pdf/docx 在同一 server 依次 `PARSE_FAILED` 后好文件仍可解析。预算宽松（CSV <12s、XLSX <20s、PDF <20s、DOCX <15s、HTML <8s、image <1s）；本机实测 CSV ~92ms、XLSX ~605ms、PDF ~102ms、DOCX ~1756ms、HTML ~128ms、image ~0.1ms（仅指示性，耗时打印 stderr `[perf]`）。缓存长路径：`test_cache.py::test_write_assets_supports_long_paths_and_replaces_atomically`。
- **Rust 端到端**：`crates/sync/tests/sync_service.rs::large_csv_and_image_sync_through_real_sidecar_within_budget`（真实 sidecar，5001 行 CSV+约 1MB 图片：本机全量同步 ~2.36s，≤30s NFR-01；二次 no-op ~75ms）。
- 缓存：`parsed.json` + `meta.json` 原子写；**W4-C2** 修复 Windows 下 `<cache>/.../<hash>/parsed.json.tmp-<pid>` 超过 MAX_PATH(260) 导致的本机 sidecar round-trip INTERNAL：`cache._long_path` 对长路径加 `\\?\` 前缀（mkdir/write/replace/read_meta/write_assets），返回的 cache_path 仍为原路径。
- 模式：`--mode native`（默认，真实解析全部格式）；`--mode echo`（空块+FALLBACK）；`--mode golden`（回放 `tests/mocks/sidecar/`）。
- `initialize.supported_formats` 现为 11 个 FileKind（除 other）；`mineru_version` 在 native 模式下仍报 `unavailable`。

## 6. 明确不做 / 后续

- MinerU 适配（`mineru_adapter.py`，四档模式/PDF OCR/复杂版式）不在 W4-C1；PDF 仅文本层（扫描件 → `EMPTY_TEXT`，OCR 为扩展）。
- 旧 `.xls` 尽力而为（当前 openpyxl 打不开 → `PARSE_FAILED`）；PPT/图片内文字 OCR 不做。
- 并发 worker / 空闲回收（W2/W4 由 Rust 侧单飞排队；`max_parallel` 只上报）、cancel 中断正在跑的 native 解析（同步短任务；Rust 侧按 CANCELLED 处理）。
- 文档内抽取图目前只覆盖 DOCX/PDF 的 png/jpg（复杂 EMF/WMF 不抽）；PDF 大文档/加密/字体编码差异的鲁棒性后续可换 MinerU/OCR 增强。
