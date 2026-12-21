"""方法分发、取消、并发计数与生命周期（契约：interface-contracts.md §6.2/§6.4）。

模式（--mode）：

- `native`（默认）：真实解析 txt/md/json/code/ipynb（native_parser），写解析缓存（cache）。
- `echo`：不做解析，返回空块 + FALLBACK 警告（协议连通性测试）。
- `golden`：回放 tests/mocks/sidecar 下的契约样例，供 Rust/D 侧做协议级断言。

禁止（BAN-10）：写 kb.sqlite3、连 Qdrant、改 files/ 下原文件；只写调用方给的 cache_dir。
"""

from __future__ import annotations

import hashlib
import json
import logging
import time
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, BinaryIO, Callable, Mapping

from . import cache, models, native_parser, protocol
from .protocol import JsonRpcCode, ProtocolError

LOG = logging.getLogger("perknow_parsers.server")

#: echo 模式的占位“解析器版本”（真实 MinerU 版本在 W4 由 mineru_adapter 报告）。
ECHO_MINERU_VERSION = "echo-0"

#: W1 没有集成 MinerU；initialize/health 如实上报，不假装有 PDF/Office 解析能力。
NATIVE_MINERU_VERSION = "unavailable"

#: echo 模式声明自己是一个“什么都不解析”的解析器。
ECHO_PARSER = models.ParserInfo(name="echo", version="0", mode="echo")

#: initialize.supported_formats：W1 只报 native 能实际处理的 FileKind（C-9 取值集待定）。
SUPPORTED_FORMATS: tuple[str, ...] = native_parser.NATIVE_KINDS

#: 支持的运行模式。
MODES: tuple[str, ...] = ("native", "echo", "golden")

#: 方法名 -> handler 名（§6.2 的 5 个方法）。
METHODS: tuple[str, ...] = ("initialize", "health", "parse_file", "cancel", "shutdown")


def _now_rfc3339() -> str:
    """RFC 3339 UTC 毫秒（contracts/README.md §4）。"""
    stamp = datetime.now(timezone.utc).isoformat(timespec="milliseconds")
    return stamp.replace("+00:00", "Z")


def _decode_text(data: bytes) -> tuple[str, models.ParseWarning | None]:
    """UTF-8（含 BOM）优先；失败退到 GB18030；再失败用有损 UTF-8 并给 FALLBACK 警告。"""
    for encoding in ("utf-8-sig", "gb18030"):
        try:
            text = data.decode(encoding)
            warning = None
            if encoding != "utf-8-sig":
                warning = models.ParseWarning(
                    code="FALLBACK",
                    message="file is not valid UTF-8; decoded as gb18030",
                )
            return text.replace("\r\n", "\n").replace("\r", "\n"), warning
        except UnicodeDecodeError:
            continue
    warning = models.ParseWarning(
        code="FALLBACK",
        message="file is not valid UTF-8/GB18030; invalid bytes replaced",
    )
    return data.decode("utf-8", errors="replace").replace("\r\n", "\n"), warning


