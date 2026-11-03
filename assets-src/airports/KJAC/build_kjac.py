"""Headless Blender builder for the VectorFS M4 Reference Airport: KJAC (Jackson Hole Airport, WY).

Driven by `assets-src/airports/KJAC/layout.toml`. Exports both:
  1. Standalone modular airport kit `.glb` assets in `$VFS_ASSETS_OUT/airports/KJAC/kit/`:
     - `kjac_terminal.glb`       (Grand Teton timber-and-glass passenger terminal)
     - `kjac_fbo_hangar.glb`     (Jackson Hole Aviation FBO hangar + operations lounge)
     - `kjac_t_hangars.glb`      (6-bay General Aviation T-hangar row)
     - `kjac_tower_arff.glb`     (3-bay ARFF fire station + rotating aerodrome beacon tower)
     - `kjac_fuel_farm.glb`      (Jet-A & 100LL above-ground fuel storage farm)
     - `kjac_windsock.glb`       (Segmented lighted FAA windsock with `windsock_swivel` node)
     - `kjac_papi4.glb`          (4-box PAPI-4L visual glide slope indicator)
     - `kjac_taxiway_signs.glb`  (Mandatory hold-short `19-01` & taxiway `A | <- A1` lighted signs)
  2. Full reference airport scene `$VFS_ASSETS_OUT/airports/KJAC/kjac_scene.glb` (and `.blend`)
     with Runway 01/19, parallel Taxiway A, connectors A1..A6, concrete/asphalt aprons, FAA markings,
     and 4 EEVEE day/night preview renders (`--render-views`).

Usage:
  source scripts/env.sh antigravity
  # Acquire mesh lock `heavy-job` around Blender runs!
  ./assets-src/blender/run.sh assets-src/airports/KJAC/build_kjac.py -- --render-views
"""

from __future__ import annotations

import argparse
import math
import os
import sys
import tomllib
from pathlib import Path
from typing import Any, Callable, Dict, List, Optional, Sequence, Tuple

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

SIGN_ATLAS_W = 1024
SIGN_ATLAS_H = 512

SIGN_RECTS: Dict[str, Tuple[int, int, int, int]] = {
    "hold_short_19_01": (16, 16, 512, 168),
    "twy_loc_dir_a1": (528, 16, 1008, 168),
    "terminal_fascia": (16, 184, 1008, 296),
    "fbo_fascia": (16, 312, 680, 412),
    "fuel_jet_a": (696, 312, 1008, 404),
    "fuel_100ll": (696, 412, 1008, 500),
    "gate_1": (16, 424, 172, 500),
    "gate_2": (184, 424, 340, 500),
    "gate_3": (352, 424, 508, 500),
    "gate_4": (520, 424, 676, 500),
}

TRIM_ATLAS_W = 1024
TRIM_ATLAS_H = 1024

TRIM_RECTS: Dict[str, Tuple[int, int, int, int]] = {
    "roof_bronze": (16, 16, 1008, 248),
    "stone_teton": (16, 264, 1008, 504),
    "timber_cedar": (16, 520, 1008, 680),
    "timber_glulam": (16, 696, 1008, 840),
    "hangar_siding": (16, 856, 504, 1008),
    "corten_fascia": (520, 856, 1008, 1008),
}

_CACHED_CANVAS: Dict[str, PixelCanvas] = {}


def load_layout(toml_path: Optional[Path] = None) -> Dict[str, Any]:
    path = toml_path if toml_path is not None else (THIS_DIR / "layout.toml")
    with path.open("rb") as fh:
        return tomllib.load(fh)


def generate_kjac_signage_image(out_dir: Path) -> bpy.types.Image:
    """Generate a deterministic 1024x512 vector-authored airfield sign & terminal fascia texture."""
    png_path = out_dir / "kjac_signage.png"
    if "signage" in _CACHED_CANVAS and png_path.exists():
        img = bpy.data.images.load(str(png_path), check_existing=True)
        img.colorspace_settings.name = "sRGB"
        return img

    canvas = PixelCanvas(SIGN_ATLAS_W, SIGN_ATLAS_H, bg_rgb=(24, 26, 30))
    white = (246, 247, 249)
    black = (18, 20, 23)
    red_faa = (198, 36, 32)
    yellow_faa = (242, 183, 5)
    bronze_dark = (36, 32, 28)
    gold_letter = (232, 214, 178)

    # 1. Mandatory hold-short sign: white "19-01" on FAA crimson red
    x0, y0, x1, y1 = SIGN_RECTS["hold_short_19_01"]
    canvas.fill_rect(x0, y0, x1, y1, red_faa)
    canvas.stroke_rect(x0, y0, x1, y1, white, t=6)
    canvas.draw_text("19-01", (x0 + x1) * 0.5, (y0 + y1) * 0.5, 68.0, white, stroke_r=3.6)

    # 2. Taxiway location "A" (yellow on black) + direction "A1 ->" (black on yellow)
    x0, y0, x1, y1 = SIGN_RECTS["twy_loc_dir_a1"]
    mid_x = x0 + int((x1 - x0) * 0.36)
    canvas.fill_rect(x0, y0, mid_x, y1, black)
    canvas.stroke_rect(x0, y0, mid_x, y1, yellow_faa, t=5)
    canvas.draw_text("A", (x0 + mid_x) * 0.5, (y0 + y1) * 0.5, 70.0, yellow_faa, stroke_r=3.6)
    canvas.fill_rect(mid_x, y0, x1, y1, yellow_faa)
    canvas.stroke_rect(mid_x, y0, x1, y1, black, t=5)
    canvas.draw_text("A1", (mid_x + x1) * 0.5, (y0 + y1) * 0.5, 62.0, black, stroke_r=3.4)

    # 3. Terminal fascia board: "JACKSON HOLE AIRPORT"
    x0, y0, x1, y1 = SIGN_RECTS["terminal_fascia"]
    canvas.fill_rect(x0, y0, x1, y1, bronze_dark)
    canvas.stroke_rect(x0, y0, x1, y1, gold_letter, t=3)
    canvas.draw_text("JACKSON HOLE AIRPORT", (x0 + x1) * 0.5, y0 + 42.0, 34.0, gold_letter, stroke_r=2.1)
    canvas.draw_text("GRAND TETON NATIONAL PARK", (x0 + x1) * 0.5, y0 + 84.0, 18.0, white, stroke_r=1.3)

    # 4. FBO Hangar fascia: "JACKSON HOLE AVIATION"
    x0, y0, x1, y1 = SIGN_RECTS["fbo_fascia"]
    canvas.fill_rect(x0, y0, x1, y1, bronze_dark)
    canvas.stroke_rect(x0, y0, x1, y1, gold_letter, t=3)
    canvas.draw_text("JACKSON HOLE AVIATION", (x0 + x1) * 0.5, (y0 + y1) * 0.5, 28.0, gold_letter, stroke_r=1.8)

    # 5. Fuel farm Jet-A & 100LL placards
    x0, y0, x1, y1 = SIGN_RECTS["fuel_jet_a"]
    canvas.fill_rect(x0, y0, x1, y1, white)
    canvas.stroke_rect(x0, y0, x1, y1, red_faa, t=4)
    canvas.draw_text("JET-A FUEL", (x0 + x1) * 0.5, y0 + 30.0, 24.0, black, stroke_r=1.7)
    canvas.draw_text("FLAMMABLE", (x0 + x1) * 0.5, y0 + 64.0, 20.0, red_faa, stroke_r=1.5)

    x0, y0, x1, y1 = SIGN_RECTS["fuel_100ll"]
    canvas.fill_rect(x0, y0, x1, y1, white)
    canvas.stroke_rect(x0, y0, x1, y1, red_faa, t=4)
    canvas.draw_text("100LL AVGAS", (x0 + x1) * 0.5, y0 + 30.0, 24.0, red_faa, stroke_r=1.7)
    canvas.draw_text("NO SMOKING", (x0 + x1) * 0.5, y0 + 62.0, 18.0, black, stroke_r=1.4)

    # 6. Terminal boarding gate portal signs: "GATE 1" .. "GATE 4"
    for g_num in range(1, 5):
        gx0, gy0, gx1, gy1 = SIGN_RECTS[f"gate_{g_num}"]
        canvas.fill_rect(gx0, gy0, gx1, gy1, bronze_dark)
        canvas.stroke_rect(gx0, gy0, gx1, gy1, gold_letter, t=2)
        canvas.draw_text(f"GATE {g_num}", (gx0 + gx1) * 0.5, (gy0 + gy1) * 0.5, 26.0, gold_letter, stroke_r=1.8)

    _CACHED_CANVAS["signage"] = canvas
    return canvas.save_to_blender_image("kjac_signage.png", png_path)


