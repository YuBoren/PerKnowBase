"""NDJSON JSON-RPC 2.0 协议层（契约：`contracts/interface-contracts.md` §6.1/§6.3）。

- 一行一个 JSON 对象，UTF-8，无 BOM，无多余空白行；单行上限 32 MiB。
- stdout 只能出现协议帧；日志一律走 stderr（BAN-10 的传输侧要求）。
- JSON-RPC 帧错误码与 app_code 的映射在本模块集中定义，server 与测试共用一份。

Phase-0 只实现编解码与错误映射，不做真实解析。
"""

from __future__ import annotations

import json
from enum import IntEnum
from typing import Any, Mapping

#: 与 `contract_version` 解耦的 sidecar 协议版本（§6.5，MAJOR.MINOR）。
PROTOCOL_VERSION = "1.0"

JSONRPC_VERSION = "2.0"

#: §6.1：单行上限 32 MiB，超限视为协议错误并由 Rust 侧重启 sidecar。
MAX_FRAME_BYTES = 32 * 1024 * 1024


class JsonRpcCode(IntEnum):
    """帧级错误码：标准 JSON-RPC 码 + 契约 §6.3 定义的 -320xx。"""

    PARSE_ERROR = -32700
    INVALID_REQUEST = -32600
    METHOD_NOT_FOUND = -32601
    INVALID_PARAMS = -32602
    INTERNAL_ERROR = -32603

    # ↓ 契约 §6.3 表
    PROTOCOL_MISMATCH = -32001
    CANCELLED = -32002
    PARSE_FAILED = -32010
    PARSE_UNSUPPORTED = -32011
    PATH_NOT_FOUND = -32012
    SIDECAR_INTERNAL = -32099


#: 契约 §6.3 的 6 个映射；标准 JSON-RPC 码没有契约映射，统一按 `INTERNAL` 上抛。
APP_CODE_BY_JSONRPC: dict[int, str] = {
    JsonRpcCode.PROTOCOL_MISMATCH: "PARSER_UNAVAILABLE",
    JsonRpcCode.CANCELLED: "CANCELLED",
    JsonRpcCode.PARSE_FAILED: "PARSE_FAILED",
    JsonRpcCode.PARSE_UNSUPPORTED: "PARSE_UNSUPPORTED",
    JsonRpcCode.PATH_NOT_FOUND: "PATH_NOT_FOUND",
    JsonRpcCode.SIDECAR_INTERNAL: "INTERNAL",
    JsonRpcCode.PARSE_ERROR: "INTERNAL",
    JsonRpcCode.INVALID_REQUEST: "INTERNAL",
    JsonRpcCode.METHOD_NOT_FOUND: "INTERNAL",
    JsonRpcCode.INVALID_PARAMS: "INTERNAL",
    JsonRpcCode.INTERNAL_ERROR: "INTERNAL",
}

#: 与 `interface-contracts.md` §2 的 retryable 列一致（`PARSER_UNAVAILABLE` 为 True）。
RETRYABLE_BY_APP_CODE: dict[str, bool] = {
    "PARSER_UNAVAILABLE": True,
    "CANCELLED": False,
    "PARSE_FAILED": True,
    "PARSE_UNSUPPORTED": False,
    "PATH_NOT_FOUND": False,
    "INTERNAL": False,
}


def app_code_for(code: int) -> str:
    """把帧级错误码映射为 `AppError.code`；未知码按 `INTERNAL` 处理（§2.17）。"""
    return APP_CODE_BY_JSONRPC.get(int(code), "INTERNAL")


def retryable_for(app_code: str) -> bool:
    """按 app_code 给出可重试性，供 data.retryable 填充。"""
    return RETRYABLE_BY_APP_CODE.get(app_code, False)


class ProtocolError(Exception):
    """可在帧边界上报的错误；`to_frame` 生成 §6.3 形态的错误响应。"""

    def __init__(self, code: int, message: str, data: Mapping[str, Any] | None = None) -> None:
        super().__init__(message)
        self.code = int(code)
        self.message = message
        self.data: dict[str, Any] = dict(data or {})
        self.app_code = app_code_for(self.code)

    def to_frame(self, request_id: str | None) -> dict[str, Any]:
        """生成错误响应帧；data 里固定带上 `app_code`。"""
        data: dict[str, Any] = {"app_code": self.data.pop("app_code", self.app_code)}
        data.setdefault("retryable", retryable_for(data["app_code"]))
        data.update(self.data)
        payload: dict[str, Any] = {"code": self.code, "message": self.message, "data": data}
        return {"jsonrpc": JSONRPC_VERSION, "id": request_id, "error": payload}


