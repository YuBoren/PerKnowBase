"""入口冒烟：--mode 默认值与参数解析（防止 __main__ 语法/参数回归）。"""

from __future__ import annotations

import unittest

from perknow_parsers import __main__ as entry


class EntrypointTest(unittest.TestCase):
    def test_default_mode_is_native(self):
        args = entry.build_arg_parser().parse_args([])
        self.assertEqual(args.mode, "native")
        self.assertIsNone(args.golden_dir)

    def test_all_modes_are_accepted(self):
        for mode in ("native", "echo", "golden"):
            with self.subTest(mode=mode):
                args = entry.build_arg_parser().parse_args(["--mode", mode])
                self.assertEqual(args.mode, mode)
