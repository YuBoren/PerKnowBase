"""sidecar 单测包：统一注入 src 布局与仓库内契约路径（不依赖 PYTHONPATH）。"""

from __future__ import annotations

import sys
from pathlib import Path

SRC_DIR = Path(__file__).resolve().parents[1] / "src"
REPO_ROOT = Path(__file__).resolve().parents[3]
GOLDEN_DIR = REPO_ROOT / "tests" / "mocks" / "sidecar"
SCHEMA_PATH = REPO_ROOT / "contracts" / "schemas" / "sidecar.schema.json"

if str(SRC_DIR) not in sys.path:
    sys.path.insert(0, str(SRC_DIR))
