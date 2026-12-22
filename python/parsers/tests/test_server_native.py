"""native 模式的 server 端到端单测：真实文件 → ParsedDocument + 缓存 + 错误码。"""

from __future__ import annotations

import hashlib
import io
import json
import unittest
from pathlib import Path

from perknow_parsers import models, protocol
from perknow_parsers.server import NATIVE_MINERU_VERSION, SidecarServer
from tests import temp_dir


def request(method, params=None, request_id="req-1"):
    return {"jsonrpc": "2.0", "id": request_id, "method": method, "params": params or {}}


def run_native(frames):
    stdin = io.BytesIO(b"".join(protocol.encode_frame(frame) for frame in frames))
    out = io.BytesIO()
    code = SidecarServer(out=out, mode="native").serve(stdin)
    responses = [json.loads(line) for line in out.getvalue().splitlines() if line.strip()]
    return code, responses


def parse_request(path: Path, *, rel_path: str, fmt: str, cache_dir: Path, keep_cache: bool = True) -> dict:
    return request(
        "parse_file",
        {
            "file_id": "0199a1f0-cccc-7c3a-9d2e-000000000004",
            "kb_id": "0199a1f0-1111-7c3a-9d2e-000000000001",
            "rel_path": rel_path,
            "abs_path": str(path),
            "format": fmt,
            "cache_dir": str(cache_dir),
            "options": {"mode": "standard", "keep_cache": keep_cache, "ocr": False},
        },
    )


class NativeParseTest(unittest.TestCase):
    def test_parse_markdown_and_write_cache(self):
        with temp_dir() as tmp:
            root = Path(tmp)
            source = root / "files" / "optics" / "basics.md"
            source.parent.mkdir(parents=True)
            body = "# 光学基础\n\n硅的折射率约为 3.5。\n\n```python\nn = 3.5\n```\n"
            source.write_bytes(body.encode("utf-8"))
            cache_dir = root / "cache" / "f1" / "native-1-x" / hashlib.sha256(body.encode()).hexdigest()
            code, responses = run_native(
                [
                    request("initialize", {"protocol_version": "1.0"}),
                    parse_request(source, rel_path="optics/basics.md", fmt="markdown", cache_dir=cache_dir),
                    request("shutdown"),
                ]
            )
            self.assertEqual(code, 0)
            self.assertEqual(responses[0]["result"]["mineru_version"], NATIVE_MINERU_VERSION)
            document = models.ParsedDocument.from_dict(responses[1]["result"])
            self.assertEqual(document.parser.name, "native")
            self.assertEqual([block.block_type for block in document.blocks], ["TITLE", "TEXT", "CODE"])
            self.assertEqual(document.blocks[2].text, "n = 3.5")
            self.assertEqual(document.cache_path, str(cache_dir))
            self.assertTrue((cache_dir / "parsed.json").is_file())
            meta = json.loads((cache_dir / "meta.json").read_text(encoding="utf-8"))
            self.assertEqual(meta["source_hash"], hashlib.sha256(body.encode()).hexdigest())

    def test_cache_disabled_leaves_no_directory(self):
        with temp_dir() as tmp:
            root = Path(tmp)
            source = root / "a.txt"
            source.write_text("一行文本\n", encoding="utf-8")
            cache_dir = root / "cache" / "f1"
            _, responses = run_native(
                [
                    request("initialize", {"protocol_version": "1.0"}),
                    parse_request(source, rel_path="a.txt", fmt="txt", cache_dir=cache_dir, keep_cache=False),
                ]
            )
            document = models.ParsedDocument.from_dict(responses[1]["result"])
            self.assertIsNone(document.cache_path)
            self.assertFalse((root / "cache").exists())

    def test_notebook_through_server(self):
        with temp_dir() as tmp:
            source = Path(tmp) / "analysis.ipynb"
            source.write_text(
                json.dumps(
                    {
                        "cells": [
                            {"cell_type": "markdown", "metadata": {}, "source": ["# 说明"]},
                            {"cell_type": "code", "metadata": {}, "outputs": [], "execution_count": None, "source": ["x = 1"]},
                        ],
                        "metadata": {},
                        "nbformat": 4,
                        "nbformat_minor": 5,
                    }
                ),
                encoding="utf-8",
            )
            _, responses = run_native(
                [
                    request("initialize", {"protocol_version": "1.0"}),
                    parse_request(source, rel_path="analysis.ipynb", fmt="notebook", cache_dir=Path(tmp) / "c"),
                ]
            )
            document = models.ParsedDocument.from_dict(responses[1]["result"])
            self.assertEqual(document.kind, "notebook")
            self.assertTrue(any(block.source_location.to_dict()["kind"] == "notebook" for block in document.blocks))

    def test_missing_file(self):
        with temp_dir() as tmp:
            ghost = Path(tmp) / "ghost.md"
            _, responses = run_native(
                [
                    request("initialize", {"protocol_version": "1.0"}),
                    parse_request(ghost, rel_path="ghost.md", fmt="markdown", cache_dir=Path(tmp) / "c"),
                ]
            )
            self.assertEqual(responses[1]["error"]["code"], -32012)
            self.assertEqual(responses[1]["error"]["data"]["app_code"], "PATH_NOT_FOUND")

    def test_invalid_pdf_is_parse_failed(self):
        """W4-C1：pdf 已不是“不支持”，坏 PDF 映射为 PARSE_FAILED（-32010）而不是 PARSE_UNSUPPORTED。"""
        with temp_dir() as tmp:
            source = Path(tmp) / "a.pdf"
            source.write_bytes(b"%PDF-1.4\nnot a real pdf body")
            _, responses = run_native(
                [
                    request("initialize", {"protocol_version": "1.0"}),
                    parse_request(source, rel_path="a.pdf", fmt="pdf", cache_dir=Path(tmp) / "c"),
                ]
            )
            self.assertEqual(responses[1]["error"]["code"], -32010)
            self.assertEqual(responses[1]["error"]["data"]["app_code"], "PARSE_FAILED")
            self.assertEqual(responses[1]["error"]["data"]["reason"], "invalid_pdf")

    def test_invalid_notebook_is_parse_failed(self):
        with temp_dir() as tmp:
            source = Path(tmp) / "bad.ipynb"
            source.write_text("{not json", encoding="utf-8")
            _, responses = run_native(
                [
                    request("initialize", {"protocol_version": "1.0"}),
                    parse_request(source, rel_path="bad.ipynb", fmt="notebook", cache_dir=Path(tmp) / "c"),
                ]
            )
            self.assertEqual(responses[1]["error"]["code"], -32010)
            self.assertEqual(responses[1]["error"]["data"]["app_code"], "PARSE_FAILED")

    def test_gb18030_fallback_warns(self):
        with temp_dir() as tmp:
            source = Path(tmp) / "gbk.txt"
            source.write_bytes("中文编码\n".encode("gb18030"))
            _, responses = run_native(
                [
                    request("initialize", {"protocol_version": "1.0"}),
                    parse_request(source, rel_path="gbk.txt", fmt="txt", cache_dir=Path(tmp) / "c"),
                ]
            )
            document = models.ParsedDocument.from_dict(responses[1]["result"])
            self.assertEqual(document.blocks[0].text, "中文编码")
            self.assertEqual([warning.code for warning in document.warnings], ["FALLBACK"])


if __name__ == "__main__":
    unittest.main()
