"""契约数据模型单测：§2.4 报文形态、枚举大小写、§6.2 参数映射。"""

from __future__ import annotations

import json
import unittest

from perknow_parsers import models
from tests import GOLDEN_DIR


class SourceLocationTest(unittest.TestCase):
    def test_all_variants_roundtrip(self):
        samples = [
            {"kind": "text", "line_start": 42, "line_end": 48, "col_start": 0, "col_end": 0},
            {"kind": "pdf", "page": 7, "bbox": [72.1, 110.4, 510.2, 300.9]},
            {"kind": "pdf", "page": 3, "bbox": None},
            {"kind": "image", "file": "notes/pics/a.png"},
            {"kind": "table", "sheet": "Sheet1", "row": 12, "col": 3},
            {"kind": "table", "sheet": "measurements.csv", "row": None, "col": None},
            {"kind": "notebook", "cell": 5, "cell_kind": "code"},
        ]
        for sample in samples:
            with self.subTest(sample=sample):
                self.assertEqual(models.SourceLocation.from_dict(sample).to_dict(), sample)

    def test_text_invariant(self):
        with self.assertRaises(models.InvalidParams):
            models.SourceLocation.text(0, 3)
        with self.assertRaises(models.InvalidParams):
            models.SourceLocation.text(5, 4)

    def test_pdf_page_must_be_positive(self):
        with self.assertRaises(models.InvalidParams):
            models.SourceLocation.pdf(0)

    def test_unknown_kind_rejected(self):
        with self.assertRaises(models.InvalidParams):
            models.SourceLocation(kind="video")


class BlockTest(unittest.TestCase):
    def test_block_type_must_be_uppercase(self):
        with self.assertRaises(models.InvalidParams) as ctx:
            models.Block(
                block_id="b0",
                order=0,
                block_type="text",
                text="x",
                source_location=models.SourceLocation.text(1, 1),
            )
        self.assertEqual(ctx.exception.reason, "invalid_block_type")

    def test_image_block_requires_image_ref(self):
        with self.assertRaises(models.InvalidParams):
            models.Block(
                block_id="b0",
                order=0,
                block_type="IMAGE",
                text=None,
                source_location=models.SourceLocation.image("a.png"),
            )

    def test_table_block_requires_table(self):
        with self.assertRaises(models.InvalidParams):
            models.Block(
                block_id="b0",
                order=0,
                block_type="TABLE",
                text=None,
                source_location=models.SourceLocation.table("Sheet1"),
            )

    def test_warning_code_is_uppercase(self):
        with self.assertRaises(models.InvalidParams):
            models.ParseWarning(code="fallback", message="x")


class ParsedDocumentTest(unittest.TestCase):
    def setUp(self):
        frame = json.loads((GOLDEN_DIR / "parse_file.response.json").read_text(encoding="utf-8"))
        self.result = frame["result"]

    def test_golden_roundtrip_is_lossless(self):
        document = models.ParsedDocument.from_dict(self.result)
        self.assertEqual(document.to_dict(), self.result)

    def test_missing_required_field_is_rejected(self):
        broken = dict(self.result)
        broken.pop("warnings")
        with self.assertRaises(models.InvalidParams):
            models.ParsedDocument.from_dict(broken)

    def test_unknown_kind_rejected(self):
        broken = dict(self.result)
        broken["kind"] = "excel"
        with self.assertRaises(models.InvalidParams):
            models.ParsedDocument.from_dict(broken)

    def test_summary_has_no_body(self):
        summary = models.summarize_document(models.ParsedDocument.from_dict(self.result))
        self.assertEqual(summary["blocks"], 3)
        self.assertNotIn("content", summary)


class ParseFileParamsTest(unittest.TestCase):
    def setUp(self):
        frame = json.loads((GOLDEN_DIR / "parse_file.request.json").read_text(encoding="utf-8"))
        self.params = frame["params"]

    def test_golden_request_parses(self):
        parsed = models.ParseFileParams.from_wire(self.params)
        self.assertEqual(parsed.file_id, self.params["file_id"])
        self.assertEqual(parsed.options.mineru_mode, "standard")
        self.assertTrue(parsed.options.cache_enabled)
        self.assertFalse(parsed.options.ocr)

    def test_rel_path_required(self):
        broken = dict(self.params)
        broken.pop("rel_path")
        with self.assertRaises(models.InvalidParams) as ctx:
            models.ParseFileParams.from_wire(broken)
        self.assertIn("C-3", str(ctx.exception))

    def test_wire_uses_contract_field_names(self):
        wire = models.ParseFileParams.from_wire(self.params).to_wire()
        self.assertIn("mode", wire["options"])
        self.assertIn("keep_cache", wire["options"])
        self.assertNotIn("mineru_mode", wire["options"])

    def test_invalid_mode_rejected(self):
        broken = json.loads(json.dumps(self.params))
        broken["options"]["mode"] = "ultra"
        with self.assertRaises(models.InvalidParams):
            models.ParseFileParams.from_wire(broken)


class InitializeParamsTest(unittest.TestCase):
    def test_defaults(self):
        parsed = models.InitializeParams.from_wire({"protocol_version": "1.0"})
        self.assertEqual(parsed.max_parallel, 2)
        self.assertEqual(parsed.log_level, "info")

    def test_missing_protocol_version(self):
        with self.assertRaises(models.InvalidParams):
            models.InitializeParams.from_wire({})

    def test_page_range_invariant(self):
        with self.assertRaises(models.InvalidParams):
            models.PageRange(start=5, end=3)


class ConstantsTest(unittest.TestCase):
    def test_block_types_and_kinds_are_from_contract(self):
        self.assertEqual(models.BLOCK_TYPES, ("TEXT", "TITLE", "TABLE", "CODE", "IMAGE", "LIST"))
        self.assertIn("xlsx", models.FILE_KINDS)
        self.assertEqual(models.protocol_major("1.9"), "1")
