"""解析错误的公共类型（native_parser / native_formats 共用，避免循环导入）。"""

from __future__ import annotations


class NativeParseError(Exception):
    """带上 app_code 语义的解析错误，由 server 映射到 §6.3 的错误码。"""

    def __init__(self, message: str, *, code: str = "PARSE_FAILED", reason: str = "parse_failed") -> None:
        super().__init__(message)
        self.code = code
        self.reason = reason
