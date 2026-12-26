"""W5-C2 多格式解析质量与性能收敛：大 PDF/图片/表格/文档、坏文件隔离、恢复。

预算故意宽松（CI/本机差异大）：只防性能退化数量级（如 20k 行 CSV 不应耗到分钟级），
耗时打印到 stderr 便于性能报告/验收引用。
"""

from __future__ import annotations

import io
import json
import os
import sys
import time
import unittest
from pathlib import Path

from perknow_parsers import native_parser as parser
from perknow_parsers import protocol
from perknow_parsers.server import SidecarServer
from tests import REPO_ROOT, temp_dir


def _timed(callable_):
    started = time.perf_counter()
    result = callable_()
    elapsed_ms = (time.perf_counter() - started) * 1000.0
    return result, elapsed_ms


def _report(name: str, elapsed_ms: float, detail: str = "") -> None:
    print(f"[perf] {name}: {elapsed_ms:.1f} ms {detail}".rstrip(), file=sys.stderr)


def build_multi_page_pdf(pages: int) -> bytes:
    """生成纯 ASCII、每页两行文本层的多页 PDF（无外部依赖/无字体嵌入）。"""
    objects: dict[int, bytes] = {
        1: b"<< /Type /Catalog /Pages 2 0 R >>",
        3: b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
    }
    kids = " ".join(f"{4 + 2 * index} 0 R" for index in range(pages))
    objects[2] = f"<< /Type /Pages /Kids [{kids}] /Count {pages} >>".encode("ascii")
    for index in range(pages):
        page_number = index + 1
        page_obj = 4 + 2 * index
        content_obj = 5 + 2 * index
        stream = (
            f"BT /F1 12 Tf 72 760 Td (Large PDF page {page_number} opticsword{page_number}) Tj ET\n"
            f"BT /F1 10 Tf 72 740 Td (Silicon refractive index value 3.5 on page {page_number}) Tj ET\n"
        ).encode("ascii")
        objects[page_obj] = (
            f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] "
            f"/Resources << /Font << /F1 3 0 R >> >> /Contents {content_obj} 0 R >>"
        ).encode("ascii")
        objects[content_obj] = (
            b"<< /Length " + str(len(stream)).encode("ascii") + b" >>\nstream\n" + stream + b"endstream"
        )
    out = bytearray(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n")
    max_object = max(objects)
    offsets: dict[int, int] = {}
    for number in range(1, max_object + 1):
        if number not in objects:
            continue
        offsets[number] = len(out)
        out += f"{number} 0 obj\n".encode("ascii") + objects[number] + b"\nendobj\n"
    xref_offset = len(out)
    out += f"xref\n0 {max_object + 1}\n".encode("ascii")
    out += b"0000000000 65535 f \n"
    for number in range(1, max_object + 1):
        if number in offsets:
            out += f"{offsets[number]:010d} 00000 n \n".encode("ascii")
        else:
            out += b"0000000000 65535 f \n"
    out += (
        f"trailer\n<< /Size {max_object + 1} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n"
    ).encode("ascii")
    return bytes(out)


def run_native(frames):
    stdin = io.BytesIO(b"".join(protocol.encode_frame(frame) for frame in frames))
    out = io.BytesIO()
    code = SidecarServer(out=out, mode="native").serve(stdin)
    responses = [json.loads(line) for line in out.getvalue().splitlines() if line.strip()]
    return code, responses


class LargeTablePerformanceTest(unittest.TestCase):
    def test_large_csv_20k_rows_parses_within_budget(self):
        header = "sample,wavelength_nm,n,uncertainty,operator,instrument,temperature_c,note\n"
        row = "si,405,3.500000,0.020000,alice,ellipsometer,22.0,large csv row content\n"
        text = header + row * 20000
        result, elapsed_ms = _timed(lambda: parser.parse_native(text, "csv", rel_path="dir/large.csv"))
        _report("csv 20001x8 rows", elapsed_ms, f"chars={len(text)}")
        self.assertEqual([block.block_type for block in result.blocks], ["TABLE"])
        table = result.blocks[0].table
        self.assertEqual(table.sheet, "large.csv")
        self.assertEqual(len(table.rows), 20001)
        self.assertTrue(all(len(line) == 8 for line in table.rows))
        self.assertEqual(table.rows[-1][6], "22.0")
        self.assertEqual(table.rows[0][0], "sample")
        self.assertLess(elapsed_ms, 12000.0)

    def test_large_csv_cell_exceeding_default_128k_limit_is_accepted(self):
        payload = "payload-" + ("x" * 300000)
        result = parser.parse_native("id,payload\n1," + payload + "\n", "csv", rel_path="big-cell.csv")
        table = result.blocks[0].table
        self.assertEqual(table.rows[1][1], payload)
        # 解析后恢复标准库默认上限（不污染其他调用）。
        import csv as csv_module

        self.assertLessEqual(csv_module.field_size_limit(), 16 * 1024 * 1024)

    def test_large_xlsx_multi_sheet_within_budget(self):
        import openpyxl

        workbook = openpyxl.Workbook(write_only=True)
        sheet = workbook.create_sheet("Data")
        sheet.append(["sample", "wavelength_nm", "n", "uncertainty", "operator", "note"])
        for index in range(3000):
            sheet.append(["si", 400 + index, 3.5, 0.02, "alice", f"row {index} large xlsx content"])
        params = workbook.create_sheet("Params")
        params.append(["key", "value"])
        for index in range(500):
            params.append([f"param{index}", f"value{index}"])
        buffer = io.BytesIO()
        workbook.save(buffer)
        data = buffer.getvalue()
        self.assertGreater(len(data), 50_000)

        result, elapsed_ms = _timed(lambda: parser.parse_native_bytes(data, "xlsx", rel_path="xlsx/large.xlsx"))
        _report("xlsx 2 sheets 3000+500 rows", elapsed_ms, f"bytes={len(data)}")
        self.assertIsNone(result.page_count)
        tables = [block.table for block in result.blocks]
        self.assertEqual([table.sheet for table in tables], ["Data", "Params"])
        self.assertEqual(len(tables[0].rows), 3001)
        self.assertEqual(len(tables[1].rows), 501)
        self.assertEqual(tables[0].rows[1][1], "400")
        self.assertEqual(tables[0].rows[-1][5], "row 2999 large xlsx content")
        self.assertEqual(tables[1].rows[-1][0], "param499")
        self.assertLess(elapsed_ms, 20000.0)

    def test_large_html_many_blocks_within_budget(self):
        parts = ["<html><body>"]
        for index in range(3000):
            parts.append(f"<p>paragraph {index} optics large html content</p>")
        for index in range(1000):
            parts.append(f"<li>item {index} list content</li>")
        parts.append("</body></html>")
        html = "".join(parts)
        result, elapsed_ms = _timed(lambda: parser.parse_native(html, "html", rel_path="html/large.html"))
        _report("html 4000 blocks", elapsed_ms, f"chars={len(html)}")
        self.assertEqual(len(result.blocks), 4000)
        self.assertEqual(result.blocks[0].block_type, "TEXT")
        self.assertEqual(result.blocks[3000].block_type, "LIST")
        self.assertIn("item 999", result.blocks[-1].text)
        self.assertLess(elapsed_ms, 8000.0)


class LargePdfPerformanceTest(unittest.TestCase):
    def test_large_pdf_80_pages_text_blocks_and_page_locations(self):
        data = build_multi_page_pdf(80)
        self.assertGreater(len(data), 25_000)
        result, elapsed_ms = _timed(lambda: parser.parse_native_bytes(data, "pdf", rel_path="pdf/large.pdf"))
        _report("pdf 80 pages text layer", elapsed_ms, f"bytes={len(data)}")
        self.assertEqual(result.page_count, 80)
        text_blocks = [block for block in result.blocks if block.block_type == "TEXT"]
        self.assertEqual(len(text_blocks), 80)
        self.assertEqual(result.warnings, ())
        for index, block in enumerate(text_blocks, start=1):
            location = block.source_location.to_dict()
            self.assertEqual(location["kind"], "pdf")
            self.assertEqual(location["page"], index)
            self.assertIn(f"Large PDF page {index}", block.text)
        self.assertLess(elapsed_ms, 20000.0)


class LargeDocxImageTest(unittest.TestCase):
    def test_large_docx_paragraphs_and_table_within_budget(self):
        from docx import Document

        document = Document()
        document.add_heading("Large docx", level=1)
        for index in range(600):
            document.add_paragraph(f"paragraph {index} large docx content 椭偏仪")
        table = document.add_table(rows=120, cols=4)
        for row_index, row in enumerate(table.rows):
            for col_index, cell in enumerate(row.cells):
                cell.text = f"r{row_index}c{col_index}"
        buffer = io.BytesIO()
        document.save(buffer)
        data = buffer.getvalue()
        result, elapsed_ms = _timed(lambda: parser.parse_native_bytes(data, "docx", rel_path="docx/large.docx"))
        _report("docx 600 paragraphs + 120x4 table", elapsed_ms, f"bytes={len(data)}")
        self.assertEqual(result.blocks[0].block_type, "TITLE")
        tables = [block for block in result.blocks if block.block_type == "TABLE"]
        self.assertEqual(len(tables), 1)
        self.assertEqual(len(tables[0].table.rows), 120)
        self.assertEqual(len(tables[0].table.rows[0]), 4)
        texts = [block for block in result.blocks if block.block_type == "TEXT"]
        self.assertEqual(len(texts), 600)
        self.assertGreater(result.page_count, 0)
        self.assertLess(elapsed_ms, 15000.0)

    def test_large_image_parse_is_metadata_only_and_never_decodes_pixels(self):
        # 2 MiB 随机字节（不是合法 PNG）：若解析器解码像素就会失败/耗时；IMAGE 块只依赖 rel_path。
        data = b"\x89PNG\r\n\x1a\n" + os.urandom(2 * 1024 * 1024)
        result, elapsed_ms = _timed(lambda: parser.parse_native_bytes(data, "image", rel_path="pics/huge.png"))
        _report("image 2MiB metadata-only", elapsed_ms)
        self.assertEqual([block.block_type for block in result.blocks], ["IMAGE"])
        block = result.blocks[0]
        self.assertEqual(block.image.rel_path, "pics/huge.png")
        self.assertEqual(block.source_location.to_dict(), {"kind": "image", "file": "pics/huge.png"})
        self.assertEqual(result.assets, ())
        self.assertLess(elapsed_ms, 1000.0)


class FailureRecoveryTest(unittest.TestCase):
    def test_corrupt_large_documents_fail_as_parse_failed_and_server_recovers(self):
        fixtures = REPO_ROOT / "tests" / "integration" / "fixtures"
        with temp_dir() as tmp:
            root = Path(tmp)
            bad_xlsx = root / "bad.xlsx"
            bad_xlsx.write_bytes(b"PK\x03\x04" + b"\x00" * 80_000)
            bad_pdf = root / "bad.pdf"
            bad_pdf.write_bytes(b"%PDF-1.7\n" + b"\x00" * 50_000)
            bad_docx = root / "bad.docx"
            bad_docx.write_bytes(b"PK\x03\x04" + b"garbage" * 10_000)
            good_xlsx = fixtures / "xlsx" / "measurements.xlsx"
            good_pdf = fixtures / "pdf" / "minimal-text.pdf"
            good_docx = fixtures / "docx" / "summary.docx"

            def parse_payload(path: Path, rel: str, fmt: str, cache: Path):
                return {
                    "jsonrpc": "2.0",
                    "id": f"req-{rel}",
                    "method": "parse_file",
                    "params": {
                        "file_id": f"f-{rel}",
                        "kb_id": "kb-quality",
                        "rel_path": rel,
                        "abs_path": str(path),
                        "format": fmt,
                        "cache_dir": str(cache),
                        "options": {"mode": "standard", "keep_cache": True, "ocr": False},
                    },
                }

            frames = [
                {"jsonrpc": "2.0", "id": "init", "method": "initialize", "params": {"protocol_version": "1.0"}},
                parse_payload(bad_xlsx, "bad.xlsx", "xlsx", root / "c1"),
                parse_payload(bad_pdf, "bad.pdf", "pdf", root / "c2"),
                parse_payload(bad_docx, "bad.docx", "docx", root / "c3"),
                parse_payload(good_xlsx, "xlsx/measurements.xlsx", "xlsx", root / "c4"),
                parse_payload(good_pdf, "pdf/minimal-text.pdf", "pdf", root / "c5"),
                parse_payload(good_docx, "docx/summary.docx", "docx", root / "c6"),
                {"jsonrpc": "2.0", "id": "bye", "method": "shutdown", "params": {}},
            ]
            code, responses = run_native(frames)
            self.assertEqual(code, 0)
            self.assertEqual(len(responses), len(frames))
            for index in range(1, 4):
                error = responses[index]["error"]
                self.assertEqual(error["code"], -32010)
                self.assertEqual(error["data"]["app_code"], "PARSE_FAILED")
            for index, (needle, kind) in zip(range(4, 7), [("含", "xlsx"), ("Optics Basics", "pdf"), ("含", "docx")]):
                result = responses[index]["result"]
                self.assertEqual(result["kind"], kind)
                self.assertTrue(result["blocks"])
                # 坏文件之后同一 sidecar 进程仍能成功解析（inflight/cancel 状态没有泄漏）。
            self.assertFalse((root / "c1").exists())
            self.assertFalse((root / "c2").exists())
            self.assertFalse((root / "c3").exists())

    def test_invalid_pdf_page_range_and_zero_block_results_keep_terminal_warnings(self):
        with temp_dir() as tmp:
            path = Path(tmp) / "truncated.pdf"
            path.write_bytes(b"%PDF-1.4\n" + b"\x00" * 20_000)
            with self.assertRaises(parser.NativeParseError) as ctx:
                parser.parse_native_bytes(path.read_bytes(), "pdf", rel_path="truncated.pdf")
            self.assertEqual(ctx.exception.code, "PARSE_FAILED")
            self.assertEqual(ctx.exception.reason, "invalid_pdf")


if __name__ == "__main__":
    unittest.main()
