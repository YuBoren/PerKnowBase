# tests/integration/fixtures — 集成样例与期望清单（PC-03，C 提供数据）

> 归属：样例与期望由 **C** 维护（任务分工建议.md §三 / §二“B/C 提供 fixtures”），集成场景由 **D** 牵头（`tests/integration/scenarios/`）。
> 解析行为以契约为准：`contracts/data-model.md` §2.4/§5.2、`contracts/interface-contracts.md` §3.5。
> 报文样例不在这里，在 `tests/mocks/sidecar/`。

## 1. 规则（新增样例前先读）

1. **单文件 ≤ 1 MiB、总量 ≤ 8 MiB**（`manifest.json` 的 `limits`）；更大的样例放 `remote/README.md` 说明获取方式，不入库。
2. **禁止真实个人数据、本机绝对路径、用户名**（BAN-16/BAN-19）；样例内容一律是自造的短文本。
3. **新增/修改样例必须同步 `manifest.json`**：`check_fixtures.py` 会报“未登记 / 哈希不符 / 体积超限”。
4. **二进制样例只用 `tools/make_binary_fixtures.py` 生成**，不要手工塞入来历不明的文件；生成后跑 `check_fixtures.py --update` 回写字节数与哈希。
5. 样例的**期望是契约级判定**（kind、块类型、定位符种类、warnings、块数下界），不描述解析实现细节；实现自由度大的地方用 `block_types_exact: false`。
6. 不允许改样例去迁就实现：解析不达标时先改实现或写 DEC，再动期望。

## 2. 目录

```
tests/integration/fixtures/
├─ manifest.json                 # 清单 + 期望（唯一机器可读来源）
├─ check_fixtures.py             # 自检：清单↔文件、体积、哈希、期望字段形态
├─ README.md                     # 本文件
├─ tools/make_binary_fixtures.py # 生成 pdf/docx/xlsx/png
├─ md/  optics-basics.md, empty.md
├─ txt/ notes.txt
├─ json/params.json
├─ code/snippet.py
├─ ipynb/analysis.ipynb
├─ csv/measurements.csv
├─ html/article.html
├─ pdf/minimal-text.pdf
├─ docx/summary.docx
├─ xlsx/measurements.xlsx
├─ image/diagram.png
└─ remote/README.md              # >1 MiB 样例的获取说明（目录内容不入库）
```

## 3. `manifest.json` 字段

| 字段 | 含义 |
|---|---|
| `path` | 相对本目录的 POSIX 路径 |
| `kind` | `FileKind`（data-model §5.2 小写取值） |
| `parser` | `native`（W4-C1 起全部格式由 sidecar native 解析：txt/md/json/ipynb/code/image + pdf/docx/html/csv/xlsx，DEC-20261221-56） |
| `bytes` / `sha256` | 由 `check_fixtures.py --update` 回写；评审可据此判断样例是否被悄悄替换 |
| `purpose` | 这个样例证明什么（一句话） |
| `acceptance` | 关联验收编号（F-xx / FR-xx / DR-xx），与 `docs/acceptance-traceability.md` 对齐 |
| `expect.page_count` | `null` = 该格式无页概念；PDF 必须等于页数 |
| `expect.block_types` | 必须**按序出现**的块类型（大写，DEC-20261031-26）；`block_types_exact: true` 表示还要求“不多不少” |
| `expect.line_anchors` | 期望存在的块及其 `source_location` 起始行（1-based）与标题层级 |
| `expect.text_contains` | 所有块文本拼接后必须包含的子串（不得包含标签/样式残留） |
| `expect.warnings` | 期望的警告码集合（大写）；`[]` 表示“必须没有警告” |
| `expect.warnings_min` | 至少出现的警告码（用于“允许更多”的场景） |
| `expect.table` | `{sheet, rows, cols}`（csv）或 `{sheets: [...]}`（xlsx） |
| `expect.notebook` | `{cells: [cell_type...]}`，校验 code/markdown 分离 |
| `expect.images` | `[{rel_path}]`，校验 `SourceLocation.image.file` 回指 |
| `expect.chunk` | `{min_chunks, content_must_include}`：分块数与必含内容（下界，防止“解析出空块”） |
| `expect.notes` | 人读的判定口径补充 |

## 4. 样例 → 验收映射

| 样例 | 验收 | 说明 |
|---|---|---|
| `md/optics-basics.md` | F-12、FR-03 | 标题层级、列表、代码块、行号定位的基准 |
| `md/empty.md` | DR-03、F-12 | 空文件必须 `EMPTY_TEXT` 而不是失败（数据质量） |
| `txt/notes.txt` | F-12 | 纯文本直读与行号 |
| `json/params.json` | F-12 | JSON 键值可检索 |
| `code/snippet.py` | F-12、FR-03 | AST 感知分块 |
| `ipynb/analysis.ipynb` | F-12、FR-03 | code/markdown cell 分离（立项报告 2.4） |
| `csv/measurements.csv` | F-12、FR-03 | `table` 块，`sheet` 为文件名 |
| `html/article.html` | F-12 | 抽正文、去标签 |
| `pdf/minimal-text.pdf` | F-12、FR-02 | 页码定位（`pdf.page` 1-based） |
| `docx/summary.docx` | F-12 | 标题 + 段落 + 表格 |
| `xlsx/measurements.xlsx` | F-12、FR-03 | 按 sheet 拆块（DEC-20261028-19） |
| `image/diagram.png` | F-11、FR-04 | 图片只做语义向量，不抽文本（OCR 为【扩展】） |

## 5. 怎么校验 / 再生成

```bash
# 校验：清单与文件一致、体积、哈希、期望字段形态（CI/评审跑这条）
python tests/integration/fixtures/check_fixtures.py

# 重建二进制样例（需要 python-docx / openpyxl / Pillow，仅生成时用）
python tests/integration/fixtures/tools/make_binary_fixtures.py
python tests/integration/fixtures/check_fixtures.py --update   # 回写 bytes/sha256
```

- 只用标准库；不需要安装依赖也能校验。
- 退出码 `0` 通过、`1` 有失败项。

## 6. 已知缺口（不算完成）

| 事项 | 原因 | 计划 |
|---|---|---|
| 没有 CRLF 换行样例 | git 的换行转换会让“CRLF 样例”在不同平台变异（`core.autocrlf`） | 由 `crates/pipeline` 的 `content_hash` 归一化单测覆盖（去首尾空白 + CRLF→LF），不入 fixture |
| 没有扫描版 PDF / 大 PDF / 大 xlsx | 体积远超 1 MiB | `remote/README.md` 说明获取方式；OCR 为【扩展】 |
| 期望尚未被执行 | `tests/integration/scenarios/` 由 D 牵头，Phase-1 才有用例 | W1–W2 由 D 建场景，C 提供断言口径 |
| CI 不跑本目录 | `.github/workflows/ci.yml` 的 integration-smoke 只检测 `*.rs`；fixtures 校验未进 CI | A 在加 python 作业时一并纳入（已在 docs/contract-review-0.1.0.md §4.5 提出） |
