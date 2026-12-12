"""sidecar 入口：stdio 循环（契约：interface-contracts.md §6.1/§6.4）。

stdout 只允许协议帧（BAN-10）；所有日志写 stderr。

模式：`native`（默认，真实解析 txt/md/json/code/ipynb 并写缓存）、`echo`（协议连通性）、
`golden`（回放 tests/mocks/sidecar 的契约样例）。"""

from __future__ import annotations

import argparse
import logging
import sys
from typing import Sequence

from . import models, protocol
from .server import SidecarServer

LOG = logging.getLogger("perknow_parsers")


def build_arg_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="perknow-parsers",
        description="PerKnowBase 解析 sidecar（native 解析 txt/md/json/code/ipynb；echo/golden 用于协议测试）",
    )
    parser.add_argument(
        "--mode",
        choices=("native", "echo", "golden"),
        default="native",
        help="native=真实解析并写缓存（默认）；echo=空块协议骨架；golden=回放契约样例",
    )
    parser.add_argument("--golden-dir", default=None, help="golden 模式下的样例目录（默认仓库 tests/mocks/sidecar）")
    parser.add_argument("--log-level", choices=models.LOG_LEVELS, default="info", help="stderr 日志级别")
    return parser


def main(argv: Sequence[str] | None = None) -> int:
    args = build_arg_parser().parse_args(argv)
    # 日志走 stderr 且固定 UTF-8：Rust 侧按 UTF-8 读取 stderr，不认 Windows 代码页（BAN-10 的日志侧）。
    for stream in (sys.stderr,):
        reconfigure = getattr(stream, "reconfigure", None)
        if callable(reconfigure):
            reconfigure(encoding="utf-8", errors="backslashreplace")
    logging.basicConfig(
        level=getattr(logging, str(args.log_level).upper(), logging.INFO),
        stream=sys.stderr,
        format="%(asctime)s %(levelname)s %(name)s %(message)s",
    )
    if args.mode == "golden" and not args.golden_dir:
        # 默认目录按仓库布局推导，避免在代码里硬编码绝对路径（BAN-19）。
        from pathlib import Path

        args.golden_dir = str(Path(__file__).resolve().parents[4] / "tests" / "mocks" / "sidecar")
    LOG.info("protocol_version=%s mode=%s", protocol.PROTOCOL_VERSION, args.mode)
    server = SidecarServer(
        out=sys.stdout.buffer,
        golden_dir=args.golden_dir if args.mode == "golden" else None,
        mode=args.mode,
    )
    try:
        return server.serve(sys.stdin.buffer)
    except KeyboardInterrupt:
        LOG.info("收到中断信号，退出")
        return 0


if __name__ == "__main__":  # pragma: no cover - 入口
    raise SystemExit(main())
