"""Headless Blender builder for the VectorFS Trainer 180 exterior (Pass 2: Bakes + LOD0/1/2).

Implements:
  - Refined flat-four 180 hp cowling with cheek cooling intakes & tucked chin (Note #6)
  - 1.5x scaled-down teardrop wheel fairings hugging tires above exact physics ground contact (Note #6)
  - Spanwise airfoil thickness taper (12.0% root -> 9.2% tip) + sculpted Hoerner wingtip caps (Note #7)
  - Straight 3D Model-space `(x, y)` fuselage stripe with crisp breaks at cabin door seams (Note #8)
  - Deterministic non-overlapping analytical UV atlas shared across LOD0, LOD1, and LOD2
  - Cycles high-poly 3D panel-seam groove + 3D dome-rivet -> tangent-space `exterior_normal.png` (BC5-ready)
  - Cycles full-airframe ambient occlusion -> `exterior_ao.png` (BC7/BC4-ready)
  - Vectorized roughness + wear masks (`exterior_roughness_wear.png`, `exterior_wear_mask.png`)
    featuring exhaust soot streak aft of `[1.32, -0.42, 0.14]`, wing-walk scuff pad, and lower cowl oil streak
  - Separate `livery_n180vf.png` RGBA layer kept distinct from `exterior_base_albedo.png`
  - Exports `trainer180_exterior.glb` (LOD0), `trainer180_exterior_lod1.glb` (~50% tris),
    and `trainer180_exterior_lod2.glb` (~15% tris), all preserving the 16 `JointName` pivots.

Usage:
  source scripts/env.sh antigravity
  # Acquire mesh lock `heavy-job` around Blender bakes and renders!
  ./assets-src/blender/run.sh assets-src/aircraft/trainer180/build_exterior.py -- --render-views
"""

from __future__ import annotations

import argparse
import json
import math
import os
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Callable, Dict, List, Optional, Sequence, Tuple

import bpy
import numpy as np

THIS_DIR = Path(__file__).resolve().parent
BLENDER_ROOT = THIS_DIR.parents[1] / "blender"
if str(BLENDER_ROOT) not in sys.path:
    sys.path.insert(0, str(BLENDER_ROOT))

from lib.vfs_axes import Vec3, body_to_model, clamp, lerp, model_to_blender, normalize3, sub3  # noqa: E402
from lib.vfs_export import export_glb, render_eevee_views  # noqa: E402
from lib.vfs_scene import (  # noqa: E402
    UV2,
    build_grid_faces,
    create_joint_pivot,
    create_mesh_object,
    ensure_collection,
    make_pbr_material,
    reset_scene,
)

UVRect = Tuple[float, float, float, float]

# Disjoint padded UV atlas rectangles in [0, 1]^2 (minimum 16+ px gutter at 2048x2048)
UV_ATLAS: Dict[str, UVRect] = {
    "fuselage_left": (0.015, 0.775, 0.985, 0.985),
    "fuselage_right": (0.015, 0.545, 0.985, 0.755),
    "fuselage_cap_nose": (0.910, 0.500, 0.945, 0.532),
    "fuselage_cap_tail": (0.952, 0.500, 0.985, 0.532),
    "wing_main_left": (0.015, 0.375, 0.485, 0.525),
    "wing_main_right": (0.515, 0.375, 0.985, 0.525),
    "wing_center_carrythrough": (0.425, 0.285, 0.575, 0.360),
    "flapLeft_mesh": (0.015, 0.285, 0.210, 0.360),
    "aileronLeft_mesh": (0.222, 0.285, 0.410, 0.360),
    "flapRight_mesh": (0.590, 0.285, 0.778, 0.360),
    "aileronRight_mesh": (0.790, 0.285, 0.985, 0.360),
    "wing_te_fixed_left_0": (0.015, 0.225, 0.065, 0.270),
    "wing_te_fixed_left_1": (0.075, 0.225, 0.132, 0.270),
    "wing_te_fixed_left_2": (0.142, 0.225, 0.198, 0.270),
    "wing_tip_left": (0.210, 0.225, 0.302, 0.270),
    "wing_strut_left": (0.315, 0.225, 0.485, 0.270),
    "wing_strut_right": (0.515, 0.225, 0.685, 0.270),
    "wing_tip_right": (0.698, 0.225, 0.790, 0.270),
    "wing_te_fixed_right_0": (0.802, 0.225, 0.852, 0.270),
    "wing_te_fixed_right_1": (0.862, 0.225, 0.918, 0.270),
    "wing_te_fixed_right_2": (0.928, 0.225, 0.985, 0.270),
    "vfin_fixed": (0.015, 0.095, 0.245, 0.210),
    "rudder_mesh": (0.260, 0.095, 0.405, 0.210),
    "hstab_left": (0.420, 0.156, 0.600, 0.210),
    "hstab_right": (0.615, 0.156, 0.795, 0.210),
    "elevator_left_mesh": (0.420, 0.095, 0.600, 0.146),
    "elevator_right_mesh": (0.615, 0.095, 0.795, 0.146),
    "propeller_spinner": (0.810, 0.095, 0.985, 0.210),
    "nose_wheel_fairing": (0.015, 0.015, 0.195, 0.080),
    "gearLeft_wheel_fairing": (0.210, 0.015, 0.390, 0.080),
    "gearRight_wheel_fairing": (0.405, 0.015, 0.585, 0.080),
    "gearLeft_spring_strut": (0.600, 0.015, 0.785, 0.080),
    "gearRight_spring_strut": (0.800, 0.015, 0.985, 0.080),
}


@dataclass(frozen=True)
class LodConfig:
    suffix: str
    fus_cols: int  # Must be even so left/right flank UV split is exact
    fus_rows: int
    include_lining: bool
    include_cabin_seats: bool
    wing_pts: int
    wing_steps: int
    tip_steps: int
    tail_pts: int
    tail_steps: int
    strut_segs: int
    tire_segs: int  # Must be divisible by 4 for exact bottom tire contact vertex!
    tire_rings: int
    fairing_u: int
    fairing_v: int
    spinner_segs: int
    blade_pts: int
    blade_rings: int


LOD_PRESETS: Tuple[LodConfig, ...] = (
    LodConfig(
        suffix="",
        fus_cols=64,
        fus_rows=86,
        include_lining=True,
        include_cabin_seats=True,
        wing_pts=22,
        wing_steps=10,
        tip_steps=6,
        tail_pts=18,
        tail_steps=8,
        strut_segs=16,
        tire_segs=32,
        tire_rings=7,
        fairing_u=24,
        fairing_v=11,
        spinner_segs=28,
        blade_pts=12,
        blade_rings=12,
    ),
    LodConfig(
        suffix="_lod1",
        fus_cols=46,
        fus_rows=60,
        include_lining=True,
        include_cabin_seats=True,
        wing_pts=15,
        wing_steps=7,
        tip_steps=4,
        tail_pts=13,
        tail_steps=5,
        strut_segs=12,
        tire_segs=24,
        tire_rings=5,
        fairing_u=16,
        fairing_v=8,
        spinner_segs=20,
        blade_pts=9,
        blade_rings=8,
    ),
    LodConfig(
        suffix="_lod2",
        fus_cols=26,
        fus_rows=32,
        include_lining=False,
        include_cabin_seats=False,
        wing_pts=8,
        wing_steps=4,
        tip_steps=2,
        tail_pts=7,
        tail_steps=3,
        strut_segs=8,
        tire_segs=12,
        tire_rings=5,
        fairing_u=10,
        fairing_v=5,
        spinner_segs=12,
        blade_pts=5,
        blade_rings=5,
    ),
)

# Clean stroke glyphs for crisp vector-rasterized N180VF tail registration
GLYPH_STROKES: Dict[str, List[Tuple[float, float, float, float]]] = {
    "N": [(0.12, 0.08, 0.12, 0.92), (0.12, 0.92, 0.88, 0.08), (0.88, 0.08, 0.88, 0.92)],
    "1": [(0.26, 0.76, 0.54, 0.92), (0.54, 0.92, 0.54, 0.08), (0.24, 0.08, 0.82, 0.08)],
    "8": [
        (0.22, 0.52, 0.78, 0.52),
        (0.20, 0.90, 0.80, 0.90),
        (0.16, 0.54, 0.16, 0.88),
        (0.84, 0.54, 0.84, 0.88),
        (0.14, 0.10, 0.86, 0.10),
        (0.14, 0.10, 0.14, 0.50),
        (0.86, 0.10, 0.86, 0.50),
    ],
    "0": [
        (0.18, 0.10, 0.82, 0.10),
        (0.18, 0.90, 0.82, 0.90),
        (0.15, 0.12, 0.15, 0.88),
        (0.85, 0.12, 0.85, 0.88),
    ],
    "V": [(0.10, 0.92, 0.50, 0.08), (0.50, 0.08, 0.90, 0.92)],
    "F": [(0.15, 0.08, 0.15, 0.92), (0.15, 0.92, 0.88, 0.92), (0.15, 0.52, 0.74, 0.52)],
}


def load_aircraft_spec(spec_path: Optional[Path] = None) -> Dict[str, Any]:
    path = spec_path if spec_path is not None else (THIS_DIR / "dims.json")
    with path.open("r", encoding="utf-8") as fh:
        return json.load(fh)


def gear_of(physics: Dict[str, Any], version: int) -> List[Dict[str, Any]]:
    """The wheels of the airplane's `version`: 2 has positions of its own and the rest of 1's."""
    if version == 1:
        return physics["gear"]
    places = {gear["id"]: gear["position"] for gear in physics[f"gearV{version}"]}
    return [{**gear, "position": places[gear["id"]]} for gear in physics["gear"]]


def refined_fuselage_stations(raw_stations: Sequence[Sequence[float]]) -> List[List[float]]:
    """Refine forward cowling and windshield stations for a flat-top tapered cowl and straight windshield."""
    refined: List[List[float]] = []
    # Tapered flat-four 180 hp cowling envelope (x = 1.02 .. 2.17 m) + straight-sloped windshield (0.38 .. 1.02 m)
    cowl_overrides = {
        2.17: [2.17, 0.178, -0.142, 0.168],
        2.08: [2.08, 0.245, -0.185, 0.260],
        1.82: [1.82, 0.365, -0.265, 0.395],
        1.25: [1.25, 0.495, -0.375, 0.495],
        1.02: [1.02, 0.535, -0.430, 0.540],
        0.72: [0.72, 0.785, -0.455, 0.558],
        0.38: [0.38, 1.050, -0.460, 0.565],
    }
    for st in raw_stations:
        x_key = round(float(st[0]), 2)
        if x_key in cowl_overrides:
            refined.append(list(cowl_overrides[x_key]))
        else:
            refined.append([float(st[0]), float(st[1]), float(st[2]), float(st[3])])
    return refined


def fuselage_station_interp(stations: Sequence[Sequence[float]], x: float) -> Tuple[float, float, float]:
    i = 0
    while i < len(stations) - 2 and x < stations[i + 1][0]:
        i += 1
    p = lambda k: stations[int(clamp(k, 0, len(stations) - 1))]
    a, b = p(i), p(i + 1)
    denom = a[0] - b[0]
    t = 0.0 if abs(denom) < 1e-12 else clamp((a[0] - x) / denom, 0.0, 1.0)

    def blend(idx: int) -> float:
        p0, p1, p2, p3 = p(i - 1)[idx], a[idx], b[idx], p(i + 2)[idx]
        val = p1 + 0.5 * t * (
            p2 - p0 + t * (2 * p0 - 5 * p1 + 4 * p2 - p3 + t * (3 * (p1 - p2) + p3 - p0))
        )
        # Clamp within interval [min(p1, p2), max(p1, p2)] so steep windshield/cowl transitions never overshoot
        lo, hi = min(p1, p2), max(p1, p2)
        return clamp(val, lo, hi)

    return (blend(1), blend(2), blend(3))


def fuselage_surface_point(
    stations: Sequence[Sequence[float]],
    base_exp: float,
    x: float,
    ang: float,
) -> Vec3:
    """Evaluate exact 3D fuselage/cowling point with flat-four cheek & tucked-chin shaping on nose."""
    top, bottom, half = fuselage_station_interp(stations, x)
    cy = (top + bottom) * 0.5
    hy = (top - bottom) * 0.5

    # Forward of firewall (x > 1.02 m), square upper cylinder-head cheeks and flatten top cowl deck;
    # over cabin (-1.55 .. 1.02 m), square cabin sides so side windows sit flush and windshield is planar.
    cowl_t = clamp((x - 1.02) / (2.17 - 1.02), 0.0, 1.0)
    cabin_t = math.exp(-(((x - (-0.15)) / 1.15) ** 2))
    local_exp = clamp(base_exp - 0.19 * cabin_t - 0.12 * cowl_t, 0.52, base_exp)

    sa, ca = math.sin(ang), math.cos(ang)
    # Regularized C^inf signed power across equator (ca = 0) so triangle UV interpolation never sawtooths
    sy = ca * (((ca * ca + 0.04) / 1.04) ** (0.5 * (local_exp - 1.0)))
    sz = sa * (((sa * sa + 0.04) / 1.04) ** (0.5 * (local_exp - 1.0)))

    # Flatten top cowling deck slightly so nose tapers with a crisp horizontal upper deck
    cowl_deck_flat = 1.0 - 0.14 * cowl_t * (clamp(ca, 0.0, 1.0) ** 2)
    # Narrow lower chin bowl smoothly on cowling so opposed-4 cheeks read horizontal & crisp
    chin_factor = 1.0 - 0.24 * cowl_t * clamp(-ca, 0.0, 1.0)
    # Subtle horizontal cylinder cheek shoulder around y ~ +0.04 m on forward cowling
    cheek_bump = 1.0 + 0.05 * math.sin(cowl_t * math.pi) * math.exp(-((ca - 0.12) ** 2) / 0.16)

    y_pt = cy + hy * sy * cowl_deck_flat
    z_pt = half * sz * chin_factor * cheek_bump
    return (x, y_pt, z_pt)


