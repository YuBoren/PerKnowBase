"""native_parser 单测：块类型/定位符/警告码/确定性（data-model.md §2.4、§5.2）。"""

from __future__ import annotations

import unittest

from perknow_parsers import native_parser as parser


class KindTest(unittest.TestCase):
    def test_aliases_and_extensions(self):
        self.assertEqual(parser.resolve_kind("txt"), "text")
        self.assertEqual(parser.resolve_kind(".md"), "markdown")
        self.assertEqual(parser.resolve_kind("ipynb"), "notebook")
        self.assertEqual(parser.resolve_kind("py"), "code")
        self.assertEqual(parser.resolve_kind("text"), "text")

    def test_w4_formats_resolve_to_their_kinds(self):
        pairs = [
            ("pdf", "pdf"), ("docx", "docx"), ("html", "html"), ("htm", "html"),
            ("csv", "csv"), ("xlsx", "xlsx"), ("xls", "xlsx"), ("image", "image"),
            ("png", "image"), ("jpg", "image"), ("jpeg", "image"),
        ]
        for value, kind in pairs:
            with self.subTest(value=value):
                self.assertEqual(parser.resolve_kind(value), kind)

    def test_other_format_is_unsupported(self):
        with self.assertRaises(parser.NativeParseError) as ctx:
            parser.resolve_kind("other")
        self.assertEqual(ctx.exception.code, "PARSE_UNSUPPORTED")
        self.assertEqual(ctx.exception.reason, "format_not_supported")

    def test_unknown_format(self):
        with self.assertRaises(parser.NativeParseError) as ctx:
            parser.resolve_kind("exe")
        self.assertEqual(ctx.exception.code, "PARSE_UNSUPPORTED")
        self.assertEqual(ctx.exception.reason, "format_not_supported")


class TextTest(unittest.TestCase):
    def test_paragraphs_with_line_numbers(self):
        result = parser.parse_native("第一段\n续行\n\n第二段\n", "txt")
        self.assertEqual([block.block_type for block in result.blocks], ["TEXT", "TEXT"])
        self.assertEqual(result.blocks[0].text, "第一段\n续行")
        self.assertEqual(result.blocks[0].source_location.to_dict()["line_start"], 1)
        self.assertEqual(result.blocks[0].source_location.to_dict()["line_end"], 2)
        self.assertEqual(result.blocks[1].source_location.to_dict()["line_start"], 4)
        self.assertEqual(result.warnings, ())

    def test_empty_file_gets_warning(self):
        result = parser.parse_native("\n\n", "txt")
        self.assertEqual(result.blocks, ())
        self.assertEqual([warning.code for warning in result.warnings], ["EMPTY_TEXT"])


class MarkdownTest(unittest.TestCase):
    def test_blocks_and_code_fence(self):
        text = "# 标题\n\n正文一行。\n\n- 项一\n- 项二\n\n```python\nn = 1\n```\n"
        result = parser.parse_native(text, "md")
        types = [block.block_type for block in result.blocks]
        self.assertEqual(types, ["TITLE", "TEXT", "LIST", "CODE"])
        title = result.blocks[0]
        self.assertEqual(title.level, 1)
        self.assertEqual(title.text, "标题")
        code = result.blocks[3]
        self.assertEqual(code.text, "n = 1")
        self.assertEqual(code.metadata, {"lang": "python"})
        # 代码体在围栏内（第 9 行）：定位只覆盖代码体，便于 chunk 行号对齐
        self.assertEqual(code.source_location.to_dict()["line_start"], 9)
        self.assertEqual(code.source_location.to_dict()["line_end"], 9)

    def test_unclosed_fence_warns_partial(self):
        result = parser.parse_native("# t\n\n```\nx = 1\n", "md")
        self.assertEqual([warning.code for warning in result.warnings], ["PARTIAL"])
        self.assertEqual(result.blocks[-1].block_type, "CODE")

    def test_deterministic(self):
        text = "# a\n\ntext\n"
        first = parser.parse_native(text, "md")
        second = parser.parse_native(text, "md")
        self.assertEqual(
            [block.to_dict() for block in first.blocks],
            [block.to_dict() for block in second.blocks],
        )


class NotebookTest(unittest.TestCase):
    def test_cells_are_mapped_with_notebook_locations(self):
        text = (
            "{\n"
            '  "cells": [\n'
            '    {"cell_type": "markdown", "metadata": {}, "source": ["# 标题\\n", "说明"]},\n'
            '    {"cell_type": "code", "execution_count": null, "metadata": {}, "outputs": [], '
            '"source": ["print(1)"]}\n'
            "  ],\n"
            '  "metadata": {},\n'
            '  "nbformat": 4,\n'
            '  "nbformat_minor": 5\n'
            "}\n"
        )
        result = parser.parse_native(text, "ipynb")
        self.assertEqual(result.kind, "notebook")
        code_blocks = [block for block in result.blocks if block.block_type == "CODE"]
        self.assertEqual(len(code_blocks), 1)
        self.assertEqual(code_blocks[0].text, "print(1)")
        self.assertEqual(
            code_blocks[0].source_location.to_dict(),
            {"kind": "notebook", "cell": 1, "cell_kind": "code"},
        )
        titles = [block for block in result.blocks if block.block_type == "TITLE"]
        self.assertEqual(titles[0].source_location.to_dict()["cell"], 0)
        self.assertEqual(titles[0].source_location.to_dict()["cell_kind"], "markdown")

    def test_invalid_notebook_fails(self):
        with self.assertRaises(parser.NativeParseError) as ctx:
            parser.parse_native("{not json", "ipynb")
        self.assertEqual(ctx.exception.code, "PARSE_FAILED")


class JsonAndCodeTest(unittest.TestCase):
    def test_json_block_and_invalid_json(self):
        result = parser.parse_native('{\n  "a": 1\n}\n', "json")
        self.assertEqual(result.blocks[0].block_type, "TEXT")
        self.assertIn('"a": 1', result.blocks[0].text)
        with self.assertRaises(parser.NativeParseError) as ctx:
            parser.parse_native("{oops}", "json")
        self.assertEqual(ctx.exception.code, "PARSE_FAILED")

    def test_code_file_is_single_code_block(self):
        result = parser.parse_native("def f():\n    return 1\n", "py")
        self.assertEqual(result.kind, "code")
        self.assertEqual([block.block_type for block in result.blocks], ["CODE"])
        self.assertEqual(result.blocks[0].source_location.to_dict()["line_end"], 2)
