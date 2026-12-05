"""PerKnowBase 解析 sidecar（Phase-0：协议层 + echo 骨架，不含真实解析）。

契约指针：

- contracts/interface-contracts.md §6：传输、方法、错误映射、生命周期
- contracts/data-model.md §2.4 / §7：ParsedDocument 与解析缓存布局
- contracts/schemas/sidecar.schema.json：帧与产物的机器可校验形态
- tests/mocks/sidecar/：黄金报文（契约级 mock，PC-02）

Phase-1 待建模块（见 docs/project-structure.md §4.3）：mineru_adapter.py、
native_parser.py、cache.py。
"""

from .protocol import PROTOCOL_VERSION

__all__ = ["PROTOCOL_VERSION"]
