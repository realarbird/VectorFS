"""Headless Blender builder for the VectorFS Trainer 180 interactive 3D cockpit blockout.

Driven directly by `assets-src/aircraft/trainer180/interaction_map.toml` so every
`[nodes.<name>]` entry (all 97 interactive controls) is instantiated at its exact
hinge/rail pivot with identity glTF rest rotation `[0, 0, 0, 1]`, unit scale `[1, 1, 1]`,
and matching `vfs_*` glTF extras validated by `assets-src/tools/validate-glb.mjs --cockpit`.

Usage:
  source scripts/env.sh antigravity
  # Acquire mesh lock `heavy-job` around Blender runs!
  ./assets-src/blender/run.sh assets-src/aircraft/trainer180/build_cockpit.py -- --render-views

Outputs (in $VFS_ASSETS_OUT/trainer180/):
  - trainer180_cockpit.glb
  - trainer180_cockpit.blend
  - renders/cockpit_pilot_pov.png
  - renders/cockpit_three_quarter.png
  - renders/cockpit_pedestal_stack.png
"""

from __future__ import annotations

import argparse
import math
import os
import sys
import tomllib
from pathlib import Path
from typing import Any, Dict, List, Optional, Sequence, Tuple

import bpy
from mathutils import Vector
from mathutils.geometry import tessellate_polygon

THIS_DIR = Path(__file__).resolve().parent
BLENDER_ROOT = THIS_DIR.parents[1] / "blender"
if str(BLENDER_ROOT) not in sys.path:
    sys.path.insert(0, str(BLENDER_ROOT))
if str(THIS_DIR) not in sys.path:
    sys.path.insert(0, str(THIS_DIR))

from cockpit_placards import (  # noqa: E402
    apply_live_atlas_preview_for_renders,
    build_instrument_and_placard_materials,
)
from lib.vfs_axes import Vec3, lerp, normalize3, sub3  # noqa: E402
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

# Exact instrument diameters in SI metres
DIAM_3125_IN = 0.079375  # 3.125 in (79.375 mm) standard six-pack / nav / tach cutout
RAD_3125_IN = DIAM_3125_IN * 0.5
DIAM_225_IN = 0.057150  # 2.250 in (57.150 mm) standard engine / clock cutout
RAD_225_IN = DIAM_225_IN * 0.5

PANEL_FRONT_X = 0.968
PANEL_BACK_X = 0.980

# Eight 3.125-in (79.4 mm) cutouts: (node_suffix, center_y, center_z)
GAUGES_3125: List[Tuple[str, float, float]] = [
    ("asi", 0.400, -0.390),
    ("ai", 0.400, -0.270),
    ("alt", 0.400, -0.150),
    ("cdi1", 0.400, -0.030),
    ("tc", 0.260, -0.390),
    ("dg", 0.260, -0.270),
    ("vsi", 0.260, -0.150),
    ("tach", 0.260, -0.030),
]

# Five 2.25-in (57.2 mm) cutouts on pilot-left column: (node_suffix, center_y, center_z)
GAUGES_225: List[Tuple[str, float, float]] = [
    ("clock", 0.430, -0.475),
    ("fuel_qty", 0.344, -0.480),
    ("egt_ff", 0.278, -0.480),
    ("oil_tp", 0.212, -0.480),
    ("vac_amp", 0.146, -0.480),
]

# Exact world Model-space pivot [x, y, z] and optional parent node name for all 97 TOML nodes
NODE_LAYOUT: Dict[str, Tuple[Vec3, Optional[str]]] = {
    # 1. Primary Flight Controls, Trim & Brakes (15)
    "yoke_column_left": ((0.840, 0.165, -0.270), None),
    "yoke": ((0.720, 0.165, -0.270), "yoke_column_left"),
    "yoke_column_right": ((0.840, 0.165, 0.270), None),
    "yoke_right": ((0.720, 0.165, 0.270), "yoke_column_right"),
    "sw_yoke_trim_left": ((0.690, 0.235, -0.365), "yoke"),
    "btn_yoke_ap_disc": ((0.690, 0.248, -0.345), "yoke"),
    "pedal_rudder_right": ((1.060, -0.210, -0.190), None),
    "pedal_rudder_left": ((1.060, -0.210, -0.350), None),
    "pedal_copilot_right": ((1.060, -0.210, 0.350), None),
    "pedal_copilot_left": ((1.060, -0.210, 0.190), None),
    "pedal_brake_left": ((1.060, -0.130, -0.350), "pedal_rudder_left"),
    "pedal_brake_right": ((1.060, -0.130, -0.190), "pedal_rudder_right"),
    "wheel_elevator_trim": ((0.840, -0.060, -0.042), None),
    "lever_flaps": ((0.955, 0.070, 0.130), None),
    "handle_parking_brake": ((0.945, 0.032, -0.180), None),
    # 2. Powerplant, Vernier Mixture, Ignition & Alt Static (5)
    "plunger_throttle": ((0.945, 0.070, -0.030), None),
    "collar_throttle_friction": ((0.962, 0.070, -0.030), None),
    "plunger_mixture": ((0.945, 0.070, 0.050), None),
    "switch_ignition_key": ((0.966, 0.080, -0.465), None),
    "pull_alt_static": ((0.950, 0.038, -0.115), None),
    # 3. Fuel System (3)
    "selector_fuel_tank": ((0.660, -0.268, 0.000), None),
    "pull_fuel_shutoff": ((0.845, -0.160, 0.032), None),
    "rocker_fuel_pump": ((0.966, 0.086, -0.370), None),
    # 4. Electrical Master, Lights, Dimmers & Circuit Breakers (27)
    "rocker_master_alt": ((0.966, 0.086, -0.426), None),
    "rocker_master_bat": ((0.966, 0.086, -0.408), None),
    "rocker_avionics_master": ((0.966, 0.086, -0.215), None),
    "rocker_light_beacon": ((0.966, 0.086, -0.345), None),
    "rocker_light_landing": ((0.966, 0.086, -0.325), None),
    "rocker_light_taxi": ((0.966, 0.086, -0.305), None),
    "rocker_light_nav": ((0.966, 0.086, -0.285), None),
    "rocker_light_strobe": ((0.966, 0.086, -0.265), None),
    "rocker_pitot_heat": ((0.966, 0.086, -0.245), None),
    "knob_dimmer_panel": ((0.964, 0.086, -0.185), None),
    "knob_dimmer_glareshield": ((0.964, 0.086, -0.165), None),
    "knob_dimmer_radios": ((0.964, 0.086, -0.145), None),
    "knob_dimmer_pedestal": ((0.964, 0.086, -0.125), None),
    "cb_alt_field": ((0.965, 0.048, -0.440), None),
    "cb_warn_annun": ((0.965, 0.048, -0.418), None),
    "cb_fuel_pump": ((0.965, 0.048, -0.396), None),
    "cb_beacon_lt": ((0.965, 0.048, -0.374), None),
    "cb_land_lt": ((0.965, 0.048, -0.352), None),
    "cb_nav_lt": ((0.965, 0.048, -0.330), None),
    "cb_inst_lt": ((0.965, 0.048, -0.308), None),
    "cb_pitot_ht": ((0.965, 0.048, -0.286), None),
    "cb_flaps": ((0.965, 0.048, -0.264), None),
    "cb_turn_coord": ((0.965, 0.048, -0.242), None),
    "cb_avionics_bus": ((0.965, 0.048, -0.220), None),
    "cb_nav_com1": ((0.965, 0.048, -0.198), None),
    "cb_xpdr": ((0.965, 0.048, -0.176), None),
    "cb_autopilot": ((0.965, 0.048, -0.154), None),
    # 5. Flight & Engine Instrument Bezel Controls (11)
    "knob_altimeter_baro": ((0.960, 0.365, -0.185), None),
    "knob_attitude_bars": ((0.960, 0.362, -0.270), None),
    "knob_dg_cage": ((0.958, 0.225, -0.305), None),
    "knob_dg_sync": ((0.961, 0.225, -0.305), None),
    "knob_dg_heading_bug": ((0.960, 0.225, -0.235), None),
    "knob_cdi1_obs": ((0.960, 0.365, -0.065), None),
    "knob_egt_ref": ((0.960, 0.252, -0.504), None),
    "sw_annun_test_dim": ((0.965, 0.465, -0.175), None),
    "btn_clock_upper": ((0.960, 0.452, -0.450), None),
    "btn_clock_lower": ((0.960, 0.408, -0.450), None),
    "sw_elt_remote": ((0.966, 0.430, 0.440), None),
    # 6. Center Radio Stack, Moving-Map GPS, Transponder & Autopilot Head (27)
    "btn_audio_com1": ((0.961, 0.455, 0.045), None),
    "btn_audio_nav1": ((0.961, 0.455, 0.085), None),
    "btn_audio_mkr": ((0.961, 0.455, 0.125), None),
    "knob_com1_vol": ((0.960, 0.412, 0.036), None),
    "knob_com1_mhz": ((0.960, 0.358, 0.038), None),
    "knob_com1_khz": ((0.952, 0.358, 0.038), None),
    "btn_com1_flip": ((0.961, 0.405, 0.064), None),
    "knob_nav1_mhz": ((0.960, 0.312, 0.038), None),
    "knob_nav1_khz": ((0.952, 0.312, 0.038), None),
    "btn_nav1_flip": ((0.961, 0.355, 0.064), None),
    "btn_gps_cdi": ((0.961, 0.302, 0.092), None),
    "btn_gps_direct": ((0.961, 0.382, 0.184), None),
    "btn_gps_fpl": ((0.961, 0.352, 0.184), None),
    "knob_gps_range": ((0.960, 0.316, 0.184), None),
    "knob_xpdr_mode": ((0.960, 0.254, 0.038), None),
    "btn_xpdr_ident": ((0.961, 0.264, 0.066), None),
    "btn_xpdr_vfr": ((0.961, 0.264, 0.182), None),
    "knob_xpdr_code_outer": ((0.960, 0.244, 0.160), None),
    "knob_xpdr_code_inner": ((0.952, 0.244, 0.160), None),
    "btn_ap_engage": ((0.961, 0.180, 0.036), None),
    "btn_ap_hdg": ((0.961, 0.180, 0.062), None),
    "btn_ap_alt": ((0.961, 0.180, 0.088), None),
    "btn_ap_vs": ((0.961, 0.180, 0.114), None),
    "btn_ap_spd": ((0.961, 0.180, 0.140), None),
    "btn_ap_up": ((0.961, 0.191, 0.164), None),
    "btn_ap_dn": ((0.961, 0.169, 0.164), None),
    "knob_ap_alt_sel": ((0.960, 0.180, 0.186), None),
    # 7. Cabin & Environmental Controls (9)
    "pull_cabin_heat": ((0.955, 0.052, 0.250), None),
    "pull_cabin_air": ((0.955, 0.052, 0.310), None),
    "lever_defrost": ((0.955, 0.052, 0.190), None),
    "handle_door_left": ((0.220, 0.180, -0.535), None),
    "handle_door_right": ((0.220, 0.180, 0.535), None),
    "visor_left": ((0.360, 0.955, -0.260), None),
    "visor_right": ((0.360, 0.955, 0.260), None),
    "vent_air_left": ((0.580, 0.900, -0.490), None),
    "vent_air_right": ((0.580, 0.900, 0.490), None),
}