def decode_frame(raw: bytes | str) -> dict[str, Any]:
    """解析并校验一行帧，返回 dict；失败抛 `ProtocolError`。"""
    data = raw.encode("utf-8") if isinstance(raw, str) else raw
    if len(data) > MAX_FRAME_BYTES:
        raise ProtocolError(
            JsonRpcCode.INVALID_REQUEST,
            f"frame exceeds {MAX_FRAME_BYTES} bytes",
            {"reason": "frame_too_large", "bytes": len(data)},
        )
    if data.endswith(b"\n"):
        data = data[:-1]
    if not data.strip():
        raise ProtocolError(JsonRpcCode.PARSE_ERROR, "empty frame")

    try:
        text = data.decode("utf-8")
    except UnicodeDecodeError as exc:
        raise ProtocolError(JsonRpcCode.PARSE_ERROR, f"frame is not valid UTF-8: {exc.reason}") from exc
    try:
        frame = json.loads(text)
    except json.JSONDecodeError as exc:
        raise ProtocolError(JsonRpcCode.PARSE_ERROR, f"invalid JSON: {exc.msg}") from exc

    if not isinstance(frame, dict):
        raise ProtocolError(JsonRpcCode.INVALID_REQUEST, "frame must be a JSON object")
    if frame.get("jsonrpc") != JSONRPC_VERSION:
        raise ProtocolError(JsonRpcCode.INVALID_REQUEST, 'jsonrpc must be "2.0"')

    request_id = frame.get("id")
    if not isinstance(request_id, str) or not request_id:
        raise ProtocolError(JsonRpcCode.INVALID_REQUEST, "id must be a non-empty string")

    kind = frame_kind(frame)
    if kind == "request":
        method = frame.get("method")
        if not isinstance(method, str) or not method:
            raise ProtocolError(JsonRpcCode.INVALID_REQUEST, "method must be a non-empty string")
        params = frame.get("params", {})
        if not isinstance(params, dict):
            raise ProtocolError(JsonRpcCode.INVALID_PARAMS, "params must be a JSON object")
    return frame


def frame_kind(frame: Mapping[str, Any]) -> str:
    """判定帧形态：`request` / `success` / `failure`（schema 的 oneOf）。"""
    has_method = "method" in frame
    has_result = "result" in frame
    has_error = "error" in frame
    if has_method and (has_result or has_error):
        raise ProtocolError(JsonRpcCode.INVALID_REQUEST, "frame mixes request and response members")
    if has_method:
        return "request"
    if has_result and has_error:
        raise ProtocolError(JsonRpcCode.INVALID_REQUEST, "response carries both result and error")
    if has_result:
        return "success"
    if has_error:
        return "failure"
    raise ProtocolError(JsonRpcCode.INVALID_REQUEST, "frame is neither request nor response")


def encode_frame(payload: Mapping[str, Any]) -> bytes:
    """编码为单行 UTF-8 字节（含行尾 \n）；超限抛 `ProtocolError`。"""
    line = json.dumps(dict(payload), ensure_ascii=False, separators=(",", ":"))
    data = line.encode("utf-8") + b"\n"
    if len(data) > MAX_FRAME_BYTES:
        raise ProtocolError(
            JsonRpcCode.INVALID_REQUEST,
            f"response frame exceeds {MAX_FRAME_BYTES} bytes",
            {"reason": "frame_too_large", "bytes": len(data)},
        )
    return data


def success_frame(request_id: str, result: Mapping[str, Any]) -> dict[str, Any]:
    """生成成功响应帧。"""
    return {"jsonrpc": JSONRPC_VERSION, "id": request_id, "result": dict(result)}


def error_frame(request_id: str | None, error: ProtocolError) -> dict[str, Any]:
    """生成错误响应帧。"""
    return error.to_frame(request_id)
