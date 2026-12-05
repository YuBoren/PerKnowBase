"""tests/integration/fixtures 自检：清单 ↔ 文件一致、体积与哈希、期望字段形态。

用法：
    python tests/integration/fixtures/check_fixtures.py            # 校验（CI/评审用，失败即退出码 1）
    python tests/integration/fixtures/check_fixtures.py --update   # 重建二进制样例后回写 bytes/sha256

只用标准库，无第三方依赖。它只检查“样例与清单自洽”，不判断解析结果是否正确——
解析期望的判定在第 1 周起的 tests/integration/scenarios（D 牵头，C 提供数据）。
"""

from __future__ import annotations

import argparse
import csv as csv_module
import hashlib
import json
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent
MANIFEST_PATH = ROOT / "manifest.json"

#: 不参与清单的顶层项（说明文档 / 自检脚本 / 生成器 / 需要另行获取的大样例）。
IGNORED_TOP = {"manifest.json", "check_fixtures.py", "README.md", "remote", "tools"}

FILE_KINDS = {
    "text", "markdown", "pdf", "docx", "html", "csv",
    "xlsx", "json", "notebook", "code", "image", "other",
}
BLOCK_TYPES = {"TEXT", "TITLE", "TABLE", "CODE", "IMAGE", "LIST"}
WARNING_CODES = {"ENCRYPTED", "PARTIAL", "EMPTY_TEXT", "TOO_LARGE", "OCR_REQUIRED", "FALLBACK"}
SOURCE_LOCATION_KINDS = {"text", "pdf", "image", "table", "notebook"}
PARSERS = {"native", "mineru"}
EXPECT_KEYS = {
    "page_count", "block_types", "block_types_exact", "line_anchors", "text_contains",
    "warnings", "warnings_min", "table", "notebook", "images", "chunk", "notes",
}
MAX_FILE_BYTES = 1024 * 1024


