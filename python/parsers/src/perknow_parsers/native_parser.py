"""native 直读解析：txt / md / json / code / ipynb（data-model.md §2.4、§5.2）。

范围（W1，STATUS §3「C — 数据管线与同步」W1-C1）：

- 只做 native 直读；PDF/docx/html/csv/xlsx/图片在 W4 由 MinerU 适配器接手（本轮显式报 PARSE_UNSUPPORTED）。
- 输出必须满足 data-model.md §2.4：块有序、`source_location` 合法、警告码大写。
- 不读写磁盘：调用方读文件、写缓存；本模块是纯函数（便于单测与确定性验证）。

设计口径：

- 块 id 用 `b<order>`（确定性；契约只要求 string）。
- txt：按空行分段，一段一个 TEXT 块，行号覆盖该段。
- md：标题 → TITLE（带 level）；围栏代码 → CODE（text 只含代码体，行号覆盖围栏）；
  连续列表项 → LIST；其余连续非空行 → TEXT；未闭合围栏给 PARTIAL 警告。
- ipynb：一个 cell 至少一个块；code cell → CODE，markdown cell 复用 md 规则但定位改为
  notebook(cell, cell_kind)（行号不可回指，契约的 notebook 变体只有 cell）。
- json / code：整文件一个块（json 先校验语法；代码块由 Chunker 的 code_aware 再切）。
"""

from __future__ import annotations

import json
import re
from dataclasses import dataclass

from . import models, native_formats
from .errors import NativeParseError

#: native 解析器标识（写入 ParsedDocument.parser；缓存键的 parser_version 由调用方另行指定）。
NATIVE_PARSER_NAME = "native"
NATIVE_PARSER_VERSION = "1"
NATIVE_PARSER_MODE = "raw"
NATIVE_PARSER_INFO = models.ParserInfo(
    name=NATIVE_PARSER_NAME,
    version=NATIVE_PARSER_VERSION,
    mode=NATIVE_PARSER_MODE,
)

#: initialize.supported_formats 的取值（FileKind 字面；W4-C1 起 native 覆盖除 other 外的全部 kind）。
NATIVE_KINDS: tuple[str, ...] = (
    "text", "markdown", "pdf", "docx", "html", "csv", "xlsx", "json", "notebook", "code", "image",
)

#: 走二进制入口 parse_native_bytes 的 kind（其余 kind 走 parse_native(text)）。
BINARY_KINDS: frozenset[str] = frozenset({"pdf", "docx", "xlsx", "image"})

#: `format` 参数 → FileKind（同时接受 kind 字面与常见扩展名，见评审项 C-9）。
_FORMAT_ALIASES: dict[str, str] = {
    "text": "text",
    "txt": "text",
    "log": "text",
    "markdown": "markdown",
    "md": "markdown",
    "pdf": "pdf",
    "docx": "docx",
    "html": "html",
    "htm": "html",
    "csv": "csv",
    "xlsx": "xlsx",
    "xls": "xlsx",
    "image": "image",
    "png": "image",
    "jpg": "image",
    "jpeg": "image",
    "json": "json",
    "notebook": "notebook",
    "ipynb": "notebook",
    "code": "code",
}

#: 归入 FileKind.code 的常见源码扩展名。
_CODE_EXTENSIONS = frozenset(
    {
        "py", "rs", "js", "jsx", "ts", "tsx", "c", "h", "cc", "cpp", "hpp", "cxx",
        "java", "kt", "go", "rb", "php", "sh", "bash", "zsh", "ps1", "bat", "sql",
        "toml", "yaml", "yml", "lua", "swift", "cs", "m", "mm", "r", "pl", "scala",
    }
)

#: 仍不解析的 kind（other；直接报 PARSE_UNSUPPORTED，避免“解析出空块”）。
_DEFERRED_KINDS = frozenset({"other"})


@dataclass(frozen=True)
class NativeResult:
    """解析结果（不含 file_id/rel_path/时间，由调用方补齐）。"""

    kind: str
    blocks: tuple[models.Block, ...]
    warnings: tuple[models.ParseWarning, ...]
    page_count: int | None = None
    #: 抽取图资产（相对缓存目录的 assets/<name> → bytes；W4-C1）。
    assets: tuple[tuple[str, bytes], ...] = ()


def resolve_kind(format_text: str) -> str:
    """`format`（§6.2 参数）→ FileKind；不支持或未实现时报错。"""
    text = str(format_text or "").strip().lower().lstrip(".")
    if text in _FORMAT_ALIASES:
        return _FORMAT_ALIASES[text]
    if text in _CODE_EXTENSIONS:
        return "code"
    if text in _DEFERRED_KINDS:
        raise NativeParseError(
            f"format '{text}' is not supported by the native parser",
            code="PARSE_UNSUPPORTED",
            reason="format_not_supported",
        )
    raise NativeParseError(
        f"format '{text}' is not in the supported matrix",
        code="PARSE_UNSUPPORTED",
        reason="format_not_supported",
    )


