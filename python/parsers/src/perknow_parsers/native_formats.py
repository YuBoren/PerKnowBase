"""W4-C1 native 多格式解析（DEC-20261221-56）。

覆盖：PDF（pypdf）、DOCX（python-docx）、XLSX（openpyxl）、HTML（stdlib html.parser）、
CSV（stdlib csv）、独立图片（IMAGE 块）；以及 DOCX/PDF 内嵌 png/jpg 的抽取（assets/）。

约定：

- 纯函数为主：`parse_html`/`parse_csv` 收文本；`parse_binary` 收 bytes 并返回 `FormatResult`（含资产 bytes）。
  资产文件由 server 写到调用方给的 `cache_dir/assets/`（只有 cache 打开时才产出抽取图块）。
- 定位：PDF/DOCX 用 `SourceLocation.pdf(page 1-based)`（DOCX 按显式分页符/lastRenderedPageBreak 近似）；
  CSV/XLSX 用 `SourceLocation.table(sheet[, row])`；HTML 用 `SourceLocation.text(line)`（源码真实行号）；
  图片用 `SourceLocation.image(file)`，独立图片 file == 其 rel_path，抽取图 file == `assets/...`。
- 错误：加密/损坏 PDF → PARSE_FAILED(encrypted_pdf/invalid_pdf)；坏 docx/xlsx → PARSE_FAILED(invalid_docx/invalid_xlsx)；
  依赖缺失 → PARSE_FAILED(parser_dependency_missing)。空内容 → 空 blocks，由 native_parser 统一补 EMPTY_TEXT。
- 不写磁盘、不改 files/ 下原文件（资产 bytes 返回给 server 写 cache_dir）。
"""

from __future__ import annotations

import csv as csv_module
import io
import os
import zipfile
from dataclasses import dataclass, field
from datetime import date, datetime, time
from html.parser import HTMLParser

from . import models
from .errors import NativeParseError


@dataclass(frozen=True)
class FormatResult:
    """一种格式的解析结果（无 file_id/rel_path 等文档级字段）。"""

    blocks: tuple[models.Block, ...]
    warnings: tuple[models.ParseWarning, ...] = ()
    page_count: int | None = None
    #: 抽取图资产：相对缓存目录的路径（`assets/<name>`）→ 原始字节。
    assets: tuple[tuple[str, bytes], ...] = ()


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


# --------------------------------------------------------------------------- CSV


def parse_csv(text: str, rel_path: str) -> FormatResult:
    """CSV → 单个 TABLE 块（sheet 为 rel_path 的文件名；行宽不足补 ""）。"""
    name = os.path.basename((rel_path or "").replace("\\", "/")) or "data.csv"
    previous_limit = csv_module.field_size_limit()
    try:
        # 大单元格（长文本/JSON 字段）超过默认 128 KiB 限制时不被误判为坏 CSV；解析后恢复全局上限。
        csv_module.field_size_limit(max(previous_limit, 16 * 1024 * 1024))
        rows = [tuple(str(cell) for cell in row) for row in csv_module.reader(io.StringIO(text))]
    except csv_module.Error as exc:
        raise NativeParseError(f"cannot read csv: {exc.__class__.__name__}", reason="invalid_csv") from exc
    finally:
        csv_module.field_size_limit(previous_limit)
    while rows and all(cell.strip() == "" for cell in rows[-1]):
        rows.pop()
    if not rows:
        return FormatResult(blocks=())
    width = max(len(row) for row in rows)
    normalized = tuple(tuple(list(row) + [""] * (width - len(row))) for row in rows)
    block = _block(
        0,
        "TABLE",
        None,
        models.SourceLocation.table(name, 0),
        table=models.TableData(sheet=name, rows=normalized),
    )
    return FormatResult(blocks=(block,))


# --------------------------------------------------------------------------- HTML


_HTML_SKIP = frozenset({"script", "style", "noscript", "template"})
_HTML_HEADINGS = {f"h{i}": i for i in range(1, 7)}
_HTML_BLOCKS = frozenset({"p", "li", "pre", "blockquote", "tr"}) | frozenset(_HTML_HEADINGS)
_HTML_CELL = "\u0001"


@dataclass
class _OpenBlock:
    tag: str
    kind: str
    level: int | None
    start_line: int
    parts: list[str] = field(default_factory=list)


