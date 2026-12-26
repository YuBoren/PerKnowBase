"""cache 单测：缓存键、目录层级、原子写入（data-model.md §7）。"""

from __future__ import annotations

import json
import unittest
from pathlib import Path

from perknow_parsers import cache, models
from tests import temp_dir


def make_document(cache_path=None):
    return models.ParsedDocument(
        file_id="00000000-0000-0000-0000-000000000001",
        rel_path="optics/basics.md",
        kind="markdown",
        parser=models.ParserInfo(name="native", version="1", mode="raw"),
        blocks=(
            models.Block(
                block_id="b0",
                order=0,
                block_type="TEXT",
                text="正文",
                source_location=models.SourceLocation.text(1, 1),
            ),
        ),
        warnings=(),
        page_count=None,
        cache_path=cache_path,
        parsed_at="2026-12-11T12:00:00.000Z",
        elapsed_ms=3,
    )


class OptionsHashTest(unittest.TestCase):
    def test_stable_and_sensitive(self):
        base = models.ParseOptions()
        self.assertEqual(cache.options_hash(base), cache.options_hash(models.ParseOptions()))
        self.assertNotEqual(cache.options_hash(base), cache.options_hash(models.ParseOptions(mineru_mode="flash")))
        self.assertNotEqual(
            cache.options_hash(base),
            cache.options_hash(models.ParseOptions(cache_enabled=False)),
        )
        self.assertEqual(len(cache.options_hash(base)), cache.OPTIONS_HASH_LEN)


class DirectoryTest(unittest.TestCase):
    def test_layout_matches_contract(self):
        path = cache.cache_dir("/kb", "f1", "native-1", models.ParseOptions(), "a" * 64)
        parts = path.as_posix().split("/")
        self.assertEqual(parts[-4:], ["cache", "f1", path.parts[-2], "a" * 64])
        self.assertTrue(path.parts[-2].startswith("native-1-"))

    def test_version_token_is_sanitised(self):
        path = cache.cache_dir("/kb", "f1", "bad/version", models.ParseOptions(), "hash")
        self.assertNotIn("bad/version", path.as_posix())


class WriteTest(unittest.TestCase):
    def test_write_is_atomic_and_cache_path_is_null_in_file(self):
        with temp_dir() as tmp:
            target = Path(tmp) / "cache" / "f1" / "native-1-x" / "h"
            document = cache.write(make_document(), target, source_hash="deadbeef", created_at="2026-12-11T12:00:00.000Z")
            self.assertEqual(document.cache_path, str(target))
            parsed = json.loads((target / "parsed.json").read_text(encoding="utf-8"))
            self.assertIsNone(parsed["cache_path"])
            self.assertEqual(parsed["rel_path"], "optics/basics.md")
            meta = json.loads((target / "meta.json").read_text(encoding="utf-8"))
            self.assertEqual(meta["source_hash"], "deadbeef")
            self.assertEqual(meta["parser"]["name"], "native")
            self.assertEqual(meta["version"], "1")
            leftovers = [item.name for item in target.iterdir() if ".tmp-" in item.name]
            self.assertEqual(leftovers, [])

    def test_read_meta(self):
        with temp_dir() as tmp:
            target = Path(tmp) / "c"
            cache.write(make_document(), target, source_hash="x", created_at="2026-12-11T12:00:00.000Z")
            self.assertEqual(cache.read_meta(target)["source_hash"], "x")
            self.assertIsNone(cache.read_meta(Path(tmp) / "missing"))

    def test_write_supports_windows_long_cache_paths(self):
        """W4-C2：缓存目录 + `parsed.json.tmp-<pid>` 超过 Windows MAX_PATH(260) 仍能原子写入。"""
        with temp_dir() as tmp:
            # 拼出与真实契约布局等长的目录（`<kb_root>/cache/<file_id>/<parser>-<hash>/<content_hash>`）。
            kb_root = Path(tmp) / ("k" * 70)
            target = cache.cache_dir(
                kb_root,
                "0199aaaa-bbbb-7ccc-8ddd-ffffffffffff",
                "native-1",
                models.ParseOptions(),
                "a" * 64,
            )
            self.assertGreater(len(str(target)) + len("/parsed.json.tmp-12345"), 260)
            document = cache.write(make_document(), target, source_hash="long", created_at="2026-12-21T00:00:00.000Z")
            # 返回给调用方的 cache_path 仍是普通绝对/相对路径（不带 \\?\ 前缀）。
            self.assertEqual(document.cache_path, str(target))
            self.assertFalse(document.cache_path.startswith("\\\\?\\"))
            self.assertEqual(cache.read_meta(target)["source_hash"], "long")
            fs_target = cache._long_path(target)
            parsed = json.loads((fs_target / "parsed.json").read_text(encoding="utf-8"))
            self.assertIsNone(parsed["cache_path"])
            self.assertEqual(parsed["rel_path"], "optics/basics.md")
            leftovers = [item.name for item in fs_target.iterdir() if ".tmp-" in item.name]
            self.assertEqual(leftovers, [])

    def test_write_assets_supports_long_paths_and_replaces_atomically(self):
        """W5-C2：抽取图资产写入也走长路径保护（与 parsed.json 同一 cache_dir）。"""
        with temp_dir() as tmp:
            target = (
                Path(tmp)
                / ("a" * 70)
                / ("b" * 70)
                / ("c" * 70)
            )
            self.assertGreater(len(str(target)) + len("/assets/docx-1.png.tmp-12345"), 260)
            cache.write_assets(target, [("assets/docx-1.png", b"PNGDATA"), ("assets/pdf-1-1.jpg", b"JPGDATA")])
            fs_target = cache._long_path(target)
            self.assertEqual((fs_target / "assets" / "docx-1.png").read_bytes(), b"PNGDATA")
            self.assertEqual((fs_target / "assets" / "pdf-1-1.jpg").read_bytes(), b"JPGDATA")
            leftovers = [item.name for item in (fs_target / "assets").iterdir() if ".tmp-" in item.name]
            self.assertEqual(leftovers, [])
            # 覆盖写（同一路径再次写入）保持原子替换。
            cache.write_assets(target, [("assets/docx-1.png", b"NEWDATA")])
            self.assertEqual((fs_target / "assets" / "docx-1.png").read_bytes(), b"NEWDATA")