def _block(
    order: int,
    block_type: str,
    text: str | None,
    location: models.SourceLocation,
    *,
    level: int | None = None,
    table: models.TableData | None = None,
    image: models.ImageRefData | None = None,
    metadata: dict | None = None,
) -> models.Block:
    return models.Block(
        block_id=f"b{order}",
        order=order,
        block_type=block_type,
        text=text,
        source_location=location,
        level=level,
        table=table,
        image=image,
        metadata=metadata,
    )


def _text_location(line_start: int, line_end: int) -> models.SourceLocation:
    return models.SourceLocation.text(max(1, line_start), max(line_start, line_end))


def _paragraphs(text: str) -> tuple[list[models.Block], list[models.ParseWarning]]:
    """txt：空行分段。"""
    lines = text.split("\n")
    blocks: list[models.Block] = []
    buffer: list[str] = []
    start: int | None = None
    for index, line in enumerate(lines, start=1):
        if line.strip():
            if start is None:
                start = index
            buffer.append(line)
        elif buffer and start is not None:
            blocks.append(_block(len(blocks), "TEXT", "\n".join(buffer), _text_location(start, index - 1)))
            buffer = []
            start = None
    if buffer and start is not None:
        blocks.append(_block(len(blocks), "TEXT", "\n".join(buffer), _text_location(start, max(start, len(lines)))))
    return blocks, []


_HEADING_RE = re.compile(r"^(#{1,6})\s+(.*?)\s*#*\s*$")
_FENCE_RE = re.compile(r"^\s*(`{3,}|~{3,})\s*([\w+.#-]*)\s*$")
_LIST_RE = re.compile(r"^\s*(?:[-*+]|\d{1,9}[.)])\s+")


def _markdown(text: str) -> tuple[list[models.Block], list[models.ParseWarning]]:
    """md：标题 / 围栏代码 / 列表 / 段落。"""
    lines = text.split("\n")
    total = len(lines)
    blocks: list[models.Block] = []
    warnings: list[models.ParseWarning] = []
    index = 0
    while index < total:
        line = lines[index]
        if not line.strip():
            index += 1
            continue

        fence = _FENCE_RE.match(line)
        if fence:
            marker = fence.group(1)
            lang = fence.group(2) or None
            start = index + 1
            body: list[str] = []
            closing = None
            cursor = index + 1
            while cursor < total:
                candidate = lines[cursor].strip()
                if candidate.startswith(marker[0] * len(marker)) and len(candidate) >= len(marker):
                    closing = cursor
                    break
                body.append(lines[cursor])
                cursor += 1
            end = (closing + 1) if closing is not None else total
            code = "\n".join(body)
            if code.strip():
                # 定位只覆盖代码体（不含围栏行），与 Chunker 的行号推算对齐。
                body_start = start + 1
                body_end = (end - 1) if closing is not None else total
                blocks.append(
                    _block(
                        len(blocks),
                        "CODE",
                        code.rstrip("\n"),
                        _text_location(body_start, max(body_start, body_end)),
                        metadata={"lang": lang} if lang else None,
                    )
                )
            if closing is None:
                warnings.append(
                    models.ParseWarning(
                        code="PARTIAL",
                        message="unclosed code fence; parsed to end of file",
                        source_location=_text_location(start, total),
                    )
                )
            index = (closing + 1) if closing is not None else total
            continue

        heading = _HEADING_RE.match(line)
        if heading:
            level = len(heading.group(1))
            title = heading.group(2).strip()
            if title:
                blocks.append(_block(len(blocks), "TITLE", title, _text_location(index + 1, index + 1), level=level))
            index += 1
            continue

        if _LIST_RE.match(line):
            start = index + 1
            items: list[str] = []
            cursor = index
            while cursor < total:
                current = lines[cursor]
                if not current.strip():
                    break
                if _LIST_RE.match(current):
                    items.append(current)
                elif items and current[:1] in (" ", "\t"):
                    items.append(current)
                else:
                    break
                cursor += 1
            blocks.append(_block(len(blocks), "LIST", "\n".join(items), _text_location(start, cursor)))
            index = cursor
            continue

        start = index + 1
        paragraph: list[str] = []
        cursor = index
        while cursor < total:
            current = lines[cursor]
            if not current.strip():
                break
            if _HEADING_RE.match(current) or _FENCE_RE.match(current) or _LIST_RE.match(current):
                break
            paragraph.append(current)
            cursor += 1
        if paragraph:
            blocks.append(_block(len(blocks), "TEXT", "\n".join(paragraph), _text_location(start, cursor)))
        index = max(cursor, index + 1)
    return blocks, warnings


def _json_document(text: str) -> tuple[list[models.Block], list[models.ParseWarning]]:
    try:
        json.loads(text)
    except json.JSONDecodeError as exc:
        raise NativeParseError(f"invalid JSON: {exc.msg}", reason="invalid_json") from exc
    if not text.strip():
        return [], []
    line_count = max(1, text.rstrip("\n").count("\n") + 1)
    return [_block(0, "TEXT", text.strip("\n"), _text_location(1, line_count))], []


