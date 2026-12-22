"""W4-C1 fixtures 回归：用 manifest.json 的契约级期望断言 native 解析输出。

覆盖 12 个 fixture：PDF/docx/html/xlsx/csv/图片 + 既有 text/md/json/code/ipynb。
（chunk 的 min_chunks/content_must_include 由 Rust RecursiveChunker 负责，见
`crates/pipeline/tests/multiformat_fixtures.rs`；此处只对解析产物做断言。）
"""

from __future__ import annotations

import json
import unittest
from pathlib import Path

from perknow_parsers import native_parser
from tests import REPO_ROOT

FIXTURES = REPO_ROOT / "tests" / "integration" / "fixtures"


def _aggregate_text(result) -> str:
    parts: list[str] = []
    for block in result.blocks:
        if block.text:
            parts.append(block.text)
        if block.table is not None:
            parts.extend(" | ".join(row) for row in block.table.rows)
    return "\n".join(parts)


class FixtureRegressionTest(unittest.TestCase):
    def test_all_manifest_fixtures_match_expectations(self):
        manifest = json.loads((FIXTURES / "manifest.json").read_text(encoding="utf-8"))
        entries = manifest.get("fixtures") or []
        self.assertGreaterEqual(len(entries), 12)
        for entry in entries:
            with self.subTest(path=entry["path"]):
                path = FIXTURES / entry["path"]
                data = path.read_bytes()
                kind = entry["kind"]
                if kind in native_parser.BINARY_KINDS:
                    result = native_parser.parse_native_bytes(data, kind, rel_path=entry["path"])
                else:
                    result = native_parser.parse_native(
                        data.decode("utf-8-sig"), kind, rel_path=entry["path"]
                    )
                expect = entry["expect"]
                self.assertEqual(result.kind, kind)

                actual_types = [block.block_type for block in result.blocks]
                if "block_types" in expect:
                    expected_types = expect["block_types"]
                    if expect.get("block_types_exact"):
                        self.assertEqual(actual_types, expected_types, entry["path"])
                    else:
                        self.assertTrue(
                            set(expected_types) <= set(actual_types),
                            f"{entry['path']}: {actual_types} missing {expected_types}",
                        )

                aggregate = _aggregate_text(result)
                for needle in expect.get("text_contains", []):
                    self.assertIn(needle, aggregate, f"{entry['path']}: missing {needle!r}")

                if "page_count" in expect:
                    self.assertEqual(result.page_count, expect["page_count"], entry["path"])

                actual_warnings = [warning.code for warning in result.warnings]
                if "warnings" in expect:
                    self.assertEqual(actual_warnings, expect["warnings"], entry["path"])
                if "warnings_min" in expect:
                    self.assertTrue(set(expect["warnings_min"]) <= set(actual_warnings))

                table_expect = expect.get("table")
                if table_expect is not None:
                    table_blocks = [block for block in result.blocks if block.block_type == "TABLE"]
                    if "sheets" in table_expect:
                        self.assertEqual(
                            [block.table.sheet for block in table_blocks],
                            table_expect["sheets"],
                            entry["path"],
                        )
                        for block in table_blocks:
                            self.assertIsNotNone(block.table)
                            self.assertTrue(block.table.rows, entry["path"])
                            location = block.source_location.to_dict()
                            self.assertEqual(location["kind"], "table")
                            self.assertEqual(location["sheet"], block.table.sheet)
                    else:
                        self.assertEqual(len(table_blocks), 1, entry["path"])
                        table = table_blocks[0].table
                        self.assertEqual(table.sheet, table_expect["sheet"], entry["path"])
                        self.assertEqual(len(table.rows), table_expect["rows"], entry["path"])
                        if table_expect.get("cols") is not None:
                            self.assertTrue(
                                all(len(row) == table_expect["cols"] for row in table.rows),
                                entry["path"],
                            )
                        location = table_blocks[0].source_location.to_dict()
                        self.assertEqual(location["kind"], "table")
                        self.assertEqual(location["sheet"], table_expect["sheet"])

                for image_expect in expect.get("images", []):
                    matches = [
                        block
                        for block in result.blocks
                        if block.block_type == "IMAGE"
                        and block.image is not None
                        and block.image.rel_path == image_expect["rel_path"]
                    ]
                    self.assertEqual(len(matches), 1, entry["path"])
                    block = matches[0]
                    self.assertIsNone(block.text)
                    self.assertEqual(
                        block.source_location.to_dict(),
                        {"kind": "image", "file": image_expect["rel_path"]},
                    )

                # chunk.content_must_include 在解析层能验证的部分：文本聚合里出现（chunk 由 Rust 覆盖）。
                chunk_expect = expect.get("chunk") or {}
                for needle in chunk_expect.get("content_must_include", []):
                    self.assertIn(needle, aggregate, f"{entry['path']}: chunk content missing {needle!r}")
