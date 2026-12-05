"""折射率换算小工具（fixture：用于 AST 感知分块的样例）。"""

from __future__ import annotations

import math


def critical_angle(n1: float, n2: float) -> float:
    """返回临界角（弧度）；仅当 n1 > n2 时存在全反射。"""
    if n1 <= n2:
        raise ValueError("需要 n1 > n2")
    return math.asin(n2 / n1)


def reflectance(n1: float, n2: float) -> float:
    """正入射反射率。"""
    return ((n1 - n2) / (n1 + n2)) ** 2


if __name__ == "__main__":
    print(critical_angle(3.5, 1.46), reflectance(3.5, 1.0))