def stripe_datum_y(x: float) -> float:
    """Ruler-straight 3D Model-space body datum line for the fuselage livery stripe (Note #8)."""
    return -0.025 - 0.026 * x


def naca_4digit_outline(
    from_c: float,
    to_c: float,
    thickness: float,
    camber: float,
    camber_pos: float,
    points: int = 18,
) -> List[Tuple[float, float]]:
    """NACA 4-digit section points (x_chord_frac, y_chord_frac), aft-top -> fore -> aft-bottom."""

    def surface(xc: float, side: int) -> Tuple[float, float]:
        xc = clamp(xc, 0.0, 1.0)
        t = (
            5.0
            * thickness
            * (
                0.2969 * math.sqrt(xc)
                - 0.1260 * xc
                - 0.3516 * xc * xc
                + 0.2843 * (xc**3)
                - 0.1036 * (xc**4)
            )
        )
        if camber == 0.0:
            c = 0.0
        elif xc < camber_pos:
            c = (camber / (camber_pos**2)) * (2.0 * camber_pos * xc - xc * xc)
        else:
            denom = (1.0 - camber_pos) ** 2
            c = (camber / denom) * (1.0 - 2.0 * camber_pos + 2.0 * camber_pos * xc - xc * xc)
        return (xc, c + side * t)

    outline: List[Tuple[float, float]] = []
    for i in range(points + 1):
        u = (1.0 - math.cos((i / points) * math.pi)) * 0.5
        outline.append(surface(lerp(to_c, from_c, u), 1))
    start_j = 1 if from_c == 0.0 else 0
    for j in range(start_j, points + 1):
        u = (1.0 - math.cos((j / points) * math.pi)) * 0.5
        outline.append(surface(lerp(from_c, to_c, u), -1))
    return outline