class _HtmlCollector(HTMLParser):
    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.skip_depth = 0
        self.in_title = False
        self.title_line = 1
        self.title_parts: list[str] = []
        self.current: _OpenBlock | None = None
        #: (kind, text, level, line_start, line_end, tag)
        self.blocks: list[tuple[str, str, int | None, int, int, str]] = []

    def _emit(self, end_line: int | None = None) -> None:
        if self.current is None:
            return
        cur = self.current
        self.current = None
        raw = "".join(cur.parts)
        if cur.tag == "tr":
            cells = [" ".join(cell.split()) for cell in raw.split(_HTML_CELL)]
            text = " | ".join(cell for cell in cells if cell)
        elif cur.tag == "pre":
            text = raw.replace("\r\n", "\n").strip("\n")
        else:
            text = " ".join(raw.split())
        if not text.strip():
            return
        start = max(1, cur.start_line)
        end = max(start, end_line if end_line is not None else start)
        self.blocks.append((cur.kind, text, cur.level, start, end, cur.tag))

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:  # noqa: ARG002
        tag = tag.lower()
        if tag in _HTML_SKIP:
            self.skip_depth += 1
            return
        if self.skip_depth > 0:
            return
        if tag == "title":
            self.in_title = True
            self.title_line = max(1, self.getpos()[0])
            return
        if tag == "br":
            if self.current is not None:
                self.current.parts.append("\n")
            return
        if tag in _HTML_BLOCKS:
            if self.current is not None:
                self._emit(self.getpos()[0] - 1)
            kind, level = "TEXT", None
            if tag in _HTML_HEADINGS:
                kind, level = "TITLE", _HTML_HEADINGS[tag]
            elif tag == "li":
                kind = "LIST"
            elif tag == "pre":
                kind = "CODE"
            self.current = _OpenBlock(tag=tag, kind=kind, level=level, start_line=self.getpos()[0])
            return
        if tag in ("td", "th") and self.current is not None and self.current.tag == "tr":
            self.current.parts.append(_HTML_CELL)

    def handle_startendtag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        self.handle_starttag(tag, attrs)
        self.handle_endtag(tag)

    def handle_endtag(self, tag: str) -> None:
        tag = tag.lower()
        if tag in _HTML_SKIP:
            if self.skip_depth > 0:
                self.skip_depth -= 1
            return
        if self.skip_depth > 0:
            return
        if tag == "title":
            self.in_title = False
            return
        if self.current is not None and self.current.tag == tag:
            self._emit(self.getpos()[0])

    def handle_data(self, data: str) -> None:
        if self.skip_depth > 0:
            return
        if self.in_title:
            self.title_parts.append(data)
            return
        if self.current is not None:
            self.current.parts.append(data)


def parse_html(text: str) -> FormatResult:
    """HTML 抽正文：标题/段落/列表/代码/表格行；跳过 script/style/noscript/template。"""
    collector = _HtmlCollector()
    try:
        collector.feed(text)
        collector.close()
    except Exception as exc:  # noqa: BLE001 - HTMLParser 容错很好，兜底映射错误
        raise NativeParseError(f"cannot read html: {exc.__class__.__name__}", reason="invalid_html") from exc
    collector._emit(None)
    blocks: list[models.Block] = []
    for kind, value, level, start, end, _tag in collector.blocks:
        blocks.append(
            _block(
                len(blocks),
                kind,
                value,
                models.SourceLocation.text(start, end),
                level=level,
            )
        )
    if not blocks:
        # <title> 只在正文没有任何块时兜底，避免与 <h1> 重复（fixtures notes）。
        title = " ".join("".join(collector.title_parts).split())
        if title:
            line = max(1, collector.title_line)
            blocks.append(_block(0, "TITLE", title, models.SourceLocation.text(line, line), level=1))
    return FormatResult(blocks=tuple(blocks))


# --------------------------------------------------------------------------- XLSX


def _cell_text(value: object) -> str:
    if value is None:
        return ""
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, float):
        if value.is_integer():
            return str(int(value))
        return repr(value)
    if isinstance(value, (datetime, date, time)):
        return value.isoformat()
    return str(value)


def _normalize_rows(raw_rows: list[list[str] | tuple[str, ...]]) -> tuple[tuple[str, ...], ...]:
    trimmed = [tuple(str(cell) for cell in row) for row in raw_rows]
    while trimmed and all(cell.strip() == "" for cell in trimmed[-1]):
        trimmed.pop()
    if not trimmed:
        return ()
    width = max(len(row) for row in trimmed)
    return tuple(tuple(list(row) + [""] * (width - len(row))) for row in trimmed)


