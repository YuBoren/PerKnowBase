"""sidecar 单测包：统一注入 src 布局与仓库内契约路径（不依赖 PYTHONPATH）。

同时提供 `temp_dir()`：CI 的 %TEMP% 可写，但本机沙箱禁止写系统临时目录，
因此退回到仓库内被 `.gitignore` 忽略的 `.tmp/`（测试结束即删）。
"""

from __future__ import annotations

import contextlib
import os
import shutil
import sys
import uuid
from pathlib import Path

SRC_DIR = Path(__file__).resolve().parents[1] / "src"
REPO_ROOT = Path(__file__).resolve().parents[3]
GOLDEN_DIR = REPO_ROOT / "tests" / "mocks" / "sidecar"
SCHEMA_PATH = REPO_ROOT / "contracts" / "schemas" / "sidecar.schema.json"

if str(SRC_DIR) not in sys.path:
    sys.path.insert(0, str(SRC_DIR))


@contextlib.contextmanager
def temp_dir():
    """测试用临时目录：仓库内 `.tmp/unit-tests/`（.gitignore 已忽略），不写系统临时目录。

    为什么不用 `tempfile.TemporaryDirectory`：本机沙箱禁止对 %TEMP% 下的目录 chmod/删除，
    清理阶段会抛 PermissionError；仓库内目录既避开该限制，也便于清理与排查。
    """
    base = Path(os.environ.get("PERKNOW_TEST_TMP", str(Path.cwd() / ".tmp"))) / "unit-tests"
    target = base / uuid.uuid4().hex
    target.mkdir(parents=True, exist_ok=True)
    try:
        yield target
    finally:
        shutil.rmtree(target, ignore_errors=True)

