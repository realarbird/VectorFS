"""Coordinate conversions and small vector helpers for VectorFS Blender scripts.

Frames:
- Physics Body (FRD):   +X forward, +Y right, +Z down
- VectorFS Model/glTF:  +X forward, +Y up,    +Z right
- Blender (+Z up):      +X forward, +Y left,  +Z up
"""

from __future__ import annotations

import math
from typing import Iterable, Tuple

Vec3 = Tuple[float, float, float]


def lerp(a: float, b: float, t: float) -> float:
    return a + (b - a) * t


def clamp(v: float, lo: float, hi: float) -> float:
    return lo if v < lo else (hi if v > hi else v)


def add3(a: Vec3, b: Vec3) -> Vec3:
    return (a[0] + b[0], a[1] + b[1], a[2] + b[2])


def sub3(a: Vec3, b: Vec3) -> Vec3:
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


def normalize3(v: Vec3) -> Vec3:
    n = math.sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2])
    if n <= 1e-12:
        raise ValueError(f"Cannot normalize near-zero vector {v}")
    return (v[0] / n, v[1] / n, v[2] / n)


def body_to_model(v: Iterable[float]) -> Vec3:
    """Convert Physics Body FRD (x fwd, y right, z down) to VectorFS Model (x fwd, y up, z right)."""
    bx, by, bz = (float(c) for c in v)
    return (bx, -bz, by)


def model_to_body(v: Iterable[float]) -> Vec3:
    """Convert VectorFS Model (x fwd, y up, z right) to Physics Body FRD (x fwd, y right, z down)."""
    mx, my, mz = (float(c) for c in v)
    return (mx, mz, -my)


def model_to_blender(v: Iterable[float]) -> Vec3:
    """Convert VectorFS Model (x fwd, y up, z right) to Blender +Z-up (x fwd, y left, z up).

    Blender's glTF 2.0 exporter (+Y up) maps Blender (xb, yb, zb) -> glTF (xb, zb, -yb),
    recovering (mx, my, mz) identically with det = +1.
    """
    mx, my, mz = (float(c) for c in v)
    return (mx, -mz, my)


def blender_to_model(v: Iterable[float]) -> Vec3:
    """Inverse of model_to_blender."""
    xb, yb, zb = (float(c) for c in v)
    return (xb, zb, -yb)


def body_to_blender(v: Iterable[float]) -> Vec3:
    """Convert Physics Body FRD directly to Blender authoring coordinates."""
    return model_to_blender(body_to_model(v))
