"""W4-C1/W4-C2 细粒度单测：多格式 native 解析、抽取图资产、长路径缓存。"""

from __future__ import annotations

import io
import unittest
from pathlib import Path

from perknow_parsers import cache, models, native_parser as parser
from perknow_parsers.server import SidecarServer
from tests import REPO_ROOT, temp_dir

FIXTURES = REPO_ROOT / "tests" / "integration" / "fixtures"
DIAGRAM = FIXTURES / "image" / "diagram.png"


def _docx_bytes_with_picture() -> bytes:
    from docx import Document

    document = Document()
    document.add_heading("图示", level=1)
    document.add_paragraph("带图片的段落")
    document.add_picture(str(DIAGRAM))
    buffer = io.BytesIO()
    document.save(buffer)
    return buffer.getvalue()


def _run_native(frames):
    import json

    from perknow_parsers import protocol

    stdin = io.BytesIO(b"".join(protocol.encode_frame(frame) for frame in frames))
    out = io.BytesIO()
    code = SidecarServer(out=out, mode="native").serve(stdin)
    responses = [json.loads(line) for line in out.getvalue().splitlines() if line.strip()]
    return code, responses


def _payload(method, params, request_id="req-1"):
    return {"jsonrpc": "2.0", "id": request_id, "method": method, "params": params or {}}