def _xlsx(data: bytes) -> FormatResult:
    try:
        import openpyxl
    except Exception as exc:  # noqa: BLE001
        raise NativeParseError("openpyxl is not installed", reason="parser_dependency_missing") from exc
    try:
        workbook = openpyxl.load_workbook(io.BytesIO(data), read_only=True, data_only=True)
    except Exception as exc:  # noqa: BLE001 - 坏 zip/坏 xml/旧 xls 都归 invalid_xlsx
        raise NativeParseError(f"cannot read xlsx: {exc.__class__.__name__}", reason="invalid_xlsx") from exc
    blocks: list[models.Block] = []
    try:
        for sheet_name in workbook.sheetnames:
            worksheet = workbook[sheet_name]
            raw_rows: list[tuple[str, ...]] = []
            for row in worksheet.iter_rows(values_only=True):
                cells = [_cell_text(value) for value in row]
                while cells and cells[-1] == "":
                    cells.pop()
                raw_rows.append(tuple(cells))
            rows = _normalize_rows(raw_rows)
            # 每个 sheet 至少一个 TABLE 块（空 sheet 也产空表，chunker 不会为它产块）。
            blocks.append(
                _block(
                    len(blocks),
                    "TABLE",
                    None,
                    models.SourceLocation.table(str(sheet_name)),
                    table=models.TableData(sheet=str(sheet_name), rows=rows),
                )
            )
    except Exception as exc:  # noqa: BLE001
        raise NativeParseError(f"cannot read xlsx: {exc.__class__.__name__}", reason="invalid_xlsx") from exc
    finally:
        workbook.close()
    return FormatResult(blocks=tuple(blocks))


# --------------------------------------------------------------------------- DOCX


def _paragraph_kind(style_name: str) -> tuple[str, int | None]:
    name = (style_name or "").strip().lower()
    if name.startswith("heading"):
        digits = "".join(ch for ch in name if ch.isdigit())
        level = int(digits) if digits else 1
        return "TITLE", max(1, min(level, 6))
    if name == "title":
        return "TITLE", 1
    if name.startswith("list bullet") or name.startswith("list number") or name.startswith("list paragraph"):
        return "LIST", None
    return "TEXT", None


def _docx(data: bytes, with_assets: bool) -> FormatResult:
    try:
        from docx import Document
        from docx.table import Table
        from docx.text.paragraph import Paragraph
    except Exception as exc:  # noqa: BLE001
        raise NativeParseError("python-docx is not installed", reason="parser_dependency_missing") from exc
    try:
        document = Document(io.BytesIO(data))
    except Exception as exc:  # noqa: BLE001
        raise NativeParseError(f"cannot read docx: {exc.__class__.__name__}", reason="invalid_docx") from exc

    blocks: list[models.Block] = []
    # DOCX 不能可靠还原排版后的真实页码；按显式分页符与 Word 保存的
    # lastRenderedPageBreak 近似分页（至少给出页级定位，不再向用户显示无意义的逻辑行号）。
    page = 1
    table_index = 0

    def page_breaks(element) -> int:
        try:
            from docx.oxml.ns import qn

            count = 0
            for br in element.iter(qn("w:br")):
                if br.get(qn("w:type")) == "page":
                    count += 1
            count += len(list(element.iter(qn("w:lastRenderedPageBreak"))))
            return count
        except Exception:  # noqa: BLE001 - 分页提示尽力而为
            return 0

    try:
        for item in document.iter_inner_content():
            if isinstance(item, Paragraph):
                breaks = page_breaks(item._element)
                text = item.text.strip()
                if not text:
                    page += breaks
                    continue
                style_name = item.style.name if item.style is not None else ""
                kind, level = _paragraph_kind(style_name or "")
                blocks.append(
                    _block(
                        len(blocks),
                        kind,
                        text,
                        models.SourceLocation.pdf(page),
                        level=level,
                    )
                )
                page += breaks
            elif isinstance(item, Table):
                breaks = page_breaks(item._element)
                table_index += 1
                raw_rows: list[tuple[str, ...]] = []
                for row in item.rows:
                    raw_rows.append(tuple(cell.text.strip() for cell in row.cells))
                rows = _normalize_rows(raw_rows)
                if not rows:
                    page += breaks
                    continue
                sheet = f"table-{table_index}"
                blocks.append(
                    _block(
                        len(blocks),
                        "TABLE",
                        None,
                        models.SourceLocation.pdf(page),
                        table=models.TableData(sheet=sheet, rows=rows),
                        metadata={"sheet": sheet},
                    )
                )
                page += breaks
    except Exception as exc:  # noqa: BLE001
        raise NativeParseError(f"cannot read docx: {exc.__class__.__name__}", reason="invalid_docx") from exc

    assets: list[tuple[str, bytes]] = []
    if with_assets:
        try:
            with zipfile.ZipFile(io.BytesIO(data)) as archive:
                names = sorted(
                    name
                    for name in archive.namelist()
                    if name.startswith("word/media/") and name.lower().endswith((".png", ".jpg", ".jpeg"))
                )
                for index, name in enumerate(names, start=1):
                    payload = archive.read(name)
                    if not payload:
                        continue
                    ext = name.rsplit(".", 1)[-1].lower()
                    if ext == "jpeg":
                        ext = "jpg"
                    rel = f"assets/docx-{index}.{ext}"
                    assets.append((rel, payload))
                    blocks.append(
                        _block(
                            len(blocks),
                            "IMAGE",
                            None,
                            models.SourceLocation.image(rel),
                            image=models.ImageRefData(rel_path=rel),
                        )
                    )
        except Exception:  # noqa: BLE001 - 抽取失败不影响文本解析
            assets = []
            blocks = [block for block in blocks if block.block_type != "IMAGE"]

    return FormatResult(blocks=tuple(blocks), page_count=page, assets=tuple(assets))


