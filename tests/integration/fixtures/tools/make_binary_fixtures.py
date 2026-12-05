"""生成 tests/integration/fixtures 下的二进制样例（pdf/docx/xlsx/png）。

为什么要有生成脚本：二进制样例无法在评审里逐行看，必须能一键重建；
生成后的体积/sha256 由 check_fixtures.py 钉在 manifest.json 里。

用法：
    python tests/integration/fixtures/tools/make_binary_fixtures.py
    python tests/integration/fixtures/check_fixtures.py --update   # 回写 bytes/sha256

依赖（仅生成时用，运行期与测试不依赖）：python-docx、openpyxl、Pillow。
缺依赖时跳过对应文件并打印说明，不 fail（仓库里已提交生成物）。
"""

from __future__ import annotations

import sys
from datetime import datetime, timezone
from pathlib import Path

FIXTURES_ROOT = Path(__file__).resolve().parents[1]
FIXED_TIME = datetime(2026, 12, 5, 0, 0, 0, tzinfo=timezone.utc)


def build_pdf() -> bytes:
    """最小可解析的单页 PDF（纯 ASCII 文本，避免嵌入 CJK 字体）。"""
    stream = "\n".join(
        [
            "BT /F1 18 Tf 72 720 Td (Optics Basics: Refractive Index) Tj ET",
            "BT /F1 11 Tf 72 690 Td (Silicon Si has n ~ 3.5 at 633 nm.) Tj ET",
            "BT /F1 11 Tf 72 672 Td (Silicon dioxide SiO2 has n ~ 1.46 at 633 nm.) Tj ET",
        ]
    ) + "\n"
    payload = stream.encode("ascii")
    bodies = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] "
        b"/Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>",
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
        b"<< /Length " + str(len(payload)).encode("ascii") + b" >>\nstream\n" + payload + b"endstream",
    ]
    out = bytearray(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n")
    offsets = []
    for index, body in enumerate(bodies, start=1):
        offsets.append(len(out))
        out += f"{index} 0 obj\n".encode("ascii") + body + b"\nendobj\n"
    xref_offset = len(out)
    out += f"xref\n0 {len(bodies) + 1}\n".encode("ascii")
    out += b"0000000000 65535 f \n"
    for offset in offsets:
        out += f"{offset:010d} 00000 n \n".encode("ascii")
    out += (
        f"trailer\n<< /Size {len(bodies) + 1} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n"
    ).encode("ascii")
    return bytes(out)


def write_pdf(path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(build_pdf())


def write_docx(path: Path) -> bool:
    try:
        from docx import Document  # type: ignore
    except Exception:  # noqa: BLE001
        print("[skip] 未安装 python-docx，跳过 docx 生成")
        return False
    document = Document()
    document.core_properties.title = "薄膜测量摘要"
    document.core_properties.author = "PerKnowBase fixtures"
    document.core_properties.created = FIXED_TIME
    document.add_heading("薄膜测量摘要", level=1)
    document.add_paragraph("本样例用于 F-12 的 docx 解析、标题层级与表格块验收。")
    document.add_heading("样品参数", level=2)
    table = document.add_table(rows=3, cols=3)
    rows = [("样品", "波长 nm", "折射率"), ("si", "633", "3.50"), ("sio2", "633", "1.46")]
    for row_index, values in enumerate(rows):
        for col_index, value in enumerate(values):
            table.cell(row_index, col_index).text = value
    document.add_paragraph("结论：硅的折射率显著高于二氧化硅。")
    path.parent.mkdir(parents=True, exist_ok=True)
    document.save(str(path))
    return True


def write_xlsx(path: Path) -> bool:
    try:
        from openpyxl import Workbook  # type: ignore
    except Exception:  # noqa: BLE001
        print("[skip] 未安装 openpyxl，跳过 xlsx 生成")
        return False
    workbook = Workbook()
    sheet = workbook.active
    sheet.title = "Sheet1"
    rows = [
        ("sample", "wavelength_nm", "n", "uncertainty"),
        ("si", 405, 3.50, 0.02),
        ("si", 532, 3.48, 0.02),
        ("sio2", 633, 1.46, 0.01),
    ]
    for row in rows:
        sheet.append(list(row))
    params = workbook.create_sheet("Params")
    params.append(["参数", "值"])
    params.append(["仪器", "椭偏仪"])
    params.append(["温度C", 22])
    workbook.properties.creator = "PerKnowBase fixtures"
    workbook.properties.created = FIXED_TIME
    path.parent.mkdir(parents=True, exist_ok=True)
    workbook.save(str(path))
    return True


def write_png(path: Path) -> bool:
    try:
        from PIL import Image, ImageDraw  # type: ignore
    except Exception:  # noqa: BLE001
        print("[skip] 未安装 Pillow，跳过 png 生成")
        return False
    image = Image.new("RGB", (96, 64), (250, 250, 245))
    draw = ImageDraw.Draw(image)
    draw.rectangle([8, 8, 88, 56], outline=(40, 40, 40))
    draw.line([(12, 48), (32, 30), (52, 36), (84, 12)], fill=(200, 60, 60), width=2)
    path.parent.mkdir(parents=True, exist_ok=True)
    image.save(str(path))
    return True


def main() -> int:
    write_pdf(FIXTURES_ROOT / "pdf" / "minimal-text.pdf")
    print("[ok]   pdf/minimal-text.pdf")
    if write_docx(FIXTURES_ROOT / "docx" / "summary.docx"):
        print("[ok]   docx/summary.docx")
    if write_xlsx(FIXTURES_ROOT / "xlsx" / "measurements.xlsx"):
        print("[ok]   xlsx/measurements.xlsx")
    if write_png(FIXTURES_ROOT / "image" / "diagram.png"):
        print("[ok]   image/diagram.png")
    print("提示：生成会改变字节，随后执行 check_fixtures.py --update 回写 bytes/sha256。")
    return 0


if __name__ == "__main__":
    sys.exit(main())