def generate_kjac_trim_sheet_image(out_dir: Path) -> bpy.types.Image:
    """Generate a deterministic 1024x1024 architectural trim sheet (`kjac_trim_sheet.png`).

    Bands:
      1. `roof_bronze`:   Dark architectural bronze standing-seam metal roof with 32 raised seam ribs & weather banding
      2. `stone_teton`:   Grand Teton dry-stacked ashlar river-stone masonry courses with staggered mortar joints
      3. `timber_cedar`:  Western red cedar tongue-and-groove horizontal plank siding with warm grain & V-grooves
      4. `timber_glulam`: Laminated Douglas-fir glulam structural timber with glue-lamination courses
      5. `hangar_siding`: Pre-engineered corrugated box-rib metal hangar wall panels & fastener lines
      6. `corten_fascia`: Weathered Corten steel fascia plate with vertical weld seams & warm oxide patina
    """
    png_path = out_dir / "kjac_trim_sheet.png"
    if "trim_sheet" in _CACHED_CANVAS and png_path.exists():
        img = bpy.data.images.load(str(png_path), check_existing=True)
        img.colorspace_settings.name = "sRGB"
        return img

    canvas = PixelCanvas(TRIM_ATLAS_W, TRIM_ATLAS_H, bg_rgb=(32, 30, 28))

    # 1. `roof_bronze` standing-seam roof sheet (16, 16, 1008, 248)
    rx0, ry0, rx1, ry1 = TRIM_RECTS["roof_bronze"]
    canvas.fill_rect(rx0, ry0, rx1, ry1, (44, 41, 38))
    # Subtle horizontal weather runoff bands
    for wy in range(ry0, ry1, 12):
        tone = 42 + ((wy * 7) % 6)
        canvas.fill_rect(rx0, wy, rx1, min(ry1, wy + 6), (tone, tone - 3, tone - 5))
    # 32 vertical standing-seam ribs with dark shadow trough and metallic highlight
    seam_step = (rx1 - rx0) // 32
    for s_idx in range(33):
        sx = rx0 + s_idx * seam_step
        canvas.fill_rect(max(rx0, sx - 3), ry0, sx, ry1, (24, 22, 20))
        canvas.fill_rect(sx, ry0, min(rx1, sx + 3), ry1, (72, 67, 61))
    # Horizontal snow-guard clamping bar across lower eave third
    eave_y = ry0 + int((ry1 - ry0) * 0.78)
    canvas.fill_rect(rx0, eave_y - 3, rx1, eave_y + 3, (64, 59, 54))

    # 2. `stone_teton` dry-stacked ashlar masonry (16, 264, 1008, 504)
    sx0, sy0, sx1, sy1 = TRIM_RECTS["stone_teton"]
    mortar_rgb = (54, 52, 49)
    canvas.fill_rect(sx0, sy0, sx1, sy1, mortar_rgb)
    stone_palette = [
        (98, 95, 89),
        (86, 84, 80),
        (110, 104, 95),
        (78, 77, 74),
        (104, 96, 86),
        (91, 90, 86),
    ]
    courses = 8
    course_h = (sy1 - sy0) // courses
    for c_idx in range(courses):
        cy0 = sy0 + c_idx * course_h + 2
        cy1 = min(sy1 - 2, sy0 + (c_idx + 1) * course_h - 2)
        bx = sx0 + 2
        b_idx = 0
        while bx < sx1 - 4:
            bw = 54 + ((c_idx * 37 + b_idx * 53) % 68)
            bx1 = min(sx1 - 2, bx + bw)
            col_rgb = stone_palette[(c_idx * 5 + b_idx * 3) % len(stone_palette)]
            canvas.fill_rect(bx, cy0, bx1 - 3, cy1, col_rgb)
            # Subtle top chisel highlight & bottom shadow lip on each stone block
            hi_rgb = (min(255, col_rgb[0] + 14), min(255, col_rgb[1] + 13), min(255, col_rgb[2] + 12))
            sh_rgb = (max(0, col_rgb[0] - 16), max(0, col_rgb[1] - 16), max(0, col_rgb[2] - 15))
            canvas.fill_rect(bx, cy0, bx1 - 3, min(cy1, cy0 + 3), hi_rgb)
            canvas.fill_rect(bx, max(cy0, cy1 - 3), bx1 - 3, cy1, sh_rgb)
            bx = bx1 + 2
            b_idx += 1

    # 3. `timber_cedar` tongue-and-groove horizontal plank siding (16, 520, 1008, 680)
    tx0, ty0, tx1, ty1 = TRIM_RECTS["timber_cedar"]
    canvas.fill_rect(tx0, ty0, tx1, ty1, (112, 73, 44))
    plank_rows = 8
    plank_h = (ty1 - ty0) // plank_rows
    cedar_tones = [
        (118, 76, 46),
        (106, 68, 41),
        (126, 82, 50),
        (112, 72, 44),
    ]
    for p_idx in range(plank_rows):
        py0 = ty0 + p_idx * plank_h
        py1 = min(ty1, py0 + plank_h)
        c_rgb = cedar_tones[p_idx % len(cedar_tones)]
        canvas.fill_rect(tx0, py0 + 2, tx1, py1 - 2, c_rgb)
        # V-groove shadow joint between planks
        canvas.fill_rect(tx0, py0, tx1, min(ty1, py0 + 2), (58, 36, 22))
        # Fine wood-grain streaks along plank
        grain_y = py0 + plank_h // 2
        canvas.fill_rect(tx0, grain_y, tx1, min(py1 - 2, grain_y + 2), (c_rgb[0] - 8, c_rgb[1] - 6, c_rgb[2] - 4))
        # Staggered butt joint
        joint_x = tx0 + 120 + ((p_idx * 230) % (tx1 - tx0 - 240))
        canvas.fill_rect(joint_x, py0 + 2, joint_x + 2, py1 - 2, (64, 40, 24))

    # 4. `timber_glulam` structural laminated Douglas-fir timber (16, 696, 1008, 840)
    gx0, gy0, gx1, gy1 = TRIM_RECTS["timber_glulam"]
    canvas.fill_rect(gx0, gy0, gx1, gy1, (138, 91, 55))
    lam_rows = 12
    lam_h = (gy1 - gy0) // lam_rows
    for l_idx in range(lam_rows):
        ly0 = gy0 + l_idx * lam_h
        ly1 = min(gy1, ly0 + lam_h)
        delta = ((l_idx * 11) % 13) - 6
        lam_rgb = (138 + delta, 91 + delta // 2, 55 + delta // 3)
        canvas.fill_rect(gx0, ly0 + 1, gx1, ly1 - 1, lam_rgb)
        canvas.fill_rect(gx0, ly0, gx1, min(gy1, ly0 + 1), (92, 58, 34))

    # 5. `hangar_siding` corrugated box-rib metal wall panels (16, 856, 504, 1008)
    hx0, hy0, hx1, hy1 = TRIM_RECTS["hangar_siding"]
    canvas.fill_rect(hx0, hy0, hx1, hy1, (102, 106, 112))
    rib_step = 16
    for rx in range(hx0, hx1 - 6, rib_step):
        canvas.fill_rect(rx, hy0, rx + 4, hy1, (122, 127, 134))
        canvas.fill_rect(rx + 4, hy0, rx + 7, hy1, (76, 80, 86))
    for gy in (hy0 + 48, hy0 + 104):
        canvas.fill_rect(hx0, gy, hx1, gy + 3, (82, 86, 92))

    # 6. `corten_fascia` weathered Corten steel fascia plate (520, 856, 1008, 1008)
    cx0, cy0, cx1, cy1 = TRIM_RECTS["corten_fascia"]
    canvas.fill_rect(cx0, cy0, cx1, cy1, (64, 45, 38))
    for py in range(cy0 + 6, cy1 - 6, 14):
        patina = (72 + (py % 9), 49 + (py % 7), 40 + (py % 5))
        canvas.fill_rect(cx0 + 4, py, cx1 - 4, min(cy1 - 4, py + 7), patina)
    # Top and bottom drip-edge flanges + vertical plate seam
    canvas.fill_rect(cx0, cy0, cx1, cy0 + 6, (88, 62, 50))
    canvas.fill_rect(cx0, cy1 - 6, cx1, cy1, (38, 26, 22))
    for seam_x in range(cx0 + 96, cx1 - 32, 112):
        canvas.fill_rect(seam_x, cy0, seam_x + 3, cy1, (42, 29, 24))
        canvas.fill_rect(seam_x + 3, cy0, seam_x + 5, cy1, (84, 58, 48))

    _CACHED_CANVAS["trim_sheet"] = canvas
    return canvas.save_to_blender_image("kjac_trim_sheet.png", png_path)


_MATERIAL_UV_SUBRECT: Dict[str, Tuple[float, float, float, float]] = {}


def make_direct_uv_subrect_material(
    mat_name: str,
    image: bpy.types.Image,
    atlas_w: float,
    atlas_h: float,
    rect_top_down: Tuple[float, float, float, float],
    roughness: float = 0.25,
    metallic: float = 0.0,
    emission_strength: float = 0.0,
) -> bpy.types.Material:
    """Create a Principled BSDF material whose UV subrect is baked directly into mesh TEXCOORD_0 UVs.

    Connecting `UV -> ShaderNodeTexImage` directly without `ShaderNodeMapping` ensures Blender's
    glTF 2.0 exporter writes standard materials without `KHR_texture_transform`, while native
    `vfs-model` (and Blender EEVEE) samples the exact atlas band via vertex UVs.
    """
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
    """Map normalized `[0, 1]^2` UVs into the material's baked atlas subrect if present."""
    sub = _MATERIAL_UV_SUBRECT.get(material.name)
    if sub is None:
        return [(float(u), float(v)) for u, v in norm_uvs]
    loc_u, loc_v, scale_u, scale_v = sub
    return [(loc_u + float(u) * scale_u, loc_v + float(v) * scale_v) for u, v in norm_uvs]


def build_kjac_materials(out_dir: Path) -> Dict[str, bpy.types.Material]:
    _MATERIAL_UV_SUBRECT.clear()
    trim_img = generate_kjac_trim_sheet_image(out_dir)

    def trim_mat(key: str, roughness: float, metallic: float) -> bpy.types.Material:
        r = TRIM_RECTS[key]
        return make_direct_uv_subrect_material(
            mat_name=key,
            image=trim_img,
            atlas_w=float(TRIM_ATLAS_W),
            atlas_h=float(TRIM_ATLAS_H),
            rect_top_down=(float(r[0]), float(r[1]), float(r[2]), float(r[3])),
            roughness=roughness,
            metallic=metallic,
            emission_strength=0.0,
        )

    mats: Dict[str, bpy.types.Material] = {
        "timber_cedar": trim_mat("timber_cedar", roughness=0.72, metallic=0.0),
        "timber_glulam": trim_mat("timber_glulam", roughness=0.64, metallic=0.0),
        "stone_teton": trim_mat("stone_teton", roughness=0.88, metallic=0.0),
        "corten_fascia": trim_mat("corten_fascia", roughness=0.62, metallic=0.35),
        "roof_bronze": trim_mat("roof_bronze", roughness=0.50, metallic=0.48),
        "hangar_siding": trim_mat("hangar_siding", roughness=0.56, metallic=0.42),
        "hangar_door_slate": make_pbr_material("hangar_door_slate", "#373B42", roughness=0.52, metallic=0.38),
        "mullion_dark": make_pbr_material("mullion_dark", "#1D2024", roughness=0.42, metallic=0.65),
        "curtain_glass": make_pbr_material(
            "curtain_glass",
            "#14222E",
            roughness=0.06,
            metallic=0.18,
            alpha=0.72,
            coat_weight=0.90,
            emission_hex="#FFDCA8",
            emission_strength=0.14,
        ),
        "concourse_warm": make_pbr_material(
            "concourse_warm",
            "#C89D66",
            roughness=0.55,
            metallic=0.0,
            emission_hex="#FFC978",
            emission_strength=0.65,
        ),
        "teton_sage_ground": make_pbr_material("teton_sage_ground", "#3B4235", roughness=0.94, metallic=0.0),
        "arff_red": make_pbr_material("arff_red", "#B82924", roughness=0.38, metallic=0.15),
        "tank_white": make_pbr_material("tank_white", "#E8EAED", roughness=0.36, metallic=0.25),
        "steel_galv": make_pbr_material("steel_galv", "#9BA2AB", roughness=0.44, metallic=0.82),
        "safety_orange": make_pbr_material("safety_orange", "#E8591C", roughness=0.46, metallic=0.05),
        "safety_white": make_pbr_material("safety_white", "#F2F4F7", roughness=0.48, metallic=0.0),
        "sign_cabinet_black": make_pbr_material("sign_cabinet_black", "#181A1E", roughness=0.55, metallic=0.25),
        "asphalt_rwy": make_pbr_material("asphalt_rwy", "#2B2D31", roughness=0.88, metallic=0.0),
        "asphalt_twy": make_pbr_material("asphalt_twy", "#33363B", roughness=0.86, metallic=0.0),
        "concrete_apron": make_pbr_material("concrete_apron", "#7C8085", roughness=0.80, metallic=0.0),
        "marking_white": make_pbr_material("marking_white", "#EAECEF", roughness=0.65, metallic=0.0),
        "marking_yellow": make_pbr_material("marking_yellow", "#E5B217", roughness=0.62, metallic=0.0),
        "emit_Flood_white": make_pbr_material(
            "emit_flood_white",
            "#FFF9EB",
            roughness=0.15,
            metallic=0.0,
            emission_hex="#FFF4D9",
            emission_strength=4.5,
        ),
        "emit_papi_white": make_pbr_material(
            "emit_papi_white",
            "#FFF8E7",
            roughness=0.12,
            metallic=0.0,
            emission_hex="#FFF4D2",
            emission_strength=6.0,
        ),
        "emit_papi_red": make_pbr_material(
            "emit_papi_red",
            "#FF2A1A",
            roughness=0.12,
            metallic=0.0,
            emission_hex="#FF2211",
            emission_strength=6.0,
        ),
        "emit_beacon_green": make_pbr_material(
            "emit_beacon_green",
            "#2CE66B",
            roughness=0.12,
            metallic=0.0,
            emission_hex="#26F068",
            emission_strength=5.5,
        ),
        "emit_twy_blue": make_pbr_material(
            "emit_twy_blue",
            "#3B82F6",
            roughness=0.15,
            metallic=0.0,
            emission_hex="#3B82F6",
            emission_strength=4.0,
        ),
    }

    sign_img = generate_kjac_signage_image(out_dir)
    for key, rect in SIGN_RECTS.items():
        em = 0.85 if key in ("hold_short_19_01", "twy_loc_dir_a1") else 0.18
        mats[f"sign_{key}"] = make_direct_uv_subrect_material(
            mat_name=f"mat_sign_{key}",
            image=sign_img,
            atlas_w=float(SIGN_ATLAS_W),
            atlas_h=float(SIGN_ATLAS_H),
            rect_top_down=(float(rect[0]), float(rect[1]), float(rect[2]), float(rect[3])),
            roughness=0.35,
            metallic=0.05,
            emission_strength=em,
        )
    return mats


def transform_pt(pt: Vec3, offset: Vec3, yaw_deg: float) -> Vec3:
    if abs(yaw_deg) < 1e-6:
        return (pt[0] + offset[0], pt[1] + offset[1], pt[2] + offset[2])
    rad = math.radians(yaw_deg)
    c, s = math.cos(rad), math.sin(rad)
    # Yaw around +Y (up): +X -> +Z for positive angle
    rx = pt[0] * c - pt[2] * s
    rz = pt[0] * s + pt[2] * c
    return (rx + offset[0], pt[1] + offset[1], rz + offset[2])


_BOX_FACE_LOOP_UVS: Tuple[UV2, ...] = (
    # Face 0: (0, 3, 2, 1) -Z face
    (0.0, 0.0),
    (0.0, 1.0),
    (1.0, 1.0),
    (1.0, 0.0),
    # Face 1: (4, 5, 6, 7) +Z face
    (0.0, 0.0),
    (1.0, 0.0),
    (1.0, 1.0),
    (0.0, 1.0),
    # Face 2: (0, 1, 5, 4) -Y bottom face
    (0.0, 0.0),
    (1.0, 0.0),
    (1.0, 1.0),
    (0.0, 1.0),
    # Face 3: (2, 3, 7, 6) +Y top face
    (0.0, 0.0),
    (1.0, 0.0),
    (1.0, 1.0),
    (0.0, 1.0),
    # Face 4: (0, 4, 7, 3) -X face
    (0.0, 0.0),
    (1.0, 0.0),
    (1.0, 1.0),
    (0.0, 1.0),
    # Face 5: (1, 2, 6, 5) +X face
    (1.0, 0.0),
    (1.0, 1.0),
    (0.0, 1.0),
    (0.0, 0.0),
)


def make_box(
    name: str,
    size_model: Vec3,
    center_local: Vec3,
    material: bpy.types.Material,
    col: bpy.types.Collection,
    offset: Vec3 = (0.0, 0.0, 0.0),
    yaw_deg: float = 0.0,
    parent: Optional[bpy.types.Object] = None,
) -> bpy.types.Object:
    hx, hy, hz = size_model[0] * 0.5, size_model[1] * 0.5, size_model[2] * 0.5
    cx, cy, cz = center_local
    raw_verts: List[Vec3] = [
        (cx - hx, cy - hy, cz - hz),
        (cx + hx, cy - hy, cz - hz),
        (cx + hx, cy + hy, cz - hz),
        (cx - hx, cy + hy, cz - hz),
        (cx - hx, cy - hy, cz + hz),
        (cx + hx, cy - hy, cz + hz),
        (cx + hx, cy + hy, cz + hz),
        (cx - hx, cy + hy, cz + hz),
    ]
    verts = [transform_pt(v, offset, yaw_deg) for v in raw_verts]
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
    offset: Vec3 = (0.0, 0.0, 0.0),
    yaw_deg: float = 0.0,
    parent: Optional[bpy.types.Object] = None,
    cap_ends: bool = True,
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
            local_pt = (
                pt[0] + rad * (ca * u[0] + sa * w[0]),
                pt[1] + rad * (ca * u[1] + sa * w[1]),
                pt[2] + rad * (ca * u[2] + sa * w[2]),
            )
            ring.append(transform_pt(local_pt, offset, yaw_deg))
            uvs.append((s / segments, float(row_idx)))
        rings.append(ring)
    verts = [pt for ring in rings for pt in ring]
    faces = build_grid_faces(2, segments, closed_cols=True, flip=True, cap_ends=cap_ends)
    mapped_uvs = map_uvs_for_material(material, uvs)
    return create_mesh_object(name, verts, faces, material, col, parent=parent, smooth=True, vert_uvs=mapped_uvs)


def make_sign_quad_plus_x(
    name: str,
    x_pos: float,
    y0: float,
    y1: float,
    z0: float,
    z1: float,
    material: bpy.types.Material,
    col: bpy.types.Collection,
    offset: Vec3 = (0.0, 0.0, 0.0),
    yaw_deg: float = 0.0,
) -> bpy.types.Object:
    """Create a +X-facing vertical sign/fascia quad with baked subrect UVs."""
    raw = [
        (x_pos, y0, z1),
        (x_pos, y0, z0),
        (x_pos, y1, z0),
        (x_pos, y1, z1),
    ]
    verts = [transform_pt(v, offset, yaw_deg) for v in raw]
    uvs: List[UV2] = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
    mapped_uvs = map_uvs_for_material(material, uvs)
    return create_mesh_object(name, verts, [(0, 1, 2, 3)], material, col, smooth=False, vert_uvs=mapped_uvs)


def build_kjac_terminal(
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
    offset: Vec3 = (0.0, 0.0, 0.0),
    yaw_deg: float = 0.0,
    prefix: str = "terminal",
) -> None:
    """Build KJAC's signature Grand Teton timber-and-glass passenger terminal (footprint 36 x 136 m, height 9.2 m).

    Primary airside facade faces +X (`x = +14.0 m` with colonnade out to `x = +18.0 m`); ground at `y = 0.0`.
    """
    # Base stone plinth & recessed warm interior concourse core (touches y = 0.0)
    make_box(f"{prefix}_plinth_slab", (30.0, 0.45, 132.0), (0.0, 0.225, 0.0), mats["stone_teton"], col, offset, yaw_deg)
    make_box(f"{prefix}_interior_concourse", (18.0, 6.0, 120.0), (-2.2, 3.30, 0.0), mats["concourse_warm"], col, offset, yaw_deg)

    # Airside & landside architectural bronze-tinted glass curtainwall volumes
    make_box(f"{prefix}_curtainwall_main", (26.8, 6.6, 128.0), (0.0, 3.75, 0.0), mats["curtain_glass"], col, offset, yaw_deg)

    # 25 vertical mullion frames + 3 horizontal transom bars across the 128 m airside facade
    for idx in range(25):
        zz = -60.0 + idx * 5.0
        make_box(
            f"{prefix}_mullion_{idx:02d}",
            (0.32, 6.65, 0.22),
            (13.48, 3.75, zz),
            mats["mullion_dark"],
            col,
            offset,
            yaw_deg,
        )
    for t_idx, ty in enumerate((2.40, 5.15, 6.95)):
        make_box(
            f"{prefix}_transom_{t_idx}",
            (0.34, 0.24, 128.2),
            (13.50, ty, 0.0),
            mats["mullion_dark"],
            col,
            offset,
            yaw_deg,
        )

    # 11 signature Grand Teton glulam timber portal bents & stone piers along the airside colonnade
    for b_idx in range(11):
        zz = -60.0 + b_idx * 12.0
        # Airside stone masonry pier base (y = 0..2.2 m)
        make_box(
            f"{prefix}_stone_pier_air_{b_idx:02d}",
            (1.65, 2.20, 1.85),
            (16.2, 1.10, zz),
            mats["stone_teton"],
            col,
            offset,
            yaw_deg,
        )
        # Landside stone masonry pier base
        make_box(
            f"{prefix}_stone_pier_land_{b_idx:02d}",
            (1.65, 2.20, 1.85),
            (-15.5, 1.10, zz),
            mats["stone_teton"],
            col,
            offset,
            yaw_deg,
        )
        # Twin glulam timber columns rising from each stone pier to the overhanging roof beam
        for dy_side, s_tag in ((-0.38, "l"), (0.38, "r")):
            make_box(
                f"{prefix}_timber_col_air_{b_idx:02d}_{s_tag}",
                (0.55, 5.40, 0.28),
                (16.2, 4.90, zz + dy_side),
                mats["timber_glulam"],
                col,
                offset,
                yaw_deg,
            )
            make_box(
                f"{prefix}_timber_col_land_{b_idx:02d}_{s_tag}",
                (0.55, 4.90, 0.28),
                (-15.5, 4.65, zz + dy_side),
                mats["timber_glulam"],
                col,
                offset,
                yaw_deg,
            )
        # Transverse glulam roof rafter beam spanning 36 m from landside to airside eave
        make_box(
            f"{prefix}_glulam_rafter_{b_idx:02d}",
            (36.0, 0.85, 0.48),
            (0.0, 7.65, zz),
            mats["timber_glulam"],
            col,
            offset,
            yaw_deg,
        )

    # Overhanging low-slope standing-seam bronze roof deck, warm cedar soffit & Corten fascia
    make_box(f"{prefix}_roof_soffit", (34.8, 0.18, 134.8), (0.0, 7.92, 0.0), mats["timber_cedar"], col, offset, yaw_deg)
    make_box(f"{prefix}_roof_deck", (35.6, 0.55, 136.0), (0.0, 8.25, 0.0), mats["roof_bronze"], col, offset, yaw_deg)
    make_box(f"{prefix}_fascia_trim", (36.0, 0.68, 136.4), (0.0, 8.42, 0.0), mats["corten_fascia"], col, offset, yaw_deg)

    # 3D standing-seam roof battens across the 136 m terminal roof deck & alpine snow-guard rails along both eaves
    for r_idx in range(27):
        rz = -65.0 + r_idx * 5.0
        make_box(
            f"{prefix}_roof_batten_{r_idx:02d}",
            (35.2, 0.09, 0.16),
            (0.0, 8.56, rz),
            mats["corten_fascia"],
            col,
            offset,
            yaw_deg,
        )
    for e_side, e_tag in ((-1.0, "land"), (1.0, "air")):
        ex = e_side * 17.1
        make_box(
            f"{prefix}_snow_guard_rail_{e_tag}",
            (0.10, 0.14, 134.0),
            (ex, 8.66, 0.0),
            mats["steel_galv"],
            col,
            offset,
            yaw_deg,
        )

    # Four apron floodlight luminaires mounted under the airside colonnade eave
    for fl_idx, fz in enumerate((-48.0, -16.0, 16.0, 48.0)):
        make_box(
            f"{prefix}_eave_flood_{fl_idx}",
            (0.85, 0.28, 1.60),
            (17.1, 7.82, fz),
            mats["emit_Flood_white"],
            col,
            offset,
            yaw_deg,
        )

    # Raised central departure hall clerestory monitor (y = 8.5 .. 9.2 m) with skylight mullions
    make_box(f"{prefix}_clerestory_glass", (11.5, 0.65, 58.0), (1.0, 8.75, 0.0), mats["curtain_glass"], col, offset, yaw_deg)
    make_box(f"{prefix}_clerestory_roof", (13.2, 0.28, 60.0), (1.0, 9.06, 0.0), mats["roof_bronze"], col, offset, yaw_deg)
    for cm_idx in range(13):
        cmz = -28.8 + cm_idx * 4.8
        make_box(
            f"{prefix}_clerestory_mullion_{cm_idx:02d}",
            (13.0, 0.08, 0.14),
            (1.0, 9.23, cmz),
            mats["mullion_dark"],
            col,
            offset,
            yaw_deg,
        )

    # Packaged rooftop HVAC mechanical units on acoustic isolation curbs (back-of-house roof zone)
    for h_idx, hz in enumerate((-44.0, 0.0, 44.0)):
        make_box(
            f"{prefix}_hvac_curb_{h_idx}",
            (3.6, 0.28, 4.8),
            (-9.6, 8.66, hz),
            mats["corten_fascia"],
            col,
            offset,
            yaw_deg,
        )
        make_box(
            f"{prefix}_hvac_unit_{h_idx}",
            (3.2, 0.72, 4.2),
            (-9.6, 9.16, hz),
            mats["steel_galv"],
            col,
            offset,
            yaw_deg,
        )

    # Four timber-and-stone airside boarding gate vestibule portals (Gates 1..4) with illuminated GATE signs
    for g_idx, gz in enumerate((-42.0, -14.0, 14.0, 42.0)):
        g_num = g_idx + 1
        make_box(
            f"{prefix}_gate_portal_{g_num}",
            (4.2, 4.2, 5.6),
            (15.2, 2.10, gz),
            mats["timber_cedar"],
            col,
            offset,
            yaw_deg,
        )
        make_box(
            f"{prefix}_gate_canopy_{g_num}",
            (5.4, 0.35, 6.4),
            (15.6, 4.35, gz),
            mats["corten_fascia"],
            col,
            offset,
            yaw_deg,
        )
        make_sign_quad_plus_x(
            f"{prefix}_gate_sign_{g_num}",
            18.32,
            4.20,
            4.52,
            gz - 1.10,
            gz + 1.10,
            mats[f"sign_gate_{g_num}"],
            col,
            offset,
            yaw_deg,
        )

    # Airside terminal name fascia board ("JACKSON HOLE AIRPORT / GRAND TETON NATIONAL PARK")
    make_sign_quad_plus_x(
        f"{prefix}_sign_fascia",
        18.04,
        8.08,
        8.76,
        -16.0,
        16.0,
        mats["sign_terminal_fascia"],
        col,
        offset,
        yaw_deg,
    )


def build_kjac_fbo_hangar(
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
    offset: Vec3 = (0.0, 0.0, 0.0),
    yaw_deg: float = 0.0,
    prefix: str = "fbo",
) -> None:
    """Build Jackson Hole Aviation FBO executive hangar + glass pilot lounge (34 x 56 m, height 11.4 m)."""
    # Main high-bay hangar volume (z = -18 .. +28 m)
    make_box(f"{prefix}_foundation", (32.0, 0.40, 56.0), (0.0, 0.20, 0.0), mats["stone_teton"], col, offset, yaw_deg)
    make_box(f"{prefix}_wainscot", (30.4, 2.40, 44.0), (0.0, 1.20, 5.0), mats["timber_cedar"], col, offset, yaw_deg)
    make_box(f"{prefix}_hangar_body", (30.0, 9.80, 43.6), (0.0, 5.30, 5.0), mats["hangar_siding"], col, offset, yaw_deg)

    # Gabled bronze roof (stepped ridge reaching 11.4 m) with standing-seam battens, skylights & snow guards
    make_box(f"{prefix}_roof_lower", (32.8, 0.55, 45.6), (0.0, 10.35, 5.0), mats["roof_bronze"], col, offset, yaw_deg)
    make_box(f"{prefix}_roof_ridge", (18.0, 0.65, 45.2), (0.0, 10.95, 5.0), mats["roof_bronze"], col, offset, yaw_deg)
    for fb_idx in range(10):
        fbz = -15.25 + fb_idx * 4.5
        make_box(
            f"{prefix}_roof_batten_{fb_idx:02d}",
            (32.4, 0.08, 0.14),
            (0.0, 10.66, fbz),
            mats["corten_fascia"],
            col,
            offset,
            yaw_deg,
        )
    for sk_side, sk_tag in ((-1.0, "w"), (1.0, "e")):
        make_box(
            f"{prefix}_roof_skylight_{sk_tag}",
            (2.8, 0.08, 38.0),
            (sk_side * 11.2, 10.66, 5.0),
            mats["curtain_glass"],
            col,
            offset,
            yaw_deg,
        )
    make_box(
        f"{prefix}_eave_snow_guard",
        (0.10, 0.14, 44.8),
        (15.9, 10.70, 5.0),
        mats["steel_galv"],
        col,
        offset,
        yaw_deg,
    )

    # 6-panel bifold hangar door facing +X (`x = +15.2 m`, `y = 0.2..8.2 m`, `z = -12..+22 m`)
    for d_idx in range(6):
        dz = -9.15 + d_idx * 5.5
        make_box(
            f"{prefix}_bifold_door_{d_idx}",
            (0.35, 7.80, 5.35),
            (15.15, 4.10, dz),
            mats["hangar_door_slate"],
            col,
            offset,
            yaw_deg,
        )
        make_box(
            f"{prefix}_door_glazing_{d_idx}",
            (0.40, 1.40, 4.60),
            (15.18, 5.80, dz),
            mats["curtain_glass"],
            col,
            offset,
            yaw_deg,
        )

    # South FBO pilot operations lounge wing (z = -28 .. -16 m) with rooftop HVAC package unit
    make_box(f"{prefix}_lounge_body", (22.0, 5.20, 12.5), (3.5, 2.60, -21.5), mats["timber_cedar"], col, offset, yaw_deg)
    make_box(f"{prefix}_lounge_glass", (20.4, 3.80, 11.2), (4.6, 2.40, -21.5), mats["curtain_glass"], col, offset, yaw_deg)
    make_box(f"{prefix}_lounge_roof", (24.5, 0.48, 14.0), (3.8, 5.40, -21.5), mats["corten_fascia"], col, offset, yaw_deg)
    make_box(f"{prefix}_lounge_hvac", (2.6, 0.68, 3.2), (-2.0, 5.98, -21.5), mats["steel_galv"], col, offset, yaw_deg)

    # FBO fascia sign above hangar door ("JACKSON HOLE AVIATION")
    make_sign_quad_plus_x(
        f"{prefix}_sign_fascia",
        15.25,
        8.60,
        9.75,
        -7.0,
        17.0,
        mats["sign_fbo_fascia"],
        col,
        offset,
        yaw_deg,
    )

    # Three apron floodlight hood fixtures above the hangar door
    for fl_idx, fz in enumerate((-8.0, 5.0, 18.0)):
        make_box(
            f"{prefix}_flood_hood_{fl_idx}",
            (0.95, 0.35, 1.40),
            (15.55, 9.95, fz),
            mats["emit_Flood_white"],
            col,
            offset,
            yaw_deg,
        )


def build_kjac_t_hangars(
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
    offset: Vec3 = (0.0, 0.0, 0.0),
    yaw_deg: float = 0.0,
    prefix: str = "thangar",
) -> None:
    """Build a 6-bay General Aviation nested T-hangar building (18 x 72 m, height 5.4 m)."""
    make_box(f"{prefix}_slab", (18.0, 0.30, 72.0), (0.0, 0.15, 0.0), mats["stone_teton"], col, offset, yaw_deg)
    make_box(f"{prefix}_wainscot", (17.2, 1.40, 71.2), (0.0, 0.85, 0.0), mats["timber_cedar"], col, offset, yaw_deg)
    make_box(f"{prefix}_walls", (16.8, 4.60, 70.8), (0.0, 2.60, 0.0), mats["hangar_siding"], col, offset, yaw_deg)
    make_box(f"{prefix}_roof", (18.0, 0.45, 72.0), (0.0, 5.12, 0.0), mats["roof_bronze"], col, offset, yaw_deg)
    for tr_idx in range(13):
        trz = -34.8 + tr_idx * 5.8
        make_box(
            f"{prefix}_roof_batten_{tr_idx:02d}",
            (17.6, 0.07, 0.12),
            (0.0, 5.38, trz),
            mats["corten_fascia"],
            col,
            offset,
            yaw_deg,
        )
    for cup_idx, cup_z in enumerate((-23.2, 0.0, 23.2)):
        make_box(
            f"{prefix}_ridge_cupola_{cup_idx}",
            (1.40, 0.42, 1.80),
            (0.0, 5.55, cup_z),
            mats["corten_fascia"],
            col,
            offset,
            yaw_deg,
        )

    for bay in range(6):
        bz = -29.0 + bay * 11.6
        make_box(
            f"{prefix}_door_bay_{bay + 1}",
            (0.30, 4.10, 9.80),
            (8.45, 2.25, bz),
            mats["hangar_door_slate"],
            col,
            offset,
            yaw_deg,
        )


def build_kjac_tower_arff(
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
    offset: Vec3 = (0.0, 0.0, 0.0),
    yaw_deg: float = 0.0,
    prefix: str = "arff",
    include_joint: bool = True,
) -> None:
    """Build 3-bay ARFF fire station + timber-and-stone airfield beacon tower (24 x 38 m, height 17.5 m)."""
    # 3-bay ARFF apparatus hall (y = 0..6.4 m) with standing-seam roof battens & exhaust stacks
    make_box(f"{prefix}_plinth", (22.0, 0.35, 36.0), (0.0, 0.175, 0.0), mats["stone_teton"], col, offset, yaw_deg)
    make_box(f"{prefix}_station_body", (20.0, 5.80, 28.0), (0.0, 3.05, -3.5), mats["timber_cedar"], col, offset, yaw_deg)
    make_box(f"{prefix}_station_roof", (21.6, 0.48, 29.6), (0.0, 6.16, -3.5), mats["roof_bronze"], col, offset, yaw_deg)
    for ab_idx in range(7):
        abz = -16.5 + ab_idx * 4.3
        make_box(
            f"{prefix}_roof_batten_{ab_idx}",
            (21.2, 0.07, 0.12),
            (0.0, 6.43, abz),
            mats["corten_fascia"],
            col,
            offset,
            yaw_deg,
        )
    for ex_idx, ex_z in enumerate((-9.5, 1.5)):
        make_cylinder(
            f"{prefix}_exhaust_stack_{ex_idx}",
            (-4.5, 6.40, ex_z),
            (-4.5, 7.15, ex_z),
            0.22,
            0.20,
            10,
            mats["steel_galv"],
            col,
            offset,
            yaw_deg,
        )

    for bay, bz in enumerate((-11.5, -3.5, 4.5)):
        make_box(
            f"{prefix}_bay_door_{bay + 1}",
            (0.32, 4.40, 5.20),
            (10.05, 2.35, bz),
            mats["arff_red"],
            col,
            offset,
            yaw_deg,
        )
        make_box(
            f"{prefix}_bay_window_{bay + 1}",
            (0.38, 1.30, 4.40),
            (10.08, 3.20, bz),
            mats["curtain_glass"],
            col,
            offset,
            yaw_deg,
        )

    # Timber & stone observation / aerodrome beacon tower on north end (`z = +13.0 m`) with catwalk guardrails
    make_box(f"{prefix}_tower_base", (6.8, 5.50, 6.8), (2.0, 2.75, 13.0), mats["stone_teton"], col, offset, yaw_deg)
    make_box(f"{prefix}_tower_shaft", (5.6, 6.80, 5.6), (2.0, 8.90, 13.0), mats["timber_glulam"], col, offset, yaw_deg)
    make_box(f"{prefix}_tower_catwalk", (7.8, 0.35, 7.8), (2.0, 12.40, 13.0), mats["corten_fascia"], col, offset, yaw_deg)
    for rail_side, r_tag in ((-3.75, "s"), (3.75, "n")):
        make_box(
            f"{prefix}_catwalk_rail_z_{r_tag}",
            (7.6, 0.08, 0.08),
            (2.0, 13.45, 13.0 + rail_side),
            mats["steel_galv"],
            col,
            offset,
            yaw_deg,
        )
        make_box(
            f"{prefix}_catwalk_rail_x_{r_tag}",
            (0.08, 0.08, 7.6),
            (2.0 + rail_side, 13.45, 13.0),
            mats["steel_galv"],
            col,
            offset,
            yaw_deg,
        )
    make_box(f"{prefix}_tower_cab_glass", (6.2, 2.80, 6.2), (2.0, 13.95, 13.0), mats["curtain_glass"], col, offset, yaw_deg)
    make_box(f"{prefix}_tower_roof", (7.4, 0.42, 7.4), (2.0, 15.55, 13.0), mats["roof_bronze"], col, offset, yaw_deg)
    make_cylinder(
        f"{prefix}_beacon_mast",
        (2.0, 15.75, 13.0),
        (2.0, 16.85, 13.0),
        0.18,
        0.14,
        12,
        mats["steel_galv"],
        col,
        offset,
        yaw_deg,
    )

    beacon_pos = transform_pt((2.0, 17.05, 13.0), offset, yaw_deg)
    if include_joint:
        beacon_pivot = create_joint_pivot(
            name="beacon_head",
            world_pos_model=beacon_pos,
            axis_model=(0.0, 1.0, 0.0),
            collection=col,
            joint_kind="revolute",
        )
        make_cylinder(
            f"{prefix}_beacon_drum",
            (-0.42, 0.0, 0.0),
            (0.42, 0.0, 0.0),
            0.32,
            0.32,
            16,
            mats["mullion_dark"],
            col,
            parent=beacon_pivot,
        )
        make_box(
            f"{prefix}_beacon_lens_white",
            (0.12, 0.44, 0.44),
            (0.42, 0.0, 0.0),
            mats["emit_Flood_white"],
            col,
            parent=beacon_pivot,
        )
        make_box(
            f"{prefix}_beacon_lens_green",
            (0.12, 0.44, 0.44),
            (-0.42, 0.0, 0.0),
            mats["emit_beacon_green"],
            col,
            parent=beacon_pivot,
        )
    else:
        make_box(f"{prefix}_beacon_lens_white", (0.75, 0.45, 0.45), (2.0, 17.05, 13.0), mats["emit_Flood_white"], col, offset, yaw_deg)
        make_box(f"{prefix}_beacon_lens_green", (0.45, 0.45, 0.75), (2.0, 17.05, 13.0), mats["emit_beacon_green"], col, offset, yaw_deg)


def build_kjac_fuel_farm(
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
    offset: Vec3 = (0.0, 0.0, 0.0),
    yaw_deg: float = 0.0,
    prefix: str = "fuelfarm",
) -> None:
    """Build above-ground Jet-A & 100LL fuel storage farm on concrete containment pad (16 x 24 m, height 4.6 m)."""
    make_box(f"{prefix}_containment_slab", (16.0, 0.35, 24.0), (0.0, 0.175, 0.0), mats["concrete_apron"], col, offset, yaw_deg)
    # Perimeter containment dike walls
    make_box(f"{prefix}_dike_front", (0.45, 0.95, 24.0), (7.75, 0.475, 0.0), mats["concrete_apron"], col, offset, yaw_deg)
    make_box(f"{prefix}_dike_back", (0.45, 0.95, 24.0), (-7.75, 0.475, 0.0), mats["concrete_apron"], col, offset, yaw_deg)
    make_box(f"{prefix}_dike_left", (15.1, 0.95, 0.45), (0.0, 0.475, -11.75), mats["concrete_apron"], col, offset, yaw_deg)
    make_box(f"{prefix}_dike_right", (15.1, 0.95, 0.45), (0.0, 0.475, 11.75), mats["concrete_apron"], col, offset, yaw_deg)

    # Two horizontal cylindrical fuel tanks (`Jet-A` at z = -5.2 m, `100LL` at z = +5.2 m)
    for t_idx, (tz, sign_mat) in enumerate(((-5.2, mats["sign_fuel_jet_a"]), (5.2, mats["sign_fuel_100ll"]))):
        for sx in (-3.6, 3.6):
            make_box(
                f"{prefix}_saddle_{t_idx}_{'a' if sx < 0 else 'b'}",
                (0.65, 1.35, 3.10),
                (sx, 0.85, tz),
                mats["stone_teton"],
                col,
                offset,
                yaw_deg,
            )
        make_cylinder(
            f"{prefix}_tank_{t_idx}",
            (-5.8, 2.75, tz),
            (5.8, 2.75, tz),
            1.65,
            1.65,
            24,
            mats["tank_white"],
            col,
            offset,
            yaw_deg,
        )
        make_sign_quad_plus_x(
            f"{prefix}_placard_{t_idx}",
            5.85,
            2.20,
            3.30,
            tz - 1.25,
            tz + 1.25,
            sign_mat,
            col,
            offset,
            yaw_deg,
        )

    # Dispensing pump shelter canopy
    make_box(f"{prefix}_pump_cabinet", (2.2, 2.10, 3.4), (5.2, 1.20, 0.0), mats["arff_red"], col, offset, yaw_deg)
    make_box(f"{prefix}_pump_canopy", (3.6, 0.25, 4.8), (5.2, 4.45, 0.0), mats["roof_bronze"], col, offset, yaw_deg)


def build_kjac_windsock(
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
    offset: Vec3 = (0.0, 0.0, 0.0),
    yaw_deg: float = 0.0,
    prefix: str = "windsock",
    include_joint: bool = True,
) -> None:
    """Build FAA segmented lighted windsock with gravel circle & articulated `windsock_swivel` node."""
    # Segmented white concrete marker circle at y = 0..0.08 m
    make_cylinder(
        f"{prefix}_circle_pad",
        (0.0, 0.0, 0.0),
        (0.0, 0.08, 0.0),
        2.10,
        2.05,
        24,
        mats["marking_white"],
        col,
        offset,
        yaw_deg,
    )
    make_cylinder(
        f"{prefix}_mast_pole",
        (0.0, 0.0, 0.0),
        (0.0, 6.40, 0.0),
        0.09,
        0.06,
        14,
        mats["safety_orange"],
        col,
        offset,
        yaw_deg,
    )
    # Overhead 4-arm floodlight ring & red obstruction beacon at y = 6.4..6.8 m
    make_cylinder(
        f"{prefix}_obstruction_light",
        (0.0, 6.40, 0.0),
        (0.0, 6.80, 0.0),
        0.08,
        0.07,
        12,
        mats["emit_papi_red"],
        col,
        offset,
        yaw_deg,
    )
    for arm_idx in range(4):
        ang = arm_idx * (math.pi * 0.5)
        ax, az = math.cos(ang) * 0.85, math.sin(ang) * 0.85
        make_cylinder(
            f"{prefix}_light_arm_{arm_idx}",
            (0.0, 6.35, 0.0),
            (ax, 6.35, az),
            0.025,
            0.025,
            8,
            mats["steel_galv"],
            col,
            offset,
            yaw_deg,
        )

    swivel_pos = transform_pt((0.0, 5.45, 0.0), offset, yaw_deg)
    parent_obj: Optional[bpy.types.Object] = None
    sock_off = offset
    sock_yaw = yaw_deg
    if include_joint:
        parent_obj = create_joint_pivot(
            name="windsock_swivel",
            world_pos_model=swivel_pos,
            axis_model=(0.0, 1.0, 0.0),
            collection=col,
            joint_kind="revolute",
        )
        sock_off = (0.0, 0.0, 0.0)
        sock_yaw = 0.0

    # 5 alternating orange/white fabric cone bands
    band_radii = [0.46, 0.40, 0.34, 0.28, 0.22, 0.16]
    for b_idx in range(5):
        x0 = 0.35 + b_idx * 0.52
        x1 = x0 + 0.52
        y_center_0 = (0.0 if include_joint else 5.45) - b_idx * 0.04
        y_center_1 = y_center_0 - 0.04
        mat = mats["safety_orange"] if b_idx % 2 == 0 else mats["safety_white"]
        make_cylinder(
            f"{prefix}_band_{b_idx}",
            (x0, y_center_0, 0.0),
            (x1, y_center_1, 0.0),
            band_radii[b_idx],
            band_radii[b_idx + 1],
            18,
            mat,
            col,
            sock_off,
            sock_yaw,
            parent=parent_obj,
            cap_ends=False,
        )


def build_kjac_papi4(
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
    offset: Vec3 = (0.0, 0.0, 0.0),
    yaw_deg: float = 0.0,
    prefix: str = "papi",
) -> None:
    """Build 4-box PAPI-4L visual glide slope indicator array (spaced across z = -13.5 .. +13.5 m)."""
    # Standard on-slope 3.0 deg indication: 2 inner boxes red, 2 outer boxes white
    for idx, zz in enumerate((-13.5, -4.5, 4.5, 13.5)):
        is_white = idx < 2
        lens_mat = mats["emit_papi_white"] if is_white else mats["emit_papi_red"]
        make_box(
            f"{prefix}_pad_{idx + 1}",
            (1.60, 0.12, 1.60),
            (0.0, 0.06, zz),
            mats["concrete_apron"],
            col,
            offset,
            yaw_deg,
        )
        for lx, lz in ((-0.45, zz - 0.42), (-0.45, zz + 0.42), (0.45, zz)):
            make_cylinder(
                f"{prefix}_leg_{idx + 1}_{int(lx * 10)}_{int((lz - zz) * 10)}",
                (lx, 0.10, lz),
                (lx, 1.05, lz),
                0.035,
                0.030,
                8,
                mats["safety_orange"],
                col,
                offset,
                yaw_deg,
            )
        make_box(
            f"{prefix}_housing_{idx + 1}",
            (1.45, 0.38, 1.15),
            (0.0, 1.24, zz),
            mats["safety_orange"],
            col,
            offset,
            yaw_deg,
        )
        make_box(
            f"{prefix}_lens_{idx + 1}",
            (0.08, 0.24, 0.88),
            (0.73, 1.24, zz),
            lens_mat,
            col,
            offset,
            yaw_deg,
        )


def build_kjac_taxiway_signs(
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
    offset: Vec3 = (0.0, 0.0, 0.0),
    yaw_deg: float = 0.0,
    prefix: str = "twysign",
) -> None:
    """Build FAA mandatory hold-short (`19-01`) and taxiway location/direction (`A | A1`) sign pair."""
    for s_idx, (zz, sign_mat) in enumerate(((-1.35, mats["sign_hold_short_19_01"]), (1.35, mats["sign_twy_loc_dir_a1"]))):
        make_box(
            f"{prefix}_pad_{s_idx}",
            (0.95, 0.10, 2.40),
            (0.0, 0.05, zz),
            mats["concrete_apron"],
            col,
            offset,
            yaw_deg,
        )
        for lz in (zz - 0.75, zz + 0.75):
            make_cylinder(
                f"{prefix}_leg_{s_idx}_{'l' if lz < zz else 'r'}",
                (0.0, 0.08, lz),
                (0.0, 0.42, lz),
                0.035,
                0.035,
                8,
                mats["steel_galv"],
                col,
                offset,
                yaw_deg,
            )
        make_box(
            f"{prefix}_cabinet_{s_idx}",
            (0.36, 0.68, 2.25),
            (0.0, 0.76, zz),
            mats["sign_cabinet_black"],
            col,
            offset,
            yaw_deg,
        )
        make_sign_quad_plus_x(
            f"{prefix}_face_{s_idx}",
            0.185,
            0.45,
            1.07,
            zz - 1.08,
            zz + 1.08,
            sign_mat,
            col,
            offset,
            yaw_deg,
        )


def build_pavement_and_markings(
    layout: Dict[str, Any],
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
) -> None:
    """Build Runway 01/19, parallel Taxiway A, connectors A1..A6, concrete/asphalt aprons, FAA markings, and edge lights."""
    # Surrounding Grand Teton valley sagebrush ground plane below the airfield pavement (y = -0.14 .. -0.08 m)
    make_box(
        "terrain_teton_valley_ground",
        (2200.0, 0.06, 680.0),
        (0.0, -0.11, 110.0),
        mats["teton_sage_ground"],
        col,
    )

    for patch in layout.get("pavement_patches", []):
        pid = str(patch["id"])
        surface = str(patch["surface"])
        kind = str(patch["kind"])
        x0, x1 = float(patch["along_min_m"]), float(patch["along_max_m"])
        z0, z1 = float(patch["cross_min_m"]), float(patch["cross_max_m"])
        y_top = 0.0 if kind == "apron" else (-0.01 if kind.startswith("taxiway") else 0.01)
        mat = (
            mats["concrete_apron"]
            if surface == "concrete"
            else (mats["asphalt_rwy"] if kind == "runway" else mats["asphalt_twy"])
        )
        make_box(
            f"pavement_{pid}",
            (x1 - x0, 0.12, z1 - z0),
            ((x0 + x1) * 0.5, y_top - 0.06, (z0 + z1) * 0.5),
            mat,
            col,
        )

    # FAA Runway 01/19 markings (threshold piano keys, aiming point blocks, centerline dashes, side stripes)
    rwy = layout["runway"]
    half_len = float(rwy["length_m"]) * 0.5
    half_w = float(rwy["width_m"]) * 0.5
    y_mark = 0.03

    for side in (-1.0, 1.0):
        make_box(
            f"marking_rwy_edge_{'w' if side < 0 else 'e'}",
            (half_len * 2.0 - 12.0, 0.02, 0.90),
            (0.0, y_mark, side * (half_w - 0.9)),
            mats["marking_white"],
            col,
        )

    # Centerline dashes every 60 m
    dash_x = -half_len + 90.0
    dash_idx = 0
    while dash_x < half_len - 90.0:
        make_box(
            f"marking_rwy_cl_{dash_idx:02d}",
            (36.0, 0.02, 0.90),
            (dash_x, y_mark, 0.0),
            mats["marking_white"],
            col,
        )
        dash_x += 60.0
        dash_idx += 1

    # Threshold piano keys and 1,000-ft (300 m) aiming point blocks at both ends
    for end_tag, end_x, sign in (("01", -half_len, 1.0), ("19", half_len, -1.0)):
        for k in range(8):
            cz = -16.8 + k * 4.8
            make_box(
                f"marking_thresh_{end_tag}_{k}",
                (30.0, 0.02, 1.80),
                (end_x + sign * 21.0, y_mark, cz),
                mats["marking_white"],
                col,
            )
        for side in (-1.0, 1.0):
            make_box(
                f"marking_aim_{end_tag}_{'l' if side < 0 else 'r'}",
                (45.0, 0.02, 6.0),
                (end_x + sign * 315.0, y_mark, side * 9.5),
                mats["marking_white"],
                col,
            )

    # Yellow taxiway centerline along Taxiway Alpha (z = 120.0 m) and lead-ins to Terminal/FBO ramps
    make_box("marking_twy_alpha_cl", (1900.0, 0.02, 0.45), (0.0, 0.015, 120.0), mats["marking_yellow"], col)
    for idx, ax in enumerate((-221.5, 48.5, 453.0, 941.5)):
        make_box(f"marking_conn_cl_{idx}", (0.45, 0.02, 98.0), (ax, 0.015, 71.0), mats["marking_yellow"], col)
        # Hold-short bar at z = 54.0 m
        make_box(f"marking_hold_short_{idx}", (18.0, 0.025, 1.20), (ax, 0.02, 54.0), mats["marking_yellow"], col)

    # Terminal gate lead-in lines onto concrete ramp (z = 120 .. 248 m)
    for g_idx, gx in enumerate((-67.0, -39.0, -11.0, 17.0, 225.0)):
        make_box(f"marking_stand_lead_{g_idx}", (0.40, 0.02, 118.0), (gx, 0.02, 180.0), mats["marking_yellow"], col)

    # Runway white edge lights & Taxiway blue edge lights along the terminal/threshold corridor
    for lx_idx, lx in enumerate(range(-300, 960, 60)):
        for side in (-1.0, 1.0):
            make_cylinder(
                f"rwy_edge_light_{lx_idx}_{'w' if side < 0 else 'e'}",
                (float(lx), 0.0, side * (half_w + 1.8)),
                (float(lx), 0.45, side * (half_w + 1.8)),
                0.14,
                0.12,
                8,
                mats["emit_Flood_white"],
                col,
            )
        make_cylinder(
            f"twy_edge_light_{lx_idx}",
            (float(lx), 0.0, 107.0),
            (float(lx), 0.42, 107.0),
            0.12,
            0.10,
            8,
            mats["emit_twy_blue"],
            col,
        )


KIT_BUILDERS: Dict[str, Callable[..., None]] = {
    "kjac_terminal": build_kjac_terminal,
    "kjac_fbo_hangar": build_kjac_fbo_hangar,
    "kjac_t_hangars": build_kjac_t_hangars,
    "kjac_tower_arff": build_kjac_tower_arff,
    "kjac_fuel_farm": build_kjac_fuel_farm,
    "kjac_windsock": build_kjac_windsock,
    "kjac_papi4": build_kjac_papi4,
    "kjac_taxiway_signs": build_kjac_taxiway_signs,
}


def export_standalone_kit_models(layout: Dict[str, Any], out_dir: Path) -> None:
    """Export each of the 8 modular KJAC kit assets centered at (0, 0, 0) with ground at y = 0."""
    kit_dir = out_dir / "kit"
    kit_dir.mkdir(parents=True, exist_ok=True)
    for struct in layout.get("structures", []):
        sid = str(struct["id"])
        builder = KIT_BUILDERS.get(sid)
        if builder is None:
            raise RuntimeError(f"Missing kit builder for structure '{sid}'")
        reset_scene()
        col = ensure_collection(f"KJAC_Kit_{sid}")
        mats = build_kjac_materials(out_dir)
        builder(mats, col, offset=(0.0, 0.0, 0.0), yaw_deg=0.0, prefix=sid)
        glb_path = out_dir / str(struct["kit_glb"])
        export_glb(glb_path)
        print(f"Exported KJAC Kit GLB:  {glb_path}")


def build_assembled_kjac_scene(layout: Dict[str, Any], out_dir: Path) -> Tuple[Path, Path]:
    """Build the complete KJAC reference airport scene (`kjac_scene.glb` and `kjac_scene.blend`)."""
    reset_scene()
    col = ensure_collection("KJAC_Airport_Scene")
    mats = build_kjac_materials(out_dir)

    build_pavement_and_markings(layout, mats, col)

    for struct in layout.get("structures", []):
        sid = str(struct["id"])
        along_m = float(struct["along_m"])
        cross_m = float(struct["cross_m"])
        heading_deg = float(struct["heading_local_deg"])
        builder = KIT_BUILDERS[sid]
        if sid in ("kjac_tower_arff", "kjac_windsock"):
            builder(mats, col, offset=(along_m, 0.0, cross_m), yaw_deg=heading_deg, prefix=sid, include_joint=True)
        else:
            builder(mats, col, offset=(along_m, 0.0, cross_m), yaw_deg=heading_deg, prefix=sid)

    scene_glb = out_dir / "kjac_scene.glb"
    scene_blend = out_dir / "kjac_scene.blend"
    export_glb(scene_glb)
    bpy.ops.wm.save_as_mainfile(filepath=str(scene_blend), check_existing=False)
    print(f"Exported KJAC Scene GLB: {scene_glb}")
    print(f"Saved KJAC Scene Blend:  {scene_blend}")
    return scene_glb, scene_blend


def parse_args() -> argparse.Namespace:
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    parser = argparse.ArgumentParser(description="Build KJAC reference airport kit and scene")
    parser.add_argument("--out-dir", type=Path, default=None, help="Override output directory")
    parser.add_argument("--layout", type=Path, default=None, help="Override path to layout.toml")
    parser.add_argument("--render-views", action="store_true", help="Render 4 KJAC day & night EEVEE camera angles")
    return parser.parse_args(argv)


def main() -> None:
    args = parse_args()
    assets_root = os.environ.get("VFS_ASSETS_OUT")
    if not assets_root and args.out_dir is None:
        raise RuntimeError("VFS_ASSETS_OUT is not set and --out-dir was not provided")

    out_dir = args.out_dir if args.out_dir is not None else (Path(assets_root) / "airports" / "KJAC")
    out_dir.mkdir(parents=True, exist_ok=True)

    layout = load_layout(args.layout)
    export_standalone_kit_models(layout, out_dir)
    build_assembled_kjac_scene(layout, out_dir)

    if args.render_views:
        renders_dir = out_dir / "renders"
        day_views = [
            # 1. Ground-level apron view looking across concrete ramp toward Grand Teton Timber & Glass Terminal
            (renders_dir / "kjac_apron_day.png", (-65.0, 5.2, 178.0), (-18.0, 4.6, 272.0), 28.0),
            # 2. Elevated overview of Terminal, FBO Hangar, T-Hangars, ARFF Beacon Tower, Fuel Farm, Taxiway A & Runway 01/19
            (renders_dir / "kjac_aerial_overview.png", (140.0, 68.0, 55.0), (50.0, 6.0, 255.0), 22.0),
            # 3. Runway 19 threshold, PAPI-4L boxes, segmented lighted windsock & piano-key markings
            (renders_dir / "kjac_threshold_papi.png", (685.0, 4.2, -52.0), (625.0, 1.5, -18.0), 28.0),
        ]
        render_eevee_views(
            views=day_views,
            width=1280,
            height=720,
            ground_y_model=None,
            bg_rgba=(0.44, 0.56, 0.72, 1.0),
            bg_strength=1.35,
            sun_energy=4.2,
        )
        # 4. Night apron & terminal concourse view with warm interior glow, floodlights, and beacon
        night_views = [
            (renders_dir / "kjac_apron_night.png", (-65.0, 5.2, 178.0), (-18.0, 4.6, 272.0), 28.0),
        ]
        night_lights = [
            ((-25.0, 7.5, 252.0), 950.0, 2.5),
            ((225.0, 9.5, 244.0), 850.0, 2.5),
            ((-215.0, 17.5, 253.0), 650.0, 1.8),
        ]
        render_eevee_views(
            views=night_views,
            width=1280,
            height=720,
            ground_y_model=None,
            bg_rgba=(0.02, 0.04, 0.08, 1.0),
            bg_strength=0.14,
            sun_energy=0.05,
            interior_lights_model=night_lights,
        )
        for v_path, _, _, _ in [*day_views, *night_views]:
            print(f"Rendered KJAC PNG:      {v_path}")


if __name__ == "__main__":
    main()
