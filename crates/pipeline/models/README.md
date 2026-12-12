# W1 占位嵌入模型（text-projection-64-768）

> 产物：`text-projection-64-768.onnx`（≈190 KB，入库）；生成器：`generate_text_projection.py`。
> **这不是语义模型**：它把 64 维词法特征（特征哈希 + L2 归一化）线性投影到 768 维，
> 只为在 W1 跑通 `ort` 的真实 ONNX 推理链路（DEC-20261211-34）。

## 模型接口

| 项 | 值 |
|---|---|
| 输入 | `features`：float32 `[batch, 64]`（Rust 侧 `lexical_features` 产出） |
| 输出 | `embedding`：float32 `[batch, 768]`（Rust 侧再 L2 归一化） |
| 算子 | 单个 `MatMul`（权重固定种子随机投影） |
| opset / ir | 17 / 8 |
| model_id | `hash-project-64-768-v1`（写入 `EmbeddingRecord.model_id`） |

## 为什么入库

- 让 CI/本地在提供 ONNX Runtime 后能实跑“文本 → 向量”的完整通路（模型 ≈190 KB，小于 1 MB 限制）；
- 让 `OnnxEmbedder` 的形状校验、错误映射、批量/等长同序有真实输入可测；
- 语义质量不计入 W1 验收（W1 检索走 BM25；W2 换 embeddinggemma-2-768 另写 DEC）。

## 重建

```bash
pip install onnx numpy
python crates/pipeline/models/generate_text_projection.py
```

生成器固定 `SEED=20261211`，重建后字节可复现（onnx 版本差异可能改变序列化细节，属正常）。

## 运行期依赖

- ONNX Runtime 动态库 ≥1.17（`load-dynamic`）：`PERKNOW_ORT_DYLIB` / `ORT_DYLIB_PATH` 指向即可；
- 缺库时 `OnnxEmbedder::interim()` 返回 `MODEL_NOT_READY`，测试打印 skip（不算失败）。
