"""解析缓存写入（data-model.md §7）。

目录形态：`<kb_root>/cache/<file_id>/<parser_version>-<options_hash>/<content_hash>/`。

职责边界：

- **Rust 侧**（crates/pipeline）负责算目录、命中判断、反序列化 `parsed.json`；
- **sidecar** 只写调用方给的 `cache_dir`（§6.4.7 数据边界），不决定缓存键。
- 本模块只写 `parsed.json` + `meta.json`，原子替换，失败不留半成品。
"""

from __future__ import annotations

import hashlib
import json
import os
from dataclasses import replace
from pathlib import Path
from typing import Sequence

from . import models

#: 缓存键里 options 哈希的长度（16 hex；目录长度可控，碰撞概率可忽略）。
OPTIONS_HASH_LEN = 16

#: 目录名里不允许的字符（Windows 与 POSIX 取交集）。
_UNSAFE = set('<>:"/\\|?*')


def _safe_token(value: str) -> str:
    cleaned = "".join("_" if (char in _UNSAFE or ord(char) < 32) else char for char in value.strip())
    return cleaned or "unknown"


def options_hash(options: models.ParseOptions) -> str:
    """`parse_options_hash`：对线上口径的 options 做稳定序列化再取 SHA-256 前 16 hex。"""
    canonical = json.dumps(options.to_wire(), ensure_ascii=False, sort_keys=True, separators=(",", ":"))
    return hashlib.sha256(canonical.encode("utf-8")).hexdigest()[:OPTIONS_HASH_LEN]


def cache_dir(
    kb_root: str | Path,
    file_id: str,
    parser_version: str,
    options: models.ParseOptions,
    content_hash: str,
) -> Path:
    """按 §7 的层级拼出缓存目录（Rust 侧也用同一口径）。"""
    token = f"{_safe_token(parser_version)}-{options_hash(options)}"
    return Path(kb_root) / "cache" / _safe_token(file_id) / token / _safe_token(content_hash)


def _long_path(path: Path) -> Path:
    r"""Windows MAX_PATH（260）保护：真实文件操作改用 \\?\ 扩展长度路径。

    缓存目录按契约是 `<kb_root>/cache/<file_id>/<parser_version>-<options_hash>/<content_hash>/`，
    再加 `parsed.json.tmp-<pid>` 中段可达 260+ 字符；Python 的 pathlib 默认不带 `\\?\` 前缀，
    会在原子写的临时文件名上抛 FileNotFoundError（W4-C2 本机 sidecar round-trip 失败根因）。
    仅在 Windows 且路径 >= 240 字符时加前缀；返回给调用方/写进文档的 `cache_path` 仍是原始路径。
    """
    if os.name != "nt":
        return path
    text = str(path)
    if len(text) < 240 or text.startswith("\\\\?\\"):
        return path
    absolute = os.path.abspath(text)
    if absolute.startswith("\\\\"):
        # UNC：\\server\share -> \\?\UNC\server\share
        return Path("\\\\?\\UNC\\" + absolute.lstrip("\\"))
    return Path("\\\\?\\" + absolute)


def _atomic_write(path: Path, payload: str) -> None:
    fs_path = _long_path(path)
    tmp = fs_path.with_name(f"{fs_path.name}.tmp-{os.getpid()}")
    tmp.write_text(payload, encoding="utf-8", newline="\n")
    os.replace(tmp, fs_path)


def _atomic_write_bytes(path: Path, payload: bytes) -> None:
    fs_path = _long_path(path)
    tmp = fs_path.with_name(f"{fs_path.name}.tmp-{os.getpid()}")
    tmp.write_bytes(payload)
    os.replace(tmp, fs_path)


def write_assets(directory: str | Path, assets: Sequence[tuple[str, bytes]]) -> None:
    """把抽取图资产写到 `<cache_dir>/assets/...`（W4-C1；仅允许安全的相对路径）。

    资产只写调用方给的 cache_dir（BAN-10）；Windows 长路径走 `_long_path`；每张图原子替换。
    """
    target = _long_path(Path(directory))
    for rel_path, payload in assets:
        rel_posix = rel_path.replace("\\", "/")
        parts = [part for part in rel_posix.split("/") if part]
        if (
            not parts
            or rel_posix.startswith("/")
            or ":" in rel_posix
            or any(part in (".", "..") for part in parts)
        ):
            raise ValueError(f"unsafe asset path: {rel_path!r}")
        destination = target.joinpath(*parts)
        destination.parent.mkdir(parents=True, exist_ok=True)
        _atomic_write_bytes(destination, payload)


def write(
    document: models.ParsedDocument,
    directory: str | Path,
    *,
    source_hash: str,
    created_at: str,
) -> models.ParsedDocument:
    """把解析产物写入缓存目录，返回带绝对 `cache_path` 的文档副本。

    `parsed.json` 内 `cache_path` 置 null（§7 规则 3：缓存文件内只用相对路径）。
    """
    target = Path(directory)
    _long_path(target).mkdir(parents=True, exist_ok=True)

    payload = document.to_dict()
    payload["cache_path"] = None
    _atomic_write(target / "parsed.json", json.dumps(payload, ensure_ascii=False, indent=2) + "\n")

    meta = {
        "parser": document.parser.to_dict(),
        "version": document.parser.version,
        "mode": document.parser.mode,
        "created_at": created_at,
        "source_hash": source_hash,
    }
    _atomic_write(target / "meta.json", json.dumps(meta, ensure_ascii=False, indent=2) + "\n")
    return replace(document, cache_path=str(target))


def read_meta(directory: str | Path) -> dict | None:
    """读 `meta.json`（Rust 侧命中后可用来判断 parser/version 是否一致）。"""
    path = _long_path(Path(directory)) / "meta.json"
    if not path.is_file():
        return None
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return None