def _parse_payload(path: Path, *, rel_path: str, fmt: str, cache_dir: Path, keep_cache: bool = True):
    return _payload(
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


class TextFormatsTest(unittest.TestCase):
    def test_csv_pads_short_rows_and_sheet_is_basename(self):
        result = parser.parse_native("a,b\n1\n", "csv", rel_path="dir/t.csv")
        self.assertEqual([block.block_type for block in result.blocks], ["TABLE"])
        table = result.blocks[0].table
        self.assertEqual(table.sheet, "t.csv")
        self.assertEqual(table.rows, (("a", "b"), ("1", "")))
        self.assertEqual(result.blocks[0].source_location.to_dict()["kind"], "table")
        self.assertEqual(result.blocks[0].source_location.to_dict()["sheet"], "t.csv")

    def test_empty_csv_is_empty_text_warning(self):
        result = parser.parse_native("\n\n", "csv", rel_path="x.csv")
        self.assertEqual(result.blocks, ())
        self.assertEqual([warning.code for warning in result.warnings], ["EMPTY_TEXT"])

    def test_html_drops_script_and_style_and_uses_title_only_as_fallback(self):
        html = (
            "<html><head><title>T</title><style>p{color:red}</style>"
            "<script>evil()</script></head><body><p>Hello <b>world</b></p></body></html>"
        )
        result = parser.parse_native(html, "html")
        self.assertEqual([block.block_type for block in result.blocks], ["TEXT"])
        self.assertEqual(result.blocks[0].text, "Hello world")
        self.assertNotIn("evil", result.blocks[0].text)

        only_title = parser.parse_native("<html><head><title>Only Title</title></head><body></body></html>", "html")
        self.assertEqual([block.block_type for block in only_title.blocks], ["TITLE"])
        self.assertEqual(only_title.blocks[0].text, "Only Title")

    def test_html_table_rows_become_text_with_cell_separators(self):
        result = parser.parse_native("<table><tr><th>A</th><th>B</th></tr><tr><td>1</td><td>2</td></tr></table>", "html")
        texts = [block.text for block in result.blocks]
        self.assertEqual(texts, ["A | B", "1 | 2"])


class PdfTest(unittest.TestCase):
    def test_page_range_outside_document_yields_empty_text(self):
        data = (FIXTURES / "pdf" / "minimal-text.pdf").read_bytes()
        result = parser.parse_native_bytes(data, "pdf", rel_path="pdf/minimal-text.pdf", page_range=(2, 5))
        self.assertEqual(result.page_count, 1)
        self.assertEqual(result.blocks, ())
        self.assertEqual([warning.code for warning in result.warnings], ["EMPTY_TEXT"])

        in_range = parser.parse_native_bytes(data, "pdf", rel_path="pdf/minimal-text.pdf", page_range=(1, 1))
        self.assertEqual([block.block_type for block in in_range.blocks], ["TEXT"])
        self.assertEqual(in_range.blocks[0].source_location.to_dict()["kind"], "pdf")
        self.assertEqual(in_range.blocks[0].source_location.to_dict()["page"], 1)

    def test_encrypted_pdf_is_parse_failed(self):
        from pypdf import PdfWriter

        writer = PdfWriter()
        writer.add_blank_page(width=200, height=200)
        writer.encrypt("secret")
        buffer = io.BytesIO()
        writer.write(buffer)
        with self.assertRaises(parser.NativeParseError) as ctx:
            parser.parse_native_bytes(buffer.getvalue(), "pdf", rel_path="secret.pdf")
        self.assertEqual(ctx.exception.code, "PARSE_FAILED")
        self.assertEqual(ctx.exception.reason, "encrypted_pdf")


class DocxImageTest(unittest.TestCase):
    def test_embedded_picture_is_extracted_with_assets_flag(self):
        data = _docx_bytes_with_picture()
        with self.assertRaises(parser.NativeParseError):
            parser.parse_native_bytes(b"not a zip", "docx", rel_path="bad.docx")
        result = parser.parse_native_bytes(data, "docx", rel_path="docs/with-image.docx")
        self.assertEqual(result.blocks[0].block_type, "TITLE")
        images = [block for block in result.blocks if block.block_type == "IMAGE"]
        self.assertEqual(len(images), 1)
        self.assertEqual(images[0].image.rel_path, "assets/docx-1.png")
        self.assertEqual(images[0].source_location.to_dict(), {"kind": "image", "file": "assets/docx-1.png"})
        self.assertEqual([name for name, _ in result.assets], ["assets/docx-1.png"])
        self.assertTrue(result.assets[0][1].startswith(b"\x89PNG\r\n\x1a\n"))

        without = parser.parse_native_bytes(data, "docx", rel_path="docs/with-image.docx", with_assets=False)
        self.assertEqual([block for block in without.blocks if block.block_type == "IMAGE"], [])
        self.assertEqual(without.assets, ())


class ServerAssetTest(unittest.TestCase):
    def test_docx_embedded_image_written_under_cache_path_assets(self):
        data = _docx_bytes_with_picture()
        with temp_dir() as tmp:
            root = Path(tmp)
            source = root / "files" / "docs" / "with-image.docx"
            source.parent.mkdir(parents=True)
            source.write_bytes(data)
            cache_dir = root / "cache" / "f1" / "native-1-abc" / "hash"
            code, responses = _run_native(
                [
                    _payload("initialize", {"protocol_version": "1.0"}),
                    _parse_payload(source, rel_path="docs/with-image.docx", fmt="docx", cache_dir=cache_dir),
                    _payload("shutdown", {}),
                ]
            )
            self.assertEqual(code, 0)
            result = responses[1]["result"]
            self.assertEqual(result["cache_path"], str(cache_dir))
            image_blocks = [block for block in result["blocks"] if block["block_type"] == "IMAGE"]
            self.assertEqual(len(image_blocks), 1)
            self.assertEqual(image_blocks[0]["image"]["rel_path"], "assets/docx-1.png")
            self.assertTrue((cache_dir / "assets" / "docx-1.png").is_file())
            self.assertTrue((cache_dir / "parsed.json").is_file())
            parsed = (cache_dir / "parsed.json").read_text(encoding="utf-8")
            self.assertIn("assets/docx-1.png", parsed)

    def test_docx_cache_disabled_has_no_extracted_image_blocks(self):
        data = _docx_bytes_with_picture()
        with temp_dir() as tmp:
            root = Path(tmp)
            source = root / "files" / "docs" / "with-image.docx"
            source.parent.mkdir(parents=True)
            source.write_bytes(data)
            cache_dir = root / "cache-disabled"
            code, responses = _run_native(
                [
                    _payload("initialize", {"protocol_version": "1.0"}),
                    _parse_payload(
                        source, rel_path="docs/with-image.docx", fmt="docx", cache_dir=cache_dir, keep_cache=False
                    ),
                    _payload("shutdown", {}),
                ]
            )
            self.assertEqual(code, 0)
            result = responses[1]["result"]
            self.assertIsNone(result["cache_path"])
            self.assertEqual([block for block in result["blocks"] if block["block_type"] == "IMAGE"], [])
            self.assertFalse(cache_dir.exists())


class CacheAssetGuardTest(unittest.TestCase):
    def test_write_assets_rejects_traversal_and_writes_normal_assets(self):
        with temp_dir() as tmp:
            target = Path(tmp)
            with self.assertRaises(ValueError):
                cache.write_assets(target, [("../evil.png", b"x")])
            with self.assertRaises(ValueError):
                cache.write_assets(target, [("/abs.png", b"x")])
            cache.write_assets(target, [("assets/a.png", b"PNGDATA")])
            self.assertEqual((target / "assets" / "a.png").read_bytes(), b"PNGDATA")
