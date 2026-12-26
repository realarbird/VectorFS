"""Headless Blender builder for the VectorFS M8 Part 6 shared modular airport kit.

Generates one shared deterministic 1024x1024 architectural trim sheet (`common_trim_sheet.png`)
and exports 6 standalone PBR `.glb` modules to `$VFS_ASSETS_OUT/airports/common/kit/`:
  - `common_windsock.glb`     (<= 600 tris,  `windsock_swivel` joint)
  - `common_beacon_tower.glb` (<= 1200 tris, `beacon_head` joint)
  - `common_atc_tower.glb`    (<= 4500 tris, `beacon_head` joint)
  - `common_ga_hangar.glb`    (<= 2500 tris)
  - `common_fuel_farm.glb`    (<= 1500 tris)
  - `common_terminal_bay.glb` (<= 3000 tris)

All geometry uses VectorFS Model space (`+Y` up, ground plane at `y = 0`, centered in XZ).

Usage:
  source scripts/env.sh antigravity
  ./assets-src/blender/run.sh assets-src/airports/common/build_common_kit.py [-- --render-views]
"""

from __future__ import annotations

import argparse
import math
import os
import sys
from pathlib import Path
from typing import Callable, Dict, List, Optional, Sequence, Tuple

import bpy

THIS_DIR = Path(__file__).resolve().parent
BLENDER_ROOT = THIS_DIR.parents[1] / "blender"
TRAINER_DIR = THIS_DIR.parents[1] / "aircraft" / "trainer180"
for p in (BLENDER_ROOT, TRAINER_DIR):
    if str(p) not in sys.path:
        sys.path.insert(0, str(p))

from cockpit_placards import PixelCanvas  # noqa: E402
from lib.vfs_axes import Vec3, normalize3, sub3  # noqa: E402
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

TRIM_ATLAS_W = 1024
TRIM_ATLAS_H = 1024

# Single shared neutral international-hub trim sheet (including fuel & FBO sign bands).
TRIM_RECTS: Dict[str, Tuple[int, int, int, int]] = {
    "roof_standing_seam": (16, 16, 1008, 224),
    "precast_concrete": (16, 240, 1008, 448),
    "corrugated_steel": (16, 464, 1008, 656),
    "apron_concrete": (16, 672, 1008, 816),
    "brushed_fascia": (16, 832, 256, 1008),
    "sign_fbo_fascia": (272, 832, 664, 912),
    "sign_terminal_fascia": (680, 832, 1008, 912),
    "sign_terminal_gate": (272, 924, 464, 1008),
    "sign_fuel_jet_a": (480, 924, 736, 1008),
    "sign_fuel_100ll": (752, 924, 1008, 1008),
}

MODULE_TRI_BUDGETS: Dict[str, int] = {
    "common_windsock": 600,
    "common_beacon_tower": 1200,
    "common_atc_tower": 4500,
    "common_ga_hangar": 2500,
    "common_fuel_farm": 1500,
    "common_terminal_bay": 3000,
}

MAX_TOTAL_BYTES = 1_500_000

_CACHED_TRIM_READY = False
_MATERIAL_UV_SUBRECT: Dict[str, Tuple[float, float, float, float]] = {}