class SidecarServer:
    """stdio 之上的方法分发器；对每一帧请求产出一帧响应。"""

    def __init__(
        self,
        *,
        out: BinaryIO,
        golden_dir: str | Path | None = None,
        mode: str = "echo",
        clock: Callable[[], float] = time.monotonic,
    ) -> None:
        if mode not in MODES:
            raise ValueError(f"mode must be one of {MODES}, got {mode!r}")
        self._out = out
        self._mode = mode
        self._golden_dir = Path(golden_dir) if golden_dir else None
        self._clock = clock
        self._started_at = clock()
        self._initialized = False
        self._max_parallel = 2
        self._inflight: dict[str, str] = {}
        self._stop = False
        self._handlers: dict[str, Callable[[Mapping[str, Any]], Mapping[str, Any]]] = {
            "initialize": self._initialize,
            "health": self._health,
            "parse_file": self._parse_file,
            "cancel": self._cancel,
            "shutdown": self._shutdown,
        }

    # ------------------------------------------------------------------ 生命周期
    @property
    def stopped(self) -> bool:
        return self._stop

    def serve(self, stdin: BinaryIO) -> int:
        """逐行读帧、逐帧响应；返回进程退出码（0 正常，2 协议错误需重启）。"""
        LOG.info("sidecar 启动：protocol=%s golden=%s", protocol.PROTOCOL_VERSION, bool(self._golden_dir))
        for raw in stdin:
            if not raw.strip():
                continue
            try:
                frame = protocol.decode_frame(raw)
            except ProtocolError as exc:
                # §6.1：帧级错误无法可靠定位请求 id -> 由 Rust 侧重启 sidecar。
                LOG.error("帧级协议错误，退出以便重启：code=%s reason=%s", exc.code, exc.data.get("reason"))
                return 2
            try:
                response = self.handle(frame)
            except ProtocolError as exc:
                LOG.error("帧形态非法，退出以便重启：code=%s reason=%s", exc.code, exc.data.get("reason"))
                return 2
            if response is not None:
                try:
                    self._write(response)
                except ProtocolError as exc:
                    LOG.error("响应帧超限，退出以便重启：code=%s", exc.code)
                    return 2
            if self._stop:
                LOG.info("sidecar 收到 shutdown，正常退出")
                return 0
        LOG.info("stdin 关闭，sidecar 退出")
        return 0

    # ------------------------------------------------------------------ 分发
    def handle(self, frame: Mapping[str, Any]) -> dict[str, Any] | None:
        """处理一帧请求，返回响应帧；不可恢复的帧级问题向上抛 ProtocolError。"""
        if protocol.frame_kind(frame) != "request":
            raise ProtocolError(JsonRpcCode.INVALID_REQUEST, "sidecar 只接受请求帧")
        request_id = str(frame["id"])
        method = str(frame["method"])
        params = frame.get("params") or {}
        if not isinstance(params, dict):
            raise ProtocolError(JsonRpcCode.INVALID_PARAMS, "params 必须是对象")

        handler = self._handlers.get(method)
        if handler is None:
            # §6.5 MINOR 不匹配时，调用方按“能力缺失”处理。
            error = ProtocolError(
                JsonRpcCode.METHOD_NOT_FOUND,
                f"未知方法：{method}",
                {"reason": "method_not_found", "method": method},
            )
            return protocol.error_frame(request_id, error)

        started = self._clock()
        try:
            result = handler(params)
        except ProtocolError as exc:
            LOG.warning("方法失败：method=%s code=%s app_code=%s", method, exc.code, exc.app_code)
            return protocol.error_frame(request_id, exc)
        except models.InvalidParams as exc:
            error = ProtocolError(
                JsonRpcCode.INVALID_PARAMS,
                str(exc),
                {"reason": exc.reason, "method": method},
            )
            LOG.warning("参数非法：method=%s reason=%s", method, exc.reason)
            return protocol.error_frame(request_id, error)
        except Exception:  # noqa: BLE001 - sidecar 不得因单帧异常退出（§6.3 -32099）
            LOG.exception("方法内部异常：method=%s", method)
            error = ProtocolError(
                JsonRpcCode.SIDECAR_INTERNAL,
                "sidecar 内部异常",
                {"reason": "internal_error", "method": method},
            )
            return protocol.error_frame(request_id, error)

        LOG.debug("方法完成：method=%s elapsed_ms=%.1f", method, (self._clock() - started) * 1000.0)
        return protocol.success_frame(request_id, result)

    def _write(self, frame: Mapping[str, Any]) -> None:
        data = protocol.encode_frame(frame)
        self._out.write(data)  # type: ignore[arg-type]
        self._out.flush()

    # ------------------------------------------------------------------ 方法
    def _initialize(self, params: Mapping[str, Any]) -> Mapping[str, Any]:
        parsed = models.InitializeParams.from_wire(params)
        requested = parsed.protocol_version
        if models.protocol_major(requested) != models.protocol_major(protocol.PROTOCOL_VERSION):
            # §6.5：MAJOR 不同 -> 拒绝启动；重启无意义，data.retryable 必须为 false（评审项 C-7）。
            raise ProtocolError(
                JsonRpcCode.PROTOCOL_MISMATCH,
                f"sidecar 协议不兼容：期望 {protocol.PROTOCOL_VERSION}，收到 {requested}",
                {
                    "retryable": False,
                    "reason": "protocol_major_mismatch",
                    "expected": protocol.PROTOCOL_VERSION,
                    "received": requested,
                },
            )
        if models.protocol_major(requested) == models.protocol_major(protocol.PROTOCOL_VERSION) and (
            requested != protocol.PROTOCOL_VERSION
        ):
            LOG.warning("MINOR 协议差异：期望 %s 收到 %s（缺方法按 -32601 处理）", protocol.PROTOCOL_VERSION, requested)

        self._initialized = True
        self._max_parallel = parsed.max_parallel
        LOG.info("initialize 完成：max_parallel=%s cache_root=%s", parsed.max_parallel, bool(parsed.cache_root))
        replay = self._replay_result("initialize")
        if replay is not None:
            return replay
        return models.InitializeResult(
            protocol_version=protocol.PROTOCOL_VERSION,
            mineru_version=self._mineru_version(),
            supported_formats=SUPPORTED_FORMATS,
            device="cpu",
        ).to_dict()

    def _health(self, _params: Mapping[str, Any]) -> Mapping[str, Any]:
        replay = self._replay_result("health")
        if replay is not None:
            return replay
        return models.HealthResult(
            ok=True,
            protocol_version=protocol.PROTOCOL_VERSION,
            mineru_version=self._mineru_version(),
            inflight=len(self._inflight),
            supported_formats=SUPPORTED_FORMATS,
            uptime_ms=int((self._clock() - self._started_at) * 1000.0),
        ).to_dict()

    def _mineru_version(self) -> str:
        return ECHO_MINERU_VERSION if self._mode == "echo" else NATIVE_MINERU_VERSION

    def _parse_file(self, params: Mapping[str, Any]) -> Mapping[str, Any]:
        if not self._initialized:
            raise ProtocolError(
                JsonRpcCode.PROTOCOL_MISMATCH,
                "sidecar 尚未 initialize",
                {"retryable": True, "reason": "not_initialized"},
            )
        parsed = models.ParseFileParams.from_wire(params)
        try:
            native_parser.resolve_kind(parsed.format)
        except native_parser.NativeParseError as exc:
            code = JsonRpcCode.PARSE_UNSUPPORTED if exc.code == "PARSE_UNSUPPORTED" else JsonRpcCode.PARSE_FAILED
            raise ProtocolError(
                code,
                str(exc),
                {"file_id": parsed.file_id, "reason": exc.reason, "format": parsed.format},
            ) from exc

        started = self._clock()
        self._inflight[parsed.file_id] = parsed.format
        try:
            replay = self._replay_result("parse_file")
            if replay is not None:
                result = dict(replay)
                # 让 mock 回放对任意请求可用：只替换与请求相关的定位字段。
                result["file_id"] = parsed.file_id
                result["rel_path"] = parsed.rel_path
                if parsed.format in native_parser.NATIVE_KINDS:
                    result["kind"] = parsed.format
                return result
            if self._mode == "echo":
                return self._parse_echo(parsed, started)
            return self._parse_native(parsed, started)
        finally:
            self._inflight.pop(parsed.file_id, None)

    def _parse_echo(self, parsed: models.ParseFileParams, started: float) -> Mapping[str, Any]:
        """echo 模式：不解析真实文件，返回空块 + FALLBACK（明确表示“没解析”）。"""
        return models.ParsedDocument(
            file_id=parsed.file_id,
            rel_path=parsed.rel_path,
            kind=parsed.format if parsed.format in native_parser.NATIVE_KINDS else "other",
            parser=ECHO_PARSER,
            blocks=(),
            warnings=(
                models.ParseWarning(
                    code="FALLBACK",
                    message="echo 模式：未做真实解析（W1 仅 native 模式解析 txt/md/json/code/ipynb）",
                ),
            ),
            page_count=None,
            cache_path=None,
            parsed_at=_now_rfc3339(),
            elapsed_ms=int((self._clock() - started) * 1000.0),
        ).to_dict()

    def _parse_native(self, parsed: models.ParseFileParams, started: float) -> Mapping[str, Any]:
        """native 模式：读文件 → 纯函数解析 → 写缓存（§6.4.7 只写 cache_dir）。

        W4-C1：pdf/docx/xlsx/image 走 `parse_native_bytes`（不解码成文本）；其余走 `parse_native(text)`。
        抽取图资产只在 cache 打开且给定 cache_dir 时写入 `<cache_dir>/assets/`（此时文档才带抽取图 IMAGE 块）。
        """
        try:
            kind = native_parser.resolve_kind(parsed.format)
        except native_parser.NativeParseError as exc:
            code = JsonRpcCode.PARSE_UNSUPPORTED if exc.code == "PARSE_UNSUPPORTED" else JsonRpcCode.PARSE_FAILED
            raise ProtocolError(
                code,
                str(exc),
                {"file_id": parsed.file_id, "reason": exc.reason, "format": parsed.format},
            ) from exc

        path = Path(parsed.abs_path)
        if not path.is_file():
            raise ProtocolError(
                JsonRpcCode.PATH_NOT_FOUND,
                "file is missing at parse time",
                {"file_id": parsed.file_id, "reason": "file_missing"},
            )
        try:
            data = path.read_bytes()
        except OSError as exc:
            # 不把绝对路径/系统消息透出去（BAN-16）。
            raise ProtocolError(
                JsonRpcCode.PARSE_FAILED,
                f"cannot read file: {exc.__class__.__name__}",
                {"file_id": parsed.file_id, "reason": "io_error"},
            ) from exc

        cache_available = bool(parsed.options.cache_enabled and parsed.cache_dir)
        encoding_warning: models.ParseWarning | None = None
        try:
            if kind in native_parser.BINARY_KINDS:
                page_range = None
                if parsed.options.page_range is not None:
                    page_range = (parsed.options.page_range.start, parsed.options.page_range.end)
                result = native_parser.parse_native_bytes(
                    data,
                    parsed.format,
                    rel_path=parsed.rel_path,
                    page_range=page_range,
                    with_assets=cache_available,
                )
            else:
                text, encoding_warning = _decode_text(data)
                result = native_parser.parse_native(text, parsed.format, rel_path=parsed.rel_path)
        except native_parser.NativeParseError as exc:
            raise ProtocolError(
                JsonRpcCode.PARSE_FAILED,
                str(exc),
                {"file_id": parsed.file_id, "reason": exc.reason},
            ) from exc

        if result.assets and cache_available:
            try:
                cache.write_assets(parsed.cache_dir, result.assets)
            except OSError as exc:
                raise ProtocolError(
                    JsonRpcCode.PARSE_FAILED,
                    f"cannot write extracted image assets: {exc.__class__.__name__}",
                    {"file_id": parsed.file_id, "reason": "cache_asset_write_failed"},
                ) from exc

        warnings = list(result.warnings)
        if encoding_warning is not None:
            warnings.insert(0, encoding_warning)
        document = models.ParsedDocument(
            file_id=parsed.file_id,
            rel_path=parsed.rel_path,
            kind=result.kind,
            parser=native_parser.NATIVE_PARSER_INFO,
            blocks=result.blocks,
            warnings=tuple(warnings),
            page_count=result.page_count,
            cache_path=None,
            parsed_at=_now_rfc3339(),
            elapsed_ms=int((self._clock() - started) * 1000.0),
        )
        if cache_available:
            source_hash = hashlib.sha256(data).hexdigest()
            document = cache.write(
                document,
                parsed.cache_dir,
                source_hash=source_hash,
                created_at=document.parsed_at,
            )
        LOG.debug(
            "parse_file ok: file_id=%s kind=%s blocks=%d warnings=%d cached=%s",
            document.file_id,
            document.kind,
            len(document.blocks),
            len(document.warnings),
            bool(document.cache_path),
        )
        return document.to_dict()

    def _cancel(self, params: Mapping[str, Any]) -> Mapping[str, Any]:
        # §6.2 的参数名是 id；target_id 作为兼容别名（评审项 C-4）。
        target = params.get("target_id") or params.get("id")
        if not isinstance(target, str) or not target:
            raise models.InvalidParams("cancel.params.id 必填（被取消的 parse_file 请求 id）", reason="missing_id")
        cancelled = target in self._inflight
        LOG.info("cancel：target=%s cancelled=%s", target, cancelled)
        replay = self._replay_result("cancel")
        if replay is not None:
            return replay
        return {"cancelled": cancelled}

    def _shutdown(self, _params: Mapping[str, Any]) -> Mapping[str, Any]:
        self._stop = True
        replay = self._replay_result("shutdown")
        if replay is not None:
            return replay
        return {"ok": True}

    # ------------------------------------------------------------------ golden 回放
    def _replay_result(self, method: str) -> Mapping[str, Any] | None:
        """回放 tests/mocks/sidecar 下的契约样例（mock sidecar，不做真实解析）。"""
        if self._golden_dir is None:
            return None
        path = self._golden_dir / f"{method}.response.json"
        if not path.is_file():
            return None
        frame = json.loads(path.read_text(encoding="utf-8"))
        if not isinstance(frame, dict) or not isinstance(frame.get("result"), dict):
            raise ProtocolError(
                JsonRpcCode.SIDECAR_INTERNAL,
                f"黄金报文缺少 result：{path.name}",
                {"reason": "golden_sample_invalid"},
            )
        return frame["result"]
