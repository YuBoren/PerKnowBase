# remote — 大样例（不入库）

> `.gitignore` 已忽略 `tests/integration/fixtures/remote/*`，除本 README 外**不允许提交**任何文件到这里。
> 用途：解析矩阵与同步验收需要 >1 MiB 或含真实排版的样例，但仓库不保存（体积、许可、隐私）。

## 需要哪些样例

| 名称 | 用途 | 规格 | 获取方式 |
|---|---|---|---|
| `long-text.pdf` | 长文档解析覆盖与页码定位（对照 ima“后 1/4 丢内容”的问题） | ≥ 100 页、带文本层、≤ 20 MB | 自备公开论文（如 arXiv 下载）或自己用 LibreOffice 导出；不得用含个人信息的文档 |
| `scanned.pdf` | 扫描件/无文本层：本期应给 `OCR_REQUIRED` 或 `EMPTY_TEXT` 警告 | 3–5 页 | 自备；OCR 属【扩展】，只验证“有明确警告、不崩” |
| `encrypted.pdf` | 密码保护：应给 `ENCRYPTED` 警告并标记失败 | 1 页 | 用 qpdf 或自带工具加密一个自造 PDF |
| `large-table.xlsx` | 多 sheet / 大表（>5000 行）分块与 `has_more` | 3 sheet、≥ 5k 行 | 用 `tools/make_binary_fixtures.py` 的写法自造，脚本另存（不入库也行） |

## 放置与使用

```
tests/integration/fixtures/remote/
├─ README.md          # 本文件（唯一入库文件）
├─ long-text.pdf      # 本地放置，不提交
└─ ...
```

- 场景用例按“文件存在才跑、不存在则 skip 并打印获取方式”处理（不得让 CI 因缺大样例变红）。
- 任何大样例的期望写入 `manifest.json` 前先确认：体积、许可、是否含个人信息（BAN-16）。
- 需要长期留存的样例请放到对象存储/内网共享，并在本文件写链接与校验和（sha256），不要塞进 git 历史。
