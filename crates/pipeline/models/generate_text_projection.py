"""生成 W1 占位嵌入模型（64 维词法特征 → 768 维向量的线性投影）。

契约定位（data-model.md §2.6、interface-contracts.md §3.5）：

- 这只是“先把 ONNX 推理通路跑通”的**小模型**：输入是 Rust 侧算好的 64 维词法特征
  （特征哈希 + L2 归一化），输出 768 维向量（Rust 侧再 L2 归一化）。
- 权重是固定种子生成的随机正交投影，**不是语义模型**；W2 用 embeddinggemma-2-768 替换时
  只需换掉模型文件并把 `model_id` 改掉，Rust 端 `OnnxEmbedder` 不用改。

用法：
    pip install onnx numpy
    python crates/pipeline/models/generate_text_projection.py

产物：`crates/pipeline/models/text-projection-64-768.onnx`（约 200 KB，入库）。
"""

from __future__ import annotations

from pathlib import Path

import numpy as np
import onnx
from onnx import TensorProto, helper

FEATURE_DIM = 64
OUTPUT_DIM = 768
SEED = 20261211
OPSET = 17
IR_VERSION = 8

HERE = Path(__file__).resolve().parent
OUTPUT = HERE / "text-projection-64-768.onnx"


def build_model() -> onnx.ModelProto:
    rng = np.random.default_rng(SEED)
    weight = rng.normal(0.0, 1.0 / np.sqrt(FEATURE_DIM), size=(FEATURE_DIM, OUTPUT_DIM)).astype(np.float32)

    nodes = [
        helper.make_node("MatMul", ["features", "projection"], ["embedding"], name="project"),
    ]
    inputs = [
        helper.make_tensor_value_info("features", TensorProto.FLOAT, ["batch", FEATURE_DIM]),
    ]
    outputs = [
        helper.make_tensor_value_info("embedding", TensorProto.FLOAT, ["batch", OUTPUT_DIM]),
    ]
    initializers = [
        helper.make_tensor("projection", TensorProto.FLOAT, [FEATURE_DIM, OUTPUT_DIM], weight.reshape(-1).tolist()),
    ]
    graph = helper.make_graph(
        nodes,
        "perknow_text_projection",
        inputs,
        outputs,
        initializer=initializers,
    )
    model = helper.make_model(
        graph,
        producer_name="perknow-pipeline",
        opset_imports=[helper.make_opsetid("", OPSET)],
    )
    model.ir_version = IR_VERSION
    return model


def main() -> None:
    model = build_model()
    onnx.checker.check_model(model)
    onnx.save(model, OUTPUT)
    size = OUTPUT.stat().st_size
    print(f"wrote {OUTPUT} ({size} bytes, dim {FEATURE_DIM} -> {OUTPUT_DIM})")


if __name__ == "__main__":
    main()
