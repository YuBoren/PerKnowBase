"""契约报文的 Python 形态（sidecar 侧唯一数据模型）。

契约来源：

- contracts/data-model.md §2.4：ParsedDocument / Block / ParseWarning / SourceLocation
- contracts/data-model.md §5.2：FileKind 与扩展名矩阵
- contracts/data-model.md §2.16：ParseOptions、ParserHealth（命令/端口类型登记表）
- contracts/interface-contracts.md §6.2：initialize / health / parse_file / cancel 参数与返回
- contracts/schemas/sidecar.schema.json：帧与解析产物的机器可校验形态

编码约定（contracts/README.md §4）：

- 字段 snake_case；时间 RFC 3339 UTC 毫秒字符串。
- 代码型枚举大写（BlockType、ParseWarningCode）；业务类别枚举小写（FileKind、kind）。
- 所有 to_dict() 按 schema 的 required 输出全部键，缺值用 null，不用空串/0 代替。

评审项（docs/contract-review-0.1.0.md §4.5）：

- C-1：ParseOptions 的线上字段是 mode / keep_cache（§6.2），Rust 类型是 mineru_mode /
  cache_enabled（§2.16）；映射只在本模块 from_wire/to_wire 一处，禁止散落。
- C-3：§6.2 的 parse_file 参数缺 rel_path，而 ParsedDocument.rel_path 必填且 sidecar
  无法从 abs_path 安全推导（BAN-12）。本模块按补入 rel_path 后的报文实现，等 A 以
  PATCH 补契约；A 若不采纳，只删本字段即可，其余报文不受影响。
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any, Mapping, Sequence

#: 块类型（大写，DEC-20261031-26；data-model.md §2.4）。
BLOCK_TYPES: tuple[str, ...] = ("TEXT", "TITLE", "TABLE", "CODE", "IMAGE", "LIST")

#: 解析警告码（大写，data-model.md §2.4）。
PARSE_WARNING_CODES: tuple[str, ...] = (
    "ENCRYPTED",
    "PARTIAL",
    "EMPTY_TEXT",
    "TOO_LARGE",
    "OCR_REQUIRED",
    "FALLBACK",
)

#: 文件类型（小写，data-model.md §5.2）。
FILE_KINDS: tuple[str, ...] = (
    "text",
    "markdown",
    "pdf",
    "docx",
    "html",
    "csv",
    "xlsx",
    "json",
    "notebook",
    "code",
    "image",
    "other",
)

#: 定位符变体（data-model.md §2.3）。
SOURCE_LOCATION_KINDS: tuple[str, ...] = ("text", "pdf", "image", "table", "notebook")

#: MinerU 四档模式（interface-contracts.md §6.2）。
MINERU_MODES: tuple[str, ...] = ("flash", "basic", "standard", "advanced")

#: log_level 允许值（sidecar 只写 stderr）。
LOG_LEVELS: tuple[str, ...] = ("trace", "debug", "info", "warn", "warning", "error")

#: initialize 返回的 supported_formats[]：扩展名去点，取自 data-model.md §5.2 解析矩阵。
SUPPORTED_FORMATS: tuple[str, ...] = (
    "txt",
    "log",
    "md",
    "markdown",
    "pdf",
    "docx",
    "html",
    "htm",
    "csv",
    "xlsx",
    "json",
    "ipynb",
    "code",
    "jpg",
    "jpeg",
    "png",
)


class InvalidParams(ValueError):
    """参数不满足契约（对应帧错误码 -32602）。"""

    def __init__(self, message: str, reason: str = "invalid_params") -> None:
        super().__init__(message)
        self.reason = reason


def _require_str(data: Mapping[str, Any], key: str, context: str) -> str:
    value = data.get(key)
    if not isinstance(value, str) or not value:
        raise InvalidParams(f"{context}: 缺少或非法的字符串字段 {key}", reason=f"missing_{key}")
    return value


def _optional_str(data: Mapping[str, Any], key: str) -> str | None:
    value = data.get(key)
    return value if isinstance(value, str) and value else None


def _require_int(data: Mapping[str, Any], key: str, context: str, *, minimum: int = 0) -> int:
    value = data.get(key)
    if isinstance(value, bool) or not isinstance(value, int):
        raise InvalidParams(f"{context}: 字段 {key} 必须是整数", reason=f"missing_{key}")
    if value < minimum:
        raise InvalidParams(f"{context}: 字段 {key} 必须 >= {minimum}", reason=f"invalid_{key}")
    return value


def _optional_int(data: Mapping[str, Any], key: str) -> int | None:
    value = data.get(key)
    if isinstance(value, bool) or not isinstance(value, int):
        return None
    return value


@dataclass(frozen=True)
class SourceLocation:
    """联合定位符；用 kind 判别，to_dict() 只输出该变体的字段（schema oneOf）。"""

    kind: str
    line_start: int | None = None
    line_end: int | None = None
    col_start: int = 0
    col_end: int = 0
    page: int | None = None
    bbox: tuple[float, float, float, float] | None = None
    file: str | None = None
    sheet: str | None = None
    row: int | None = None
    col: int | None = None
    cell: int | None = None
    cell_kind: str | None = None

    def __post_init__(self) -> None:
        if self.kind not in SOURCE_LOCATION_KINDS:
            raise InvalidParams(
                f"source_location.kind 必须是 {SOURCE_LOCATION_KINDS} 之一，收到 {self.kind!r}",
                reason="invalid_source_location_kind",
            )
        if self.kind == "text":
            if self.line_start is None or self.line_end is None:
                raise InvalidParams("text 定位符必须带 line_start/line_end")
            if self.line_start < 1 or self.line_end < self.line_start:
                raise InvalidParams(
                    "text 定位符不变量：line_end >= line_start >= 1",
                    reason="invalid_line_range",
                )
        elif self.kind == "pdf":
            if self.page is None or self.page < 1:
                raise InvalidParams("pdf 定位符必须带 page >= 1", reason="invalid_page")
            if self.bbox is not None and len(self.bbox) != 4:
                raise InvalidParams("pdf.bbox 必须是 4 个数字", reason="invalid_bbox")
        elif self.kind == "image":
            if not self.file:
                raise InvalidParams("image 定位符必须带 file")
        elif self.kind == "table":
            if not self.sheet:
                raise InvalidParams("table 定位符必须带 sheet")
        elif self.kind == "notebook":
            if self.cell is None or self.cell < 0:
                raise InvalidParams("notebook 定位符必须带 cell >= 0", reason="invalid_cell")
            if not self.cell_kind:
                raise InvalidParams("notebook 定位符必须带 cell_kind")

    # ---- 构造器 ----
    @classmethod
    def text(cls, line_start: int, line_end: int, col_start: int = 0, col_end: int = 0) -> "SourceLocation":
        return cls(kind="text", line_start=line_start, line_end=line_end, col_start=col_start, col_end=col_end)

    @classmethod
    def pdf(cls, page: int, bbox: Sequence[float] | None = None) -> "SourceLocation":
        box = tuple(float(v) for v in bbox) if bbox is not None else None
        return cls(kind="pdf", page=page, bbox=box)  # type: ignore[arg-type]

    @classmethod
    def image(cls, file: str) -> "SourceLocation":
        return cls(kind="image", file=file)

    @classmethod
    def table(cls, sheet: str, row: int | None = None, col: int | None = None) -> "SourceLocation":
        return cls(kind="table", sheet=sheet, row=row, col=col)

    @classmethod
    def notebook(cls, cell: int, cell_kind: str) -> "SourceLocation":
        return cls(kind="notebook", cell=cell, cell_kind=cell_kind)

    # ---- 序列化 ----
    def to_dict(self) -> dict[str, Any]:
        if self.kind == "text":
            return {
                "kind": "text",
                "line_start": self.line_start,
                "line_end": self.line_end,
                "col_start": self.col_start,
                "col_end": self.col_end,
            }
        if self.kind == "pdf":
            return {"kind": "pdf", "page": self.page, "bbox": list(self.bbox) if self.bbox else None}
        if self.kind == "image":
            return {"kind": "image", "file": self.file}
        if self.kind == "table":
            return {"kind": "table", "sheet": self.sheet, "row": self.row, "col": self.col}
        return {"kind": "notebook", "cell": self.cell, "cell_kind": self.cell_kind}

    @classmethod
    def from_dict(cls, data: Mapping[str, Any]) -> "SourceLocation":
        kind = data.get("kind")
        if not isinstance(kind, str):
            raise InvalidParams("source_location 缺少 kind")
        if kind == "text":
            return cls.text(
                _require_int(data, "line_start", "source_location.text", minimum=1),
                _require_int(data, "line_end", "source_location.text", minimum=1),
                _optional_int(data, "col_start") or 0,
                _optional_int(data, "col_end") or 0,
            )
        if kind == "pdf":
            bbox = data.get("bbox")
            return cls.pdf(
                _require_int(data, "page", "source_location.pdf", minimum=1),
                bbox if isinstance(bbox, (list, tuple)) else None,
            )
        if kind == "image":
            return cls.image(_require_str(data, "file", "source_location.image"))
        if kind == "table":
            return cls.table(
                _require_str(data, "sheet", "source_location.table"),
                _optional_int(data, "row"),
                _optional_int(data, "col"),
            )
        if kind == "notebook":
            return cls.notebook(
                _require_int(data, "cell", "source_location.notebook"),
                _require_str(data, "cell_kind", "source_location.notebook"),
            )
        raise InvalidParams(f"未知 source_location.kind：{kind!r}", reason="invalid_source_location_kind")


@dataclass(frozen=True)
class TableData:
    """表格块内容：{sheet, rows}（data-model.md §2.4）。"""

    sheet: str
    rows: tuple[tuple[str, ...], ...]

    def to_dict(self) -> dict[str, Any]:
        return {"sheet": self.sheet, "rows": [list(row) for row in self.rows]}

    @classmethod
    def from_dict(cls, data: Mapping[str, Any]) -> "TableData":
        raw_rows = data.get("rows")
        if not isinstance(raw_rows, list):
            raise InvalidParams("table.rows 必须是二层数组")
        rows = tuple(tuple(str(cell) for cell in row) for row in raw_rows if isinstance(row, list))
        return cls(sheet=_require_str(data, "sheet", "table"), rows=rows)


@dataclass(frozen=True)
class ImageRefData:
    """图片块的相对引用：{rel_path}。"""

    rel_path: str

    def to_dict(self) -> dict[str, Any]:
        return {"rel_path": self.rel_path}

    @classmethod
    def from_dict(cls, data: Mapping[str, Any]) -> "ImageRefData":
        return cls(rel_path=_require_str(data, "rel_path", "block.image"))


@dataclass(frozen=True)
class ParserInfo:
    """解析器标识：{name, version, mode}。"""

    name: str
    version: str
    mode: str

    def to_dict(self) -> dict[str, Any]:
        return {"name": self.name, "version": self.version, "mode": self.mode}

    @classmethod
    def from_dict(cls, data: Mapping[str, Any]) -> "ParserInfo":
        return cls(
            name=_require_str(data, "name", "parser"),
            version=_require_str(data, "version", "parser"),
            mode=_require_str(data, "mode", "parser"),
        )


@dataclass(frozen=True)
class Block:
    """解析产物的一个块（data-model.md §2.4）。"""

    block_id: str
    order: int
    block_type: str
    text: str | None
    source_location: SourceLocation
    level: int | None = None
    table: TableData | None = None
    image: ImageRefData | None = None
    metadata: Mapping[str, Any] | None = None

    def __post_init__(self) -> None:
        if self.block_type not in BLOCK_TYPES:
            raise InvalidParams(
                f"block_type 必须是 {BLOCK_TYPES} 之一（大写，DEC-20261031-26），收到 {self.block_type!r}",
                reason="invalid_block_type",
            )
        if self.order < 0:
            raise InvalidParams("block.order 必须 >= 0")
        if self.block_type == "IMAGE" and self.image is None:
            raise InvalidParams("IMAGE 块必须带 image.rel_path", reason="missing_image")
        if self.block_type == "TABLE" and self.table is None:
            raise InvalidParams("TABLE 块必须带 table", reason="missing_table")

    def to_dict(self) -> dict[str, Any]:
        return {
            "block_id": self.block_id,
            "order": self.order,
            "block_type": self.block_type,
            "text": self.text,
            "source_location": self.source_location.to_dict(),
            "level": self.level,
            "table": self.table.to_dict() if self.table else None,
            "image": self.image.to_dict() if self.image else None,
            "metadata": dict(self.metadata) if self.metadata is not None else None,
        }

    @classmethod
    def from_dict(cls, data: Mapping[str, Any]) -> "Block":
        location = data.get("source_location")
        if not isinstance(location, dict):
            raise InvalidParams("block.source_location 必填")
        table = data.get("table")
        image = data.get("image")
        metadata = data.get("metadata")
        return cls(
            block_id=_require_str(data, "block_id", "block"),
            order=_require_int(data, "order", "block"),
            block_type=_require_str(data, "block_type", "block"),
            text=data.get("text") if isinstance(data.get("text"), str) else None,
            source_location=SourceLocation.from_dict(location),
            level=_optional_int(data, "level"),
            table=TableData.from_dict(table) if isinstance(table, dict) else None,
            image=ImageRefData.from_dict(image) if isinstance(image, dict) else None,
            metadata=metadata if isinstance(metadata, dict) else None,
        )


@dataclass(frozen=True)
class ParseWarning:
    """解析警告（code 大写）。"""

    code: str
    message: str
    source_location: SourceLocation | None = None

    def __post_init__(self) -> None:
        if self.code not in PARSE_WARNING_CODES:
            raise InvalidParams(
                f"ParseWarning.code 必须是 {PARSE_WARNING_CODES} 之一，收到 {self.code!r}",
                reason="invalid_warning_code",
            )

    def to_dict(self) -> dict[str, Any]:
        payload: dict[str, Any] = {"code": self.code, "message": self.message}
        if self.source_location is not None:
            payload["source_location"] = self.source_location.to_dict()
        return payload

    @classmethod
    def from_dict(cls, data: Mapping[str, Any]) -> "ParseWarning":
        location = data.get("source_location")
        return cls(
            code=_require_str(data, "code", "warning"),
            message=_require_str(data, "message", "warning"),
            source_location=SourceLocation.from_dict(location) if isinstance(location, dict) else None,
        )


@dataclass(frozen=True)
class ParsedDocument:
    """parse_file 的 result（data-model.md §2.4）。"""

    file_id: str
    rel_path: str
    kind: str
    parser: ParserInfo
    blocks: tuple[Block, ...]
    warnings: tuple[ParseWarning, ...]
    page_count: int | None
    cache_path: str | None
    parsed_at: str
    elapsed_ms: int

    def __post_init__(self) -> None:
        if self.kind not in FILE_KINDS:
            raise InvalidParams(f"kind 必须是 {FILE_KINDS} 之一，收到 {self.kind!r}", reason="invalid_kind")
        if self.elapsed_ms < 0:
            raise InvalidParams("elapsed_ms 必须 >= 0")
        if self.page_count is not None and self.page_count < 0:
            raise InvalidParams("page_count 必须 >= 0 或 null")

    def to_dict(self) -> dict[str, Any]:
        return {
            "file_id": self.file_id,
            "rel_path": self.rel_path,
            "kind": self.kind,
            "parser": self.parser.to_dict(),
            "blocks": [block.to_dict() for block in self.blocks],
            "warnings": [warning.to_dict() for warning in self.warnings],
            "page_count": self.page_count,
            "cache_path": self.cache_path,
            "parsed_at": self.parsed_at,
            "elapsed_ms": self.elapsed_ms,
        }

    @classmethod
    def from_dict(cls, data: Mapping[str, Any]) -> "ParsedDocument":
        parser = data.get("parser")
        if not isinstance(parser, dict):
            raise InvalidParams("parser 必填")
        blocks = data.get("blocks")
        warnings = data.get("warnings")
        if not isinstance(blocks, list) or not isinstance(warnings, list):
            raise InvalidParams("blocks / warnings 必须是数组")
        return cls(
            file_id=_require_str(data, "file_id", "ParsedDocument"),
            rel_path=_require_str(data, "rel_path", "ParsedDocument"),
            kind=_require_str(data, "kind", "ParsedDocument"),
            parser=ParserInfo.from_dict(parser),
            blocks=tuple(Block.from_dict(item) for item in blocks if isinstance(item, dict)),
            warnings=tuple(ParseWarning.from_dict(item) for item in warnings if isinstance(item, dict)),
            page_count=_optional_int(data, "page_count"),
            cache_path=_optional_str(data, "cache_path"),
            parsed_at=_require_str(data, "parsed_at", "ParsedDocument"),
            elapsed_ms=_require_int(data, "elapsed_ms", "ParsedDocument"),
        )


@dataclass(frozen=True)
class PageRange:
    """PDF 页范围，1-based 闭区间（data-model.md §2.16）。"""

    start: int
    end: int

    def __post_init__(self) -> None:
        if self.start < 1 or self.end < self.start:
            raise InvalidParams("page_range 不变量：end >= start >= 1", reason="invalid_page_range")

    def to_dict(self) -> dict[str, int]:
        return {"start": self.start, "end": self.end}

    @classmethod
    def from_dict(cls, data: Mapping[str, Any]) -> "PageRange":
        return cls(
            start=_require_int(data, "start", "page_range", minimum=1),
            end=_require_int(data, "end", "page_range", minimum=1),
        )


@dataclass(frozen=True)
class ParseOptions:
    """解析选项（data-model.md §2.16；线上字段名见 interface-contracts.md §6.2）。"""

    mineru_mode: str = "standard"
    cache_enabled: bool = True
    ocr: bool = False
    page_range: PageRange | None = None

    def __post_init__(self) -> None:
        if self.mineru_mode not in MINERU_MODES:
            raise InvalidParams(
                f"mineru_mode 必须是 {MINERU_MODES} 之一，收到 {self.mineru_mode!r}",
                reason="invalid_mineru_mode",
            )

    def to_wire(self) -> dict[str, Any]:
        """转为 parse_file.params.options（§6.2：mode / page_range? / keep_cache / ocr）。"""
        payload: dict[str, Any] = {
            "mode": self.mineru_mode,
            "keep_cache": self.cache_enabled,
            "ocr": self.ocr,
        }
        if self.page_range is not None:
            payload["page_range"] = self.page_range.to_dict()
        return payload

    @classmethod
    def from_wire(cls, data: Mapping[str, Any]) -> "ParseOptions":
        mode = data.get("mode", data.get("mineru_mode", "standard"))
        if mode not in MINERU_MODES:
            raise InvalidParams(
                f"options.mode 必须是 {MINERU_MODES} 之一，收到 {mode!r}",
                reason="invalid_mineru_mode",
            )
        raw_range = data.get("page_range")
        return cls(
            mineru_mode=str(mode),
            cache_enabled=bool(data.get("keep_cache", data.get("cache_enabled", True))),
            ocr=bool(data.get("ocr", False)),
            page_range=PageRange.from_dict(raw_range) if isinstance(raw_range, dict) else None,
        )


@dataclass(frozen=True)
class ParseFileParams:
    """parse_file 请求参数（interface-contracts.md §6.2 + 评审项 C-3 的 rel_path）。"""

    file_id: str
    kb_id: str
    rel_path: str
    abs_path: str
    format: str
    cache_dir: str
    options: ParseOptions = field(default_factory=ParseOptions)

    @classmethod
    def from_wire(cls, params: Mapping[str, Any]) -> "ParseFileParams":
        options = params.get("options")
        return cls(
            file_id=_require_str(params, "file_id", "parse_file.params"),
            kb_id=_require_str(params, "kb_id", "parse_file.params"),
            # 评审项 C-3：A 未补契约前，这里就是“契约缺字段”的唯一失败点。
            rel_path=_require_str(params, "rel_path", "parse_file.params（评审项 C-3）"),
            abs_path=_require_str(params, "abs_path", "parse_file.params"),
            format=_require_str(params, "format", "parse_file.params"),
            cache_dir=_require_str(params, "cache_dir", "parse_file.params"),
            options=ParseOptions.from_wire(options) if isinstance(options, dict) else ParseOptions(),
        )

    def to_wire(self) -> dict[str, Any]:
        return {
            "file_id": self.file_id,
            "kb_id": self.kb_id,
            "rel_path": self.rel_path,
            "abs_path": self.abs_path,
            "format": self.format,
            "cache_dir": self.cache_dir,
            "options": self.options.to_wire(),
        }


@dataclass(frozen=True)
class InitializeParams:
    """initialize 参数（§6.2）。"""

    protocol_version: str
    app_version: str = ""
    cache_root: str = ""
    log_level: str = "info"
    max_parallel: int = 2

    def __post_init__(self) -> None:
        if self.max_parallel < 1:
            raise InvalidParams("initialize.max_parallel 必须 >= 1", reason="invalid_max_parallel")

    @classmethod
    def from_wire(cls, params: Mapping[str, Any]) -> "InitializeParams":
        log_level = params.get("log_level", "info")
        return cls(
            protocol_version=_require_str(params, "protocol_version", "initialize.params"),
            app_version=_optional_str(params, "app_version") or "",
            cache_root=_optional_str(params, "cache_root") or "",
            log_level=str(log_level if log_level in LOG_LEVELS else "info"),
            max_parallel=_optional_int(params, "max_parallel") or 2,
        )


@dataclass(frozen=True)
class InitializeResult:
    """initialize 返回（§6.2）。"""

    protocol_version: str
    mineru_version: str
    supported_formats: tuple[str, ...]
    device: str

    def to_dict(self) -> dict[str, Any]:
        return {
            "protocol_version": self.protocol_version,
            "mineru_version": self.mineru_version,
            "supported_formats": list(self.supported_formats),
            "device": self.device,
        }


@dataclass(frozen=True)
class HealthResult:
    """health 返回：§2.16 ParserHealth + §6.2 的 uptime_ms（评审项 C-2）。"""

    ok: bool
    protocol_version: str
    mineru_version: str
    inflight: int
    supported_formats: tuple[str, ...]
    uptime_ms: int

    def to_dict(self) -> dict[str, Any]:
        return {
            "ok": self.ok,
            "protocol_version": self.protocol_version,
            "mineru_version": self.mineru_version,
            "inflight": self.inflight,
            "supported_formats": list(self.supported_formats),
            "uptime_ms": self.uptime_ms,
        }


def protocol_major(version: str) -> str:
    """取 MAJOR（§6.5：MAJOR 不同即拒绝启动）。"""
    return version.split(".", 1)[0]


def summarize_document(document: ParsedDocument) -> dict[str, Any]:
    """给日志用的摘要：只含 id/计数，不含正文（BAN-16）。"""
    return {
        "file_id": document.file_id,
        "kind": document.kind,
        "blocks": len(document.blocks),
        "warnings": len(document.warnings),
    }