# --------------------------------------------------------------------------- PDF


def _sniff_image(payload: bytes) -> str | None:
    if payload.startswith(b"\x89PNG\r\n\x1a\n"):
        return "png"
    if payload.startswith(b"\xff\xd8"):
        return "jpg"
    return None


def _pdf(
    data: bytes,
    page_range: tuple[int, int] | None,
    with_assets: bool,
) -> FormatResult:
    try:
        from pypdf import PdfReader
    except Exception as exc:  # noqa: BLE001
        raise NativeParseError("pypdf is not installed", reason="parser_dependency_missing") from exc
    try:
        reader = PdfReader(io.BytesIO(data))
    except Exception as exc:  # noqa: BLE001
        raise NativeParseError(f"cannot read pdf: {exc.__class__.__name__}", reason="invalid_pdf") from exc
    if getattr(reader, "is_encrypted", False):
        decrypted = False
        try:
            decrypted = bool(reader.decrypt(""))
        except Exception:  # noqa: BLE001
            decrypted = False
        if not decrypted:
            raise NativeParseError("pdf is encrypted", reason="encrypted_pdf")
    try:
        page_count = len(reader.pages)
    except Exception as exc:  # noqa: BLE001
        raise NativeParseError(f"cannot read pdf: {exc.__class__.__name__}", reason="invalid_pdf") from exc

    start, end = 1, page_count
    if page_range is not None:
        start = max(1, min(page_range[0], page_count + 1))
        end = max(start - 1, min(page_range[1], page_count))

    blocks: list[models.Block] = []
    warnings: list[models.ParseWarning] = []
    assets: list[tuple[str, bytes]] = []
    for page_number in range(start, end + 1):
        page = None
        text = ""
        try:
            page = reader.pages[page_number - 1]
            text = page.extract_text() or ""
        except Exception as exc:  # noqa: BLE001
            # 单页抽取失败不拖垮整份大 PDF：该页给 PARTIAL 警告，其余页照常输出（W5-C2）。
            warnings.append(
                models.ParseWarning(
                    code="PARTIAL",
                    message=f"page {page_number}: text extraction failed ({exc.__class__.__name__})",
                    source_location=models.SourceLocation.pdf(page_number),
                )
            )
        if page is not None:
            text = text.replace("\r\n", "\n").replace("\r", "\n").strip("\n")
            if text.strip():
                blocks.append(
                    _block(len(blocks), "TEXT", text, models.SourceLocation.pdf(page_number))
                )
        if with_assets and page is not None:
            try:
                images = list(page.images)
            except Exception:  # noqa: BLE001
                images = []
            for index, image in enumerate(images, start=1):
                try:
                    payload = bytes(image.data)
                except Exception:  # noqa: BLE001
                    continue
                ext = _sniff_image(payload)
                if ext is None or not payload:
                    continue  # 只抽 png/jpg；其它（jb2/ccitt/…）跳过
                rel = f"assets/pdf-{page_number}-{index}.{ext}"
                assets.append((rel, payload))
                blocks.append(
                    _block(
                        len(blocks),
                        "IMAGE",
                        None,
                        models.SourceLocation.image(rel),
                        image=models.ImageRefData(rel_path=rel),
                    )
                )
    return FormatResult(
        blocks=tuple(blocks),
        warnings=tuple(warnings),
        assets=tuple(assets),
        page_count=page_count,
    )


# --------------------------------------------------------------------------- images


def _standalone_image(rel_path: str) -> FormatResult:
    rel = (rel_path or "").replace("\\", "/") or "image"
    block = _block(
        0,
        "IMAGE",
        None,
        models.SourceLocation.image(rel),
        image=models.ImageRefData(rel_path=rel),
    )
    return FormatResult(blocks=(block,))


# --------------------------------------------------------------------------- binary dispatch


def parse_binary(
    kind: str,
    data: bytes,
    rel_path: str,
    *,
    page_range: tuple[int, int] | None = None,
    with_assets: bool = True,
) -> FormatResult:
    """二进制类格式的统一入口：pdf / docx / xlsx / image。"""
    if kind == "pdf":
        return _pdf(data, page_range, with_assets)
    if kind == "docx":
        return _docx(data, with_assets)
    if kind == "xlsx":
        return _xlsx(data)
    if kind == "image":
        return _standalone_image(rel_path)
    raise NativeParseError(f"format '{kind}' is not a binary native format", reason="format_not_supported")