def sha256_of(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def iter_files():
    for path in sorted(ROOT.rglob("*")):
        if not path.is_file():
            continue
        rel = path.relative_to(ROOT).as_posix()
        if rel.split("/")[0] in IGNORED_TOP:
            continue
        yield rel, path


def check_expect(entry: dict, problems: list[str]) -> None:
    where = entry["path"]
    expect = entry.get("expect")
    if not isinstance(expect, dict):
        problems.append(f"{where}: 缺少 expect 对象")
        return
    unknown = set(expect) - EXPECT_KEYS
    if unknown:
        problems.append(f"{where}: expect 出现未定义字段 {sorted(unknown)}")
    if "page_count" in expect:
        value = expect["page_count"]
        if value is not None and (isinstance(value, bool) or not isinstance(value, int) or value < 0):
            problems.append(f"{where}: expect.page_count 必须是 >=0 的整数或 null")
    for key in ("block_types", "warnings", "warnings_min"):
        if key not in expect:
            continue
        values = expect[key]
        allowed = BLOCK_TYPES if key == "block_types" else WARNING_CODES
        if not isinstance(values, list):
            problems.append(f"{where}: expect.{key} 必须是数组")
            continue
        if key == "block_types" and not values:
            problems.append(f"{where}: expect.block_types 不能为空（不要它就直接省略该字段）")
        for value in values:
            if value not in allowed:
                problems.append(f"{where}: expect.{key} 出现非法取值 {value!r}")
    for anchor in expect.get("line_anchors", []) or []:
        if not isinstance(anchor, dict) or "block_type" not in anchor or "line_start" not in anchor:
            problems.append(f"{where}: expect.line_anchors 每项必须有 block_type 与 line_start")
            continue
        if anchor["block_type"] not in BLOCK_TYPES:
            problems.append(f"{where}: line_anchor.block_type 非法 {anchor['block_type']!r}")
        if not isinstance(anchor["line_start"], int) or anchor["line_start"] < 1:
            problems.append(f"{where}: line_anchor.line_start 必须 >=1")
    chunk = expect.get("chunk")
    if chunk is not None:
        if not isinstance(chunk, dict) or "min_chunks" not in chunk:
            problems.append(f"{where}: expect.chunk 必须含 min_chunks")
        elif not isinstance(chunk["min_chunks"], int) or chunk["min_chunks"] < 1:
            problems.append(f"{where}: expect.chunk.min_chunks 必须 >=1")


def check_file_semantics(entry: dict, path: Path, problems: list[str]) -> None:
    where = entry["path"]
    kind = entry["kind"]
    expect = entry.get("expect") or {}
    data = path.read_bytes()

    if kind == "csv":
        table = expect.get("table") or {}
        rows = list(csv_module.reader(data.decode("utf-8").splitlines()))
        if table:
            if table.get("rows") != len(rows):
                problems.append(f"{where}: expect.table.rows={table.get('rows')} 与实际 {len(rows)} 行不符")
            width = len(rows[0]) if rows else 0
            if table.get("cols") != width:
                problems.append(f"{where}: expect.table.cols={table.get('cols')} 与实际 {width} 列不符")
            if table.get("sheet") != path.name:
                problems.append(f"{where}: csv 的 sheet 约定为文件名 {path.name}")
    elif kind == "json":
        try:
            json.loads(data.decode("utf-8"))
        except json.JSONDecodeError as exc:
            problems.append(f"{where}: 不是合法 JSON（{exc.msg}）")
    elif kind == "notebook":
        notebook = expect.get("notebook") or {}
        try:
            document = json.loads(data.decode("utf-8"))
        except json.JSONDecodeError as exc:
            problems.append(f"{where}: 不是合法 ipynb JSON（{exc.msg}）")
            return
        cells = document.get("cells", [])
        kinds = [cell.get("cell_type") for cell in cells]
        if notebook.get("cells") and notebook["cells"] != kinds:
            problems.append(f"{where}: expect.notebook.cells={notebook['cells']} 与实际 {kinds} 不符")
        if document.get("nbformat") != 4:
            problems.append(f"{where}: nbformat 必须是 4")
        if not any(kind == "code" for kind in kinds):
            problems.append(f"{where}: ipynb 至少要有一个 code cell（验收要求 code/markdown 分离）")
    elif kind == "pdf":
        if not data.startswith(b"%PDF-"):
            problems.append(f"{where}: 缺少 %PDF- 头")
        if not data.rstrip().endswith(b"%%EOF"):
            problems.append(f"{where}: 缺少 %%EOF")
        pages = data.count(b"/Type /Page ")
        if expect.get("page_count") not in (None, pages):
            problems.append(f"{where}: expect.page_count={expect.get('page_count')} 与实际 {pages} 页不符")
    elif kind == "xlsx":
        try:
            with zipfile.ZipFile(path) as archive:
                names = set(archive.namelist())
                workbook = archive.read("xl/workbook.xml").decode("utf-8")
        except (zipfile.BadZipFile, KeyError) as exc:
            problems.append(f"{where}: xlsx 结构异常（{exc}）")
            return
        sheets = expect.get("table", {}).get("sheets") or []
        for name in sheets:
            if name not in workbook:
                problems.append(f"{where}: 工作簿里找不到 sheet {name!r}")
        if "xl/workbook.xml" not in names:
            problems.append(f"{where}: 缺少 xl/workbook.xml")
    elif kind == "docx":
        try:
            with zipfile.ZipFile(path) as archive:
                archive.read("word/document.xml")
        except (zipfile.BadZipFile, KeyError) as exc:
            problems.append(f"{where}: docx 结构异常（{exc}）")
    elif kind == "image":
        if not data.startswith(b"\x89PNG\r\n\x1a\n"):
            problems.append(f"{where}: 不是 PNG 文件")
    elif kind in ("markdown", "text", "code", "html"):
        lines = data.decode("utf-8").count("\n")
        for anchor in expect.get("line_anchors", []) or []:
            if anchor["line_start"] > lines:
                problems.append(f"{where}: line_anchor {anchor['line_start']} 超出文件行数 {lines}")
        if entry["path"] == "md/empty.md" and data:
            problems.append(f"{where}: 该样例必须为空文件（EMPTY_TEXT 场景）")


def run(update: bool) -> int:
    manifest = json.loads(MANIFEST_PATH.read_text(encoding="utf-8"))
    entries = manifest.get("fixtures") or []
    problems: list[str] = []

    if not entries:
        problems.append("manifest.json 里没有 fixtures 条目")

    listed: set[str] = set()
    total_bytes = 0
    for entry in entries:
        rel = entry.get("path")
        if not isinstance(rel, str) or not rel:
            problems.append(f"条目缺少 path：{entry!r}")
            continue
        if rel in listed:
            problems.append(f"{rel}: 在清单里重复出现")
        listed.add(rel)
        path = ROOT / rel
        if not path.is_file():
            problems.append(f"{rel}: 文件不存在")
            continue
        data = path.read_bytes()
        total_bytes += len(data)
        if update:
            entry["bytes"] = len(data)
            entry["sha256"] = sha256_of(path)
        else:
            if entry.get("bytes") != len(data):
                problems.append(f"{rel}: bytes={entry.get('bytes')} 与实际 {len(data)} 不符（改样例后跑 --update）")
            if entry.get("sha256") != sha256_of(path):
                problems.append(f"{rel}: sha256 不符（改样例后跑 --update）")
        if len(data) > int(manifest.get("limits", {}).get("max_committed_bytes", MAX_FILE_BYTES)):
            problems.append(f"{rel}: 超过单文件体积上限（{len(data)} 字节；大样例放 remote/README.md）")
        if entry.get("kind") not in FILE_KINDS:
            problems.append(f"{rel}: kind 非法 {entry.get('kind')!r}")
        if entry.get("parser") not in PARSERS:
            problems.append(f"{rel}: parser 必须是 {sorted(PARSERS)} 之一")
        if not entry.get("acceptance"):
            problems.append(f"{rel}: acceptance 不能为空（列出 F-xx / FR-xx）")
        if entry.get("kind") == "other" and entry.get("parser") != "native":
            problems.append(f"{rel}: other 类型不得声明 mineru 解析")
        check_expect(entry, problems)
        check_file_semantics(entry, path, problems)

    for rel, _path in iter_files():
        if rel not in listed:
            problems.append(f"{rel}: 文件未在 manifest.json 登记（新增样例必须登记期望）")

    limit_total = int(manifest.get("limits", {}).get("max_total_bytes", 8 * 1024 * 1024))
    if total_bytes > limit_total:
        problems.append(f"样例总体积 {total_bytes} 超过上限 {limit_total}")

    if update:
        MANIFEST_PATH.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        print(f"[ok] 已回写 manifest.json：{len(entries)} 条，{total_bytes} 字节")

    if problems:
        for problem in problems:
            print(f"[FAIL] {problem}")
        print(f"check_fixtures: {len(problems)} 项失败")
        return 1
    print(f"[ok]   fixtures 与 manifest.json 一致：{len(entries)} 条，{total_bytes} 字节")
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="校验 tests/integration/fixtures 与 manifest.json 是否一致")
    parser.add_argument("--update", action="store_true", help="重建样例后回写 bytes/sha256")
    args = parser.parse_args(argv)
    return run(args.update)


if __name__ == "__main__":
    sys.exit(main())
