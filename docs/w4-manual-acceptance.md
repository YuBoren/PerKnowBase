1# W4 手动验收建议

> 状态：W4 阶段已收尾。本文件记录 W4 交付功能的手动验收清单，供 W5 回归或手动验收时逐项核对。
> 关联：功能需求见 [`acceptance-traceability.md`](acceptance-traceability.md)；执行要点见 [`AGENTS.md`](../AGENTS.md) §11 与 [`STATUS.md`](../STATUS.md) §6。

## 1. 历史 UI

打开知识库 →「历史」，逐项验证：

- 筛选：查询关键字、检索模式、起止时间
- 展开命中快照
- 复现历史检索
- 删除单条 / 清空
- `alive=false` 的记录应置灰、不可跳转

## 2. 设置

- 保存 LLM 配置与密钥、测试连接
- 导出设置 / 导入设置
- 主题 / 语言
- 高级项：预览上限、默认返回条数、RRF 常数、监听周期、主动同步

## 3. 多格式与图片

- 在「知识库」用包含 PDF / docx / html / xlsx / csv / 图片的目录建库，或导入文件，确认解析成功
- 检索页使用「折线图」「图表」等查询以文搜图，确认命中图片
- 点击 PDF / docx / xlsx / csv / 图片结果应调用系统应用打开；文本结果走内置查看器

## 4. 索引快照导出 / 导入

- 导出知识库后确认包含 `kb/index/**` 且 `manifest.index.tantivy=true`
- 导入后应直接恢复索引（失败时自动重建）

## 5. 首次打开旧库

- 因图片模型新增 `image` 命名向量，旧 collection 首次检索会自动 `rebuild_vectors`，首次可能较慢，请等待完成

---

## 验收结果（2026-12-23）

| 项 | 结果 | 说明 |
|---|---|---|
| 1. 历史 UI | ✅ 通过 | 筛选/展开/复现/删除/清空正常；删除文件后命中 `alive=false` 置灰并显示「原文件已变更」 |
| 2. 设置 | ⏭️ 跳过 | 用户决定不测（非 D 范围） |
| 3. 多格式与图片 | ✅ 通过 | 12/12 解析；`图表`→`image/diagram.png` rank#0；pdf/docx/xlsx/image 系统应用打开、文本走内置查看器 |
| 4. 索引快照导出/导入 | ⏭️ 跳过 | 用户决定不测（A 范围） |
| 5. 首次打开旧库 rebuild_vectors | ⏭️ 跳过 | 本机无旧库样本（B 范围） |

### 环境与修复记录

- **PDF 解析失败**：根因是本机 Python 3.10 环境缺少 `pypdf`（`native_formats.py` 惰性 import 报 `parser_dependency_missing`）；已安装 `pypdf==7.4.2`（项目 `pyproject.toml` 已声明，仅本地环境缺失），修复后 12/12 解析成功。
- **待办（W5 关注）**：Qdrant 存在孤立 collection `kb_01a2a2cd9194720182ccccc2b2ddf296`，对应一个已删除但索引未清理的旧知识库。