def load_interaction_map(toml_path: Optional[Path] = None) -> Dict[str, Any]:
    path = toml_path if toml_path is not None else (THIS_DIR / "interaction_map.toml")
    with path.open("rb") as fh:
        return tomllib.load(fh)


def build_materials() -> Dict[str, bpy.types.Material]:
    return {
        "panel_powder": make_pbr_material("panel_powder", "#26292E", roughness=0.74, metallic=0.12),
        "subpanel_slate": make_pbr_material("subpanel_slate", "#32363D", roughness=0.68, metallic=0.18),
        "glareshield_vinyl": make_pbr_material("glareshield_vinyl", "#1A1C1F", roughness=0.88, metallic=0.0),
        "bezel_black": make_pbr_material("bezel_black", "#17191C", roughness=0.58, metallic=0.08),
        "avionics_faceplate": make_pbr_material("avionics_faceplate", "#1E2126", roughness=0.52, metallic=0.15),
        "gauge_blank_uv": make_pbr_material("gauge_blank_uv", "#111418", roughness=0.22, metallic=0.0),
        "display_blank_uv": make_pbr_material("display_blank_uv", "#0D131A", roughness=0.16, metallic=0.0),
        "yoke_grip": make_pbr_material("yoke_grip", "#1D1F22", roughness=0.62, metallic=0.04),
        "chrome_shaft": make_pbr_material("chrome_shaft", "#C8CDD2", roughness=0.20, metallic=0.95),
        "aluminum_cast": make_pbr_material("aluminum_cast", "#8F959C", roughness=0.44, metallic=0.85),
        "control_black": make_pbr_material("control_black", "#1B1D20", roughness=0.50, metallic=0.05),
        "control_red": make_pbr_material("control_red", "#B82924", roughness=0.42, metallic=0.05),
        "control_white": make_pbr_material("control_white", "#EAE7DF", roughness=0.40, metallic=0.0),
        "guard_amber": make_pbr_material("guard_amber", "#C97A1E", roughness=0.38, metallic=0.10),
        "cabin_carpet": make_pbr_material("cabin_carpet", "#232528", roughness=0.94, metallic=0.0),
        "cabin_sidewall": make_pbr_material("cabin_sidewall", "#6E6A61", roughness=0.84, metallic=0.0),
        "cabin_headliner": make_pbr_material("cabin_headliner", "#ABA69B", roughness=0.88, metallic=0.0),
        "seat_leather": make_pbr_material("seat_leather", "#4B4239", roughness=0.76, metallic=0.0),
        "seat_bolster": make_pbr_material("seat_bolster", "#3A332C", roughness=0.80, metallic=0.0),
        "visor_acrylic": make_pbr_material("visor_acrylic", "#2B3830", roughness=0.12, metallic=0.0, alpha=0.38),
        "firewall_quilt": make_pbr_material("firewall_quilt", "#2A2E35", roughness=0.88, metallic=0.05),
        "pedal_cast_dark": make_pbr_material("pedal_cast_dark", "#3C4149", roughness=0.54, metallic=0.72),
        "cadmium_gold": make_pbr_material("cadmium_gold", "#B89642", roughness=0.36, metallic=0.82),
        "rubber_mat": make_pbr_material("rubber_mat", "#181A1D", roughness=0.86, metallic=0.02),
        "yoke_leather": make_pbr_material("yoke_leather", "#15171A", roughness=0.56, metallic=0.02),
    }