def generate_common_trim_sheet_image(out_dir: Path) -> bpy.types.Image:
    """Generate a deterministic 1024x1024 neutral international-hub trim sheet."""
    global _CACHED_TRIM_READY
    png_path = out_dir / "common_trim_sheet.png"
    if _CACHED_TRIM_READY and png_path.exists():
        img = bpy.data.images.load(str(png_path), check_existing=True)
        img.colorspace_settings.name = "sRGB"
        return img

    canvas = PixelCanvas(TRIM_ATLAS_W, TRIM_ATLAS_H, bg_rgb=(36, 40, 46))

    # 1. `roof_standing_seam`: cool charcoal standing-seam architectural metal roof
    x0, y0, x1, y1 = TRIM_RECTS["roof_standing_seam"]
    canvas.fill_rect(x0, y0, x1, y1, (54, 59, 66))
    for wy in range(y0, y1, 14):
        tone = 52 + ((wy * 5) % 6)
        canvas.fill_rect(x0, wy, x1, min(y1, wy + 7), (tone, tone + 4, tone + 9))
    step = (x1 - x0) // 32
    for i in range(33):
        sx = x0 + i * step
        canvas.fill_rect(max(x0, sx - 2), y0, sx, y1, (32, 35, 40))
        canvas.fill_rect(sx, y0, min(x1, sx + 3), y1, (82, 88, 96))

    # 2. `precast_concrete`: neutral architectural precast concrete wall panels with reveal joints
    x0, y0, x1, y1 = TRIM_RECTS["precast_concrete"]
    canvas.fill_rect(x0, y0, x1, y1, (132, 136, 140))
    rows, cols = 4, 8
    rh, cw = (y1 - y0) // rows, (x1 - x0) // cols
    for r in range(rows):
        for c in range(cols):
            px0, py0 = x0 + c * cw + 2, y0 + r * rh + 2
            px1, py1 = x0 + (c + 1) * cw - 2, y0 + (r + 1) * rh - 2
            delta = ((r * 7 + c * 11) % 13) - 6
            col = (146 + delta, 149 + delta, 152 + delta)
            canvas.fill_rect(px0, py0, px1, py1, col)
            canvas.fill_rect(px0, py0, px1, min(py1, py0 + 2), (col[0] + 10, col[1] + 10, col[2] + 10))
            canvas.fill_rect(px0, max(py0, py1 - 2), px1, py1, (col[0] - 14, col[1] - 14, col[2] - 14))
            # Subtle tie-rod dimples
            for tx in (px0 + 14, px1 - 14):
                canvas.fill_rect(tx - 1, py0 + 10, tx + 1, py0 + 12, (98, 101, 105))
                canvas.fill_rect(tx - 1, py1 - 12, tx + 1, py1 - 10, (98, 101, 105))

    # 3. `corrugated_steel`: box-rib light-grey steel hangar siding
    x0, y0, x1, y1 = TRIM_RECTS["corrugated_steel"]
    canvas.fill_rect(x0, y0, x1, y1, (164, 170, 177))
    rib_w = 16
    for rx in range(x0, x1, rib_w):
        canvas.fill_rect(rx, y0, min(x1, rx + 4), y1, (124, 130, 138))
        canvas.fill_rect(min(x1, rx + 4), y0, min(x1, rx + 10), y1, (186, 191, 198))
        canvas.fill_rect(min(x1, rx + 10), y0, min(x1, rx + 12), y1, (148, 154, 162))
    # Horizontal girt fastener lines
    for fy in (y0 + 38, y0 + 96, y0 + 154):
        canvas.fill_rect(x0, fy, x1, min(y1, fy + 2), (108, 114, 122))

    # 4. `apron_concrete`: weathered concrete plinth/containment pad with expansion joints
    x0, y0, x1, y1 = TRIM_RECTS["apron_concrete"]
    canvas.fill_rect(x0, y0, x1, y1, (118, 121, 124))
    for r in range(2):
        for c in range(4):
            px0 = x0 + c * ((x1 - x0) // 4) + 2
            px1 = x0 + (c + 1) * ((x1 - x0) // 4) - 2
            py0 = y0 + r * ((y1 - y0) // 2) + 2
            py1 = y0 + (r + 1) * ((y1 - y0) // 2) - 2
            tone = 122 + ((r * 3 + c * 5) % 8)
            canvas.fill_rect(px0, py0, px1, py1, (tone, tone + 2, tone + 3))
            canvas.stroke_rect(px0, py0, px1, py1, (82, 84, 87), t=2)

    # 5. `brushed_fascia`: dark anodized aluminum architectural fascia panel
    x0, y0, x1, y1 = TRIM_RECTS["brushed_fascia"]
    canvas.fill_rect(x0, y0, x1, y1, (58, 66, 76))
    for sy in range(y0, y1, 6):
        tone = 56 + ((sy * 3) % 8)
        canvas.fill_rect(x0, sy, x1, min(y1, sy + 3), (tone, tone + 7, tone + 16))
    for sx in range(x0, x1, 88):
        canvas.fill_rect(sx, y0, min(x1, sx + 2), y1, (34, 39, 46))

    # 6. `sign_fbo_fascia`, `sign_terminal_fascia`, `sign_terminal_gate` (generic, no airport name)
    x0, y0, x1, y1 = TRIM_RECTS["sign_fbo_fascia"]
    canvas.fill_rect(x0, y0, x1, y1, (26, 36, 52))
    canvas.stroke_rect(x0, y0, x1, y1, (218, 224, 232), t=3)
    canvas.draw_text("AVIATION SERVICES", (x0 + x1) * 0.5, (y0 + y1) * 0.5, 22.0, (242, 245, 249), stroke_r=1.5)

    x0, y0, x1, y1 = TRIM_RECTS["sign_terminal_fascia"]
    canvas.fill_rect(x0, y0, x1, y1, (26, 36, 52))
    canvas.stroke_rect(x0, y0, x1, y1, (218, 224, 232), t=3)
    canvas.draw_text("TERMINAL", (x0 + x1) * 0.5, (y0 + y1) * 0.5, 26.0, (242, 245, 249), stroke_r=1.8)

    x0, y0, x1, y1 = TRIM_RECTS["sign_terminal_gate"]
    canvas.fill_rect(x0, y0, x1, y1, (26, 36, 52))
    canvas.stroke_rect(x0, y0, x1, y1, (218, 224, 232), t=3)
    canvas.draw_text("GATE", (x0 + x1) * 0.5, (y0 + y1) * 0.5, 26.0, (242, 245, 249), stroke_r=1.8)

    # 7. `sign_fuel_jet_a` & `sign_fuel_100ll`: standard fuel placards
    x0, y0, x1, y1 = TRIM_RECTS["sign_fuel_jet_a"]
    canvas.fill_rect(x0, y0, x1, y1, (244, 246, 248))
    canvas.stroke_rect(x0, y0, x1, y1, (198, 36, 32), t=4)
    canvas.draw_text("JET-A FUEL", (x0 + x1) * 0.5, y0 + 28.0, 22.0, (18, 20, 24), stroke_r=1.5)
    canvas.draw_text("FLAMMABLE", (x0 + x1) * 0.5, y0 + 58.0, 18.0, (198, 36, 32), stroke_r=1.4)

    x0, y0, x1, y1 = TRIM_RECTS["sign_fuel_100ll"]
    canvas.fill_rect(x0, y0, x1, y1, (244, 246, 248))
    canvas.stroke_rect(x0, y0, x1, y1, (198, 36, 32), t=4)
    canvas.draw_text("100LL AVGAS", (x0 + x1) * 0.5, y0 + 28.0, 22.0, (198, 36, 32), stroke_r=1.5)
    canvas.draw_text("NO SMOKING", (x0 + x1) * 0.5, y0 + 58.0, 16.0, (18, 20, 24), stroke_r=1.3)

    _CACHED_TRIM_READY = True
    return canvas.save_to_blender_image("common_trim_sheet.png", png_path)


def make_direct_uv_subrect_material(
    mat_name: str,
    image: bpy.types.Image,
    atlas_w: float,
    atlas_h: float,
    rect_top_down: Tuple[float, float, float, float],
    roughness: float = 0.5,
    metallic: float = 0.0,
    emission_strength: float = 0.0,
) -> bpy.types.Material:
    """Connect `UV -> ShaderNodeTexImage` directly without `ShaderNodeMapping` (no `KHR_texture_transform`)."""
    mat = bpy.data.materials.new(name=mat_name)
    mat.use_nodes = True
    tree = mat.node_tree
    nodes = tree.nodes
    links = tree.links

    bsdf = nodes.get("Principled BSDF")
    if bsdf is None:
        bsdf = nodes.new("ShaderNodeBsdfPrincipled")
    bsdf.inputs["Roughness"].default_value = float(roughness)
    bsdf.inputs["Metallic"].default_value = float(metallic)

    uv_node = nodes.new("ShaderNodeTexCoord")
    tex_node = nodes.new("ShaderNodeTexImage")
    tex_node.image = image
    tex_node.extension = "CLIP"

    x0, y0, x1, y1 = rect_top_down
    scale_u = (x1 - x0) / atlas_w
    scale_v = (y1 - y0) / atlas_h
    loc_u = x0 / atlas_w
    loc_v = (atlas_h - y1) / atlas_h
    _MATERIAL_UV_SUBRECT[mat.name] = (float(loc_u), float(loc_v), float(scale_u), float(scale_v))

    links.new(uv_node.outputs["UV"], tex_node.inputs["Vector"])
    links.new(tex_node.outputs["Color"], bsdf.inputs["Base Color"])

    if emission_strength > 0.0:
        if "Emission Color" in bsdf.inputs:
            links.new(tex_node.outputs["Color"], bsdf.inputs["Emission Color"])
        elif "Emission" in bsdf.inputs:
            links.new(tex_node.outputs["Color"], bsdf.inputs["Emission"])
        if "Emission Strength" in bsdf.inputs:
            bsdf.inputs["Emission Strength"].default_value = float(emission_strength)

    return mat


def map_uvs_for_material(material: bpy.types.Material, norm_uvs: Sequence[UV2]) -> List[UV2]:
    sub = _MATERIAL_UV_SUBRECT.get(material.name)
    if sub is None:
        return [(float(u), float(v)) for u, v in norm_uvs]
    loc_u, loc_v, scale_u, scale_v = sub
    return [(loc_u + float(u) * scale_u, loc_v + float(v) * scale_v) for u, v in norm_uvs]


def build_common_materials(out_dir: Path, use_trim: bool = True) -> Dict[str, bpy.types.Material]:
    _MATERIAL_UV_SUBRECT.clear()
    mats: Dict[str, bpy.types.Material] = {
        "mullion_dark": make_pbr_material("mullion_dark", "#1E232A", roughness=0.40, metallic=0.65),
        "steel_galv": make_pbr_material("steel_galv", "#9CA4AE", roughness=0.44, metallic=0.82),
        "hangar_door": make_pbr_material("hangar_door", "#444B55", roughness=0.50, metallic=0.42),
        "curtain_glass": make_pbr_material(
            "curtain_glass",
            "#162636",
            roughness=0.06,
            metallic=0.18,
            alpha=0.72,
            coat_weight=0.90,
            emission_hex="#FFDCA8",
            emission_strength=0.12,
        ),
        "interior_warm": make_pbr_material(
            "interior_warm",
            "#CAA06B",
            roughness=0.55,
            metallic=0.0,
            emission_hex="#FFC978",
            emission_strength=0.65,
        ),
        "tank_white": make_pbr_material("tank_white", "#E6E9ED", roughness=0.36, metallic=0.25),
        "pump_red": make_pbr_material("pump_red", "#B82924", roughness=0.38, metallic=0.15),
        "safety_orange": make_pbr_material("safety_orange", "#E8591C", roughness=0.46, metallic=0.05),
        "safety_white": make_pbr_material("safety_white", "#F2F4F7", roughness=0.48, metallic=0.0),
        # The windsock's fabric gives off its own color, for the app to set how much
        # (docs/design/m8-lit-windsock.md). The same two colors as the safety ones.
        "sock_orange": make_pbr_material(
            "sock_orange", "#E8591C", roughness=0.46, metallic=0.05, emission_hex="#E8591C", emission_strength=1.0
        ),
        "sock_white": make_pbr_material(
            "sock_white", "#F2F4F7", roughness=0.48, metallic=0.0, emission_hex="#F2F4F7", emission_strength=1.0
        ),
        "marking_white": make_pbr_material("marking_white", "#EAECEF", roughness=0.65, metallic=0.0),
        "hvac_grey": make_pbr_material("hvac_grey", "#7E858E", roughness=0.58, metallic=0.35),
        "emit_flood_white": make_pbr_material(
            "emit_flood_white",
            "#FFF9EB",
            roughness=0.15,
            metallic=0.0,
            emission_hex="#FFF4D9",
            emission_strength=4.5,
        ),
        "emit_beacon_green": make_pbr_material(
            "emit_beacon_green",
            "#2CE66B",
            roughness=0.12,
            metallic=0.0,
            emission_hex="#26F068",
            emission_strength=5.5,
        ),
        "emit_obstruction_red": make_pbr_material(
            "emit_obstruction_red",
            "#FF2A1A",
            roughness=0.12,
            metallic=0.0,
            emission_hex="#FF2211",
            emission_strength=6.0,
        ),
    }

    if use_trim:
        trim_img = generate_common_trim_sheet_image(out_dir)

        def trim_mat(key: str, roughness: float, metallic: float, emission: float = 0.0) -> bpy.types.Material:
            r = TRIM_RECTS[key]
            return make_direct_uv_subrect_material(
                mat_name=key,
                image=trim_img,
                atlas_w=float(TRIM_ATLAS_W),
                atlas_h=float(TRIM_ATLAS_H),
                rect_top_down=(float(r[0]), float(r[1]), float(r[2]), float(r[3])),
                roughness=roughness,
                metallic=metallic,
                emission_strength=emission,
            )

        mats["roof_standing_seam"] = trim_mat("roof_standing_seam", roughness=0.48, metallic=0.52)
        mats["precast_concrete"] = trim_mat("precast_concrete", roughness=0.84, metallic=0.0)
        mats["corrugated_steel"] = trim_mat("corrugated_steel", roughness=0.54, metallic=0.45)
        mats["apron_concrete"] = trim_mat("apron_concrete", roughness=0.82, metallic=0.0)
        mats["brushed_fascia"] = trim_mat("brushed_fascia", roughness=0.46, metallic=0.55)
        mats["sign_fbo_fascia"] = trim_mat("sign_fbo_fascia", roughness=0.35, metallic=0.05, emission=0.18)
        mats["sign_terminal_fascia"] = trim_mat("sign_terminal_fascia", roughness=0.35, metallic=0.05, emission=0.18)
        mats["sign_terminal_gate"] = trim_mat("sign_terminal_gate", roughness=0.35, metallic=0.05, emission=0.18)
        mats["sign_fuel_jet_a"] = trim_mat("sign_fuel_jet_a", roughness=0.35, metallic=0.05, emission=0.18)
        mats["sign_fuel_100ll"] = trim_mat("sign_fuel_100ll", roughness=0.35, metallic=0.05, emission=0.18)

    return mats


_BOX_FACE_LOOP_UVS: Tuple[UV2, ...] = (
    (0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0),
    (0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0),
    (0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0),
    (0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0),
    (0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0),
    (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0),
)


def make_box(
    name: str,
    size_model: Vec3,
    center_local: Vec3,
    material: bpy.types.Material,
    col: bpy.types.Collection,
    parent: Optional[bpy.types.Object] = None,
) -> bpy.types.Object:
    hx, hy, hz = size_model[0] * 0.5, size_model[1] * 0.5, size_model[2] * 0.5
    cx, cy, cz = center_local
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
    loop_uvs = map_uvs_for_material(material, _BOX_FACE_LOOP_UVS)
    return create_mesh_object(name, verts, faces, material, col, parent=parent, smooth=False, loop_uvs=loop_uvs)


def make_cylinder(
    name: str,
    p0: Vec3,
    p1: Vec3,
    r0: float,
    r1: float,
    segments: int,
    material: bpy.types.Material,
    col: bpy.types.Collection,
    parent: Optional[bpy.types.Object] = None,
    cap_ends: bool = True,
    smooth: bool = True,
) -> bpy.types.Object:
    axis = normalize3(sub3(p1, p0))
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
    uvs: List[UV2] = []
    for row_idx, (pt, rad) in enumerate(((p0, r0), (p1, r1))):
        ring: List[Vec3] = []
        for s in range(segments):
            ang = (s / segments) * 2.0 * math.pi
            ca, sa = math.cos(ang), math.sin(ang)
            ring.append(
                (
                    pt[0] + rad * (ca * u[0] + sa * w[0]),
                    pt[1] + rad * (ca * u[1] + sa * w[1]),
                    pt[2] + rad * (ca * u[2] + sa * w[2]),
                )
            )
            uvs.append((s / segments, float(row_idx)))
        rings.append(ring)
    verts = [pt for ring in rings for pt in ring]
    faces = build_grid_faces(2, segments, closed_cols=True, flip=True, cap_ends=cap_ends)
    mapped_uvs = map_uvs_for_material(material, uvs)
    return create_mesh_object(name, verts, faces, material, col, parent=parent, smooth=smooth, vert_uvs=mapped_uvs)


def make_strut(
    name: str,
    p0: Vec3,
    p1: Vec3,
    radius: float,
    material: bpy.types.Material,
    col: bpy.types.Collection,
) -> bpy.types.Object:
    return make_cylinder(name, p0, p1, radius, radius, 4, material, col, cap_ends=False, smooth=False)


def make_sign_quad_plus_x(
    name: str,
    x_pos: float,
    y0: float,
    y1: float,
    z0: float,
    z1: float,
    material: bpy.types.Material,
    col: bpy.types.Collection,
) -> bpy.types.Object:
    verts: List[Vec3] = [
        (x_pos, y0, z1),
        (x_pos, y0, z0),
        (x_pos, y1, z0),
        (x_pos, y1, z1),
    ]
    uvs: List[UV2] = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
    mapped_uvs = map_uvs_for_material(material, uvs)
    return create_mesh_object(name, verts, [(0, 1, 2, 3)], material, col, smooth=False, vert_uvs=mapped_uvs)


def make_frustum(
    name: str,
    y0: float,
    y1: float,
    half_x0: float,
    half_z0: float,
    half_x1: float,
    half_z1: float,
    material: bpy.types.Material,
    col: bpy.types.Collection,
) -> bpy.types.Object:
    """Create a symmetric axis-aligned rectangular frustum (for flared ATC cab & pitched roofs)."""
    verts: List[Vec3] = [
        (-half_x0, y0, -half_z0),
        (half_x0, y0, -half_z0),
        (half_x0, y0, half_z0),
        (-half_x0, y0, half_z0),
        (-half_x1, y1, -half_z1),
        (half_x1, y1, -half_z1),
        (half_x1, y1, half_z1),
        (-half_x1, y1, half_z1),
    ]
    faces = [
        (0, 1, 2, 3),  # bottom
        (4, 7, 6, 5),  # top
        (0, 4, 5, 1),  # -Z
        (1, 5, 6, 2),  # +X
        (2, 6, 7, 3),  # +Z
        (3, 7, 4, 0),  # -X
    ]
    loop_uvs = map_uvs_for_material(material, _BOX_FACE_LOOP_UVS)
    return create_mesh_object(name, verts, faces, material, col, smooth=False, loop_uvs=loop_uvs)


def make_gable_prism(
    name: str,
    length_x: float,
    width_z: float,
    eave_y: float,
    ridge_y: float,
    material: bpy.types.Material,
    col: bpy.types.Collection,
) -> bpy.types.Object:
    hx = length_x * 0.5
    hz = width_z * 0.5
    verts: List[Vec3] = [
        (-hx, eave_y, -hz),
        (-hx, eave_y, hz),
        (-hx, ridge_y, 0.0),
        (hx, eave_y, -hz),
        (hx, eave_y, hz),
        (hx, ridge_y, 0.0),
    ]
    faces = [
        (0, 1, 2),
        (3, 5, 4),
        (0, 3, 4, 1),
        (0, 2, 5, 3),
        (1, 4, 5, 2),
    ]
    loop_uvs: List[UV2] = [
        (0.0, 0.0), (1.0, 0.0), (0.5, 1.0),
        (0.0, 0.0), (0.5, 1.0), (1.0, 0.0),
        (0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0),
        (0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0),
        (0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0),
    ]
    return create_mesh_object(
        name, verts, faces, material, col, smooth=False, loop_uvs=map_uvs_for_material(material, loop_uvs)
    )


def _add_beacon_head(
    prefix: str,
    pos_model: Vec3,
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
) -> None:
    pivot = create_joint_pivot(
        name="beacon_head",
        world_pos_model=pos_model,
        axis_model=(0.0, 1.0, 0.0),
        collection=col,
        joint_kind="revolute",
    )
    make_cylinder(
        f"{prefix}_beacon_drum",
        (-0.42, 0.0, 0.0),
        (0.42, 0.0, 0.0),
        0.30,
        0.30,
        12,
        mats["mullion_dark"],
        col,
        parent=pivot,
    )
    make_box(
        f"{prefix}_beacon_lens_white",
        (0.12, 0.42, 0.42),
        (0.42, 0.0, 0.0),
        mats["emit_flood_white"],
        col,
        parent=pivot,
    )
    make_box(
        f"{prefix}_beacon_lens_green",
        (0.12, 0.42, 0.42),
        (-0.42, 0.0, 0.0),
        mats["emit_beacon_green"],
        col,
        parent=pivot,
    )


def build_common_windsock(mats: Dict[str, bpy.types.Material], col: bpy.types.Collection) -> None:
    """Segmented circle pad, lighted mast, obstruction beacon, and swiveling 5-band sock (<= 600 tris)."""
    p = "common_windsock"
    make_cylinder(f"{p}_circle_pad", (0.0, 0.0, 0.0), (0.0, 0.08, 0.0), 2.10, 2.05, 16, mats["marking_white"], col)
    make_cylinder(f"{p}_mast_pole", (0.0, 0.0, 0.0), (0.0, 6.40, 0.0), 0.09, 0.06, 10, mats["safety_orange"], col)
    make_cylinder(
        f"{p}_obstruction_light",
        (0.0, 6.40, 0.0),
        (0.0, 6.80, 0.0),
        0.08,
        0.07,
        8,
        mats["emit_obstruction_red"],
        col,
    )
    for arm_idx in range(4):
        ang = arm_idx * (math.pi * 0.5)
        ax, az = math.cos(ang) * 0.85, math.sin(ang) * 0.85
        make_cylinder(
            f"{p}_light_arm_{arm_idx}",
            (0.0, 6.35, 0.0),
            (ax, 6.35, az),
            0.025,
            0.025,
            6,
            mats["steel_galv"],
            col,
        )

    pivot = create_joint_pivot(
        name="windsock_swivel",
        world_pos_model=(0.0, 5.45, 0.0),
        axis_model=(0.0, 1.0, 0.0),
        collection=col,
        joint_kind="revolute",
    )
    band_radii = [0.46, 0.40, 0.34, 0.28, 0.22, 0.16]
    for b_idx in range(5):
        x0 = 0.35 + b_idx * 0.52
        x1 = x0 + 0.52
        y0 = -b_idx * 0.04
        y1 = y0 - 0.04
        mat = mats["sock_orange"] if b_idx % 2 == 0 else mats["sock_white"]
        make_cylinder(
            f"{p}_band_{b_idx}",
            (x0, y0, 0.0),
            (x1, y1, 0.0),
            band_radii[b_idx],
            band_radii[b_idx + 1],
            12,
            mat,
            col,
            parent=pivot,
            cap_ends=False,
        )


def build_common_beacon_tower(mats: Dict[str, bpy.types.Material], col: bpy.types.Collection) -> None:
    """~15 m tapered 4-leg galvanized lattice beacon tower with rotating `beacon_head` (<= 1200 tris)."""
    p = "common_beacon_tower"
    make_box(f"{p}_pad", (4.8, 0.40, 4.8), (0.0, 0.20, 0.0), mats["apron_concrete"], col)

    y_base, y_top = 0.40, 13.0
    hw_base, hw_top = 1.65, 0.72
    levels = 4

    def corner(i: int, t: float) -> Vec3:
        hw = hw_base + (hw_top - hw_base) * t
        y = y_base + (y_top - y_base) * t
        sx = -1.0 if i in (0, 3) else 1.0
        sz = -1.0 if i in (0, 1) else 1.0
        return (sx * hw, y, sz * hw)

    # 4 corner legs
    for i in range(4):
        make_cylinder(
            f"{p}_leg_{i}",
            corner(i, 0.0),
            corner(i, 1.0),
            0.09,
            0.07,
            6,
            mats["steel_galv"],
            col,
            cap_ends=False,
            smooth=False,
        )

    # Horizontal girts and X-bracing diagonals
    for lvl in range(levels):
        t0 = lvl / levels
        t1 = (lvl + 1) / levels
        for side in range(4):
            a0 = corner(side, t0)
            b0 = corner((side + 1) % 4, t0)
            a1 = corner(side, t1)
            b1 = corner((side + 1) % 4, t1)
            if lvl > 0:
                make_strut(f"{p}_girt_{lvl}_{side}", a0, b0, 0.045, mats["steel_galv"], col)
            make_strut(f"{p}_diag_a_{lvl}_{side}", a0, b1, 0.032, mats["steel_galv"], col)
            make_strut(f"{p}_diag_b_{lvl}_{side}", b0, a1, 0.032, mats["steel_galv"], col)

    # Service platform + guardrails
    make_box(f"{p}_platform", (2.8, 0.22, 2.8), (0.0, 13.11, 0.0), mats["steel_galv"], col)
    for side, tag in ((-1.35, "s"), (1.35, "n")):
        make_box(f"{p}_rail_z_{tag}", (2.75, 0.06, 0.06), (0.0, 14.15, side), mats["safety_orange"], col)
        make_box(f"{p}_rail_x_{tag}", (0.06, 0.06, 2.75), (side, 14.15, 0.0), mats["safety_orange"], col)
    for sx in (-1.35, 1.35):
        for sz in (-1.35, 1.35):
            make_box(f"{p}_post_{'w' if sx < 0 else 'e'}_{'s' if sz < 0 else 'n'}", (0.06, 1.0, 0.06), (sx, 13.68, sz), mats["steel_galv"], col)

    # Beacon mast + side obstruction light
    make_cylinder(f"{p}_beacon_mast", (0.0, 13.22, 0.0), (0.0, 14.65, 0.0), 0.14, 0.11, 8, mats["steel_galv"], col)
    make_cylinder(
        f"{p}_obstruction_light",
        (1.30, 14.20, 1.30),
        (1.30, 14.52, 1.30),
        0.07,
        0.06,
        8,
        mats["emit_obstruction_red"],
        col,
    )
    _add_beacon_head(p, (0.0, 14.90, 0.0), mats, col)


def build_common_atc_tower(mats: Dict[str, bpy.types.Material], col: bpy.types.Collection) -> None:
    """~32 m commercial ATC tower with flared glazed cab, night interior & `beacon_head` (<= 4500 tris)."""
    p = "common_atc_tower"
    # Base podium (12 x 12 m)
    make_box(f"{p}_podium", (12.0, 4.2, 12.0), (0.0, 2.1, 0.0), mats["precast_concrete"], col)
    make_box(f"{p}_podium_roof", (12.6, 0.35, 12.6), (0.0, 4.375, 0.0), mats["brushed_fascia"], col)

    # Flared concrete shaft (y = 4.2..24.2 m) with subtle buttress ribs
    make_frustum(f"{p}_shaft", 4.2, 24.2, 3.2, 3.2, 2.6, 2.6, mats["precast_concrete"], col)
    for sx in (-2.9, 2.9):
        make_box(f"{p}_rib_x_{'w' if sx < 0 else 'e'}", (0.55, 19.6, 1.2), (sx, 14.0, 0.0), mats["brushed_fascia"], col)
    for sz in (-2.9, 2.9):
        make_box(f"{p}_rib_z_{'s' if sz < 0 else 'n'}", (1.2, 19.6, 0.55), (0.0, 14.0, sz), mats["brushed_fascia"], col)

    # Equipment collar + catwalk + guardrails
    make_box(f"{p}_collar", (7.4, 1.4, 7.4), (0.0, 24.8, 0.0), mats["brushed_fascia"], col)
    make_box(f"{p}_catwalk", (9.6, 0.32, 9.6), (0.0, 25.66, 0.0), mats["apron_concrete"], col)
    for side, tag in ((-4.72, "s"), (4.72, "n")):
        make_box(f"{p}_rail_z_{tag}", (9.5, 0.08, 0.08), (0.0, 26.75, side), mats["steel_galv"], col)
        make_box(f"{p}_rail_x_{tag}", (0.08, 0.08, 9.5), (side, 26.75, 0.0), mats["steel_galv"], col)
    for i in (-4.72, 0.0, 4.72):
        for s in (-4.72, 4.72):
            make_box(f"{p}_post_a_{i:.0f}_{s:.0f}", (0.08, 1.0, 0.08), (i, 26.25, s), mats["steel_galv"], col)
            if abs(i) < 1.0:
                make_box(f"{p}_post_b_{s:.0f}", (0.08, 1.0, 0.08), (s, 26.25, i), mats["steel_galv"], col)

    # Flared glazed cab + warm night interior core
    make_frustum(f"{p}_cab_interior", 25.9, 29.0, 2.7, 2.7, 3.2, 3.2, mats["interior_warm"], col)
    make_frustum(f"{p}_cab_glass", 25.8, 29.3, 3.55, 3.55, 4.25, 4.25, mats["curtain_glass"], col)

    # Corner & mid mullions around flared cab
    for mx, mz in (
        (-3.9, -3.9), (3.9, -3.9), (3.9, 3.9), (-3.9, 3.9),
        (0.0, -3.95), (0.0, 3.95), (-3.95, 0.0), (3.95, 0.0),
    ):
        make_box(f"{p}_mullion_{mx:.1f}_{mz:.1f}", (0.18, 3.55, 0.18), (mx, 27.55, mz), mats["mullion_dark"], col)

    # Overhanging roof + rooftop VHF antennas + obstruction light + rotating beacon
    make_box(f"{p}_roof", (9.6, 0.55, 9.6), (0.0, 29.55, 0.0), mats["roof_standing_seam"], col)
    make_box(f"{p}_roof_fascia", (9.8, 0.32, 9.8), (0.0, 29.52, 0.0), mats["brushed_fascia"], col)
    make_box(f"{p}_roof_penthouse", (3.6, 1.15, 3.6), (0.0, 30.40, 0.0), mats["hvac_grey"], col)

    for idx, (ax, az, h) in enumerate(((-3.4, -3.4, 3.0), (3.4, -3.4, 2.6), (-3.4, 3.4, 2.4))):
        make_cylinder(
            f"{p}_antenna_{idx}",
            (ax, 29.82, az),
            (ax, 29.82 + h, az),
            0.06,
            0.03,
            6,
            mats["steel_galv"],
            col,
        )

    make_cylinder(
        f"{p}_obstruction_light",
        (3.4, 29.82, 3.4),
        (3.4, 30.35, 3.4),
        0.10,
        0.09,
        8,
        mats["emit_obstruction_red"],
        col,
    )
    make_cylinder(f"{p}_beacon_mast", (0.0, 30.97, 0.0), (0.0, 32.0, 0.0), 0.18, 0.14, 10, mats["steel_galv"], col)
    _add_beacon_head(p, (0.0, 32.25, 0.0), mats, col)


def build_common_ga_hangar(mats: Dict[str, bpy.types.Material], col: bpy.types.Collection) -> None:
    """28 x 22 m (~9 m tall) steel-clad GA/FBO hangar with apron floods & fascia sign (<= 2500 tris)."""
    p = "common_ga_hangar"
    make_box(f"{p}_plinth", (28.0, 0.35, 22.0), (0.0, 0.175, 0.0), mats["apron_concrete"], col)
    make_box(f"{p}_body", (26.4, 6.8, 20.6), (0.0, 3.75, 0.0), mats["corrugated_steel"], col)
    make_box(f"{p}_eave_fascia", (28.2, 0.65, 22.4), (0.0, 7.25, 0.0), mats["brushed_fascia"], col)
    make_gable_prism(f"{p}_roof", 28.0, 22.2, 7.55, 9.55, mats["roof_standing_seam"], col)

    # Sliding hangar door bays on +X apron facade
    for idx, dz in enumerate((-4.8, 0.0, 4.8)):
        make_box(f"{p}_door_{idx}", (0.28, 5.4, 4.6), (13.28, 3.05, dz), mats["hangar_door"], col)
        make_box(f"{p}_door_frame_{idx}", (0.12, 5.5, 0.18), (13.38, 3.05, dz - 2.35), mats["mullion_dark"], col)

    # Upper clerical ribbon window band on +X side
    make_box(f"{p}_clerestory", (0.18, 0.85, 16.0), (13.26, 6.35, 0.0), mats["curtain_glass"], col)

    # Backlit fascia sign on +X facade
    make_sign_quad_plus_x(f"{p}_sign_fascia", 14.14, 6.96, 7.54, -4.6, 4.6, mats["sign_fbo_fascia"], col)

    # 4 under-eave apron floodlight hoods on +X side
    for idx, fz in enumerate((-7.5, -2.5, 2.5, 7.5)):
        make_box(f"{p}_flood_housing_{idx}", (0.45, 0.22, 0.65), (13.85, 6.88, fz), mats["mullion_dark"], col)
        make_box(f"{p}_flood_hood_{idx}", (0.34, 0.08, 0.50), (13.88, 6.74, fz), mats["emit_flood_white"], col)


def build_common_fuel_farm(mats: Dict[str, bpy.types.Material], col: bpy.types.Collection) -> None:
    """16 x 24 m containment slab, 2 horizontal tanks, pump shelter & backlit placards (<= 1500 tris)."""
    p = "common_fuel_farm"
    make_box(f"{p}_slab", (16.0, 0.35, 24.0), (0.0, 0.175, 0.0), mats["apron_concrete"], col)
    make_box(f"{p}_dike_front", (0.45, 0.95, 24.0), (7.75, 0.475, 0.0), mats["precast_concrete"], col)
    make_box(f"{p}_dike_back", (0.45, 0.95, 24.0), (-7.75, 0.475, 0.0), mats["precast_concrete"], col)
    make_box(f"{p}_dike_left", (15.1, 0.95, 0.45), (0.0, 0.475, -11.75), mats["precast_concrete"], col)
    make_box(f"{p}_dike_right", (15.1, 0.95, 0.45), (0.0, 0.475, 11.75), mats["precast_concrete"], col)

    for t_idx, (tz, sign_mat) in enumerate(((-5.2, mats["sign_fuel_jet_a"]), (5.2, mats["sign_fuel_100ll"]))):
        for sx in (-3.6, 3.6):
            make_box(
                f"{p}_saddle_{t_idx}_{'a' if sx < 0 else 'b'}",
                (0.65, 1.35, 3.10),
                (sx, 0.85, tz),
                mats["precast_concrete"],
                col,
            )
        make_cylinder(
            f"{p}_tank_{t_idx}",
            (-5.8, 2.75, tz),
            (5.8, 2.75, tz),
            1.65,
            1.65,
            20,
            mats["tank_white"],
            col,
        )
        make_sign_quad_plus_x(f"{p}_placard_{t_idx}", 5.86, 2.20, 3.30, tz - 1.25, tz + 1.25, sign_mat, col)

    make_box(f"{p}_pump_cabinet", (2.2, 2.10, 3.4), (5.2, 1.20, 0.0), mats["pump_red"], col)
    make_box(f"{p}_pump_canopy", (3.6, 0.25, 4.8), (5.2, 4.45, 0.0), mats["roof_standing_seam"], col)
    for cz in (-1.9, 1.9):
        make_box(f"{p}_canopy_post_{'s' if cz < 0 else 'n'}", (0.16, 4.2, 0.16), (6.6, 2.25, cz), mats["steel_galv"], col)


def build_common_terminal_bay(mats: Dict[str, bpy.types.Material], col: bpy.types.Collection) -> None:
    """36 x 18 m (~11 m tall) modular commercial concourse bay + fixed jetbridge stub (<= 3000 tris)."""
    p = "common_terminal_bay"
    # Base podium and warm glowing interior concourse core
    make_box(f"{p}_plinth", (18.0, 0.45, 36.0), (0.0, 0.225, 0.0), mats["apron_concrete"], col)
    make_box(f"{p}_interior_concourse", (12.8, 7.6, 32.0), (-0.8, 4.25, 0.0), mats["interior_warm"], col)

    # Structural roof slab & solid rear wall
    make_box(f"{p}_rear_wall", (2.6, 8.8, 35.6), (-7.5, 4.85, 0.0), mats["precast_concrete"], col)
    make_box(f"{p}_roof", (19.6, 0.65, 36.4), (0.6, 9.55, 0.0), mats["roof_standing_seam"], col)
    make_box(f"{p}_fascia", (20.0, 0.85, 36.6), (0.6, 9.65, 0.0), mats["brushed_fascia"], col)

    # Glazed airside (+X) facade and mullions
    make_box(f"{p}_glass_airside", (0.22, 8.4, 34.4), (6.6, 4.65, 0.0), mats["curtain_glass"], col)
    for i in range(9):
        mz = -16.8 + i * 4.2
        make_box(f"{p}_mullion_{i}", (0.28, 8.8, 0.24), (6.68, 4.85, mz), mats["mullion_dark"], col)
    for my in (3.2, 6.2):
        make_box(f"{p}_transom_{my:.0f}", (0.26, 0.22, 34.6), (6.68, my, 0.0), mats["mullion_dark"], col)

    # Cantilevered airside canopy & 4 under-eave apron floodlights
    make_box(f"{p}_canopy", (4.2, 0.36, 36.2), (8.6, 8.85, 0.0), mats["brushed_fascia"], col)
    for idx, fz in enumerate((-12.0, -4.0, 4.0, 12.0)):
        make_box(f"{p}_eave_housing_{idx}", (0.5, 0.18, 0.8), (9.4, 8.62, fz), mats["mullion_dark"], col)
        make_box(f"{p}_eave_flood_{idx}", (0.36, 0.08, 0.62), (9.4, 8.50, fz), mats["emit_flood_white"], col)

    # Rooftop HVAC units
    for idx, hz in enumerate((-10.5, 0.0, 10.5)):
        make_box(f"{p}_hvac_{idx}", (3.4, 1.35, 4.2), (-2.5, 10.55, hz), mats["hvac_grey"], col)

    # Backlit airside fascia & gate signs matching EmissionProfile::Terminal prefixes
    make_sign_quad_plus_x(f"{p}_sign_fascia", 10.64, 9.28, 10.02, -5.5, 5.5, mats["sign_terminal_fascia"], col)
    make_sign_quad_plus_x(f"{p}_gate_sign_0", 10.64, 7.65, 8.35, -1.6, 1.6, mats["sign_terminal_gate"], col)

    # Fixed jetbridge rotunda & boarding tunnel stub extending along +X
    make_cylinder(f"{p}_jb_column", (8.2, 0.0, 0.0), (8.2, 3.8, 0.0), 0.55, 0.55, 10, mats["steel_galv"], col)
    make_cylinder(f"{p}_jb_rotunda", (8.2, 3.8, 0.0), (8.2, 6.8, 0.0), 2.1, 2.1, 12, mats["precast_concrete"], col)
    make_box(f"{p}_jb_tunnel", (6.2, 2.8, 2.2), (12.0, 5.2, 0.0), mats["corrugated_steel"], col)
    make_box(f"{p}_jb_cab", (1.6, 2.9, 2.6), (15.6, 5.2, 0.0), mats["mullion_dark"], col)
    make_box(f"{p}_jb_bogie_col", (0.35, 3.8, 0.35), (14.4, 1.9, 0.0), mats["steel_galv"], col)


KIT_BUILDERS: Dict[str, Tuple[Callable[[Dict[str, bpy.types.Material], bpy.types.Collection], None], bool]] = {
    "common_windsock": (build_common_windsock, False),
    "common_beacon_tower": (build_common_beacon_tower, True),
    "common_atc_tower": (build_common_atc_tower, True),
    "common_ga_hangar": (build_common_ga_hangar, True),
    "common_fuel_farm": (build_common_fuel_farm, True),
    "common_terminal_bay": (build_common_terminal_bay, True),
}


def count_scene_tris() -> int:
    total = 0
    for obj in bpy.data.objects:
        if obj.type != "MESH":
            continue
        mesh = obj.data
        mesh.calc_loop_triangles()
        total += len(mesh.loop_triangles)
    return total


def export_common_kit(out_dir: Path) -> None:
    kit_dir = out_dir / "kit"
    kit_dir.mkdir(parents=True, exist_ok=True)
    total_bytes = 0
    print("Common airport kit export:")
    for sid, (builder, use_trim) in KIT_BUILDERS.items():
        reset_scene()
        col = ensure_collection(f"Common_Kit_{sid}")
        mats = build_common_materials(out_dir, use_trim=use_trim)
        builder(mats, col)
        tris = count_scene_tris()
        budget = MODULE_TRI_BUDGETS[sid]
        glb_path = kit_dir / f"{sid}.glb"
        export_glb(glb_path)
        size = glb_path.stat().st_size
        total_bytes += size
        print(f"  {sid}.glb: {size:7d} bytes, {tris:4d}/{budget:4d} tris -> {glb_path}")
        if tris > budget:
            raise RuntimeError(f"{sid} exceeded triangle budget: {tris} > {budget}")
    print(f"Total common kit size: {total_bytes} bytes (budget {MAX_TOTAL_BYTES} bytes)")
    if total_bytes > MAX_TOTAL_BYTES:
        raise RuntimeError(f"Common kit exceeded total byte budget: {total_bytes} > {MAX_TOTAL_BYTES}")


def render_common_previews(out_dir: Path) -> None:
    renders_dir = out_dir / "renders"
    renders_dir.mkdir(parents=True, exist_ok=True)
    for sid, (builder, use_trim) in KIT_BUILDERS.items():
        reset_scene()
        col = ensure_collection(f"Common_Preview_{sid}")
        mats = build_common_materials(out_dir, use_trim=use_trim)
        builder(mats, col)
        target, eye = {
            "common_windsock": ((0.5, 4.0, 0.0), (8.0, 5.5, 8.0)),
            "common_beacon_tower": ((0.0, 8.0, 0.0), (18.0, 11.0, 18.0)),
            "common_atc_tower": ((0.0, 16.0, 0.0), (36.0, 22.0, 36.0)),
            "common_ga_hangar": ((0.0, 4.5, 0.0), (38.0, 14.0, 30.0)),
            "common_fuel_farm": ((0.0, 2.5, 0.0), (26.0, 11.0, 24.0)),
            "common_terminal_bay": ((2.0, 5.0, 0.0), (42.0, 16.0, 36.0)),
        }[sid]
        render_eevee_views(
            views=[(renders_dir / f"{sid}_day.png", eye, target, 28.0)],
            width=960,
            height=540,
            ground_y_model=0.0,
        )
        print(f"  Rendered preview: {renders_dir / f'{sid}_day.png'}")


def parse_args() -> argparse.Namespace:
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    parser = argparse.ArgumentParser(description="Build shared modular airport kit GLBs")
    parser.add_argument("--out-dir", type=Path, default=None, help="Override output directory")
    parser.add_argument("--render-views", action="store_true", help="Render EEVEE preview PNGs per module")
    return parser.parse_args(argv)


def main() -> None:
    args = parse_args()
    assets_root = os.environ.get("VFS_ASSETS_OUT")
    if not assets_root and args.out_dir is None:
        raise RuntimeError("VFS_ASSETS_OUT is not set and --out-dir was not provided")
    out_dir = args.out_dir if args.out_dir is not None else (Path(assets_root) / "airports" / "common")
    out_dir.mkdir(parents=True, exist_ok=True)
    export_common_kit(out_dir)
    if args.render_views:
        render_common_previews(out_dir)


if __name__ == "__main__":
    main()