def loft_rings_mesh_uv(
    name: str,
    rings_world_model: Sequence[Sequence[Vec3]],
    material: bpy.types.Material,
    collection: bpy.types.Collection,
    uv_rect: Optional[UVRect] = None,
    row_params: Optional[Sequence[float]] = None,
    parent: Optional[bpy.types.Object] = None,
    origin_world_model: Vec3 = (0.0, 0.0, 0.0),
    closed_cols: bool = True,
    keep: Optional[Callable[[int, int], bool]] = None,
    flip: bool = False,
    cap_ends: bool = True,
    smooth: bool = True,
    fuselage_split_uv: bool = False,
) -> bpy.types.Object:
    """Loft rings into a watertight 3D mesh with seamless smooth normals and non-overlapping per-loop UVs."""
    rows = len(rings_world_model)
    cols = len(rings_world_model[0])
    verts_local: List[Vec3] = [sub3(pt, origin_world_model) for ring in rings_world_model for pt in ring]

    r_fracs = list(row_params) if row_params is not None else [r / max(1, rows - 1) for r in range(rows)]
    denom_c = cols if closed_cols else max(1, cols - 1)

    faces: List[Tuple[int, ...]] = []
    loop_uvs: Optional[List[UV2]] = [] if (uv_rect is not None or fuselage_split_uv) else None

    # Reserve inner 88% of uv_rect width for side skin when cap_ends=True so end-caps get dedicated non-overlapping boxes
    if uv_rect is not None:
        ru0, rv0, ru1, rv1 = uv_rect
        if cap_ends and not fuselage_split_uv:
            span_u = ru1 - ru0
            skin_rect: UVRect = (ru0 + 0.06 * span_u, rv0, ru1 - 0.06 * span_u, rv1)
            cap0_rect: UVRect = (ru0, rv0, ru0 + 0.05 * span_u, rv0 + 0.48 * (rv1 - rv0))
            cap1_rect: UVRect = (ru1 - 0.05 * span_u, rv0, ru1, rv0 + 0.48 * (rv1 - rv0))
        else:
            skin_rect = uv_rect
            cap0_rect = UV_ATLAS["fuselage_cap_nose"]
            cap1_rect = UV_ATLAS["fuselage_cap_tail"]
    else:
        skin_rect = (0.0, 0.0, 1.0, 1.0)
        cap0_rect = UV_ATLAS["fuselage_cap_nose"]
        cap1_rect = UV_ATLAS["fuselage_cap_tail"]

    def quad_uv(r_idx: int, c_raw: int, is_left_fus: bool) -> UV2:
        rf = r_fracs[r_idx]
        if fuselage_split_uv:
            half_c = cols // 2
            rect = UV_ATLAS["fuselage_left"] if is_left_fus else UV_ATLAS["fuselage_right"]
            if is_left_fus:
                # c_raw in [half_c .. cols]: bottom (pi) -> top (2*pi)
                vf = (c_raw - half_c) / max(1, half_c)
            else:
                # c_raw in [0 .. half_c]: top (0) -> bottom (pi), flip so bottom=0, top=1
                vf = 1.0 - (c_raw / max(1, half_c))
            return (lerp(rect[0], rect[2], rf), lerp(rect[1], rect[3], vf))
        cf = c_raw / denom_c
        return (lerp(skin_rect[0], skin_rect[2], rf), lerp(skin_rect[1], skin_rect[3], cf))

    last_c = cols if closed_cols else cols - 1
    for r in range(rows - 1):
        for c in range(last_c):
            if keep is not None and not keep(r, c):
                continue
            c_next = (c + 1) % cols
            a = r * cols + c
            b = r * cols + c_next
            d = a + cols
            e = b + cols
            is_left = fuselage_split_uv and (c >= cols // 2)

            if flip:
                faces.append((a, b, d))
                faces.append((b, e, d))
                if loop_uvs is not None:
                    ua = quad_uv(r, c, is_left)
                    ub = quad_uv(r, c + 1, is_left)
                    ud = quad_uv(r + 1, c, is_left)
                    ue = quad_uv(r + 1, c + 1, is_left)
                    loop_uvs.extend((ua, ub, ud, ub, ue, ud))
            else:
                faces.append((a, d, b))
                faces.append((b, d, e))
                if loop_uvs is not None:
                    ua = quad_uv(r, c, is_left)
                    ub = quad_uv(r, c + 1, is_left)
                    ud = quad_uv(r + 1, c, is_left)
                    ue = quad_uv(r + 1, c + 1, is_left)
                    loop_uvs.extend((ua, ud, ub, ub, ud, ue))

    if cap_ends and rows >= 2 and cols >= 3:
        last_row = (rows - 1) * cols

        def cap_uv(c_idx: int, rect: UVRect) -> UV2:
            ang = (c_idx / cols) * 2.0 * math.pi
            return (
                lerp(rect[0], rect[2], 0.5 + 0.45 * math.cos(ang)),
                lerp(rect[1], rect[3], 0.5 + 0.45 * math.sin(ang)),
            )

        for c in range(1, cols - 1):
            if flip:
                faces.append((0, c + 1, c))
                faces.append((last_row, last_row + c, last_row + c + 1))
                if loop_uvs is not None:
                    loop_uvs.extend((cap_uv(0, cap0_rect), cap_uv(c + 1, cap0_rect), cap_uv(c, cap0_rect)))
                    loop_uvs.extend((cap_uv(0, cap1_rect), cap_uv(c, cap1_rect), cap_uv(c + 1, cap1_rect)))
            else:
                faces.append((0, c, c + 1))
                faces.append((last_row, last_row + c + 1, last_row + c))
                if loop_uvs is not None:
                    loop_uvs.extend((cap_uv(0, cap0_rect), cap_uv(c, cap0_rect), cap_uv(c + 1, cap0_rect)))
                    loop_uvs.extend((cap_uv(0, cap1_rect), cap_uv(c + 1, cap1_rect), cap_uv(c, cap1_rect)))

    return create_mesh_object(
        name=name,
        verts_local_model=verts_local,
        faces=faces,
        material=material,
        collection=collection,
        parent=parent,
        local_offset_model=(0.0, 0.0, 0.0),
        smooth=smooth,
        loop_uvs=loop_uvs,
    )


def make_box_mesh(
    name: str,
    size_model: Vec3,
    center_local_model: Vec3,
    material: bpy.types.Material,
    collection: bpy.types.Collection,
    parent: Optional[bpy.types.Object] = None,
) -> bpy.types.Object:
    hx, hy, hz = size_model[0] * 0.5, size_model[1] * 0.5, size_model[2] * 0.5
    cx, cy, cz = center_local_model
    verts: List[Vec3] = [
        (cx - hx, cy - hy, cz - hz),
        (cx + hx, cy - hy, cz - hz),
        (cx + hx, cy + hy, cz - hz),
        (cx - hx, cy + hy, cz - hz),
        (cx - hx, cy - hy, cz + hz),
        (cx + hx, cy - hy, cz + hz),
        (cx + hx, cy + hy, cz + hz),
        (cx - hx, cy + hy, cz + hz),
    ]
    faces = [
        (0, 3, 2, 1),
        (4, 5, 6, 7),
        (0, 1, 5, 4),
        (2, 3, 7, 6),
        (0, 4, 7, 3),
        (1, 2, 6, 5),
    ]
    return create_mesh_object(
        name=name,
        verts_local_model=verts,
        faces=faces,
        material=material,
        collection=collection,
        parent=parent,
        smooth=False,
    )


def make_tube_between(
    name: str,
    p0_local: Vec3,
    p1_local: Vec3,
    r0: float,
    r1: float,
    segments: int,
    material: bpy.types.Material,
    collection: bpy.types.Collection,
    parent: Optional[bpy.types.Object] = None,
    z_squash: float = 1.0,
    uv_rect: Optional[UVRect] = None,
) -> bpy.types.Object:
    axis = normalize3(sub3(p1_local, p0_local))
    ref: Vec3 = (1.0, 0.0, 0.0) if abs(axis[0]) < 0.85 else (0.0, 1.0, 0.0)
    u = normalize3(
        (
            axis[1] * ref[2] - axis[2] * ref[1],
            axis[2] * ref[0] - axis[0] * ref[2],
            axis[0] * ref[1] - axis[1] * ref[0],
        )
    )
    w = normalize3(
        (
            axis[1] * u[2] - axis[2] * u[1],
            axis[2] * u[0] - axis[0] * u[2],
            axis[0] * u[1] - axis[1] * u[0],
        )
    )

    rings: List[List[Vec3]] = []
    for pt, rad in ((p0_local, r0), (p1_local, r1)):
        ring: List[Vec3] = []
        for s in range(segments):
            ang = (s / segments) * 2.0 * math.pi
            ca, sa = math.cos(ang), math.sin(ang) * z_squash
            ring.append(
                (
                    pt[0] + rad * (ca * u[0] + sa * w[0]),
                    pt[1] + rad * (ca * u[1] + sa * w[1]),
                    pt[2] + rad * (ca * u[2] + sa * w[2]),
                )
            )
        rings.append(ring)
    return loft_rings_mesh_uv(
        name=name,
        rings_world_model=rings,
        material=material,
        collection=collection,
        uv_rect=uv_rect,
        parent=parent,
        closed_cols=True,
        flip=False,
        cap_ends=True,
        smooth=True,
    )


def make_uv_sphere(
    name: str,
    center_local: Vec3,
    radii_model: Vec3,
    material: bpy.types.Material,
    collection: bpy.types.Collection,
    parent: Optional[bpy.types.Object] = None,
    u_seg: int = 16,
    v_seg: int = 10,
) -> bpy.types.Object:
    rx, ry, rz = radii_model
    cx, cy, cz = center_local
    rings: List[List[Vec3]] = []
    for iv in range(v_seg + 1):
        phi = lerp(0.05, math.pi - 0.05, iv / v_seg)
        sp, cp = math.sin(phi), math.cos(phi)
        ring: List[Vec3] = []
        for iu in range(u_seg):
            theta = (iu / u_seg) * 2.0 * math.pi
            ring.append((cx + rx * sp * math.cos(theta), cy + ry * cp, cz + rz * sp * math.sin(theta)))
        rings.append(ring)
    return loft_rings_mesh_uv(
        name=name,
        rings_world_model=rings,
        material=material,
        collection=collection,
        parent=parent,
        closed_cols=True,
        cap_ends=True,
        smooth=True,
    )


def make_wheel_pant(
    name: str,
    center_local: Vec3,
    radius: float,
    material: bpy.types.Material,
    collection: bpy.types.Collection,
    uv_rect: UVRect,
    parent: bpy.types.Object,
    u_seg: int,
    v_seg: int,
) -> bpy.types.Object:
    """Build an elongated, low-profile horizontal teardrop GA speed fairing (Note #6)."""
    len_fwd = radius * 1.54
    len_aft = radius * 2.24  # Elongated low-profile horizontal teardrop tail cone
    half_h = radius * 0.72
    half_w = radius * 0.36

    # center_local is passed with cy = y_wheel + 0.36 * R so top crown is at +1.08 * R (zero tire poke-through)
    # and lower skirt lip is at -0.15 * R (exposing bottom 42% of tire cleanly).
    cx, cy, cz = center_local
    rings: List[List[Vec3]] = []
    for iv in range(v_seg + 1):
        phi = lerp(0.04, 0.75 * math.pi, iv / v_seg)
        sp_raw, cp = math.sin(phi), math.cos(phi)
        # Smooth superellipse arch in X and Z that clears the circular tire shoulder with zero poke-through
        sp_x = sp_raw ** 0.56
        sp_z = sp_raw ** 0.48
        ring: List[Vec3] = []
        for iu in range(u_seg):
            theta = (iu / u_seg) * 2.0 * math.pi
            ct, st = math.cos(theta), math.sin(theta)
            rx = len_fwd if ct >= 0.0 else len_aft
            # Only taper aft of the tire rear edge (-ct > 0.60) so the circular tire never clips through the sides or top
            aft_excess = clamp((-ct - 0.60) / 0.40, 0.0, 1.0)
            tail_pinch_z = 1.0 - 0.76 * (aft_excess ** 1.4)
            # Sweep the aft lower skirt gently upward into the pointed tail cone while keeping the top arch full over the tire
            tail_skirt_lift = radius * 0.18 * (aft_excess ** 1.5) * clamp(-cp, 0.0, 1.0)
            tail_crown_taper = radius * 0.18 * (aft_excess ** 1.6) * clamp(cp, 0.0, 1.0)
            ring.append(
                (
                    cx + rx * sp_x * ct,
                    cy + half_h * cp + tail_skirt_lift - tail_crown_taper,
                    cz + half_w * sp_z * st * tail_pinch_z,
                )
            )
        rings.append(ring)

    return loft_rings_mesh_uv(
        name=name,
        rings_world_model=rings,
        material=material,
        collection=collection,
        uv_rect=uv_rect,
        parent=parent,
        closed_cols=True,
        cap_ends=False,
        smooth=True,
    )


def ensure_gltf_occlusion_group() -> bpy.types.NodeTree:
    group = bpy.data.node_groups.get("glTF Material Output")
    if group is None:
        group = bpy.data.node_groups.new("glTF Material Output", "ShaderNodeTree")
        group.interface.new_socket("Occlusion", in_out="INPUT", socket_type="NodeSocketFloat")
    return group


def build_airframe_pbr_material(tex_paths: Optional[Dict[str, Path]]) -> bpy.types.Material:
    """Create the textured `paint_airframe` PBR material wired with baked Normal, AO, Roughness/Wear & Livery."""
    if tex_paths is None:
        return make_pbr_material("paint_airframe", "#F2F0EA", roughness=0.34, coat_weight=0.55)

    mat = bpy.data.materials.new(name="paint_airframe")
    mat.use_nodes = True
    nt = mat.node_tree
    bsdf = nt.nodes.get("Principled BSDF")
    if bsdf is None:
        bsdf = nt.nodes.new("ShaderNodeBsdfPrincipled")

    if "Coat Weight" in bsdf.inputs:
        bsdf.inputs["Coat Weight"].default_value = 0.45

    uv_node = nt.nodes.new("ShaderNodeUVMap")
    uv_node.uv_map = "UVMap"
    uv_node.location = (-760.0, 0.0)

    def load_img_node(key: str, non_color: bool, loc: Tuple[float, float]) -> bpy.types.ShaderNodeTexImage:
        img = bpy.data.images.load(str(tex_paths[key]), check_existing=True)
        img.colorspace_settings.name = "Non-Color" if non_color else "sRGB"
        node = nt.nodes.new("ShaderNodeTexImage")
        node.image = img
        node.location = loc
        nt.links.new(uv_node.outputs["UV"], node.inputs["Vector"])
        return node

    # Composited base+livery sRGB texture for standard glTF 2.0 baseColorTexture compatibility
    albedo_node = load_img_node("albedo_composited", non_color=False, loc=(-520.0, 280.0))
    nt.links.new(albedo_node.outputs["Color"], bsdf.inputs["Base Color"])

    # Channel-packed linear ORM (R=AO, G=Roughness+Wear, B=Metallic)
    orm_node = load_img_node("roughness_wear", non_color=True, loc=(-520.0, 0.0))
    sep_node = nt.nodes.new("ShaderNodeSeparateColor")
    sep_node.location = (-240.0, 0.0)
    nt.links.new(orm_node.outputs["Color"], sep_node.inputs["Color"])
    nt.links.new(sep_node.outputs["Green"], bsdf.inputs["Roughness"])
    nt.links.new(sep_node.outputs["Blue"], bsdf.inputs["Metallic"])

    # glTF 2.0 occlusionTexture output
    occ_group = nt.nodes.new("ShaderNodeGroup")
    occ_group.node_tree = ensure_gltf_occlusion_group()
    occ_group.location = (260.0, -140.0)
    nt.links.new(sep_node.outputs["Red"], occ_group.inputs["Occlusion"])

    # Tangent-space normal map from high-poly panel-line & 3D rivet Cycles bake
    norm_tex = load_img_node("normal", non_color=True, loc=(-520.0, -280.0))
    norm_map = nt.nodes.new("ShaderNodeNormalMap")
    norm_map.location = (-220.0, -280.0)
    norm_map.inputs["Strength"].default_value = 1.0
    nt.links.new(norm_tex.outputs["Color"], norm_map.inputs["Color"])
    nt.links.new(norm_map.outputs["Normal"], bsdf.inputs["Normal"])

    return mat


def build_materials(tex_paths: Optional[Dict[str, Path]] = None) -> Dict[str, bpy.types.Material]:
    airframe_mat = build_airframe_pbr_material(tex_paths)
    return {
        "paint_airframe": airframe_mat,
        "paint_trim_navy": make_pbr_material("paint_trim_navy", "#1B3556", roughness=0.38, coat_weight=0.45),
        "metal_bare": make_pbr_material("metal_bare", "#9AA0A6", roughness=0.34, metallic=0.88),
        "cowl_baffle_dark": make_pbr_material("cowl_baffle_dark", "#141619", roughness=0.86, metallic=0.15),
        "rubber_tire": make_pbr_material("rubber_tire", "#18191B", roughness=0.88, metallic=0.0),
        "glass_canopy": make_pbr_material("glass_canopy", "#BFD4DC", roughness=0.06, metallic=0.0, alpha=0.26),
        "cabin_dark": make_pbr_material("cabin_dark", "#26292E", roughness=0.82),
        "cabin_lining": make_pbr_material("cabin_lining", "#5A5852", roughness=0.90),
        "cabin_seat": make_pbr_material("cabin_seat", "#4A4238", roughness=0.82),
        "prop_blade": make_pbr_material("prop_blade", "#1A1C1E", roughness=0.46, metallic=0.18),
        "emissive_nav_red": make_pbr_material(
            "emissive_nav_red", "#D62828", roughness=0.2, emission_hex="#FF3B28", emission_strength=6.0
        ),
        "emissive_nav_green": make_pbr_material(
            "emissive_nav_green", "#1E9E54", roughness=0.2, emission_hex="#24E070", emission_strength=6.0
        ),
        "emissive_white": make_pbr_material(
            "emissive_white", "#FAF6EA", roughness=0.15, emission_hex="#FFF8E2", emission_strength=8.0
        ),
    }


def build_fuselage(
    profile: Dict[str, Any],
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
    lod: LodConfig,
) -> List[bpy.types.Object]:
    stations = refined_fuselage_stations(profile["fuselageStations"])
    exp = float(profile["superellipseExponent"])
    columns = lod.fus_cols
    assert columns % 2 == 0
    base_rows = lod.fus_rows

    x_max = stations[0][0]
    x_min = stations[-1][0]
    xs = [lerp(x_max, x_min, i / base_rows) for i in range(base_rows + 1)]
    if lod.suffix == "":
        xs.extend([1.02, 1.0, 0.38, 0.35, -0.36, -0.44, -0.92, -1.52])
    else:
        xs.extend([1.0, 0.38, 0.35, -0.36, -0.44, -1.52])
    xs = sorted(set(round(v, 6) for v in xs), reverse=True)
    row_params = [(x_max - x) / (x_max - x_min) for x in xs]

    rings: List[List[Vec3]] = []
    for x in xs:
        ring: List[Vec3] = []
        for c in range(columns):
            ang = (c / columns) * 2.0 * math.pi
            ring.append(fuselage_surface_point(stations, exp, x, ang))
        rings.append(ring)

    def is_window(x_mid: float, col_idx: int) -> bool:
        deg = (col_idx / columns) * 360.0
        from_top = min(deg, 360.0 - deg)
        # Single wraparound windshield from cowl deck (x = 1.00) up to wing root leading edge (x = 0.38),
        # sharing the exact 73.2 deg lower sill loop with the cabin side windows for a seamless edge.
        if 0.38 < x_mid < 1.00:
            return from_top < 73.2
        # Flush front cabin door side windows (-0.36 < x < 0.35) aligned with windshield lower sill
        if -0.36 < x_mid < 0.35:
            return 42.0 < from_top < 73.2
        # Flush rear cabin side windows (-1.52 < x < -0.44)
        if -1.52 < x_mid < -0.44:
            return 45.0 < from_top < 73.2
        return False

    mid_x = lambda r: (xs[r] + xs[r + 1]) * 0.5

    skin_obj = loft_rings_mesh_uv(
        name="fuselage_skin",
        rings_world_model=rings,
        material=mats["paint_airframe"],
        collection=col,
        row_params=row_params,
        closed_cols=True,
        keep=lambda r, c: not is_window(mid_x(r), c),
        cap_ends=True,
        fuselage_split_uv=True,
    )

    loft_rings_mesh_uv(
        name="fuselage_glass",
        rings_world_model=rings,
        material=mats["glass_canopy"],
        collection=col,
        closed_cols=True,
        keep=lambda r, c: is_window(mid_x(r), c),
        cap_ends=False,
    )

    if lod.include_lining:
        inset_rings = [[(p[0], p[1] * 0.985 + 0.004, p[2] * 0.975) for p in ring] for ring in rings]
        loft_rings_mesh_uv(
            name="fuselage_lining",
            rings_world_model=inset_rings,
            material=mats["cabin_lining"],
            collection=col,
            closed_cols=True,
            keep=lambda r, c: (-1.6 < mid_x(r) < 1.0) and not is_window(mid_x(r), c),
            flip=True,
            cap_ends=False,
        )

    # Flat-four cowling cheek cooling-air intakes & lower induction filter baffle (Note #6)
    def make_rounded_intake_scoop(
        name_prefix: str,
        cy_lip: float,
        cz_lip: float,
        hy_lip: float,
        hz_lip: float,
        x_lip: float,
        x_back: float,
    ) -> None:
        segs = 16
        scoop_rings: List[List[Vec3]] = []
        for x_s, scale_yz in ((x_lip, 0.74), (x_lip + 0.004, 1.00), (lerp(x_lip, x_back, 0.45), 1.06), (x_back, 0.86)):
            ring_pts: List[Vec3] = []
            for k in range(segs):
                a = (k / segs) * 2.0 * math.pi
                ca_s, sa_s = math.cos(a), math.sin(a)
                sy_s = (1.0 if ca_s >= 0.0 else -1.0) * (abs(ca_s) ** 0.55)
                sz_s = (1.0 if sa_s >= 0.0 else -1.0) * (abs(sa_s) ** 0.55)
                ring_pts.append((x_s, cy_lip + hy_lip * scale_yz * sy_s, cz_lip + hz_lip * scale_yz * sz_s))
            scoop_rings.append(ring_pts)
        loft_rings_mesh_uv(
            name=f"{name_prefix}_shroud",
            rings_world_model=scoop_rings,
            material=mats["paint_airframe"],
            collection=col,
            uv_rect=UV_ATLAS["fuselage_cap_nose"],
            closed_cols=True,
            cap_ends=False,
            smooth=True,
        )
        make_box_mesh(
            f"{name_prefix}_baffle",
            (0.028, hy_lip * 1.42, hz_lip * 1.42),
            (x_lip - 0.008, cy_lip, cz_lip),
            mats["cowl_baffle_dark"],
            col,
        )

    for side, tag in ((-1, "left"), (1, "right")):
        make_rounded_intake_scoop(
            f"cowl_intake_{tag}",
            cy_lip=0.032,
            cz_lip=side * 0.188,
            hy_lip=0.044,
            hz_lip=0.058,
            x_lip=2.148,
            x_back=1.900,
        )
        # Horizontal bare-metal cylinder diffuser bars visible inside each cheek intake
        for fin_idx, fin_y in enumerate((0.020, 0.044)):
            make_box_mesh(
                f"cowl_intake_fin_{tag}_{fin_idx}",
                (0.012, 0.006, 0.082),
                (2.152, fin_y, side * 0.188),
                mats["metal_bare"],
                col,
            )
    make_rounded_intake_scoop(
        "cowl_chin",
        cy_lip=-0.128,
        cz_lip=0.000,
        hy_lip=0.026,
        hz_lip=0.046,
        x_lip=2.142,
        x_back=1.920,
    )

    # Stainless exhaust pipe exiting at [1.32, -0.42, 0.14] under right-front cowling
    make_tube_between(
        name="exhaust_stack",
        p0_local=(1.40, -0.37, 0.14),
        p1_local=(1.24, -0.45, 0.14),
        r0=0.030,
        r1=0.030,
        segments=max(8, lod.strut_segs),
        material=mats["metal_bare"],
        collection=col,
    )

    return [skin_obj]


def build_wings(
    profile: Dict[str, Any],
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
    lod: LodConfig,
) -> List[bpy.types.Object]:
    w = profile["wing"]
    top_y = float(w["topY"])
    root_span = float(w["rootSpan"])
    break_span = float(w["breakSpan"])
    tip_span = float(w["tipSpan"])
    root_le = float(w["rootLeadingX"])
    root_chord = float(w["rootChord"])
    tip_chord = float(w["tipChord"])
    hinge_c = float(w["hingeChordFraction"])
    dihedral = float(w["dihedralRad"])
    af = w["airfoil"]
    root_tc = float(af["thickness"])  # 0.12 (NACA 2412)
    tip_tc = 0.092  # Taper thickness ratio to 9.2% at tip so outboard wing reads crisp & thin (Note #7)

    baked_objs: List[bpy.types.Object] = []

    def wing_chord(span: float) -> float:
        s = abs(span)
        if s <= break_span:
            return root_chord
        return lerp(root_chord, tip_chord, (s - break_span) / (tip_span - break_span))

    def wing_le(span: float) -> float:
        s = abs(span)
        if s <= break_span:
            return root_le
        return root_le - (root_chord - wing_chord(s)) * 0.25

    def wing_y(span: float) -> float:
        s = max(abs(span), root_span)
        return top_y + (s - root_span) * math.tan(dihedral)

    def wing_tc(span: float) -> float:
        s = abs(span)
        if s <= break_span:
            return root_tc
        t = clamp((s - break_span) / (tip_span - break_span), 0.0, 1.0)
        return lerp(root_tc, tip_tc, t)

    def make_wing_section(
        name: str,
        span_start: float,
        span_end: float,
        c_from: float,
        c_to: float,
        side: int,
        uv_rect: UVRect,
        steps: int,
        parent: Optional[bpy.types.Object] = None,
        origin_world: Vec3 = (0.0, 0.0, 0.0),
        cap_ends: bool = True,
    ) -> bpy.types.Object:
        rings: List[List[Vec3]] = []
        for i in range(steps + 1):
            sp = lerp(span_start, span_end, i / steps)
            ch = wing_chord(sp)
            le = wing_le(sp)
            up = wing_y(sp)
            tc = wing_tc(sp)
            outline = naca_4digit_outline(
                c_from, c_to, tc, float(af["camber"]), float(af["camberPos"]), points=lod.wing_pts
            )
            rings.append([(le - xc * ch, up + yc * ch, side * sp) for (xc, yc) in outline])
        obj = loft_rings_mesh_uv(
            name=name,
            rings_world_model=rings,
            material=mats["paint_airframe"],
            collection=col,
            uv_rect=uv_rect,
            parent=parent,
            origin_world_model=origin_world,
            closed_cols=True,
            flip=(side < 0),
            cap_ends=cap_ends,
        )
        baked_objs.append(obj)
        return obj

    # Cabin roof carry-through center wing section
    center_outline = naca_4digit_outline(
        0.0, 1.0, root_tc, float(af["camber"]), float(af["camberPos"]), points=max(8, lod.wing_pts - 4)
    )
    center_rings = [
        [(root_le - xc * root_chord, top_y + yc * root_chord, z_pos) for (xc, yc) in center_outline]
        for z_pos in (-root_span, 0.0, root_span)
    ]
    baked_objs.append(
        loft_rings_mesh_uv(
            name="wing_center_carrythrough",
            rings_world_model=center_rings,
            material=mats["paint_airframe"],
            collection=col,
            uv_rect=UV_ATLAS["wing_center_carrythrough"],
            closed_cols=True,
            flip=False,
            cap_ends=False,
        )
    )

    for side in (1, -1):
        tag = "right" if side > 0 else "left"
        left = side < 0
        make_wing_section(
            f"wing_main_{tag}",
            root_span,
            tip_span,
            0.0,
            hinge_c,
            side,
            UV_ATLAS[f"wing_main_{tag}"],
            steps=lod.wing_steps,
            cap_ends=False,
        )
        for idx, (s0, s1) in enumerate(w["fixedTrailingSpans"]):
            make_wing_section(
                f"wing_te_fixed_{tag}_{idx}",
                float(s0),
                float(s1),
                hinge_c,
                1.0,
                side,
                UV_ATLAS[f"wing_te_fixed_{tag}_{idx}"],
                steps=max(2, lod.wing_steps // 3),
                cap_ends=(idx < 2),
            )

        # Sculpted Hoerner wingtip fairing (5.50 -> 5.56 m) eliminating blunt thick tip wall (Note #7)
        tip_rings: List[List[Vec3]] = []
        base_le = wing_le(tip_span)
        base_y = wing_y(tip_span)
        for i in range(lod.tip_steps + 1):
            t = i / lod.tip_steps
            sp = tip_span + 0.055 * math.sin(t * math.pi * 0.5)
            ch = tip_chord * lerp(1.0, 0.46, t**1.35)
            le = base_le - (tip_chord - ch) * 0.62
            up = base_y + 0.022 * (t**1.6)
            tc = lerp(tip_tc, 0.022, t)
            outline = naca_4digit_outline(
                0.0, 1.0, tc, float(af["camber"]) * (1.0 - t), float(af["camberPos"]), points=max(6, lod.wing_pts // 2)
            )
            tip_rings.append([(le - xc * ch, up + yc * ch, side * sp) for (xc, yc) in outline])
        baked_objs.append(
            loft_rings_mesh_uv(
                name=f"wing_tip_{tag}",
                rings_world_model=tip_rings,
                material=mats["paint_airframe"],
                collection=col,
                uv_rect=UV_ATLAS[f"wing_tip_{tag}"],
                closed_cols=True,
                flip=left,
                cap_ends=True,
            )
        )

        def build_hinged_surface(joint_name: str, s0: float, s1: float) -> None:
            a: Vec3 = (wing_le(s0) - hinge_c * wing_chord(s0), wing_y(s0), side * s0)
            b: Vec3 = (wing_le(s1) - hinge_c * wing_chord(s1), wing_y(s1), side * s1)
            axis = sub3(a, b) if left else sub3(b, a)
            pivot = create_joint_pivot(
                name=joint_name,
                world_pos_model=a,
                axis_model=axis,
                collection=col,
                joint_kind="revolute",
            )
            make_wing_section(
                name=f"{joint_name}_mesh",
                span_start=s0,
                span_end=s1,
                c_from=hinge_c,
                c_to=1.0,
                side=side,
                uv_rect=UV_ATLAS[f"{joint_name}_mesh"],
                steps=max(3, lod.wing_steps // 2),
                parent=pivot,
                origin_world=a,
            )

        flap_s0, flap_s1 = float(w["flapSpan"][0]), float(w["flapSpan"][1])
        ail_s0, ail_s1 = float(w["aileronSpan"][0]), float(w["aileronSpan"][1])
        build_hinged_surface("flapLeft" if left else "flapRight", flap_s0, flap_s1)
        build_hinged_surface("aileronLeft" if left else "aileronRight", ail_s0, ail_s1)

        # Streamlined wing lift strut
        sr = w["strutRootModel"]
        strut_root: Vec3 = (float(sr[0]), float(sr[1]), side * float(sr[2]))
        tip_sp = float(w["strutTipSpan"])
        strut_tip: Vec3 = (0.18, wing_y(tip_sp) - float(w["strutTipDropY"]), side * tip_sp)
        baked_objs.append(
            make_tube_between(
                name=f"wing_strut_{tag}",
                p0_local=strut_root,
                p1_local=strut_tip,
                r0=0.040,
                r1=0.034,
                segments=lod.strut_segs,
                material=mats["paint_airframe"],
                collection=col,
                z_squash=0.42,
                uv_rect=UV_ATLAS[f"wing_strut_{tag}"],
            )
        )

        # Wingtip navigation lamp
        nav_pos: Vec3 = (
            wing_le(tip_span) - tip_chord * 0.34,
            wing_y(tip_span) + 0.018,
            side * (tip_span + 0.048),
        )
        make_uv_sphere(
            name=f"light_nav_{tag}",
            center_local=nav_pos,
            radii_model=(0.046, 0.028, 0.028),
            material=mats["emissive_nav_red"] if left else mats["emissive_nav_green"],
            collection=col,
            u_seg=max(8, lod.strut_segs),
            v_seg=6,
        )

    # Left-wing leading-edge landing lamp
    land_sp = float(profile["lightsModel"]["landingSpanLeft"])
    make_uv_sphere(
        name="light_landing_left",
        center_local=(wing_le(land_sp) + 0.005, top_y + 0.03, -land_sp),
        radii_model=(0.038, 0.050, 0.072),
        material=mats["emissive_white"],
        collection=col,
        u_seg=max(8, lod.strut_segs),
        v_seg=6,
    )
    return baked_objs


def build_empennage(
    profile: Dict[str, Any],
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
    lod: LodConfig,
) -> List[bpy.types.Object]:
    ht = profile["horizontalTail"]
    vt = profile["verticalTail"]
    baked_objs: List[bpy.types.Object] = []

    def make_hstab_piece(
        name: str,
        side: int,
        c_from: float,
        c_to: float,
        uv_rect: UVRect,
        origin_world: Vec3,
        parent: Optional[bpy.types.Object] = None,
    ) -> None:
        af = ht["airfoil"]
        outline = naca_4digit_outline(
            c_from, c_to, float(af["thickness"]), float(af["camber"]), float(af["camberPos"]), points=lod.tail_pts
        )
        rings: List[List[Vec3]] = []
        for i in range(lod.tail_steps + 1):
            t = i / lod.tail_steps
            sp = lerp(float(ht["spanRange"][0]), float(ht["spanRange"][1]), t)
            ch = lerp(float(ht["chordRange"][0]), float(ht["chordRange"][1]), t)
            le = lerp(float(ht["leadingXRange"][0]), float(ht["leadingXRange"][1]), t)
            rings.append([(le - xc * ch, float(ht["planeY"]) + yc * ch, side * sp) for (xc, yc) in outline])
        baked_objs.append(
            loft_rings_mesh_uv(
                name=name,
                rings_world_model=rings,
                material=mats["paint_airframe"],
                collection=col,
                uv_rect=uv_rect,
                parent=parent,
                origin_world_model=origin_world,
                closed_cols=True,
                flip=(side < 0),
                cap_ends=True,
            )
        )

    h_frac = float(ht["hingeChordFraction"])
    for side in (1, -1):
        tag = "right" if side > 0 else "left"
        make_hstab_piece(f"hstab_{tag}", side, 0.0, h_frac, UV_ATLAS[f"hstab_{tag}"], (0.0, 0.0, 0.0))

    elev_origin: Vec3 = (float(ht["hingeX"]), float(ht["planeY"]), 0.0)
    elevator_pivot = create_joint_pivot(
        name="elevator",
        world_pos_model=elev_origin,
        axis_model=(0.0, 0.0, 1.0),
        collection=col,
        joint_kind="revolute",
    )
    for side in (1, -1):
        tag = "right" if side > 0 else "left"
        make_hstab_piece(
            f"elevator_{tag}_mesh",
            side,
            h_frac,
            1.0,
            UV_ATLAS[f"elevator_{tag}_mesh"],
            elev_origin,
            parent=elevator_pivot,
        )

    tt_off = ht["trimTabLocalOffset"]
    trim_world: Vec3 = (
        elev_origin[0] + float(tt_off[0]),
        elev_origin[1] + float(tt_off[1]),
        elev_origin[2] + float(tt_off[2]),
    )
    trim_pivot = create_joint_pivot(
        name="trimTab",
        world_pos_model=trim_world,
        axis_model=(0.0, 0.0, 1.0),
        collection=col,
        parent=elevator_pivot,
        joint_kind="revolute",
    )
    tb = ht["trimTabBoxSize"]
    make_box_mesh(
        name="trimTab_mesh",
        size_model=(float(tb[0]), float(tb[1]), float(tb[2])),
        center_local_model=(-0.05, 0.0, 0.0),
        material=mats["paint_trim_navy"],
        collection=col,
        parent=trim_pivot,
    )

    def make_vfin_piece(
        name: str,
        c_from: float,
        c_to: float,
        uv_rect: UVRect,
        origin_world: Vec3,
        parent: Optional[bpy.types.Object] = None,
    ) -> None:
        af = vt["airfoil"]
        outline = naca_4digit_outline(
            c_from, c_to, float(af["thickness"]), float(af["camber"]), float(af["camberPos"]), points=lod.tail_pts
        )
        rings: List[List[Vec3]] = []
        for i in range(lod.tail_steps + 1):
            t = i / lod.tail_steps
            h = lerp(float(vt["heightRange"][0]), float(vt["heightRange"][1]), t)
            ch = lerp(float(vt["chordRange"][0]), float(vt["chordRange"][1]), t)
            le = lerp(float(vt["leadingXRange"][0]), float(vt["leadingXRange"][1]), t)
            rings.append([(le - xc * ch, h, yc * ch) for (xc, yc) in outline])
        baked_objs.append(
            loft_rings_mesh_uv(
                name=name,
                rings_world_model=rings,
                material=mats["paint_airframe"],
                collection=col,
                uv_rect=uv_rect,
                parent=parent,
                origin_world_model=origin_world,
                closed_cols=True,
                flip=False,
                cap_ends=True,
            )
        )

    v_frac = float(vt["hingeChordFraction"])
    make_vfin_piece("vfin_fixed", 0.0, v_frac, UV_ATLAS["vfin_fixed"], (0.0, 0.0, 0.0))

    low = tuple(float(c) for c in vt["hingeLowModel"])
    high = tuple(float(c) for c in vt["hingeHighModel"])
    rudder_origin: Vec3 = (low[0], low[1], low[2])
    rudder_axis: Vec3 = (high[0] - low[0], high[1] - low[1], high[2] - low[2])
    rudder_pivot = create_joint_pivot(
        name="rudder",
        world_pos_model=rudder_origin,
        axis_model=rudder_axis,
        collection=col,
        joint_kind="revolute",
    )
    make_vfin_piece("rudder_mesh", v_frac, 1.0, UV_ATLAS["rudder_mesh"], rudder_origin, parent=rudder_pivot)

    beacon_pos = tuple(float(c) for c in profile["lightsModel"]["beacon"])
    strobe_pos = tuple(float(c) for c in profile["lightsModel"]["tailStrobe"])
    make_uv_sphere(
        name="light_beacon",
        center_local=(beacon_pos[0], beacon_pos[1], beacon_pos[2]),
        radii_model=(0.055, 0.044, 0.038),
        material=mats["emissive_nav_red"],
        collection=col,
        u_seg=max(8, lod.strut_segs),
        v_seg=6,
    )
    make_uv_sphere(
        name="light_strobe_tail",
        center_local=(strobe_pos[0], strobe_pos[1], strobe_pos[2]),
        radii_model=(0.030, 0.030, 0.030),
        material=mats["emissive_white"],
        collection=col,
        u_seg=max(8, lod.strut_segs),
        v_seg=6,
    )
    return baked_objs


def _build_wheel_meshes(
    wheel_pivot: bpy.types.Object,
    tag: str,
    radius: float,
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
    lod: LodConfig,
) -> None:
    """Build lathe tire + hub centered on wheel_pivot with exact -radius bottom vertex."""
    assert lod.tire_segs % 4 == 0
    full_profile = [
        (0.32, -0.40),
        (0.76, -0.44),
        (0.95, -0.28),
        (1.00, 0.00),
        (0.95, 0.28),
        (0.76, 0.44),
        (0.32, 0.40),
    ]
    profile = full_profile if lod.tire_rings >= 7 else [full_profile[0], full_profile[2], full_profile[3], full_profile[4], full_profile[6]]
    rings: List[List[Vec3]] = []
    for r_frac, z_frac in profile:
        rr = r_frac * radius
        zz = z_frac * radius * 0.48
        ring: List[Vec3] = []
        for k in range(lod.tire_segs):
            ang = (k / lod.tire_segs) * 2.0 * math.pi
            ring.append((rr * math.cos(ang), rr * math.sin(ang), zz))
        rings.append(ring)

    loft_rings_mesh_uv(
        name=f"{tag}_tire",
        rings_world_model=rings,
        material=mats["rubber_tire"],
        collection=col,
        parent=wheel_pivot,
        closed_cols=True,
        flip=True,
        cap_ends=True,
    )
    make_tube_between(
        name=f"{tag}_hub",
        p0_local=(0.0, 0.0, -radius * 0.21),
        p1_local=(0.0, 0.0, radius * 0.21),
        r0=radius * 0.34,
        r1=radius * 0.34,
        segments=max(8, lod.tire_segs // 2),
        material=mats["metal_bare"],
        collection=col,
        parent=wheel_pivot,
    )


def build_landing_gear(
    physics: Dict[str, Any],
    profile: Dict[str, Any],
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
    lod: LodConfig,
) -> List[bpy.types.Object]:
    leaf_cfg = profile["mainGearLeafRoot"]
    root_y = float(leaf_cfg["rootY"])
    root_abs_z = float(leaf_cfg["rootAbsZ"])
    baked_objs: List[bpy.types.Object] = []

    for gear in physics["gear"]:
        pos_model = body_to_model(gear["position"])
        radius = float(gear["radius"])
        is_nose = bool(gear["steering"])

        if is_nose:
            nose_pos: Vec3 = (pos_model[0], pos_model[1], 0.0)
            oleo = create_joint_pivot(
                name="noseOleo",
                world_pos_model=nose_pos,
                axis_model=(0.0, 1.0, 0.0),
                collection=col,
                joint_kind="prismatic",
            )
            oleo["vfs_travel_m"] = float(gear["maxTravel"])

            steer = create_joint_pivot(
                name="noseSteer",
                world_pos_model=nose_pos,
                axis_model=(0.0, 1.0, 0.0),
                collection=col,
                parent=oleo,
                joint_kind="revolute",
            )

            top_local_y = -0.39 - nose_pos[1]
            # Rake nose gear strut forward from lower firewall mount (x_local = -0.34 m) down to wheel fork
            make_tube_between(
                name="nose_strut_tube",
                p0_local=(-0.020, 0.04, 0.0),
                p1_local=(-0.340, top_local_y + 0.04, 0.0),
                r0=0.025,
                r1=0.032,
                segments=max(8, lod.strut_segs),
                material=mats["metal_bare"],
                collection=col,
                parent=steer,
            )
            baked_objs.append(
                make_wheel_pant(
                    name="nose_wheel_fairing",
                    center_local=(-0.030, radius * 0.36, 0.0),
                    radius=radius,
                    material=mats["paint_airframe"],
                    collection=col,
                    uv_rect=UV_ATLAS["nose_wheel_fairing"],
                    parent=steer,
                    u_seg=lod.fairing_u,
                    v_seg=lod.fairing_v,
                )
            )

            wheel_nose = create_joint_pivot(
                name="wheelNose",
                world_pos_model=nose_pos,
                axis_model=(0.0, 0.0, 1.0),
                collection=col,
                parent=steer,
                joint_kind="revolute",
            )
            _build_wheel_meshes(wheel_nose, "wheelNose", radius, mats, col, lod)
        else:
            side = 1 if pos_model[2] >= 0.0 else -1
            gear_name = "gearRight" if side > 0 else "gearLeft"
            wheel_name = "wheelRight" if side > 0 else "wheelLeft"

            leaf_origin: Vec3 = (pos_model[0], root_y, side * root_abs_z)
            leaf_pivot = create_joint_pivot(
                name=gear_name,
                world_pos_model=leaf_origin,
                axis_model=(1.0, 0.0, 0.0),
                collection=col,
                joint_kind="revolute",
            )

            local_wheel = sub3(pos_model, leaf_origin)
            baked_objs.append(
                make_tube_between(
                    name=f"{gear_name}_spring_strut",
                    p0_local=(0.0, 0.0, 0.0),
                    p1_local=(0.0, local_wheel[1] + 0.06, local_wheel[2]),
                    r0=0.044,
                    r1=0.032,
                    segments=max(8, lod.strut_segs - 2),
                    material=mats["paint_airframe"],
                    collection=col,
                    parent=leaf_pivot,
                    z_squash=0.35,
                    uv_rect=UV_ATLAS[f"{gear_name}_spring_strut"],
                )
            )
            baked_objs.append(
                make_wheel_pant(
                    name=f"{gear_name}_wheel_fairing",
                    center_local=(-0.035, local_wheel[1] + radius * 0.36, local_wheel[2]),
                    radius=radius,
                    material=mats["paint_airframe"],
                    collection=col,
                    uv_rect=UV_ATLAS[f"{gear_name}_wheel_fairing"],
                    parent=leaf_pivot,
                    u_seg=lod.fairing_u,
                    v_seg=lod.fairing_v,
                )
            )

            wheel_pivot = create_joint_pivot(
                name=wheel_name,
                world_pos_model=pos_model,
                axis_model=(0.0, 0.0, 1.0),
                collection=col,
                parent=leaf_pivot,
                joint_kind="revolute",
            )
            _build_wheel_meshes(wheel_pivot, wheel_name, radius, mats, col, lod)

    return baked_objs


def build_propeller(
    physics: Dict[str, Any],
    profile: Dict[str, Any],
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
    lod: LodConfig,
) -> List[bpy.types.Object]:
    hub_pos = tuple(float(c) for c in profile["propeller"]["hubModel"])
    hub_world: Vec3 = (hub_pos[0], hub_pos[1], hub_pos[2])

    prop_pivot = create_joint_pivot(
        name="propeller",
        world_pos_model=hub_world,
        axis_model=(1.0, 0.0, 0.0),
        collection=col,
        joint_kind="revolute",
    )

    spinner_stations = [
        (0.265, 0.004),
        (0.230, 0.052),
        (0.150, 0.112),
        (0.065, 0.148),
        (-0.030, 0.165),
    ]
    spinner_rings: List[List[Vec3]] = []
    for x_off, rad in spinner_stations:
        ring: List[Vec3] = []
        for k in range(lod.spinner_segs):
            ang = (k / lod.spinner_segs) * 2.0 * math.pi
            ring.append((x_off, rad * math.cos(ang), rad * math.sin(ang)))
        spinner_rings.append(ring)

    spinner_obj = loft_rings_mesh_uv(
        name="propeller_spinner",
        rings_world_model=spinner_rings,
        material=mats["paint_airframe"],
        collection=col,
        uv_rect=UV_ATLAS["propeller_spinner"],
        parent=prop_pivot,
        closed_cols=True,
        flip=False,
        cap_ends=True,
    )

    tip_r = float(physics["propDiameterM"]) * 0.5
    outline = naca_4digit_outline(0.0, 1.0, 0.11, 0.03, 0.40, points=lod.blade_pts)
    deg = math.pi / 180.0
    for sign in (1, -1):
        tag = "upper" if sign > 0 else "lower"
        blade_rings: List[List[Vec3]] = []
        for i in range(lod.blade_rings):
            t = i / max(1, lod.blade_rings - 1)
            r = lerp(0.10, tip_r, t)
            chord_shape = math.sin((min(1.0, t * 1.25) * math.pi) / 1.3)
            tip_taper = (1.0 - (t - 0.92) * 5.0) if t > 0.92 else 1.0
            chord = lerp(0.10, 0.155, chord_shape) * tip_taper
            twist = lerp(38.0, 13.0, t) * deg * sign
            ct, st = math.cos(twist), math.sin(twist)
            ring = []
            for xc, yc in outline:
                px = (xc - 0.40) * chord
                py = yc * chord
                ring.append((py * ct - px * st, sign * r, px * ct * sign + py * st))
            blade_rings.append(ring)

        loft_rings_mesh_uv(
            name=f"propeller_blade_{tag}",
            rings_world_model=blade_rings,
            material=mats["prop_blade"],
            collection=col,
            parent=prop_pivot,
            closed_cols=True,
            flip=(sign < 0),
            cap_ends=True,
        )

    return [spinner_obj]


def build_cabin_blockout(
    profile: Dict[str, Any],
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
    lod: LodConfig,
) -> None:
    make_box_mesh("cabin_floor", (1.38, 0.035, 0.72), (0.20, -0.30, 0.0), mats["cabin_dark"], col)
    make_box_mesh("cabin_panel", (0.05, 0.30, 0.78), (0.80, 0.14, 0.0), mats["cabin_dark"], col)
    make_box_mesh("cabin_glareshield", (0.22, 0.026, 0.76), (0.72, 0.30, 0.0), mats["cabin_dark"], col)

    if lod.include_cabin_seats:
        for tag, z_seat in (("left", -0.24), ("right", 0.24)):
            make_box_mesh(f"seat_front_{tag}_cushion", (0.44, 0.08, 0.38), (-0.12, -0.06, z_seat), mats["cabin_seat"], col)
            make_box_mesh(f"seat_front_{tag}_back", (0.08, 0.56, 0.38), (-0.33, 0.26, z_seat), mats["cabin_seat"], col)
        make_box_mesh("seat_rear_cushion", (0.42, 0.08, 0.76), (-0.92, -0.06, 0.0), mats["cabin_seat"], col)
        make_box_mesh("seat_rear_back", (0.08, 0.50, 0.72), (-1.12, 0.22, 0.0), mats["cabin_seat"], col)

    yp = tuple(float(c) for c in profile["cabin"]["yokePivotModel"])
    yoke_world: Vec3 = (yp[0], yp[1], yp[2])
    yoke_pivot = create_joint_pivot(
        name="yoke",
        world_pos_model=yoke_world,
        axis_model=(1.0, 0.0, 0.0),
        collection=col,
        joint_kind="compound",
    )
    make_box_mesh("yoke_hub", (0.03, 0.05, 0.21), (0.0, -0.02, 0.0), mats["cabin_dark"], col, parent=yoke_pivot)
    if lod.include_cabin_seats:
        make_tube_between(
            name="yoke_column_tube",
            p0_local=yoke_world,
            p1_local=(0.97, yoke_world[1], yoke_world[2]),
            r0=0.013,
            r1=0.013,
            segments=8,
            material=mats["metal_bare"],
            collection=col,
        )
        for sign, htag in ((-1, "left"), (1, "right")):
            make_tube_between(
                name=f"yoke_horn_{htag}",
                p0_local=(0.0, -0.02, sign * 0.10),
                p1_local=(-0.02, 0.09, sign * 0.11),
                r0=0.014,
                r1=0.013,
                segments=8,
                material=mats["cabin_dark"],
                collection=col,
                parent=yoke_pivot,
            )


def build_highpoly_panel_and_rivet_source(
    profile: Dict[str, Any],
    col: bpy.types.Collection,
) -> bpy.types.Object:
    """Build genuine 3D high-poly fuselage + wing + empennage skin with recessed panel grooves & 3D dome rivets."""
    stations = refined_fuselage_stations(profile["fuselageStations"])
    exp = float(profile["superellipseExponent"])
    hp_mat = make_pbr_material("_hp_bake_mat", "#CCCCCC", roughness=0.5)

    # 1. Dense high-poly fuselage with 1.8 mm recessed 3D panel-line grooves
    hp_cols = 144
    x_max, x_min = stations[0][0], stations[-1][0]
    seam_xs = [1.02, 0.42, -0.36, -0.95, -1.45, -1.60, -2.45, -3.30, -4.15]
    hp_xs = [lerp(x_max, x_min, i / 200) for i in range(201)]
    for sx in seam_xs:
        hp_xs.extend([sx + 0.008, sx + 0.003, sx, sx - 0.003, sx - 0.008])
    hp_xs = sorted(set(round(v, 5) for v in hp_xs), reverse=True)

    def fus_groove_depth(x: float, y: float, z: float) -> float:
        depth = 0.0
        # Circumferential bulkhead & firewall panel seams
        for sx in (1.02, -1.60, -2.45, -3.30, -4.15):
            d = abs(x - sx)
            if d < 0.006:
                depth = max(depth, 0.0018 * (1.0 - d / 0.006))
        # Upper/lower cowling split line at y = +0.02 m (x = 1.02 .. 2.14 m)
        if 1.02 <= x <= 2.14:
            dy = abs(y - 0.020)
            if dy < 0.006:
                depth = max(depth, 0.0020 * (1.0 - dy / 0.006))
        # Left & right cabin door perimeter seams (x in [-0.36, +0.42], y in [-0.28, +0.34])
        if abs(z) > 0.25 and -0.37 <= x <= 0.43 and -0.29 <= y <= 0.35:
            dx_door = min(abs(x - 0.42), abs(x - (-0.36)))
            dy_door = abs(y - (-0.28))
            d_min = min(dx_door, dy_door)
            if d_min < 0.0065:
                depth = max(depth, 0.0022 * (1.0 - d_min / 0.0065))
        # Left-flank baggage door seam (z < -0.20, x in [-1.45, -0.95], y in [-0.22, +0.18])
        if z < -0.20 and -1.46 <= x <= -0.94 and -0.23 <= y <= 0.19:
            d_bag = min(abs(x + 1.45), abs(x + 0.95), abs(y + 0.22), abs(y - 0.18))
            if d_bag < 0.006:
                depth = max(depth, 0.0020 * (1.0 - d_bag / 0.006))
        return depth

    fus_rings: List[List[Vec3]] = []
    for x in hp_xs:
        ring: List[Vec3] = []
        for c in range(hp_cols):
            ang = (c / hp_cols) * 2.0 * math.pi
            px, py, pz = fuselage_surface_point(stations, exp, x, ang)
            g = fus_groove_depth(px, py, pz)
            if g > 0.0:
                # Inset radially toward cross-section centerline
                top, bot, _ = fuselage_station_interp(stations, x)
                cy = 0.5 * (top + bot)
                vy, vz = py - cy, pz
                vn = max(1e-6, math.hypot(vy, vz))
                py -= g * (vy / vn)
                pz -= g * (vz / vn)
            ring.append((px, py, pz))
        fus_rings.append(ring)

    hp_objs: List[bpy.types.Object] = [
        loft_rings_mesh_uv("_hp_fuselage", fus_rings, hp_mat, col, closed_cols=True, cap_ends=True)
    ]

    # 2. Dense high-poly main wings with 3D leading-edge D-box spar seam + rib seams
    w = profile["wing"]
    top_y = float(w["topY"])
    root_span, break_span, tip_span = float(w["rootSpan"]), float(w["breakSpan"]), float(w["tipSpan"])
    root_le, root_chord, tip_chord = float(w["rootLeadingX"]), float(w["rootChord"]), float(w["tipChord"])
    hinge_c, dihedral = float(w["hingeChordFraction"]), float(w["dihedralRad"])
    af = w["airfoil"]
    root_tc, tip_tc = float(af["thickness"]), 0.092

    def w_chord(s: float) -> float:
        return root_chord if s <= break_span else lerp(root_chord, tip_chord, (s - break_span) / (tip_span - break_span))

    def w_le(s: float) -> float:
        return root_le if s <= break_span else root_le - (root_chord - w_chord(s)) * 0.25

    def w_y(s: float) -> float:
        return top_y + (max(s, root_span) - root_span) * math.tan(dihedral)

    def w_tc(s: float) -> float:
        return root_tc if s <= break_span else lerp(root_tc, tip_tc, (s - break_span) / (tip_span - break_span))

    rib_spans = [0.95, 1.50, 2.10, 2.75, 3.35, 3.95, 4.55, 5.10]
    span_samples = [lerp(root_span, tip_span, i / 70) for i in range(71)]
    for rs in rib_spans:
        span_samples.extend([rs - 0.007, rs - 0.0025, rs, rs + 0.0025, rs + 0.007])
    span_samples = sorted(set(round(v, 5) for v in span_samples))

    for side in (1, -1):
        w_rings: List[List[Vec3]] = []
        for sp in span_samples:
            ch, le, up, tc = w_chord(sp), w_le(sp), w_y(sp), w_tc(sp)
            rib_g = 0.0
            for rs in rib_spans:
                d = abs(sp - rs)
                if d < 0.0055:
                    rib_g = max(rib_g, 0.0015 * (1.0 - d / 0.0055))
            outline = naca_4digit_outline(0.0, hinge_c, tc, float(af["camber"]), float(af["camberPos"]), points=44)
            ring: List[Vec3] = []
            for xc, yc in outline:
                spar_g = 0.0
                for sc in (0.22, 0.56):
                    dc = abs(xc - sc) * ch
                    if dc < 0.0055:
                        spar_g = max(spar_g, 0.0016 * (1.0 - dc / 0.0055))
                g = max(rib_g, spar_g)
                yc_adj = yc - (g / ch) * (1.0 if yc >= 0.0 else -1.0)
                ring.append((le - xc * ch, up + yc_adj * ch, side * sp))
            w_rings.append(ring)
        hp_objs.append(
            loft_rings_mesh_uv(
                f"_hp_wing_{'r' if side > 0 else 'l'}",
                w_rings,
                hp_mat,
                col,
                closed_cols=True,
                flip=(side < 0),
                cap_ends=False,
            )
        )

    # 3. Real 3D hexagonal domed rivets along fuselage bulkheads/stringers and wing ribs/spars
    rivet_verts: List[Vec3] = []
    rivet_faces: List[Tuple[int, int, int]] = []
    rivet_r = 0.0032  # Crisp 6.4 mm bevel footprint for clean 2048px bake sampling
    rivet_h = 0.0011

    def add_rivet(pos: Vec3, normal: Vec3) -> None:
        n = normalize3(normal)
        ref: Vec3 = (1.0, 0.0, 0.0) if abs(n[0]) < 0.85 else (0.0, 1.0, 0.0)
        u = normalize3((n[1] * ref[2] - n[2] * ref[1], n[2] * ref[0] - n[0] * ref[2], n[0] * ref[1] - n[1] * ref[0]))
        w_vec = normalize3((n[1] * u[2] - n[2] * u[1], n[2] * u[0] - n[0] * u[2], n[0] * u[1] - n[1] * u[0]))
        base_idx = len(rivet_verts)
        # Apex dome vertex
        rivet_verts.append((pos[0] + n[0] * rivet_h, pos[1] + n[1] * rivet_h, pos[2] + n[2] * rivet_h))
        segs = 6
        for k in range(segs):
            ang = (k / segs) * 2.0 * math.pi
            ca, sa = math.cos(ang), math.sin(ang)
            rivet_verts.append(
                (
                    pos[0] - n[0] * 0.0004 + rivet_r * (ca * u[0] + sa * w_vec[0]),
                    pos[1] - n[1] * 0.0004 + rivet_r * (ca * u[1] + sa * w_vec[1]),
                    pos[2] - n[2] * 0.0004 + rivet_r * (ca * u[2] + sa * w_vec[2]),
                )
            )
        for k in range(segs):
            rivet_faces.append((base_idx, base_idx + 1 + k, base_idx + 1 + ((k + 1) % segs)))

    # Fuselage bulkhead & cowling Camloc rivet rings
    for rx in (2.10, 1.04, 1.00, 0.44, -0.38, -0.90, -1.58, -1.62, -2.43, -2.47, -3.28, -3.32, -4.13, -4.17):
        top, bot, _ = fuselage_station_interp(stations, rx)
        cy = 0.5 * (top + bot)
        for k in range(44):
            ang = (k / 44) * 2.0 * math.pi
            deg = (k / 44) * 360.0
            from_top = min(deg, 360.0 - deg)
            if -1.55 < rx < 1.0 and from_top < 83.0:
                continue
            px, py, pz = fuselage_surface_point(stations, exp, rx, ang)
            add_rivet((px, py, pz), (0.0, py - cy, pz))

    # Longitudinal tailcone stringer rivet lines & cowl split Camloc fasteners
    for ang_deg in (32.0, 58.0, 88.0, 118.0, 148.0, 212.0, 242.0, 272.0, 302.0, 328.0):
        ang = math.radians(ang_deg)
        for i in range(42):
            rx = lerp(-0.92, -4.75, i / 41)
            top, bot, _ = fuselage_station_interp(stations, rx)
            px, py, pz = fuselage_surface_point(stations, exp, rx, ang)
            add_rivet((px, py, pz), (0.0, py - 0.5 * (top + bot), pz))

    for side in (-1, 1):
        ang = math.radians(86.0 if side > 0 else 274.0)
        for i in range(18):
            rx = lerp(1.06, 2.08, i / 17)
            top, bot, _ = fuselage_station_interp(stations, rx)
            px, py, pz = fuselage_surface_point(stations, exp, rx, ang)
            add_rivet((px, py, pz), (0.0, py - 0.5 * (top + bot), pz))

    # Wing spar & rib rivet lines (upper and lower skins)
    for side in (-1, 1):
        for rs in rib_spans:
            ch, le, up, tc = w_chord(rs), w_le(rs), w_y(rs), w_tc(rs)
            outline = naca_4digit_outline(0.06, hinge_c - 0.03, tc, float(af["camber"]), float(af["camberPos"]), points=14)
            for xc, yc in outline:
                ny = 1.0 if yc >= 0.0 else -1.0
                add_rivet((le - xc * ch, up + yc * ch, side * rs), (0.0, ny, 0.0))
        for sc in (0.20, 0.24, 0.54, 0.58):
            for i in range(46):
                sp = lerp(root_span + 0.06, tip_span - 0.08, i / 45)
                ch, le, up, tc = w_chord(sp), w_le(sp), w_y(sp), w_tc(sp)
                t_half = (
                    5.0
                    * tc
                    * (0.2969 * math.sqrt(sc) - 0.1260 * sc - 0.3516 * sc**2 + 0.2843 * sc**3 - 0.1036 * sc**4)
                )
                cam = (float(af["camber"]) / (0.4**2)) * (0.8 * sc - sc**2) if sc < 0.4 else (
                    (float(af["camber"]) / (0.6**2)) * (0.2 + 0.8 * sc - sc**2)
                )
                add_rivet((le - sc * ch, up + (cam + t_half) * ch, side * sp), (0.0, 1.0, 0.0))
                add_rivet((le - sc * ch, up + (cam - t_half) * ch, side * sp), (0.0, -1.0, 0.0))

    rivet_obj = create_mesh_object("_hp_rivets", rivet_verts, rivet_faces, hp_mat, col, smooth=False)
    hp_objs.append(rivet_obj)

    # Join all high-poly detail pieces into one temporary bake source object
    bpy.ops.object.select_all(action="DESELECT")
    for o in hp_objs:
        o.select_set(True)
    bpy.context.view_layer.objects.active = hp_objs[0]
    bpy.ops.object.join()
    joined = bpy.context.view_layer.objects.active
    joined.name = "_BakeSource_High"
    return joined


def bake_cycles_normal_and_ao(
    profile: Dict[str, Any],
    low_skin_objs: Sequence[bpy.types.Object],
    tex_dir: Path,
    res: int = 2048,
) -> Tuple[np.ndarray, Path, Path]:
    """Run Cycles selected-to-active high-poly NORMAL bake + full-airframe AO bake into 2048x2048 PNGs."""
    tex_dir.mkdir(parents=True, exist_ok=True)
    scene = bpy.context.scene
    prev_engine = scene.render.engine

    bake_col = ensure_collection("_BakeTemp")
    bpy.context.view_layer.update()

    # Duplicate low-poly UV-mapped airframe objects into a single joined bake target with world transforms applied
    bpy.ops.object.select_all(action="DESELECT")
    dup_objs: List[bpy.types.Object] = []
    for src in low_skin_objs:
        dup = src.copy()
        dup.data = src.data.copy()
        dup.matrix_world = src.matrix_world.copy()
        dup.parent = None
        dup.data.materials.clear()
        bake_col.objects.link(dup)
        dup.select_set(True)
        dup_objs.append(dup)

    bpy.context.view_layer.objects.active = dup_objs[0]
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    bpy.ops.object.join()
    low_joined = bpy.context.view_layer.objects.active
    low_joined.name = "_BakeTarget_Low"

    bake_mat = bpy.data.materials.new("_BakeTargetMat")
    bake_mat.use_nodes = True
    b_nt = bake_mat.node_tree
    tex_node = b_nt.nodes.new("ShaderNodeTexImage")
    for n in b_nt.nodes:
        n.select = False
    tex_node.select = True
    b_nt.nodes.active = tex_node
    low_joined.data.materials.clear()
    low_joined.data.materials.append(bake_mat)

    # Build high-poly 3D panel grooves + 3D dome rivets
    hp_source = build_highpoly_panel_and_rivet_source(profile, bake_col)

    # Configure deterministic CPU Cycles baking
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"

    # Hide original low_skin_objs during baking so they do not intersect rays
    for src in low_skin_objs:
        src.hide_render = True

    # --- 1. Selected-to-Active Tangent-Space NORMAL Bake (BC5-ready) ---
    img_norm = bpy.data.images.new("exterior_normal_bake", width=res, height=res, alpha=False, is_data=True)
    img_norm.colorspace_settings.name = "Non-Color"
    norm_init = np.empty((res * res, 4), dtype=np.float32)
    norm_init[:, 0] = 0.5
    norm_init[:, 1] = 0.5
    norm_init[:, 2] = 1.0
    norm_init[:, 3] = 1.0
    img_norm.pixels.foreach_set(norm_init.ravel())
    tex_node.image = img_norm

    scene.cycles.samples = 1
    hp_source.hide_render = False
    bpy.ops.object.select_all(action="DESELECT")
    hp_source.select_set(True)
    low_joined.select_set(True)
    bpy.context.view_layer.objects.active = low_joined

    bpy.ops.object.bake(
        type="NORMAL",
        normal_space="TANGENT",
        normal_r="POS_X",
        normal_g="POS_Y",
        normal_b="POS_Z",
        use_selected_to_active=True,
        cage_extrusion=0.016,
        max_ray_distance=0.032,
        margin=8,
        use_clear=False,
    )

    normal_path = tex_dir / "exterior_normal.png"
    img_norm.filepath_raw = str(normal_path)
    img_norm.file_format = "PNG"
    img_norm.save()

    # Remove high-poly source immediately before AO bake so it does not self-occlude low-poly airframe
    hp_mesh = hp_source.data
    bpy.data.objects.remove(hp_source, do_unlink=True)
    bpy.data.meshes.remove(hp_mesh)

    # --- 2. Full-Airframe Cycles Ambient Occlusion Bake (BC7/BC4-ready) ---
    img_ao = bpy.data.images.new("exterior_ao_bake", width=res, height=res, alpha=False, is_data=True)
    img_ao.colorspace_settings.name = "Non-Color"
    ao_init = np.ones((res * res, 4), dtype=np.float32)
    img_ao.pixels.foreach_set(ao_init.ravel())
    tex_node.image = img_ao

    scene.cycles.samples = 20
    if hasattr(scene.world, "light_settings") and hasattr(scene.world.light_settings, "distance"):
        scene.world.light_settings.distance = 1.8

    bpy.ops.object.select_all(action="DESELECT")
    low_joined.select_set(True)
    bpy.context.view_layer.objects.active = low_joined

    bpy.ops.object.bake(
        type="AO",
        use_selected_to_active=False,
        margin=8,
        use_clear=False,
    )

    ao_path = tex_dir / "exterior_ao.png"
    img_ao.filepath_raw = str(ao_path)
    img_ao.file_format = "PNG"
    img_ao.save()

    ao_buf = np.empty(res * res * 4, dtype=np.float32)
    img_ao.pixels.foreach_get(ao_buf)
    ao_gray = ao_buf.reshape((res, res, 4))[:, :, 0].copy()

    # Restore visibility and purge temporary bake datablocks
    for src in low_skin_objs:
        src.hide_render = False
    low_mesh = low_joined.data
    bpy.data.objects.remove(low_joined, do_unlink=True)
    bpy.data.meshes.remove(low_mesh)
    bpy.data.materials.remove(bake_mat)
    bpy.data.images.remove(img_norm)
    bpy.data.images.remove(img_ao)
    bpy.data.collections.remove(bake_col)
    scene.render.engine = prev_engine

    return ao_gray, normal_path, ao_path


def _draw_stroke_text_mask(
    x_grid: np.ndarray,
    y_grid: np.ndarray,
    text: str,
    x_left: float,
    x_right: float,
    y_bot: float,
    y_top: float,
    stroke_half_w: float,
) -> np.ndarray:
    """Evaluate signed-distance anti-aliased stroke mask in 3D `(x, y)` coordinates for tail registration."""
    n = len(text)
    mask = np.zeros_like(x_grid, dtype=np.float32)
    cell_dx = (x_right - x_left) / n
    pad_x = cell_dx * 0.14
    for idx, ch in enumerate(text):
        strokes = GLYPH_STROKES.get(ch, [])
        cx0 = x_left + idx * cell_dx + pad_x
        cx1 = x_left + (idx + 1) * cell_dx - pad_x
        for gx0, gy0, gx1, gy1 in strokes:
            sx0 = lerp(cx0, cx1, gx0)
            sx1 = lerp(cx0, cx1, gx1)
            sy0 = lerp(y_bot, y_top, gy0)
            sy1 = lerp(y_bot, y_top, gy1)
            vx, vy = sx1 - sx0, sy1 - sy0
            denom = max(1e-9, vx * vx + vy * vy)
            t = np.clip(((x_grid - sx0) * vx + (y_grid - sy0) * vy) / denom, 0.0, 1.0)
            px = sx0 + t * vx
            py = sy0 + t * vy
            dist = np.hypot(x_grid - px, y_grid - py)
            mask = np.maximum(mask, np.clip((stroke_half_w - dist) / 0.0035, 0.0, 1.0))
    return mask


def _save_numpy_png(filepath: Path, rgba: np.ndarray, non_color: bool) -> None:
    h, w, _ = rgba.shape
    img = bpy.data.images.new("_tmp_export_png", width=w, height=h, alpha=True, is_data=non_color)
    img.colorspace_settings.name = "Non-Color" if non_color else "sRGB"
    img.pixels.foreach_set(rgba.astype(np.float32).ravel())
    img.filepath_raw = str(filepath)
    img.file_format = "PNG"
    img.save()
    bpy.data.images.remove(img)


def generate_surfacing_and_livery_pngs(
    profile: Dict[str, Any],
    ao_gray: np.ndarray,
    tex_dir: Path,
    res: int = 2048,
) -> Dict[str, Path]:
    """Generate BC7-ready base paint, roughness+wear mask, and separate straight-line livery layer PNGs."""
    stations = refined_fuselage_stations(profile["fuselageStations"])
    exp = float(profile["superellipseExponent"])
    x_max, x_min = stations[0][0], stations[-1][0]

    # Normalized UV coordinate grids (row 0 = v near 0 bottom, row res-1 = v near 1 top in Blender Image pixels)
    u_1d = (np.arange(res, dtype=np.float32) + 0.5) / res
    v_1d = (np.arange(res, dtype=np.float32) + 0.5) / res

    # Base paint sRGB (#F2F0EA warm aviation white)
    base_rgb = np.empty((res, res, 3), dtype=np.float32)
    base_rgb[:, :, 0] = 0.949
    base_rgb[:, :, 1] = 0.941
    base_rgb[:, :, 2] = 0.918

    roughness = np.full((res, res), 0.32, dtype=np.float32)
    metallic = np.zeros((res, res), dtype=np.float32)
    soot_mask = np.zeros((res, res), dtype=np.float32)
    scuff_mask = np.zeros((res, res), dtype=np.float32)
    oil_mask = np.zeros((res, res), dtype=np.float32)

    # Separate straight-alpha livery RGBA layer (alpha = 0 outside stripes & registration)
    livery_rgba = np.zeros((res, res, 4), dtype=np.float32)
    navy_srgb = np.array([0.106, 0.208, 0.337], dtype=np.float32)
    rust_srgb = np.array([0.784, 0.306, 0.169], dtype=np.float32)

    # --- A. Evaluate exact 3D fuselage coordinates per texel on left & right fuselage UV islands ---
    for flank_key, is_left in (("fuselage_left", True), ("fuselage_right", False)):
        u0, v0, u1, v1 = UV_ATLAS[flank_key]
        ix0, ix1 = max(0, int(u0 * res)), min(res, int(math.ceil(u1 * res)))
        iy0, iy1 = max(0, int(v0 * res)), min(res, int(math.ceil(v1 * res)))

        rf = np.clip((u_1d[ix0:ix1] - u0) / (u1 - u0), 0.0, 1.0)
        vf = np.clip((v_1d[iy0:iy1] - v0) / (v1 - v0), 0.0, 1.0)

        x_col = x_max - rf * (x_max - x_min)  # shape (W,)
        # Evaluate the exact same spline used by `fuselage_surface_point` so 2D UV texels match 3D mesh y(x) with zero ripple
        interp_cols = np.array([fuselage_station_interp(stations, float(xv)) for xv in x_col], dtype=np.float32)
        top_col = interp_cols[:, 0]
        bot_col = interp_cols[:, 1]
        half_col = interp_cols[:, 2]
        cy_col = 0.5 * (top_col + bot_col)
        hy_col = 0.5 * (top_col - bot_col)
        cowl_t = np.clip((x_col - 1.02) / (2.17 - 1.02), 0.0, 1.0)
        cabin_t = np.exp(-(((x_col - (-0.15)) / 1.15) ** 2))
        loc_exp = np.clip(exp - 0.19 * cabin_t - 0.12 * cowl_t, 0.52, exp)

        # vf=0 is bottom (ang=pi), vf=1 is top (ang=0 or 2*pi)
        ang_row = ((1.0 + vf) * math.pi) if is_left else ((1.0 - vf) * math.pi)  # shape (H,)
        ca = np.cos(ang_row)[:, None]
        sa = np.sin(ang_row)[:, None]

        sy = ca * (((ca * ca + 0.04) / 1.04) ** (0.5 * (loc_exp[None, :] - 1.0)))
        sz = sa * (((sa * sa + 0.04) / 1.04) ** (0.5 * (loc_exp[None, :] - 1.0)))
        cowl_deck_flat = 1.0 - 0.14 * cowl_t[None, :] * (np.clip(ca, 0.0, 1.0) ** 2)
        chin_f = 1.0 - 0.24 * cowl_t[None, :] * np.clip(-ca, 0.0, 1.0)
        cheek_f = 1.0 + 0.05 * np.sin(cowl_t[None, :] * math.pi) * np.exp(-((ca - 0.12) ** 2) / 0.16)

        xg = np.broadcast_to(x_col[None, :], (iy1 - iy0, ix1 - ix0))
        yg = cy_col[None, :] + hy_col[None, :] * sy * cowl_deck_flat
        zg = half_col[None, :] * sz * chin_f * cheek_f

        # 1. Ruler-straight 3D `(x, y)` fuselage stripe with crisp break at cabin door seams (Note #8)
        y_line = -0.025 - 0.026 * xg
        dy = yg - y_line

        # Crisp angled aviation slash at forward cowling nose (x_slash ~ 1.92 m) and tapered aft tail end
        x_fwd_limit = 1.92 + 0.75 * dy
        in_long_span = (xg >= -4.62) & (xg <= x_fwd_limit)
        # Cabin door seams at x = +0.420 m (forward hinge) and x = -0.360 m (aft latch): 26 mm crisp break
        door_seam_gap = ((np.abs(xg - 0.420) < 0.013) | (np.abs(xg - (-0.360)) < 0.013)) & (yg > -0.29) & (yg < 0.36)
        tail_taper = np.clip((xg - (-4.62)) / 0.35, 0.30, 1.0)
        band_scale = tail_taper

        # Anti-aliased straight navy main stripe (-0.060 .. +0.014 m around datum)
        navy_sdf = np.minimum(dy - (-0.060 * band_scale), (0.014 * band_scale) - dy)
        navy_a = np.clip(navy_sdf / 0.0028, 0.0, 1.0) * in_long_span.astype(np.float32) * (~door_seam_gap).astype(np.float32)

        # Anti-aliased straight rust upper accent pinstripe (+0.026 .. +0.052 m around datum)
        rust_sdf = np.minimum(dy - (0.026 * band_scale), (0.052 * band_scale) - dy)
        rust_a = (
            np.clip(rust_sdf / 0.0025, 0.0, 1.0)
            * ((xg >= -4.45) & (xg <= (x_fwd_limit - 0.08))).astype(np.float32)
            * (~door_seam_gap).astype(np.float32)
        )

        # Un-mirrored N180VF registration above stripe on aft tailcone (both flanks read left-to-right!)
        if is_left:
            # Left (-Z) flank: nose (+X) is left, tail (-X) is right -> x_left=-2.15, x_right=-3.25
            reg_a = _draw_stroke_text_mask(xg, yg, "N180VF", -2.15, -3.25, 0.145, 0.315, 0.0135)
        else:
            # Right (+Z) flank: tail (-X) is left, nose (+X) is right -> x_left=-3.25, x_right=-2.15
            reg_a = _draw_stroke_text_mask(xg, yg, "N180VF", -3.25, -2.15, 0.145, 0.315, 0.0135)
        reg_a *= (np.abs(zg) > 0.06).astype(np.float32)

        comb_navy = np.maximum(navy_a, reg_a)
        tot_a = np.clip(comb_navy + rust_a, 0.0, 1.0)
        sub_liv = livery_rgba[iy0:iy1, ix0:ix1]
        for ch_i in range(3):
            sub_liv[:, :, ch_i] = np.where(
                tot_a > 1e-4,
                (comb_navy * navy_srgb[ch_i] + rust_a * rust_srgb[ch_i]) / np.maximum(tot_a, 1e-4),
                0.0,
            )
        sub_liv[:, :, 3] = tot_a

        # 2. Exhaust soot streak aft of [1.32, -0.42, 0.14] (starboard/right lower flank & belly)
        dx_ex = 1.32 - xg
        in_plume = dx_ex > -0.02
        plume_z = 0.14 + 0.055 * np.clip(dx_ex, 0.0, 2.5)
        plume_y = -0.42 + 0.032 * np.clip(dx_ex, 0.0, 2.5)
        spread_yz = 0.032 + 0.052 * np.clip(dx_ex, 0.0, 2.6)
        dist2_ex = ((yg - plume_y) ** 2 + (zg - plume_z) ** 2) / (spread_yz**2)
        soot = (
            in_plume.astype(np.float32)
            * np.exp(-dist2_ex * 1.35)
            * np.exp(-np.clip(dx_ex, 0.0, 4.0) / 1.35)
            * np.clip((dx_ex + 0.02) / 0.08, 0.0, 1.0)
        )
        soot_mask[iy0:iy1, ix0:ix1] = np.maximum(soot_mask[iy0:iy1, ix0:ix1], soot * 0.85)

        # 3. Oil streak under lower cowl breather (x = 1.58 -> -0.75 m along lower belly centerline)
        dx_oil = 1.58 - xg
        in_oil = (dx_oil > 0.0) & (yg < -0.30)
        oil_w = 0.026 + 0.022 * np.clip(dx_oil, 0.0, 2.4)
        oil = (
            in_oil.astype(np.float32)
            * np.exp(-((zg + 0.025) ** 2) / (oil_w**2))
            * np.exp(-np.clip(dx_oil, 0.0, 3.5) / 1.15)
            * np.clip(dx_oil / 0.10, 0.0, 1.0)
        )
        oil_mask[iy0:iy1, ix0:ix1] = np.maximum(oil_mask[iy0:iy1, ix0:ix1], oil * 0.78)

    # --- B. Vertical fin swept livery accent flash & wingtip trim + wing-walk anti-skid scuff pad ---
    for vfin_key in ("vfin_fixed", "rudder_mesh"):
        u0, v0, u1, v1 = UV_ATLAS[vfin_key]
        ix0, ix1 = int(u0 * res), int(math.ceil(u1 * res))
        iy0, iy1 = int(v0 * res), int(math.ceil(v1 * res))
        rf = (u_1d[ix0:ix1] - u0) / (u1 - u0)  # 0 bottom -> 1 top of fin
        # Diagonal swept navy & rust flash near upper vertical tail
        band1 = (rf > 0.56) & (rf < 0.76)
        band2 = (rf >= 0.79) & (rf < 0.88)
        for c_i in range(3):
            livery_rgba[iy0:iy1, ix0:ix1, c_i] = (
                band1[None, :] * navy_srgb[c_i] + band2[None, :] * rust_srgb[c_i]
            )
        livery_rgba[iy0:iy1, ix0:ix1, 3] = (band1 | band2)[None, :].astype(np.float32)

    for tip_key in ("wing_tip_left", "wing_tip_right"):
        u0, v0, u1, v1 = UV_ATLAS[tip_key]
        ix0, ix1 = int(u0 * res), int(math.ceil(u1 * res))
        iy0, iy1 = int(v0 * res), int(math.ceil(v1 * res))
        rf = (u_1d[ix0:ix1] - u0) / (u1 - u0)
        tip_navy = (rf > 0.25).astype(np.float32)
        for c_i in range(3):
            livery_rgba[iy0:iy1, ix0:ix1, c_i] = navy_srgb[c_i]
        livery_rgba[iy0:iy1, ix0:ix1, 3] = tip_navy[None, :]

    # Spinner painted deep navy on livery layer
    su0, sv0, su1, sv1 = UV_ATLAS["propeller_spinner"]
    six0, six1 = int(su0 * res), int(math.ceil(su1 * res))
    siy0, siy1 = int(sv0 * res), int(math.ceil(sv1 * res))
    for c_i in range(3):
        livery_rgba[siy0:siy1, six0:six1, c_i] = navy_srgb[c_i]
    livery_rgba[siy0:siy1, six0:six1, 3] = 1.0

    # Subtle leading-edge & root airflow micro-scuff along inboard wing root (no low-wing black walk pads on a high-wing trainer)
    for w_key in ("wing_main_right", "wing_main_left"):
        u0, v0, u1, v1 = UV_ATLAS[w_key]
        ix0, ix1 = int(u0 * res), int(math.ceil(u1 * res))
        iy0, iy1 = int(v0 * res), int(math.ceil(v1 * res))
        span_t = (u_1d[ix0:ix1] - u0) / (u1 - u0)
        prof_t = (v_1d[iy0:iy1] - v0) / (v1 - v0)
        root_seam = np.exp(-((span_t[None, :] / 0.035) ** 2)) * np.exp(-(((prof_t[:, None] - 0.50) / 0.18) ** 2))
        scuff_mask[iy0:iy1, ix0:ix1] = np.maximum(scuff_mask[iy0:iy1, ix0:ix1], root_seam * 0.35)

    # Apply non-livery physical wear (root seam micro-scuff, exhaust carbon soot, cowl oil film) to base albedo & roughness
    walk_color = np.array([0.82, 0.81, 0.79], dtype=np.float32)
    w_blend = scuff_mask[:, :, None] * 0.35
    base_rgb = base_rgb * (1.0 - w_blend) + walk_color[None, None, :] * w_blend
    roughness = np.clip(roughness + scuff_mask * 0.18, 0.12, 0.94)

    # Exhaust soot carbon plume (matte, warm dark carbon)
    soot_color = np.array([0.15, 0.13, 0.11], dtype=np.float32)
    s_blend = soot_mask[:, :, None] * 0.72
    base_rgb = base_rgb * (1.0 - s_blend) + soot_color[None, None, :] * s_blend
    roughness = np.clip(roughness + soot_mask * 0.46, 0.12, 0.94)

    # Lower cowl oil streak (glossy amber-brown film reduces local roughness)
    oil_color = np.array([0.28, 0.21, 0.13], dtype=np.float32)
    o_blend = oil_mask[:, :, None] * 0.52
    base_rgb = base_rgb * (1.0 - o_blend) + oil_color[None, None, :] * o_blend
    roughness = np.clip(roughness - oil_mask * 0.18, 0.14, 0.94)

    # Save 1: Separate Base Albedo PNG (no livery!)
    base_rgba = np.concatenate([np.clip(base_rgb, 0.0, 1.0), np.ones((res, res, 1), dtype=np.float32)], axis=2)
    base_albedo_path = tex_dir / "exterior_base_albedo.png"
    _save_numpy_png(base_albedo_path, base_rgba, non_color=False)

    # Save 2: Separate Livery RGBA PNG (straight-line stripe with door seam break + N180VF)
    livery_path = tex_dir / "livery_n180vf.png"
    _save_numpy_png(livery_path, np.clip(livery_rgba, 0.0, 1.0), non_color=False)

    # Save 3: Composited Albedo PNG (for standard glTF 2.0 baseColorTexture; exhaust soot sits over livery too)
    liv_a = livery_rgba[:, :, 3:4]
    comp_rgb = base_rgb * (1.0 - liv_a) + livery_rgba[:, :, :3] * liv_a
    comp_rgb = comp_rgb * (1.0 - soot_mask[:, :, None] * 0.45) + soot_color[None, None, :] * (soot_mask[:, :, None] * 0.45)
    comp_rgba = np.concatenate([np.clip(comp_rgb, 0.0, 1.0), np.ones((res, res, 1), dtype=np.float32)], axis=2)
    comp_path = tex_dir / "exterior_albedo_composited.png"
    _save_numpy_png(comp_path, comp_rgba, non_color=False)

    # Save 4: glTF ORM / Roughness+Wear PNG (R = Cycles AO, G = PBR Roughness+Wear, B = Metallic)
    orm_rgba = np.stack(
        [np.clip(ao_gray, 0.68, 1.0), np.clip(roughness, 0.0, 1.0), metallic, np.ones((res, res), dtype=np.float32)],
        axis=2,
    )
    orm_path = tex_dir / "exterior_roughness_wear.png"
    _save_numpy_png(orm_path, orm_rgba, non_color=True)

    # Save 5: Dedicated Multi-Channel Wear Mask PNG (R = exhaust soot, G = wing-walk scuff, B = cowl oil streak)
    wear_rgba = np.stack(
        [
            np.clip(soot_mask, 0.0, 1.0),
            np.clip(scuff_mask, 0.0, 1.0),
            np.clip(oil_mask, 0.0, 1.0),
            np.ones((res, res), dtype=np.float32),
        ],
        axis=2,
    )
    wear_path = tex_dir / "exterior_wear_mask.png"
    _save_numpy_png(wear_path, wear_rgba, non_color=True)

    return {
        "base_albedo": base_albedo_path,
        "livery": livery_path,
        "albedo_composited": comp_path,
        "roughness_wear": orm_path,
        "wear_mask": wear_path,
    }


def assemble_exterior_lod(
    physics: Dict[str, Any],
    profile: Dict[str, Any],
    lod: LodConfig,
    tex_paths: Optional[Dict[str, Path]],
) -> List[bpy.types.Object]:
    reset_scene()
    col = ensure_collection(f"Trainer180_Exterior{lod.suffix.upper() or '_LOD0'}")
    mats = build_materials(tex_paths)

    baked_skin: List[bpy.types.Object] = []
    baked_skin.extend(build_fuselage(profile, mats, col, lod))
    baked_skin.extend(build_wings(profile, mats, col, lod))
    baked_skin.extend(build_empennage(profile, mats, col, lod))
    baked_skin.extend(build_landing_gear(physics, profile, mats, col, lod))
    baked_skin.extend(build_propeller(physics, profile, mats, col, lod))
    build_cabin_blockout(profile, mats, col, lod)
    return baked_skin


def parse_args() -> argparse.Namespace:
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    parser = argparse.ArgumentParser(description="Build Trainer 180 exterior Pass 2 (bakes + LOD0/1/2)")
    parser.add_argument("--out-dir", type=Path, default=None, help="Override output directory")
    parser.add_argument("--bake-res", type=int, default=2048, help="Texture bake resolution (default 2048)")
    parser.add_argument(
        "--wheels", type=int, choices=(1, 2), default=1, help="The airplane's version whose wheels it stands on"
    )
    parser.add_argument("--render-preview", action="store_true", help="Render preview PNGs")
    parser.add_argument("--render-views", action="store_true", help="Render 3 exterior camera angles")
    return parser.parse_args(argv)


def main() -> None:
    args = parse_args()
    assets_root = os.environ.get("VFS_ASSETS_OUT")
    if not assets_root and args.out_dir is None:
        raise RuntimeError("VFS_ASSETS_OUT is not set and --out-dir was not provided")

    out_dir = args.out_dir if args.out_dir is not None else (Path(assets_root) / "trainer180")
    out_dir.mkdir(parents=True, exist_ok=True)
    # Version 2's files stand beside version 1's, and its bakes never write over them.
    version = "" if args.wheels == 1 else f"_v{args.wheels}"
    tex_dir = out_dir / f"textures{version}"

    spec = load_aircraft_spec()
    physics = spec["physicsBodyFRD"]
    physics["gear"] = gear_of(physics, args.wheels)
    profile = spec["profileModelSpace"]

    # Step 1: Assemble LOD0 geometry and run Cycles high-poly NORMAL + full-airframe AO bakes
    lod0 = LOD_PRESETS[0]
    lod0_skin = assemble_exterior_lod(physics, profile, lod0, tex_paths=None)
    ao_gray, normal_path, ao_path = bake_cycles_normal_and_ao(profile, lod0_skin, tex_dir, res=args.bake_res)
    tex_paths = generate_surfacing_and_livery_pngs(profile, ao_gray, tex_dir, res=args.bake_res)
    tex_paths["normal"] = normal_path
    tex_paths["ao"] = ao_path

    for k, p in tex_paths.items():
        print(f"Exported Texture [{k}]: {p}")

    # Step 2: Export LOD1 (~50% tris), LOD2 (~15% tris), and finally LOD0 (kept active for .blend & renders)
    for lod in (LOD_PRESETS[1], LOD_PRESETS[2], LOD_PRESETS[0]):
        assemble_exterior_lod(physics, profile, lod, tex_paths=tex_paths)
        glb_path = out_dir / f"trainer180_exterior{version}{lod.suffix}.glb"
        export_glb(glb_path)
        print(f"Exported GLB ({lod.suffix or 'lod0'}): {glb_path}")

    blend_path = out_dir / f"trainer180_exterior{version}.blend"
    bpy.ops.wm.save_as_mainfile(filepath=str(blend_path), check_existing=False)
    print(f"Saved Blend:    {blend_path}")

    if args.render_views or args.render_preview:
        renders_dir = out_dir / f"renders{version}"
        views = [
            # 1. Starboard front three-quarter: tapered flat-deck cowling, single wraparound windshield, flush side windows, low-profile pants
            (renders_dir / "exterior_front_three_quarter.png", (6.3, 1.55, 5.3), (-0.75, 0.12, 0.0), 44.0),
            # 2. Port aft-upper three-quarter: N180VF tail, straight stripe + door seam break, wing-walk scuff pad, Hoerner tips
            (renders_dir / "exterior_rear_three_quarter.png", (-7.5, 2.35, -5.4), (-0.70, 0.25, 0.0), 42.0),
            # 3. Orthographic starboard side profile (-9.0 m width): zero near-wing perspective distortion, ruler-straight stripe
            (renders_dir / "exterior_side_profile.png", (-1.35, 0.15, 14.0), (-1.35, 0.15, 0.0), -9.0),
            # 4. Orthographic frontal elevation (-12.2 m full span + margin): wingspan, struts, cowl taper, low-profile pants
            (renders_dir / "exterior_front_cowl.png", (12.0, 0.12, 0.0), (0.0, 0.12, 0.0), -12.2),
            # 5. Orthographic top planform (-21.8 m horizontal width -> 12.26 m vertical height fitting full 11.12 m span + margin)
            (renders_dir / "exterior_top_planform.png", (-1.35, 14.0, 0.0), (-1.35, 0.0, 0.02), -21.8),
        ]
        # The floor is level and the airplane isn't, so it's under its lowest tire.
        lowest_m = max(gear["position"][2] + gear["radius"] for gear in physics["gear"])
        render_eevee_views(views=views, width=1280, height=720, ground_y_model=-lowest_m)
        # Keep top-level preview.png updated for M0 doc compatibility
        preview_alias = out_dir / f"preview{version}.png"
        preview_alias.write_bytes((renders_dir / "exterior_front_three_quarter.png").read_bytes())
        for v_path, _, _, _ in views:
            print(f"Rendered Exterior PNG: {v_path}")


if __name__ == "__main__":
    main()