def make_box(
    name: str,
    size_model: Vec3,
    center_local: Vec3,
    material: bpy.types.Material,
    col: bpy.types.Collection,
    parent: Optional[bpy.types.Object] = None,
    smooth: bool = False,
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
    return create_mesh_object(name, verts, faces, material, col, parent=parent, smooth=smooth)


def make_loft(
    name: str,
    rings_local: Sequence[Sequence[Vec3]],
    material: bpy.types.Material,
    col: bpy.types.Collection,
    parent: Optional[bpy.types.Object] = None,
    closed_cols: bool = True,
    flip: bool = False,
    cap_ends: bool = True,
    smooth: bool = True,
) -> bpy.types.Object:
    rows = len(rings_local)
    cols = len(rings_local[0])
    verts = [pt for ring in rings_local for pt in ring]
    faces = build_grid_faces(rows, cols, closed_cols=closed_cols, flip=flip, cap_ends=cap_ends)
    return create_mesh_object(name, verts, faces, material, col, parent=parent, smooth=smooth)


def make_tube(
    name: str,
    p0: Vec3,
    p1: Vec3,
    r0: float,
    r1: float,
    segments: int,
    material: bpy.types.Material,
    col: bpy.types.Collection,
    parent: Optional[bpy.types.Object] = None,
    squash_w: float = 1.0,
    flutes: int = 0,
    flute_depth: float = 0.0,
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
    for pt, rad in ((p0, r0), (p1, r1)):
        ring: List[Vec3] = []
        for s in range(segments):
            ang = (s / segments) * 2.0 * math.pi
            mod = 1.0 + (flute_depth * math.cos(flutes * ang) if flutes > 0 else 0.0)
            rr = rad * mod
            ca, sa = math.cos(ang), math.sin(ang) * squash_w
            ring.append(
                (
                    pt[0] + rr * (ca * u[0] + sa * w[0]),
                    pt[1] + rr * (ca * u[1] + sa * w[1]),
                    pt[2] + rr * (ca * u[2] + sa * w[2]),
                )
            )
        rings.append(ring)
    return make_loft(name, rings, material, col, parent=parent, closed_cols=True, flip=True, cap_ends=cap_ends)


def make_uv_disc_x(
    name: str,
    x_pos: float,
    cy: float,
    cz: float,
    radius: float,
    segments: int,
    material: bpy.types.Material,
    col: bpy.types.Collection,
) -> bpy.types.Object:
    """Create a -X-facing circular gauge face disc with exact cardinal diameter and [0,1] planar UVs."""
    # segments must be divisible by 4 so 0, 90, 180, 270 deg vertices hit exact +/-radius
    assert segments % 4 == 0
    verts: List[Vec3] = [(x_pos, cy, cz)]
    uvs: List[UV2] = [(0.5, 0.5)]
    for k in range(segments):
        ang = (k / segments) * 2.0 * math.pi
        dy = radius * math.sin(ang)
        dz = radius * math.cos(ang)
        verts.append((x_pos, cy + dy, cz + dz))
        uvs.append((0.5 + 0.5 * math.cos(ang), 0.5 + 0.5 * math.sin(ang)))

    # Winding so outward normal points along -X (toward pilot eye at x = +0.02 m)
    faces: List[Tuple[int, int, int]] = []
    for k in range(segments):
        i1 = 1 + k
        i2 = 1 + ((k + 1) % segments)
        faces.append((0, i1, i2))

    return create_mesh_object(name, verts, faces, material, col, smooth=False, vert_uvs=uvs)


def make_uv_quad_x(
    name: str,
    x_pos: float,
    y0: float,
    y1: float,
    z0: float,
    z1: float,
    material: bpy.types.Material,
    col: bpy.types.Collection,
) -> bpy.types.Object:
    """Create a -X-facing rectangular display quad with clean [0,1] UVs."""
    verts: List[Vec3] = [
        (x_pos, y0, z0),
        (x_pos, y0, z1),
        (x_pos, y1, z1),
        (x_pos, y1, z0),
    ]
    # Looking from -X toward +X: +Z is right, +Y is up -> (z0,y0)->(z1,y0)->(z1,y1)->(z0,y1) has normal (-1,0,0)
    faces = [(0, 1, 2, 3)]
    uvs: List[UV2] = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
    return create_mesh_object(name, verts, faces, material, col, smooth=False, vert_uvs=uvs)


def make_bezel_ring_x(
    name: str,
    x_front: float,
    x_back: float,
    cy: float,
    cz: float,
    r_inner: float,
    r_outer: float,
    segments: int,
    material: bpy.types.Material,
    col: bpy.types.Collection,
) -> bpy.types.Object:
    """Build a 3D stepped instrument bezel collar around a circular cutout."""
    profile = [
        (x_back, r_inner),
        (x_front + 0.002, r_inner),
        (x_front, r_inner + (r_outer - r_inner) * 0.35),
        (x_front, r_outer * 0.98),
        (x_front + 0.0045, r_outer),
    ]
    rings: List[List[Vec3]] = []
    for xp, rr in profile:
        ring: List[Vec3] = []
        for k in range(segments):
            ang = (k / segments) * 2.0 * math.pi
            ring.append((xp, cy + rr * math.sin(ang), cz + rr * math.cos(ang)))
        rings.append(ring)
    return make_loft(name, rings, material, col, closed_cols=True, flip=True, cap_ends=False, smooth=True)


def build_perforated_main_panel(
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
) -> None:
    """Construct `panel_main` (1.060 m wide x 0.390 m tall) with true 3D cutouts for all 13 gauges + radio bay."""
    z_half = 0.530  # Exact 1.060 m panel width
    y_bot = 0.102

    # Rounded crown outer loop in (z, y) CCW order
    outer_zy: List[Tuple[float, float]] = [
        (-z_half, y_bot),
        (z_half, y_bot),
        (z_half, 0.425),
    ]
    crown_steps = 24
    for i in range(crown_steps + 1):
        t = i / crown_steps
        zz = lerp(z_half - 0.018, -(z_half - 0.018), t)
        # Subtle arch peaking at y = 0.492 m across center, tapering to 0.462 m at outboard shoulders
        arch = 0.492 - 0.030 * ((zz / z_half) ** 4)
        outer_zy.append((zz, arch))
    outer_zy.append((-z_half, 0.425))

    hole_loops_zy: List[List[Tuple[float, float]]] = []

    def add_circle_hole(cy: float, cz: float, rad: float, segs: int = 32) -> None:
        # CW loop in (z, y) for interior hole
        loop: List[Tuple[float, float]] = []
        for k in range(segs):
            ang = -(k / segs) * 2.0 * math.pi
            loop.append((cz + rad * math.cos(ang), cy + rad * math.sin(ang)))
        hole_loops_zy.append(loop)

    for _, cy, cz in GAUGES_3125:
        add_circle_hole(cy, cz, RAD_3125_IN, segs=32)
    for _, cy, cz in GAUGES_225:
        add_circle_hole(cy, cz, RAD_225_IN, segs=32)

    # Rectangular radio stack bay cutout (z = +0.020 .. +0.200 m, y = 0.145 .. 0.475 m)
    hole_loops_zy.append(
        [
            (0.020, 0.145),
            (0.020, 0.475),
            (0.200, 0.475),
            (0.200, 0.145),
        ]
    )
    # Rectangular glareshield annunciator cutout (z = -0.340 .. -0.200 m, y = 0.455 .. 0.475 m)
    hole_loops_zy.append(
        [
            (-0.340, 0.455),
            (-0.340, 0.475),
            (-0.200, 0.475),
            (-0.200, 0.455),
        ]
    )

    all_loops_vec = [[Vector((z, y, 0.0)) for (z, y) in lp] for lp in [outer_zy, *hole_loops_zy]]
    tris = tessellate_polygon(all_loops_vec)

    flat_zy: List[Tuple[float, float]] = [pt for lp in [outer_zy, *hole_loops_zy] for pt in lp]
    n_pts = len(flat_zy)

    verts: List[Vec3] = []
    uvs: List[UV2] = []
    # Front sheet at PANEL_FRONT_X, rear sheet at PANEL_BACK_X
    for x_plane in (PANEL_FRONT_X, PANEL_BACK_X):
        for zz, yy in flat_zy:
            verts.append((x_plane, yy, zz))
            uvs.append(((zz + z_half) / (2.0 * z_half), (yy - y_bot) / (0.492 - y_bot)))

    faces: List[Tuple[int, ...]] = []
    for i0, i1, i2 in tris:
        # Ensure front face normal points toward -X (pilot)
        z0, y0 = flat_zy[i0]
        z1, y1 = flat_zy[i1]
        z2, y2 = flat_zy[i2]
        cross_2d = (z1 - z0) * (y2 - y0) - (y1 - y0) * (z2 - z0)
        if cross_2d >= 0.0:
            faces.append((i0, i1, i2))
            faces.append((n_pts + i0, n_pts + i2, n_pts + i1))
        else:
            faces.append((i0, i2, i1))
            faces.append((n_pts + i0, n_pts + i1, n_pts + i2))

    # Stitch rim walls around outer boundary and every cutout bore
    offset = 0
    for lp in [outer_zy, *hole_loops_zy]:
        m = len(lp)
        for k in range(m):
            a = offset + k
            b = offset + ((k + 1) % m)
            faces.append((a, b, n_pts + b, n_pts + a))
        offset += m

    create_mesh_object("panel_main", verts, faces, mats["panel_powder"], col, smooth=False, vert_uvs=uvs)

    # Build 3D instrument bezels + recessed UV-mapped gauge faces + coated lenses + corner screws
    for suffix, cy, cz in GAUGES_3125:
        face_name = f"gauge_face_{suffix}"
        make_bezel_ring_x(
            f"bezel_{suffix}",
            x_front=0.9635,
            x_back=0.976,
            cy=cy,
            cz=cz,
            r_inner=RAD_3125_IN,
            r_outer=RAD_3125_IN + 0.0055,
            segments=32,
            material=mats["bezel_black"],
            col=col,
        )
        make_uv_disc_x(
            face_name,
            x_pos=0.974,
            cy=cy,
            cz=cz,
            radius=RAD_3125_IN,
            segments=32,
            material=mats.get(face_name, mats["gauge_blank_uv"]),
            col=col,
        )
        make_uv_disc_x(
            f"gauge_lens_{suffix}",
            x_pos=0.9665,
            cy=cy,
            cz=cz,
            radius=RAD_3125_IN * 0.985,
            segments=24,
            material=mats["instrument_glass"],
            col=col,
        )
        screw_off = (RAD_3125_IN + 0.0038) * 0.72
        for sk, (sy, sz) in enumerate(((-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0))):
            if suffix in ("alt", "cdi1", "dg") and sy < 0.0 and sz < 0.0:
                continue  # Occupied by OBS / BARO / CAGE knob
            make_tube(
                f"bezel_screw_{suffix}_{sk}",
                (0.9622, cy + sy * screw_off, cz + sz * screw_off),
                (0.9675, cy + sy * screw_off, cz + sz * screw_off),
                0.0020,
                0.0022,
                8,
                mats["aluminum_cast"],
                col,
            )

    for suffix, cy, cz in GAUGES_225:
        face_name = f"gauge_face_{suffix}"
        make_bezel_ring_x(
            f"bezel_{suffix}",
            x_front=0.964,
            x_back=0.976,
            cy=cy,
            cz=cz,
            r_inner=RAD_225_IN,
            r_outer=RAD_225_IN + 0.0045,
            segments=32,
            material=mats["bezel_black"],
            col=col,
        )
        make_uv_disc_x(
            face_name,
            x_pos=0.974,
            cy=cy,
            cz=cz,
            radius=RAD_225_IN,
            segments=32,
            material=mats.get(face_name, mats["gauge_blank_uv"]),
            col=col,
        )
        make_uv_disc_x(
            f"gauge_lens_{suffix}",
            x_pos=0.9668,
            cy=cy,
            cz=cz,
            radius=RAD_225_IN * 0.985,
            segments=24,
            material=mats["instrument_glass"],
            col=col,
        )
        screw_off = (RAD_225_IN + 0.0032) * 0.72
        for sk, (sy, sz) in enumerate(((-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0))):
            if suffix == "egt_ff" and sy < 0.0 and sz < 0.0:
                continue
            make_tube(
                f"bezel_screw_{suffix}_{sk}",
                (0.9628, cy + sy * screw_off, cz + sz * screw_off),
                (0.9678, cy + sy * screw_off, cz + sz * screw_off),
                0.0016,
                0.0018,
                8,
                mats["aluminum_cast"],
                col,
            )

    # Annunciator UV display strip & automatic ALT AIR magnetic indicator housing
    make_uv_quad_x(
        "display_face_annunciator",
        0.9675,
        0.456,
        0.474,
        -0.339,
        -0.201,
        mats.get("display_face_annunciator", mats["display_blank_uv"]),
        col,
    )
    make_box("alt_air_indicator_frame", (0.008, 0.020, 0.036), (0.967, 0.465, -0.100), mats["bezel_black"], col)

    # Copilot glovebox door, ELT guard housing & vector-authored N-number + limitations placards
    make_box("copilot_glovebox_door", (0.005, 0.115, 0.175), (0.967, 0.285, 0.330), mats["subpanel_slate"], col)
    make_tube("copilot_glovebox_latch", (0.961, 0.325, 0.330), (0.965, 0.325, 0.330), 0.006, 0.007, 14, mats["chrome_shaft"], col)
    make_box("elt_guard_frame", (0.012, 0.044, 0.030), (0.966, 0.430, 0.440), mats["guard_amber"], col)
    make_uv_quad_x("placard_tail_number_quad", 0.9668, 0.422, 0.448, 0.285, 0.375, mats["placard_tail_number"], col)
    make_uv_quad_x("placard_limitations_quad", 0.9668, 0.365, 0.408, 0.245, 0.415, mats["placard_limitations"], col)


def build_radio_stack_and_glareshield(
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
) -> None:
    """Build center avionics rack bay (`panel_radio_stack_bay`), 4 avionics units, glareshield, and wet compass."""
    # Recessed avionics rack bay tray (`z = +0.018 .. +0.202 m` -> 0.184 m rack width)
    make_box("panel_radio_stack_bay", (0.090, 0.336, 0.184), (1.015, 0.310, 0.110), mats["bezel_black"], col)

    # 1. Audio control panel faceplate (y = 0.438 .. 0.474)
    make_box("avionics_audio_chassis", (0.010, 0.034, 0.178), (0.966, 0.456, 0.110), mats["avionics_faceplate"], col)

    # 2. Integrated NAV/COM/Moving-Map GPS unit (y = 0.292 .. 0.434)
    make_box("avionics_navcom_gps_chassis", (0.010, 0.138, 0.178), (0.966, 0.363, 0.110), mats["avionics_faceplate"], col)
    make_uv_quad_x(
        "display_face_navcom",
        0.9605,
        0.304,
        0.422,
        0.050,
        0.080,
        mats.get("display_face_navcom", mats["display_blank_uv"]),
        col,
    )
    make_uv_quad_x(
        "display_face_gps",
        0.9605,
        0.304,
        0.422,
        0.084,
        0.174,
        mats.get("display_face_gps", mats["display_blank_uv"]),
        col,
    )

    # 3. Mode C/S digital transponder (y = 0.222 .. 0.288)
    make_box("avionics_xpdr_chassis", (0.010, 0.062, 0.178), (0.966, 0.255, 0.110), mats["avionics_faceplate"], col)
    make_uv_quad_x(
        "display_face_xpdr",
        0.9605,
        0.236,
        0.274,
        0.076,
        0.144,
        mats.get("display_face_xpdr", mats["display_blank_uv"]),
        col,
    )

    # 4. Two-axis autopilot mode controller (y = 0.147 .. 0.218)
    make_box("avionics_ap_chassis", (0.010, 0.066, 0.178), (0.966, 0.181, 0.110), mats["avionics_faceplate"], col)
    make_uv_quad_x(
        "display_face_ap",
        0.9605,
        0.196,
        0.210,
        0.032,
        0.174,
        mats.get("display_face_ap", mats["display_blank_uv"]),
        col,
    )

    # Contoured padded glareshield eyebrow (`z = -0.540 .. +0.540 m` -> 1.080 m wide, overhanging panel top)
    glare_rings: List[List[Vec3]] = []
    z_samples = [lerp(-0.540, 0.540, i / 20) for i in range(21)]
    # Cross-section profile around eyebrow lip (aft overhang x=0.83 -> forward windshield base x=1.04)
    lip_profile = [
        (0.972, 0.484),
        (0.840, 0.494),
        (0.825, 0.506),
        (0.845, 0.518),
        (1.035, 0.512),
        (1.045, 0.495),
    ]
    for zz in z_samples:
        arch_drop = 0.028 * ((zz / 0.540) ** 4)
        taper_x = 0.025 * ((zz / 0.540) ** 2)
        glare_rings.append([(xp + taper_x, yp - arch_drop, zz) for (xp, yp) in lip_profile])
    make_loft(
        "glareshield_eyebrow",
        glare_rings,
        mats["glareshield_vinyl"],
        col,
        closed_cols=True,
        flip=False,
        cap_ends=True,
        smooth=True,
    )
    # Recessed under-glareshield LED flood strip
    make_box("glareshield_led_strip", (0.010, 0.004, 0.760), (0.905, 0.486, -0.060), mats["dome_flood_warm"], col)

    # Wet magnetic compass housing on center windshield post above glareshield ([0.86, 0.57, 0.00])
    make_tube(
        "compass_pedestal_stem",
        (0.875, 0.512, 0.0),
        (0.865, 0.548, 0.0),
        0.012,
        0.015,
        12,
        mats["bezel_black"],
        col,
    )
    make_tube(
        "compass_housing_body",
        (0.832, 0.570, 0.0),
        (0.892, 0.570, 0.0),
        0.031,
        0.028,
        20,
        mats["bezel_black"],
        col,
    )
    make_uv_quad_x(
        "compass_window_quad",
        0.831,
        0.556,
        0.582,
        -0.022,
        0.022,
        mats.get("display_face_compass", mats.get("compass_window_quad", mats["display_blank_uv"])),
        col,
    )
    make_box("compass_card_holder", (0.006, 0.026, 0.052), (0.860, 0.530, 0.0), mats["bezel_black"], col)
    make_uv_quad_x("placard_compass_card_quad", 0.856, 0.518, 0.542, -0.024, 0.024, mats["placard_compass_card"], col)


def build_cabin_structure(
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
) -> None:
    """Build lower subpanel, center floor pedestal, cabin floor, sidewalls, seats, and windshield posts."""
    # Lower metallic switch, circuit-breaker, and vernier subpanel (y = 0.026 .. 0.102 m)
    make_box("panel_subpanel_lower", (0.014, 0.076, 1.030), (0.973, 0.064, 0.000), mats["subpanel_slate"], col)

    # Silkscreened vector placards on lower subpanel (switch legend + circuit breaker ratings + flap detents)
    make_uv_quad_x("placard_subpanel_switches_quad", 0.9655, 0.091, 0.101, -0.445, -0.115, mats["placard_subpanel_switches"], col)
    make_uv_quad_x("placard_subpanel_breakers_quad", 0.9655, 0.029, 0.039, -0.450, -0.145, mats["placard_subpanel_breakers"], col)

    # Slotted flap gate bezel & vernier escutcheon collars on subpanel
    make_box("flap_slot_bezel", (0.008, 0.056, 0.024), (0.964, 0.070, 0.130), mats["bezel_black"], col)
    make_uv_quad_x("placard_flap_detents_quad", 0.9655, 0.044, 0.096, 0.144, 0.172, mats["placard_flap_detents"], col)
    make_tube("throttle_bezel_bushing", (0.963, 0.070, -0.030), (0.972, 0.070, -0.030), 0.014, 0.015, 16, mats["aluminum_cast"], col)
    make_tube("mixture_bezel_bushing", (0.963, 0.070, 0.050), (0.972, 0.070, 0.050), 0.013, 0.014, 16, mats["aluminum_cast"], col)
    make_tube("yoke_boot_left", (0.955, 0.165, -0.270), (0.972, 0.165, -0.270), 0.020, 0.025, 18, mats["glareshield_vinyl"], col)
    make_tube("yoke_boot_right", (0.955, 0.165, 0.270), (0.972, 0.165, 0.270), 0.020, 0.025, 18, mats["glareshield_vinyl"], col)

    # Contoured center floor pedestal (sculpted trim wheel tower, side cheeks, firewall fuel shutoff guard, 3-pos tank selector deck)
    ped_tower_rings: List[List[Vec3]] = []
    for y_p, x_front, z_half in (
        (-0.232, 0.852, 0.056),
        (-0.135, 0.850, 0.054),
        (-0.115, 0.814, 0.053),
        (-0.045, 0.812, 0.052),
        (0.018, 0.822, 0.050),
        (0.026, 0.838, 0.046),
    ):
        ped_tower_rings.append(
            [
                (0.985, y_p, -z_half),
                (x_front + 0.012, y_p, -z_half),
                (x_front, y_p, -z_half + 0.010),
                (x_front, y_p, z_half - 0.010),
                (x_front + 0.012, y_p, z_half),
                (0.985, y_p, z_half),
            ]
        )
    make_loft(
        "pedestal_upper_tower",
        ped_tower_rings,
        mats["bezel_black"],
        col,
        closed_cols=True,
        flip=True,
        cap_ends=True,
        smooth=True,
    )
    # Trim wheel slot guard lips (flanking wheel at z = -0.042 without intersecting disc) & side accent cheeks
    for sg_tag, sg_z in (("l", -0.054), ("r", -0.030)):
        make_box(f"pedestal_trim_slot_guard_{sg_tag}", (0.018, 0.148, 0.004), (0.818, -0.060, sg_z), mats["subpanel_slate"], col)
    for side, tag in ((-1.0, "l"), (1.0, "r")):
        make_box(f"pedestal_side_cheek_{tag}", (0.145, 0.240, 0.005), (0.892, -0.105, side * 0.054), mats["subpanel_slate"], col)
    make_uv_quad_x("placard_trim_scale_quad", 0.807, -0.115, -0.005, -0.028, 0.000, mats["placard_trim_scale"], col)

    # Beveled center floor tunnel extending aft between pilot and copilot footwells
    tunnel_rings: List[List[Vec3]] = []
    for x_t, z_bot, z_top, y_top in (
        (0.490, 0.078, 0.064, -0.232),
        (0.510, 0.082, 0.068, -0.229),
        (0.980, 0.084, 0.068, -0.229),
        (1.060, 0.086, 0.070, -0.232),
    ):
        tunnel_rings.append(
            [
                (x_t, -0.302, -z_bot),
                (x_t, y_top - 0.008, -z_top - 0.004),
                (x_t, y_top, -z_top),
                (x_t, y_top, z_top),
                (x_t, y_top - 0.008, z_top + 0.004),
                (x_t, -0.302, z_bot),
            ]
        )
    make_loft(
        "pedestal_floor_tunnel",
        tunnel_rings,
        mats["subpanel_slate"],
        col,
        closed_cols=True,
        flip=True,
        cap_ends=True,
        smooth=True,
    )
    make_tube(
        "fuel_selector_escutcheon",
        (0.660, -0.233, 0.000),
        (0.660, -0.2286, 0.000),
        0.064,
        0.060,
        28,
        mats["aluminum_cast"],
        col,
    )
    make_tube(
        "fuel_selector_recess_well",
        (0.660, -0.2286, 0.000),
        (0.660, -0.2282, 0.000),
        0.056,
        0.054,
        24,
        mats["bezel_black"],
        col,
    )
    # Horizontal fuel selector placard quad on top of floor tunnel around fuel selector pivot
    fuel_plac_verts = [
        (0.605, -0.2278, -0.055),
        (0.605, -0.2278, 0.055),
        (0.715, -0.2278, 0.055),
        (0.715, -0.2278, -0.055),
    ]
    create_mesh_object(
        "placard_fuel_selector_quad",
        fuel_plac_verts,
        [(0, 1, 2, 3)],
        mats["placard_fuel_selector"],
        col,
        smooth=False,
        vert_uvs=[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
    )
    # Tubular red guard loop around firewall fuel shutoff knob
    for gz in (-0.018, 0.018):
        make_tube(
            f"fuel_shutoff_guard_leg_{'l' if gz < 0 else 'r'}",
            (0.838, -0.160, 0.032 + gz),
            (0.862, -0.160, 0.032 + gz),
            0.0028,
            0.0028,
            8,
            mats["control_red"],
            col,
        )
    make_tube(
        "fuel_shutoff_guard_wire",
        (0.838, -0.142, 0.014),
        (0.838, -0.142, 0.050),
        0.0028,
        0.0028,
        8,
        mats["control_red"],
        col,
    )
    # Sculpted hand microphone, bracket & coiled cord on right side of pedestal tower
    make_box("pedestal_mic_clip", (0.022, 0.028, 0.010), (0.845, -0.065, 0.058), mats["aluminum_cast"], col)
    make_tube(
        "pedestal_hand_mic_body",
        (0.845, -0.095, 0.072),
        (0.845, -0.035, 0.074),
        0.014,
        0.019,
        16,
        mats["control_black"],
        col,
        squash_w=0.68,
    )
    make_tube(
        "pedestal_mic_cord",
        (0.845, -0.095, 0.070),
        (0.885, -0.185, 0.060),
        0.0045,
        0.0045,
        12,
        mats["control_black"],
        col,
        flutes=8,
        flute_depth=0.12,
    )

    # Cabin floor, dark ribbed rubber heel mats with stainless wear bars, and sealed firewall bulkhead
    make_box("cabin_floor_carpet", (2.280, 0.028, 1.120), (0.020, -0.314, 0.000), mats["cabin_carpet"], col)
    for tag, z_c in (("pilot", -0.270), ("copilot", 0.270)):
        make_box(f"heel_scuff_plate_{tag}", (0.310, 0.006, 0.340), (0.925, -0.298, z_c), mats["rubber_mat"], col)
        make_box(f"heel_mat_bezel_{tag}_f", (0.012, 0.007, 0.346), (1.078, -0.298, z_c), mats["subpanel_slate"], col)
        make_box(f"heel_mat_bezel_{tag}_a", (0.012, 0.007, 0.346), (0.772, -0.298, z_c), mats["subpanel_slate"], col)
        # Narrow brushed-metal heel wear rails aligned with left and right rudder pedal tracks
        for p_idx, z_ped in enumerate((-0.080, 0.080)):
            for r_off in (-0.022, 0.0, 0.022):
                make_box(
                    f"heel_wear_strip_{tag}_{p_idx}_{r_off:+.2f}",
                    (0.265, 0.0025, 0.0065),
                    (0.925, -0.294, z_c + z_ped + r_off),
                    mats["aluminum_cast"],
                    col,
                )

    # Full-width lower firewall bulkhead (sealed to +-0.56 m so zero background gaps show beside sidewalls)
    make_box("firewall_lower_bulkhead", (0.028, 0.480, 1.120), (1.140, -0.075, 0.000), mats["cabin_carpet"], col)

    # Quilted thermal/acoustic firewall insulation blanket pads, fastener washers, torque tubes & heat ducts
    for side_tag, z_centers in (("pilot", (-0.430, -0.270, -0.125)), ("copilot", (0.125, 0.270, 0.430))):
        for q_idx, z_q in enumerate(z_centers):
            make_box(
                f"firewall_quilt_pad_{side_tag}_{q_idx}",
                (0.010, 0.320, 0.138),
                (1.122, -0.105, z_q),
                mats["firewall_quilt"],
                col,
            )
            for wy in (-0.210, -0.105, 0.000):
                make_tube(
                    f"firewall_quilt_washer_{side_tag}_{q_idx}_{wy:+.2f}",
                    (1.115, wy, z_q),
                    (1.118, wy, z_q),
                    0.006,
                    0.006,
                    10,
                    mats["aluminum_cast"],
                    col,
                )

    # Cross-cockpit tubular steel rudder torque tubes, center bearing blocks, and return linkage rods
    make_tube(
        "rudder_torque_tube_main",
        (1.060, -0.275, -0.460),
        (1.060, -0.275, 0.460),
        0.014,
        0.014,
        16,
        mats["subpanel_slate"],
        col,
    )
    make_tube(
        "rudder_torque_tube_secondary",
        (1.095, -0.245, -0.440),
        (1.095, -0.245, 0.440),
        0.010,
        0.010,
        14,
        mats["cadmium_gold"],
        col,
    )
    for b_idx, zb in enumerate((-0.445, -0.105, 0.105, 0.445)):
        make_box(
            f"torque_tube_bearing_block_{b_idx}",
            (0.038, 0.046, 0.024),
            (1.062, -0.280, zb),
            mats["aluminum_cast"],
            col,
        )

    # Under-subpanel corrugated cabin heat / defroster scat hoses & heater distribution box
    make_box("firewall_heater_plenum", (0.058, 0.085, 0.140), (1.095, -0.025, 0.240), mats["bezel_black"], col)
    for d_tag, p0, p1 in (
        ("defrost_duct_left", (1.085, -0.005, -0.180), (1.035, 0.045, -0.320)),
        ("defrost_duct_right", (1.085, -0.005, 0.240), (1.035, 0.045, 0.340)),
        ("cabin_heat_hose_feed", (1.115, -0.065, 0.250), (0.985, 0.035, 0.250)),
    ):
        make_tube(d_tag, p0, p1, 0.018, 0.017, 14, mats["control_black"], col, flutes=8, flute_depth=0.06)

    # Cabin sidewalls, door frames, windshield A-pillars + center post, and overhead carry-through liner
    for side, tag in ((-1, "left"), (1, "right")):
        make_box(f"cabin_lower_sidewall_{tag}", (1.960, 0.560, 0.026), (0.120, -0.020, side * 0.548), mats["cabin_sidewall"], col)
        # Door trim from the lower sidewall up to the side window sill (y = 0.52 m), stopping at the
        # A-pillar foot, so nothing outside shows beside the panel.
        make_box(f"cabin_upper_sidewall_{tag}", (1.830, 0.260, 0.026), (0.055, 0.390, side * 0.548), mats["cabin_sidewall"], col)
        make_box(f"cabin_armrest_{tag}", (0.520, 0.036, 0.054), (0.060, 0.110, side * 0.515), mats["seat_bolster"], col)
        # Windshield A-pillars fitted inside the exterior superellipse windshield loft (`build_exterior.py`),
        # tucked behind the `glareshield_eyebrow` lip at the foot (`x = 0.880`) and seated into
        # `cabin_overhead_spar_trim` at the roof so every ray from either seat meets the pillar before
        # `fuselage_glass` and nothing pokes outside the glass.
        make_tube(
            f"windshield_apillar_{tag}",
            (0.880, 0.497, side * 0.424),
            (0.355, 0.960, side * 0.382),
            0.022,
            0.020,
            12,
            mats["cabin_sidewall"],
            col,
        )
        make_tube(
            f"apillar_grab_handle_{tag}",
            (0.665, 0.635, side * 0.392),
            (0.520, 0.768, side * 0.378),
            0.008,
            0.008,
            10,
            mats["yoke_grip"],
            col,
        )
        make_tube(
            f"cabin_bpillar_{tag}",
            (-0.380, -0.280, side * 0.545),
            (-0.380, 0.960, side * 0.505),
            0.024,
            0.022,
            10,
            mats["cabin_sidewall"],
            col,
        )

    make_tube("windshield_center_post", (0.985, 0.505, 0.000), (0.400, 0.975, 0.000), 0.011, 0.011, 12, mats["bezel_black"], col)
    make_box("cabin_overhead_spar_trim", (0.420, 0.048, 1.020), (0.340, 0.985, 0.000), mats["cabin_headliner"], col)
    make_box("cabin_dome_light_bezel", (0.160, 0.016, 0.110), (0.340, 0.958, 0.000), mats["bezel_black"], col)
    make_box("cabin_dome_light_lens", (0.070, 0.008, 0.068), (0.310, 0.952, 0.000), mats["dome_flood_warm"], col)
    make_tube("cabin_map_flood_left", (0.380, 0.958, -0.028), (0.402, 0.938, -0.036), 0.012, 0.010, 12, mats["dome_flood_red"], col)
    make_tube("cabin_map_flood_right", (0.380, 0.958, 0.028), (0.402, 0.938, 0.036), 0.012, 0.010, 12, mats["dome_flood_red"], col)
    make_box("cabin_aft_headliner", (1.280, 0.032, 0.980), (-0.500, 0.995, 0.000), mats["cabin_headliner"], col)

    # Contoured pilot & copilot seats on aluminum seat rails (aft of design eye point so F1 camera stays clear)
    for side, tag in ((-1, "pilot"), (1, "copilot")):
        zc = side * 0.265
        for rz in (-0.155, 0.155):
            make_box(f"seat_rail_{tag}_{'in' if rz * side < 0 else 'out'}", (0.620, 0.016, 0.020), (-0.160, -0.292, zc + rz), mats["aluminum_cast"], col)
        make_box(f"seat_frame_{tag}", (0.400, 0.140, 0.340), (-0.160, -0.215, zc), mats["bezel_black"], col)
        make_box(f"seat_cushion_{tag}", (0.450, 0.082, 0.410), (-0.145, -0.110, zc), mats["seat_leather"], col)
        for bz in (-0.185, 0.185):
            make_box(f"seat_thigh_bolster_{tag}_{'l' if bz < 0 else 'r'}", (0.430, 0.098, 0.056), (-0.140, -0.095, zc + bz), mats["seat_bolster"], col)
            make_box(f"seat_back_bolster_{tag}_{'l' if bz < 0 else 'r'}", (0.096, 0.500, 0.058), (-0.352, 0.180, zc + bz), mats["seat_bolster"], col)
        for pk, py in enumerate((0.02, 0.12, 0.22, 0.32)):
            make_box(f"seat_pleat_{tag}_{pk}", (0.016, 0.078, 0.290), (-0.318, py, zc), mats["seat_bolster"], col)
        make_box(f"seat_backrest_{tag}", (0.086, 0.540, 0.390), (-0.365, 0.185, zc), mats["seat_leather"], col)
        make_box(f"seat_headrest_{tag}", (0.072, 0.155, 0.220), (-0.390, 0.535, zc), mats["seat_bolster"], col)

    # Rear passenger bench seat
    make_box("seat_rear_cushion", (0.440, 0.090, 0.880), (-0.940, -0.105, 0.000), mats["seat_leather"], col)
    make_box("seat_rear_backrest", (0.088, 0.500, 0.860), (-1.150, 0.180, 0.000), mats["seat_leather"], col)


def populate_node_extras(pivot: bpy.types.Object, spec: Dict[str, Any]) -> None:
    """Attach exact schema metadata from interaction_map.toml onto the Blender pivot object."""
    pivot["vfs_label"] = str(spec["label"])
    pivot["vfs_zone"] = str(spec["zone"])
    pivot["vfs_domain"] = str(spec["domain"])
    pivot["vfs_channel"] = str(spec["channel"])
    pivot["vfs_value_type"] = str(spec["value_type"])
    pivot["vfs_unit"] = str(spec["unit"])
    pivot["vfs_motion"] = str(spec["motion"])
    pivot["vfs_gesture"] = str(spec["gesture"])

    if "travel" in spec:
        pivot["vfs_travel"] = [float(spec["travel"][0]), float(spec["travel"][1])]
    if "range" in spec:
        pivot["vfs_range"] = [float(spec["range"][0]), float(spec["range"][1])]
    if "detents" in spec:
        det = spec["detents"]
        if det and isinstance(det[0], str):
            pivot["vfs_detents"] = [str(x) for x in det]
        else:
            pivot["vfs_detents"] = [float(x) for x in det]
    if "detent_angles" in spec:
        pivot["vfs_detent_angles"] = [float(x) for x in spec["detent_angles"]]
    if "linked_from" in spec:
        pivot["vfs_linked_from"] = str(spec["linked_from"])
        pivot["vfs_linked_scale"] = float(spec.get("linked_scale", 1.0))
    if "input_mode" in spec:
        pivot["vfs_input_mode"] = str(spec["input_mode"])
    if "rate_per_sec" in spec:
        pivot["vfs_rate_per_sec"] = float(spec["rate_per_sec"])
    if "spring_center_pose" in spec:
        pivot["vfs_spring_center_pose"] = float(spec["spring_center_pose"])
    if "spring_from" in spec:
        sf = spec["spring_from"]
        pivot["vfs_spring_from"] = str(sf) if isinstance(sf, str) else float(sf)
    if "cursor_channel" in spec:
        pivot["vfs_cursor_channel"] = str(spec["cursor_channel"])
    if "guarded" in spec:
        pivot["vfs_guarded"] = bool(spec["guarded"])
    if "wrap" in spec:
        pivot["vfs_wrap"] = bool(spec["wrap"])
    if "step" in spec:
        pivot["vfs_step"] = float(spec["step"])
    if "fine_step" in spec:
        pivot["vfs_fine_step"] = float(spec["fine_step"])
    if "sound_event" in spec:
        pivot["vfs_sound_event"] = str(spec["sound_event"])


def build_sculpted_yoke(
    name: str,
    pivot: bpy.types.Object,
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
) -> None:
    """Build a multi-station sculpted rams-horn control yoke with rounded stadium hub, winged medallion, and ergonomic finger grips."""
    # 1. Forward chrome shaft collar & dust boot ring
    make_tube(f"{name}_shaft_collar", (0.012, 0.0, 0.0), (0.044, 0.0, 0.0), 0.019, 0.015, 18, mats["aluminum_cast"], col, parent=pivot)

    # 2. Rounded stadium center hub shell (superellipse cross-section lofted along X with front/aft bevels)
    hub_rings: List[List[Vec3]] = []
    n_seg = 20
    for x_h, ry, rz in (
        (0.020, 0.018, 0.032),
        (0.014, 0.024, 0.043),
        (-0.012, 0.025, 0.044),
        (-0.020, 0.022, 0.039),
        (-0.022, 0.017, 0.031),
    ):
        ring: List[Vec3] = []
        for s in range(n_seg):
            ang = (s / n_seg) * 2.0 * math.pi
            ca, sa = math.cos(ang), math.sin(ang)
            # Superellipse exponent ~2.5 for smooth rounded stadium profile
            sy = math.copysign(abs(sa) ** 0.72, sa) * ry
            sz = math.copysign(abs(ca) ** 0.72, ca) * rz
            ring.append((x_h, sy, sz))
        hub_rings.append(ring)
    make_loft(f"{name}_hub", hub_rings, mats["yoke_grip"], col, parent=pivot, closed_cols=True, flip=True, cap_ends=True, smooth=True)

    # Brushed-aluminum emblem bezel frame and UV-mapped winged VFS crest medallion on hub front face
    make_box(f"{name}_emblem_frame", (0.003, 0.026, 0.044), (-0.0218, 0.001, 0.0), mats["aluminum_cast"], col, parent=pivot)
    emblem_verts = [
        (-0.0236, -0.010, -0.019),
        (-0.0236, -0.010, 0.019),
        (-0.0236, 0.012, 0.019),
        (-0.0236, 0.012, -0.019),
    ]
    create_mesh_object(
        f"{name}_emblem",
        emblem_verts,
        [(0, 1, 2, 3)],
        mats.get("placard_yoke_emblem", mats["aluminum_cast"]),
        col,
        parent=pivot,
        smooth=False,
        vert_uvs=[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
    )

    # 3. Continuous multi-ring swept crossbar & ergonomic finger-contoured grip horns (left & right)
    horn_stations = [
        # (x, y, abs_z, rad_x, rad_yz)
        (0.002, -0.004, 0.034, 0.0135, 0.0155),
        (-0.001, -0.011, 0.054, 0.0130, 0.0148),
        (-0.005, -0.018, 0.075, 0.0128, 0.0142),
        (-0.009, -0.020, 0.091, 0.0132, 0.0145),
        (-0.013, -0.012, 0.101, 0.0140, 0.0150),
        (-0.016, 0.002, 0.105, 0.0148, 0.0156),
        (-0.018, 0.016, 0.105, 0.0142, 0.0146),
        (-0.020, 0.030, 0.105, 0.0158, 0.0166),
        (-0.022, 0.044, 0.104, 0.0145, 0.0150),
        (-0.024, 0.058, 0.103, 0.0162, 0.0170),
        (-0.026, 0.071, 0.099, 0.0154, 0.0160),
        (-0.027, 0.083, 0.094, 0.0172, 0.0180),
        (-0.028, 0.091, 0.089, 0.0164, 0.0172),
        (-0.027, 0.096, 0.087, 0.0105, 0.0110),
    ]
    horn_cols = 16
    for side, tag in ((-1.0, "l"), (1.0, "r")):
        rings: List[List[Vec3]] = []
        n_st = len(horn_stations)
        for idx, (hx, hy, hz_abs, rx, ryz) in enumerate(horn_stations):
            hz = side * hz_abs
            p_prev = horn_stations[max(0, idx - 1)]
            p_next = horn_stations[min(n_st - 1, idx + 1)]
            tang = normalize3(
                (
                    p_next[0] - p_prev[0],
                    p_next[1] - p_prev[1],
                    side * (p_next[2] - p_prev[2]),
                )
            )
            # Local orthonormal frame with u roughly along X and w perpendicular in YZ
            u_vec = normalize3((1.0 - tang[0] * tang[0], -tang[0] * tang[1], -tang[0] * tang[2]))
            w_vec = normalize3(
                (
                    tang[1] * u_vec[2] - tang[2] * u_vec[1],
                    tang[2] * u_vec[0] - tang[0] * u_vec[2],
                    tang[0] * u_vec[1] - tang[1] * u_vec[0],
                )
            )
            ring: List[Vec3] = []
            for s in range(horn_cols):
                ang = (s / horn_cols) * 2.0 * math.pi
                ca, sa = math.cos(ang), math.sin(ang)
                ring.append(
                    (
                        hx + rx * ca * u_vec[0] + ryz * sa * w_vec[0],
                        hy + rx * ca * u_vec[1] + ryz * sa * w_vec[1],
                        hz + rx * ca * u_vec[2] + ryz * sa * w_vec[2],
                    )
                )
            rings.append(ring)
        make_loft(
            f"{name}_horn_{tag}",
            rings,
            mats["yoke_leather"],
            col,
            parent=pivot,
            closed_cols=True,
            flip=True,
            cap_ends=True,
            smooth=True,
        )
        # Satin-aluminum grip ferrule collar rings at bottom and top of leather grip section
        make_tube(
            f"{name}_ferrule_bot_{tag}",
            (-0.015, -0.002, side * 0.104),
            (-0.016, 0.003, side * 0.105),
            0.0158,
            0.0160,
            16,
            mats["aluminum_cast"],
            col,
            parent=pivot,
        )
        make_tube(
            f"{name}_ferrule_top_{tag}",
            (-0.026, 0.073, side * 0.098),
            (-0.027, 0.077, side * 0.096),
            0.0166,
            0.0172,
            16,
            mats["aluminum_cast"],
            col,
            parent=pivot,
        )
        # Sculpted inward-canted thumb switch housing pod on upper horn crown
        make_tube(
            f"{name}_thumb_pod_{tag}",
            (-0.025, 0.082, side * 0.094),
            (-0.026, 0.084, side * 0.071),
            0.0145,
            0.0115,
            14,
            mats["yoke_grip"],
            col,
            parent=pivot,
        )

    # 4. Coiled black microphone/switch cord hanging beneath the yoke hub
    make_tube(
        f"{name}_coiled_cord",
        (0.010, -0.022, -0.028),
        (0.095, -0.078, -0.042),
        0.0055,
        0.0055,
        12,
        mats["control_black"],
        col,
        parent=pivot,
        flutes=10,
        flute_depth=0.14,
    )


def build_treaded_pedal_pad(
    name: str,
    y_center: float,
    pivot: bpy.types.Object,
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
) -> None:
    """Build a cast-aluminum rudder/toe-brake pedal faceplate with boot-retaining side lips and non-slip horizontal tread bars."""
    # Recessed dark-anodized cast backing plate
    make_box(f"{name}_backing", (0.009, 0.114, 0.084), (-0.004, y_center, 0.0), mats["pedal_cast_dark"], col, parent=pivot)
    # Left & right raised boot-retaining side flanges
    for side, tag in ((-1.0, "l"), (1.0, "r")):
        make_box(
            f"{name}_flange_{tag}",
            (0.018, 0.116, 0.006),
            (-0.007, y_center, side * 0.044),
            mats["aluminum_cast"],
            col,
            parent=pivot,
        )
    # Upper "TOE BRAKE" pressure bar & lower heel stirrup lip
    make_box(f"{name}_top_cap", (0.018, 0.010, 0.092), (-0.008, y_center + 0.055, 0.0), mats["aluminum_cast"], col, parent=pivot)
    make_box(f"{name}_heel_lip", (0.022, 0.008, 0.092), (-0.010, y_center - 0.055, 0.0), mats["aluminum_cast"], col, parent=pivot)
    # 6 horizontal brushed-aluminum non-slip tread ribs across the pedal face
    for r_idx, dy in enumerate((-0.038, -0.023, -0.008, 0.007, 0.022, 0.037)):
        make_box(
            f"{name}_tread_{r_idx}",
            (0.006, 0.0065, 0.078),
            (-0.010, y_center + dy, 0.0),
            mats["aluminum_cast"],
            col,
            parent=pivot,
        )


def build_control_geometry_for_node(
    name: str,
    pivot: bpy.types.Object,
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
) -> None:
    """Attach purpose-built, visually distinct 3D control meshes to each interactive pivot."""
    if name in ("yoke_column_left", "yoke_column_right"):
        make_tube(f"{name}_shaft", (-0.120, 0.0, 0.0), (0.145, 0.0, 0.0), 0.013, 0.013, 18, mats["chrome_shaft"], col, parent=pivot)
    elif name in ("yoke", "yoke_right"):
        build_sculpted_yoke(name, pivot, mats, col)
    elif name == "sw_yoke_trim_left":
        make_box(f"{name}_bezel", (0.008, 0.024, 0.014), (0.002, 0.0, 0.0), mats["aluminum_cast"], col, parent=pivot)
        make_box(f"{name}_rocker_l", (0.012, 0.018, 0.0045), (-0.004, 0.0, -0.003), mats["control_black"], col, parent=pivot)
        make_box(f"{name}_rocker_r", (0.012, 0.018, 0.0045), (-0.004, 0.0, 0.003), mats["control_black"], col, parent=pivot)
    elif name == "btn_yoke_ap_disc":
        make_tube(f"{name}_collar", (-0.002, 0.0, 0.0), (0.006, 0.0, 0.0), 0.0072, 0.0078, 14, mats["aluminum_cast"], col, parent=pivot)
        make_tube(f"{name}_cap", (-0.008, 0.0, 0.0), (-0.001, 0.0, 0.0), 0.0055, 0.0055, 14, mats["control_red"], col, parent=pivot)
    elif name.startswith("pedal_rudder_") or name.startswith("pedal_copilot_"):
        # Lower torque-tube collar & cross-bar at y = -0.065 (world y = -0.275)
        make_tube(f"{name}_bar", (0.012, -0.065, -0.052), (0.012, -0.065, 0.052), 0.014, 0.014, 14, mats["pedal_cast_dark"], col, parent=pivot)
        # Twin forged-aluminum vertical side arms rising behind the pedal pad (x = +0.010..+0.012, clear of backing plate)
        for side, tag in ((-1.0, "l"), (1.0, "r")):
            make_tube(
                f"{name}_arm_{tag}",
                (0.012, -0.065, side * 0.034),
                (0.010, 0.082, side * 0.034),
                0.0075,
                0.0068,
                10,
                mats["aluminum_cast"],
                col,
                parent=pivot,
            )
        # Upper hinge pin & hydraulic brake master cylinder behind pedal
        make_tube(f"{name}_hinge_pin", (0.008, 0.080, -0.044), (0.008, 0.080, 0.044), 0.0055, 0.0055, 10, mats["chrome_shaft"], col, parent=pivot)
        make_tube(f"{name}_brake_cyl", (0.038, -0.058, 0.0), (0.024, 0.018, 0.0), 0.012, 0.012, 12, mats["cadmium_gold"], col, parent=pivot)
        make_tube(f"{name}_brake_rod", (0.024, 0.018, 0.0), (0.010, 0.078, 0.0), 0.0045, 0.0045, 10, mats["chrome_shaft"], col, parent=pivot)
        if name.startswith("pedal_copilot_"):
            build_treaded_pedal_pad(name, 0.080, pivot, mats, col)
    elif name in ("pedal_brake_left", "pedal_brake_right"):
        build_treaded_pedal_pad(name, 0.000, pivot, mats, col)
    elif name == "wheel_elevator_trim":
        make_tube(
            f"{name}_disc",
            (0.0, 0.0, -0.009),
            (0.0, 0.0, 0.009),
            0.068,
            0.068,
            28,
            mats["control_black"],
            col,
            parent=pivot,
            flutes=18,
            flute_depth=0.035,
        )
        make_box(f"{name}_takeoff_stripe", (0.012, 0.006, 0.020), (-0.062, 0.0, 0.0), mats["control_white"], col, parent=pivot)
    elif name == "lever_flaps":
        make_box(f"{name}_arm", (0.052, 0.006, 0.005), (-0.026, 0.0, 0.0), mats["chrome_shaft"], col, parent=pivot)
        make_box(f"{name}_airfoil_paddle", (0.024, 0.010, 0.032), (-0.056, 0.0, 0.0), mats["control_white"], col, parent=pivot)
    elif name == "handle_parking_brake":
        make_tube(f"{name}_rod", (0.0, 0.0, 0.0), (0.032, 0.0, 0.0), 0.004, 0.004, 10, mats["chrome_shaft"], col, parent=pivot)
        make_tube(f"{name}_tbar", (-0.006, 0.0, -0.024), (-0.006, 0.0, 0.024), 0.007, 0.007, 12, mats["control_black"], col, parent=pivot)
    elif name == "plunger_throttle":
        make_tube(f"{name}_rod", (-0.010, 0.0, 0.0), (0.036, 0.0, 0.0), 0.0055, 0.0055, 14, mats["chrome_shaft"], col, parent=pivot)
        # Large smooth rounded black cushion throttle knob (distinct by diameter & smooth profile)
        make_tube(f"{name}_knob_rear", (-0.034, 0.0, 0.0), (-0.010, 0.0, 0.0), 0.021, 0.015, 22, mats["control_black"], col, parent=pivot)
        make_tube(f"{name}_knob_cap", (-0.038, 0.0, 0.0), (-0.034, 0.0, 0.0), 0.016, 0.021, 22, mats["control_black"], col, parent=pivot)
    elif name == "collar_throttle_friction":
        make_tube(
            f"{name}_nut",
            (-0.008, 0.0, 0.0),
            (0.004, 0.0, 0.0),
            0.013,
            0.013,
            20,
            mats["aluminum_cast"],
            col,
            parent=pivot,
            flutes=10,
            flute_depth=0.06,
        )
    elif name == "plunger_mixture":
        make_tube(f"{name}_rod", (-0.010, 0.0, 0.0), (0.036, 0.0, 0.0), 0.005, 0.005, 14, mats["chrome_shaft"], col, parent=pivot)
        # Red 6-fluted vernier star knob with center lock button (distinct by fluted silhouette & red color)
        make_tube(
            f"{name}_vernier_knob",
            (-0.034, 0.0, 0.0),
            (-0.010, 0.0, 0.0),
            0.018,
            0.015,
            24,
            mats["control_red"],
            col,
            parent=pivot,
            flutes=6,
            flute_depth=0.14,
        )
        make_tube(f"{name}_vernier_btn", (-0.039, 0.0, 0.0), (-0.034, 0.0, 0.0), 0.007, 0.007, 14, mats["control_red"], col, parent=pivot)
    elif name == "switch_ignition_key":
        make_tube(f"{name}_bezel", (-0.004, 0.0, 0.0), (0.006, 0.0, 0.0), 0.012, 0.013, 18, mats["aluminum_cast"], col, parent=pivot)
        make_box(f"{name}_key_blade", (0.018, 0.018, 0.003), (-0.013, 0.0, 0.0), mats["chrome_shaft"], col, parent=pivot)
    elif name == "pull_alt_static":
        make_tube(f"{name}_rod", (0.0, 0.0, 0.0), (0.024, 0.0, 0.0), 0.0035, 0.0035, 10, mats["chrome_shaft"], col, parent=pivot)
        make_tube(f"{name}_cap", (-0.010, 0.0, 0.0), (0.0, 0.0, 0.0), 0.009, 0.008, 16, mats["control_red"], col, parent=pivot)
    elif name == "selector_fuel_tank":
        make_tube(f"{name}_hub", (0.0, 0.034, 0.0), (0.0, 0.048, 0.0), 0.014, 0.012, 16, mats["control_red"], col, parent=pivot)
        make_box(f"{name}_pointer", (0.048, 0.010, 0.014), (0.016, 0.044, 0.0), mats["control_red"], col, parent=pivot)
    elif name == "pull_fuel_shutoff":
        make_tube(f"{name}_rod", (0.0, 0.0, 0.0), (0.036, 0.0, 0.0), 0.004, 0.004, 10, mats["chrome_shaft"], col, parent=pivot)
        make_box(f"{name}_red_knob", (0.014, 0.022, 0.022), (-0.008, 0.0, 0.0), mats["control_red"], col, parent=pivot)
    elif name in ("rocker_master_alt", "rocker_master_bat"):
        make_box(f"{name}_paddle", (0.012, 0.024, 0.014), (-0.005, 0.0, 0.0), mats["control_red"], col, parent=pivot)
    elif name == "rocker_avionics_master":
        make_box(f"{name}_paddle", (0.012, 0.024, 0.016), (-0.005, 0.0, 0.0), mats["control_white"], col, parent=pivot)
    elif name.startswith("rocker_"):
        make_box(f"{name}_paddle", (0.012, 0.022, 0.014), (-0.005, 0.0, 0.0), mats["control_black"], col, parent=pivot)
    elif name.startswith("knob_dimmer_"):
        make_tube(
            f"{name}_dial",
            (-0.011, 0.0, 0.0),
            (0.003, 0.0, 0.0),
            0.0075,
            0.0085,
            16,
            mats["control_black"],
            col,
            parent=pivot,
            flutes=10,
            flute_depth=0.05,
        )
        make_box(f"{name}_tick", (0.003, 0.006, 0.0018), (-0.0115, 0.0035, 0.0), mats["control_white"], col, parent=pivot)
    elif name.startswith("cb_"):
        make_tube(f"{name}_collar", (-0.003, 0.0, 0.0), (0.005, 0.0, 0.0), 0.0062, 0.0062, 14, mats["aluminum_cast"], col, parent=pivot)
        make_tube(f"{name}_button", (-0.009, 0.0, 0.0), (-0.003, 0.0, 0.0), 0.0046, 0.0046, 14, mats["control_white"], col, parent=pivot)
    elif name in ("knob_com1_khz", "knob_nav1_khz", "knob_xpdr_code_inner"):
        # Inner concentric rotary ring
        make_tube(f"{name}_inner", (-0.009, 0.0, 0.0), (0.003, 0.0, 0.0), 0.0052, 0.0055, 16, mats["control_black"], col, parent=pivot, flutes=8, flute_depth=0.05)
    elif name in ("knob_com1_mhz", "knob_nav1_mhz", "knob_xpdr_code_outer"):
        # Outer concentric rotary skirt
        make_tube(f"{name}_outer", (-0.006, 0.0, 0.0), (0.004, 0.0, 0.0), 0.0092, 0.0098, 18, mats["control_black"], col, parent=pivot, flutes=12, flute_depth=0.05)
    elif name.startswith("knob_"):
        make_tube(f"{name}_knob", (-0.010, 0.0, 0.0), (0.003, 0.0, 0.0), 0.0070, 0.0076, 16, mats["control_black"], col, parent=pivot, flutes=10, flute_depth=0.05)
    elif name in ("sw_annun_test_dim", "sw_elt_remote"):
        mat = mats["control_red"] if name == "sw_elt_remote" else mats["chrome_shaft"]
        make_tube(f"{name}_bat", (-0.015, 0.0, 0.0), (0.002, 0.0, 0.0), 0.0024, 0.0032, 10, mat, col, parent=pivot)
    elif name.startswith("btn_"):
        make_box(f"{name}_key", (0.005, 0.009, 0.014), (-0.002, 0.0, 0.0), mats["control_black"], col, parent=pivot)
    elif name in ("pull_cabin_heat", "pull_cabin_air"):
        make_tube(f"{name}_rod", (0.0, 0.0, 0.0), (0.025, 0.0, 0.0), 0.0035, 0.0035, 10, mats["chrome_shaft"], col, parent=pivot)
        make_tube(f"{name}_knob", (-0.012, 0.0, 0.0), (0.0, 0.0, 0.0), 0.010, 0.0085, 16, mats["control_black"], col, parent=pivot)
    elif name == "lever_defrost":
        make_box(f"{name}_slider", (0.014, 0.012, 0.008), (-0.006, 0.0, 0.0), mats["control_black"], col, parent=pivot)
    elif name in ("handle_door_left", "handle_door_right"):
        side = -1.0 if name.endswith("left") else 1.0
        make_box(f"{name}_escutcheon", (0.044, 0.032, 0.008), (0.0, 0.0, -side * 0.004), mats["aluminum_cast"], col, parent=pivot)
        make_box(f"{name}_lever", (0.095, 0.016, 0.012), (-0.042, 0.0, -side * 0.014), mats["chrome_shaft"], col, parent=pivot)
    elif name in ("visor_left", "visor_right"):
        make_tube(f"{name}_hinge_bar", (0.0, 0.0, -0.065), (0.0, 0.0, 0.065), 0.005, 0.005, 10, mats["aluminum_cast"], col, parent=pivot)
        make_box(f"{name}_pane", (0.185, 0.004, 0.310), (0.095, -0.012, 0.0), mats["visor_acrylic"], col, parent=pivot)
    elif name in ("vent_air_left", "vent_air_right"):
        side = -1.0 if name.endswith("left") else 1.0
        make_tube(
            f"{name}_nozzle",
            (0.0, 0.0, 0.0),
            (0.0, -0.012, -side * 0.032),
            0.022,
            0.017,
            18,
            mats["aluminum_cast"],
            col,
            parent=pivot,
        )
    else:
        raise RuntimeError(f"Unhandled 3D control mesh builder for node '{name}'")


def build_interactive_controls(
    imap: Dict[str, Any],
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
) -> None:
    """Instantiate all 97 nodes from interaction_map.toml in topological parent->child order."""
    toml_nodes: Dict[str, Dict[str, Any]] = imap.get("nodes", {})
    missing_in_layout = sorted(set(toml_nodes.keys()) - set(NODE_LAYOUT.keys()))
    extra_in_layout = sorted(set(NODE_LAYOUT.keys()) - set(toml_nodes.keys()))
    if missing_in_layout or extra_in_layout:
        raise RuntimeError(
            f"NODE_LAYOUT out of sync with interaction_map.toml: missing={missing_in_layout}, extra={extra_in_layout}"
        )

    pivots: Dict[str, bpy.types.Object] = {}

    def ensure_node(name: str) -> bpy.types.Object:
        if name in pivots:
            return pivots[name]
        world_pos, parent_name = NODE_LAYOUT[name]
        parent_obj = ensure_node(parent_name) if parent_name is not None else None
        spec = toml_nodes[name]
        motion = str(spec["motion"])
        axis_model: Optional[Vec3] = None
        if motion != "none":
            ax = spec["axis"]
            axis_model = (float(ax[0]), float(ax[1]), float(ax[2]))
        joint_kind = "revolute" if motion == "rotate" else ("prismatic" if motion == "translate" else "fixed")
        pivot = create_joint_pivot(
            name=name,
            world_pos_model=world_pos,
            axis_model=axis_model,
            collection=col,
            parent=parent_obj,
            joint_kind=joint_kind,
        )
        populate_node_extras(pivot, spec)
        build_control_geometry_for_node(name, pivot, mats, col)
        pivots[name] = pivot
        return pivot

    for node_name in toml_nodes:
        ensure_node(node_name)


def parse_args() -> argparse.Namespace:
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    parser = argparse.ArgumentParser(description="Build Trainer 180 interactive 3D cockpit blockout")
    parser.add_argument("--out-dir", type=Path, default=None, help="Override output directory")
    parser.add_argument("--toml", type=Path, default=None, help="Override path to interaction_map.toml")
    parser.add_argument("--render-views", action="store_true", help="Render 3 cockpit EEVEE camera angles")
    return parser.parse_args(argv)


def main() -> None:
    args = parse_args()
    assets_root = os.environ.get("VFS_ASSETS_OUT")
    if not assets_root and args.out_dir is None:
        raise RuntimeError("VFS_ASSETS_OUT is not set and --out-dir was not provided")

    out_dir = args.out_dir if args.out_dir is not None else (Path(assets_root) / "trainer180")
    out_dir.mkdir(parents=True, exist_ok=True)

    imap = load_interaction_map(args.toml)

    reset_scene()
    cockpit_col = ensure_collection("Trainer180_Cockpit")
    mats = build_materials()
    mats.update(build_instrument_and_placard_materials(assets_root, out_dir))

    build_perforated_main_panel(mats, cockpit_col)
    build_radio_stack_and_glareshield(mats, cockpit_col)
    build_cabin_structure(mats, cockpit_col)
    build_interactive_controls(imap, mats, cockpit_col)

    glb_path = out_dir / "trainer180_cockpit.glb"
    blend_path = out_dir / "trainer180_cockpit.blend"
    export_glb(glb_path)
    bpy.ops.wm.save_as_mainfile(filepath=str(blend_path), check_existing=False)
    print(f"Exported Cockpit GLB:   {glb_path}")
    print(f"Saved Cockpit Blend:    {blend_path}")

    if args.render_views:
        apply_live_atlas_preview_for_renders(assets_root, out_dir)
        renders_dir = out_dir / "renders"
        views = [
            # 1. Pilot design eye POV (F1 camera at [0.02, 0.56, -0.27] looking at six-pack + glareshield + radio stack)
            (renders_dir / "cockpit_pilot_pov.png", (0.04, 0.54, -0.25), (0.97, 0.30, -0.14), 24.0),
            # 2. Cabin three-quarter wide view from aft-right showing full ~1.06 m panel, dual yokes, seats, visors
            (renders_dir / "cockpit_three_quarter.png", (-0.18, 0.64, 0.36), (0.95, 0.23, -0.12), 23.0),
            # 3. Close-up of center radio stack, vernier throttle/mixture, flap lever, breakers, pedestal trim & fuel selector
            (renders_dir / "cockpit_pedestal_stack.png", (0.14, 0.32, -0.14), (0.84, 0.02, 0.03), 20.5),
        ]
        interior_lights = [
            ((0.35, 0.86, -0.24), 22.0, 0.22),
            ((0.35, 0.86, 0.24), 20.0, 0.22),
            ((0.68, 0.04, -0.18), 10.0, 0.18),
            ((0.68, 0.04, 0.18), 10.0, 0.18),
        ]
        render_eevee_views(
            views=views,
            width=1280,
            height=720,
            ground_y_model=None,
            bg_rgba=(0.45, 0.56, 0.68, 1.0),
            bg_strength=1.25,
            sun_energy=2.8,
            interior_lights_model=interior_lights,
        )
        # 4. Night / dusk backlit panel POV
        night_view = [(renders_dir / "cockpit_night_lit.png", (0.04, 0.54, -0.25), (0.97, 0.30, -0.14), 24.0)]
        night_lights = [
            ((0.75, 0.44, -0.26), 4.5, 0.14),
            ((0.75, 0.44, 0.10), 4.0, 0.14),
            ((0.35, 0.86, 0.00), 3.0, 0.22),
        ]
        render_eevee_views(
            views=night_view,
            width=1280,
            height=720,
            ground_y_model=None,
            bg_rgba=(0.03, 0.05, 0.09, 1.0),
            bg_strength=0.18,
            sun_energy=0.08,
            interior_lights_model=night_lights,
        )
        for v_path, _, _, _ in [*views, *night_view]:
            print(f"Rendered Cockpit PNG:   {v_path}")


if __name__ == "__main__":
    main()