def _code_file(text: str) -> tuple[list[models.Block], list[models.ParseWarning]]:
    if not text.strip():
        return [], []
    line_count = max(1, text.rstrip("\n").count("\n") + 1)
    return [_block(0, "CODE", text.rstrip("\n"), _text_location(1, line_count))], []


def _notebook(text: str) -> tuple[list[models.Block], list[models.ParseWarning]]:
    try:
        document = json.loads(text)
    except json.JSONDecodeError as exc:
        raise NativeParseError(f"invalid notebook JSON: {exc.msg}", reason="invalid_notebook") from exc
    if not isinstance(document, dict):
        raise NativeParseError("notebook must be a JSON object", reason="invalid_notebook")
    cells = document.get("cells")
    if not isinstance(cells, list):
        raise NativeParseError("notebook has no cells array", reason="invalid_notebook")

    blocks: list[models.Block] = []
    warnings: list[models.ParseWarning] = []
    for cell_index, cell in enumerate(cells):
        if not isinstance(cell, dict):
            continue
        cell_type = cell.get("cell_type")
        source = cell.get("source")
        if isinstance(source, list):
            raw = "".join(str(part) for part in source)
        elif isinstance(source, str):
            raw = source
        else:
            raw = ""
        if cell_type == "code":
            if not raw.strip():
                continue
            location = models.SourceLocation.notebook(cell_index, "code")
            blocks.append(
                _block(
                    len(blocks),
                    "CODE",
                    raw.rstrip("\n"),
                    location,
                    metadata={"cell_kind": "code"},
                )
            )
        elif cell_type == "markdown":
            local_blocks, local_warnings = _markdown(raw)
            location = models.SourceLocation.notebook(cell_index, "markdown")
            for item in local_blocks:
                blocks.append(
                    _block(
                        len(blocks),
                        item.block_type,
                        item.text,
                        location,
                        level=item.level,
                        metadata=dict(item.metadata or {}, cell_kind="markdown"),
                    )
                )
            for warning in local_warnings:
                warnings.append(
                    models.ParseWarning(
                        code=warning.code,
                        message=f"cell {cell_index}: {warning.message}",
                        source_location=location,
                    )
                )
    return blocks, warnings


_DISPATCH = {
    "text": _paragraphs,
    "markdown": _markdown,
    "json": _json_document,
    "code": _code_file,
    "notebook": _notebook,
}


def _finish(kind: str, result: native_formats.FormatResult) -> NativeResult:
    blocks = list(result.blocks)
    warnings = list(result.warnings)
    if not blocks and not any(warning.code in ("EMPTY_TEXT", "PARTIAL") for warning in warnings):
        warnings.append(
            models.ParseWarning(
                code="EMPTY_TEXT",
                message="no extractable text",
                source_location=None,
            )
        )
    return NativeResult(
        kind=kind,
        blocks=tuple(blocks),
        warnings=tuple(warnings),
        page_count=result.page_count,
        assets=tuple(result.assets),
    )


def parse_native(text: str, format_text: str, *, rel_path: str | None = None) -> NativeResult:
    """按 format 解析文本类格式为块序列；纯函数、确定性（同输入同输出）。

    W4-C1：`csv` 的 sheet 取 `rel_path` 的文件名；`html` 走 native_formats.parse_html。
    二进制类（pdf/docx/xlsx/image）请用 `parse_native_bytes`。
    """
    kind = resolve_kind(format_text)
    if kind in BINARY_KINDS:
        raise NativeParseError(
            f"format '{kind}' is binary; use parse_native_bytes",
            code="PARSE_UNSUPPORTED",
            reason="binary_format",
        )
    if kind == "html":
        return _finish(kind, native_formats.parse_html(text))
    if kind == "csv":
        return _finish(kind, native_formats.parse_csv(text, rel_path or ""))
    parser = _DISPATCH.get(kind)
    if parser is None:  # pragma: no cover - resolve_kind 已挡住未知 kind
        raise NativeParseError(f"no native parser for kind '{kind}'", code="PARSE_UNSUPPORTED")
    blocks, warnings = parser(text)
    return _finish(kind, native_formats.FormatResult(blocks=tuple(blocks), warnings=tuple(warnings)))


def parse_native_bytes(
    data: bytes,
    format_text: str,
    *,
    rel_path: str | None = None,
    page_range: tuple[int, int] | None = None,
    with_assets: bool = True,
) -> NativeResult:
    """按 format 解析二进制类格式（pdf/docx/xlsx/image）；纯函数（资产 bytes 随结果返回）。

    `with_assets=False`（cache 关闭/无 cache_dir）时不产抽取图 IMAGE 块，避免引用不存在的 assets。
    """
    kind = resolve_kind(format_text)
    if kind not in BINARY_KINDS:
        raise NativeParseError(
            f"format '{kind}' is not a binary native format; use parse_native",
            code="PARSE_UNSUPPORTED",
            reason="not_binary_format",
        )
    result = native_formats.parse_binary(
        kind,
        data,
        rel_path or "",
        page_range=page_range,
        with_assets=with_assets,
    )
    return _finish(kind, result)
