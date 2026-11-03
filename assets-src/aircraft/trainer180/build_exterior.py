"""Headless Blender builder for the VectorFS Trainer 180 exterior blockout (M0).

Usage:
  source scripts/env.sh antigravity
  ./assets-src/blender/run.sh assets-src/aircraft/trainer180/build_exterior.py [-- --render-preview]

Outputs (in $VFS_ASSETS_OUT/trainer180/):
  - trainer180_exterior.glb
  - trainer180_exterior.blend
  - preview.png (optional, when --render-preview is passed)
"""

from __future__ import annotations

import argparse
import json
import math
import os
import sys
from pathlib import Path
from typing import Any, Callable, Dict, List, Optional, Sequence, Tuple

import bpy

# Ensure assets-src/blender is importable when invoked via `blender -b -P`
THIS_DIR = Path(__file__).resolve().parent
BLENDER_ROOT = THIS_DIR.parents[1] / "blender"
if str(BLENDER_ROOT) not in sys.path:
    sys.path.insert(0, str(BLENDER_ROOT))

from lib.vfs_axes import Vec3, body_to_model, clamp, lerp, normalize3, sub3  # noqa: E402
from lib.vfs_export import export_glb, render_eevee_preview  # noqa: E402
from lib.vfs_scene import (  # noqa: E402
    build_grid_faces,
    create_joint_pivot,
    create_mesh_object,
    ensure_collection,
    make_pbr_material,
    reset_scene,
)


def load_aircraft_spec(spec_path: Optional[Path] = None) -> Dict[str, Any]:
    """Isolated dimension reader. Swaps cleanly to aircraft.toml once published on main."""
    path = spec_path if spec_path is not None else (THIS_DIR / "dims.json")
    with path.open("r", encoding="utf-8") as fh:
        return json.load(fh)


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


def loft_rings_mesh(
    name: str,
    rings_world_model: Sequence[Sequence[Vec3]],
    material: bpy.types.Material,
    collection: bpy.types.Collection,
    parent: Optional[bpy.types.Object] = None,
    origin_world_model: Vec3 = (0.0, 0.0, 0.0),
    closed_cols: bool = True,
    keep: Optional[Callable[[int, int], bool]] = None,
    flip: bool = False,
    cap_ends: bool = True,
    smooth: bool = True,
) -> bpy.types.Object:
    rows = len(rings_world_model)
    cols = len(rings_world_model[0])
    verts_local: List[Vec3] = []
    for ring in rings_world_model:
        for pt in ring:
            verts_local.append(sub3(pt, origin_world_model))
    faces = build_grid_faces(
        rows=rows,
        cols=cols,
        closed_cols=closed_cols,
        keep=keep,
        flip=flip,
        cap_ends=cap_ends,
    )
    return create_mesh_object(
        name=name,
        verts_local_model=verts_local,
        faces=faces,
        material=material,
        collection=collection,
        parent=parent,
        local_offset_model=(0.0, 0.0, 0.0),
        smooth=smooth,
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
) -> bpy.types.Object:
    """Create a capped cylinder/strut along an arbitrary local Model-space segment."""
    axis = normalize3(sub3(p1_local, p0_local))
    # Build orthonormal frame (u, w) perpendicular to axis
    ref: Vec3 = (1.0, 0.0, 0.0) if abs(axis[0]) < 0.85 else (0.0, 1.0, 0.0)
    ux = axis[1] * ref[2] - axis[2] * ref[1]
    uy = axis[2] * ref[0] - axis[0] * ref[2]
    uz = axis[0] * ref[1] - axis[1] * ref[0]
    u = normalize3((ux, uy, uz))
    w = normalize3(
        (
            axis[1] * u[2] - axis[2] * u[1],
            axis[2] * u[0] - axis[0] * u[2],
            axis[0] * u[1] - axis[1] * u[0],
        )
    )

    rings: List[List[Vec3]] = []
    for end_idx, (pt, rad) in enumerate(((p0_local, r0), (p1_local, r1))):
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
    return loft_rings_mesh(
        name=name,
        rings_world_model=rings,
        material=material,
        collection=collection,
        parent=parent,
        origin_world_model=(0.0, 0.0, 0.0),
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
    u_seg: int = 18,
    v_seg: int = 12,
) -> bpy.types.Object:
    rx, ry, rz = radii_model
    cx, cy, cz = center_local
    rings: List[List[Vec3]] = []
    for iv in range(v_seg + 1):
        # Clamp poles slightly off zero radius so end rings stay clean
        phi = lerp(0.04, math.pi - 0.04, iv / v_seg)
        sp, cp = math.sin(phi), math.cos(phi)
        ring: List[Vec3] = []
        for iu in range(u_seg):
            theta = (iu / u_seg) * 2.0 * math.pi
            ring.append((cx + rx * sp * math.cos(theta), cy + ry * cp, cz + rz * sp * math.sin(theta)))
        rings.append(ring)
    return loft_rings_mesh(
        name=name,
        rings_world_model=rings,
        material=material,
        collection=collection,
        parent=parent,
        origin_world_model=(0.0, 0.0, 0.0),
        closed_cols=True,
        cap_ends=True,
        smooth=True,
    )


def build_materials() -> Dict[str, bpy.types.Material]:
    return {
        "paint_fuselage": make_pbr_material("paint_fuselage", "#F2F0EA", roughness=0.32, coat_weight=0.65),
        "paint_wing": make_pbr_material("paint_wing", "#F1EFE9", roughness=0.38, coat_weight=0.50),
        "paint_trim_navy": make_pbr_material("paint_trim_navy", "#1F3A5F", roughness=0.40, coat_weight=0.45),
        "paint_trim_rust": make_pbr_material("paint_trim_rust", "#C8502E", roughness=0.42, coat_weight=0.40),
        "metal_bare": make_pbr_material("metal_bare", "#9AA0A6", roughness=0.35, metallic=0.88),
        "rubber_tire": make_pbr_material("rubber_tire", "#18191B", roughness=0.88, metallic=0.0),
        "glass_canopy": make_pbr_material("glass_canopy", "#BFD4DC", roughness=0.06, metallic=0.0, alpha=0.26),
        "cabin_dark": make_pbr_material("cabin_dark", "#2A2C30", roughness=0.82),
        "cabin_lining": make_pbr_material("cabin_lining", "#5A5852", roughness=0.90),
        "cabin_seat": make_pbr_material("cabin_seat", "#4A4238", roughness=0.85),
        "prop_blade": make_pbr_material("prop_blade", "#1A1C1E", roughness=0.50, metallic=0.15),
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
) -> None:
    stations: List[List[float]] = profile["fuselageStations"]
    exp = float(profile["superellipseExponent"])
    columns = 48
    base_rows = 72

    def station_interp(x: float) -> Tuple[float, float, float]:
        i = 0
        while i < len(stations) - 2 and x < stations[i + 1][0]:
            i += 1
        p = lambda k: stations[int(clamp(k, 0, len(stations) - 1))]
        a, b = p(i), p(i + 1)
        denom = a[0] - b[0]
        t = 0.0 if abs(denom) < 1e-12 else (a[0] - x) / denom

        def blend(idx: int) -> float:
            p0, p1, p2, p3 = p(i - 1)[idx], a[idx], b[idx], p(i + 2)[idx]
            return p1 + 0.5 * t * (
                p2 - p0 + t * (2 * p0 - 5 * p1 + 4 * p2 - p3 + t * (3 * (p1 - p2) + p3 - p0))
            )

        return (blend(1), blend(2), blend(3))

    xs = [lerp(stations[0][0], stations[-1][0], i / base_rows) for i in range(base_rows + 1)]
    xs.extend([1.0, 0.4, 0.36, -0.82, -0.92, -1.55])
    xs = sorted(set(round(v, 6) for v in xs), reverse=True)

    rings: List[List[Vec3]] = []
    for x in xs:
        top, bottom, half = station_interp(x)
        cy = (top + bottom) * 0.5
        hy = (top - bottom) * 0.5
        ring: List[Vec3] = []
        for c in range(columns):
            ang = (c / columns) * 2.0 * math.pi
            sa, ca = math.sin(ang), math.cos(ang)
            sy = (1.0 if ca >= 0.0 else -1.0) * (abs(ca) ** exp)
            sz = (1.0 if sa >= 0.0 else -1.0) * (abs(sa) ** exp)
            ring.append((x, cy + hy * sy, half * sz))
        rings.append(ring)

    def is_window(x_mid: float, col_idx: int) -> bool:
        deg = (col_idx / columns) * 360.0
        from_top = min(deg, 360.0 - deg)
        if 0.4 < x_mid < 1.0:
            return from_top < 67.5
        if -0.82 < x_mid < 0.36:
            return 37.5 < from_top < 82.5
        if -1.55 < x_mid < -0.92:
            return 45.0 < from_top < 82.5
        return False

    mid_x = lambda r: (xs[r] + xs[r + 1]) * 0.5

    loft_rings_mesh(
        name="fuselage_skin",
        rings_world_model=rings,
        material=mats["paint_fuselage"],
        collection=col,
        closed_cols=True,
        keep=lambda r, c: not is_window(mid_x(r), c),
        cap_ends=True,
    )

    loft_rings_mesh(
        name="fuselage_glass",
        rings_world_model=rings,
        material=mats["glass_canopy"],
        collection=col,
        closed_cols=True,
        keep=lambda r, c: is_window(mid_x(r), c),
        cap_ends=False,
    )

    inset_rings = [[(p[0], p[1] * 0.985 + 0.004, p[2] * 0.975) for p in ring] for ring in rings]
    loft_rings_mesh(
        name="fuselage_lining",
        rings_world_model=inset_rings,
        material=mats["cabin_lining"],
        collection=col,
        closed_cols=True,
        keep=lambda r, c: (-1.6 < mid_x(r) < 1.0) and not is_window(mid_x(r), c),
        flip=True,
        cap_ends=False,
    )

    # Livery accent bands offset 2 mm outside fuselage skin along both flanks
    outset_rings = [[(p[0], p[1], p[2] * 1.004 + (0.0015 if p[2] >= 0 else -0.0015)) for p in ring] for ring in rings]
    loft_rings_mesh(
        name="fuselage_stripe_navy",
        rings_world_model=outset_rings,
        material=mats["paint_trim_navy"],
        collection=col,
        closed_cols=True,
        keep=lambda r, c: (-4.1 < mid_x(r) < 1.75) and (c in (11, 12, 35, 36)),
        cap_ends=False,
    )
    loft_rings_mesh(
        name="fuselage_stripe_rust",
        rings_world_model=outset_rings,
        material=mats["paint_trim_rust"],
        collection=col,
        closed_cols=True,
        keep=lambda r, c: (-3.9 < mid_x(r) < 1.65) and (c in (13, 34)),
        cap_ends=False,
    )

    # Stainless exhaust pipe under right-front cowling
    make_tube_between(
        name="exhaust_stack",
        p0_local=(1.42, -0.39, 0.14),
        p1_local=(1.20, -0.46, 0.14),
        r0=0.034,
        r1=0.034,
        segments=14,
        material=mats["metal_bare"],
        collection=col,
    )


def build_wings(
    profile: Dict[str, Any],
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
) -> None:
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

    def make_wing_section(
        name: str,
        span_start: float,
        span_end: float,
        c_from: float,
        c_to: float,
        side: int,
        parent: Optional[bpy.types.Object] = None,
        origin_world: Vec3 = (0.0, 0.0, 0.0),
    ) -> bpy.types.Object:
        outline = naca_4digit_outline(
            c_from, c_to, float(af["thickness"]), float(af["camber"]), float(af["camberPos"]), points=18
        )
        rings: List[List[Vec3]] = []
        steps = 6
        for i in range(steps + 1):
            sp = lerp(span_start, span_end, i / steps)
            ch = wing_chord(sp)
            le = wing_le(sp)
            up = wing_y(sp)
            rings.append([(le - xc * ch, up + yc * ch, side * sp) for (xc, yc) in outline])
        return loft_rings_mesh(
            name=name,
            rings_world_model=rings,
            material=mats["paint_wing"],
            collection=col,
            parent=parent,
            origin_world_model=origin_world,
            closed_cols=True,
            flip=(side < 0),
            cap_ends=True,
        )

    # Cabin roof carry-through center wing section (-root_span to +root_span)
    center_outline = naca_4digit_outline(
        0.0, 1.0, float(af["thickness"]), float(af["camber"]), float(af["camberPos"]), points=16
    )
    center_rings = [
        [(root_le - xc * root_chord, top_y + yc * root_chord, z_pos) for (xc, yc) in center_outline]
        for z_pos in (-root_span, 0.0, root_span)
    ]
    loft_rings_mesh(
        name="wing_center_carrythrough",
        rings_world_model=center_rings,
        material=mats["paint_wing"],
        collection=col,
        closed_cols=True,
        flip=False,
        cap_ends=False,
    )

    for side in (1, -1):
        tag = "right" if side > 0 else "left"
        left = side < 0
        make_wing_section(f"wing_main_{tag}", root_span, tip_span, 0.0, hinge_c, side)
        for idx, (s0, s1) in enumerate(w["fixedTrailingSpans"]):
            make_wing_section(f"wing_te_fixed_{tag}_{idx}", float(s0), float(s1), hinge_c, 1.0, side)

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
        make_tube_between(
            name=f"wing_strut_{tag}",
            p0_local=strut_root,
            p1_local=strut_tip,
            r0=0.042,
            r1=0.036,
            segments=14,
            material=mats["paint_wing"],
            collection=col,
            z_squash=0.45,
        )

        # Wingtip navigation lamp
        nav_pos: Vec3 = (
            wing_le(tip_span) - tip_chord * 0.30,
            wing_y(tip_span),
            side * (tip_span + 0.03),
        )
        make_uv_sphere(
            name=f"light_nav_{tag}",
            center_local=nav_pos,
            radii_model=(0.055, 0.038, 0.038),
            material=mats["emissive_nav_red"] if left else mats["emissive_nav_green"],
            collection=col,
            u_seg=14,
            v_seg=8,
        )

    # Left-wing leading-edge landing lamp
    land_sp = float(profile["lightsModel"]["landingSpanLeft"])
    make_uv_sphere(
        name="light_landing_left",
        center_local=(wing_le(land_sp) + 0.005, top_y + 0.03, -land_sp),
        radii_model=(0.04, 0.055, 0.075),
        material=mats["emissive_white"],
        collection=col,
        u_seg=14,
        v_seg=8,
    )


def build_empennage(
    profile: Dict[str, Any],
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
) -> None:
    ht = profile["horizontalTail"]
    vt = profile["verticalTail"]

    def make_hstab_piece(
        name: str,
        side: int,
        c_from: float,
        c_to: float,
        origin_world: Vec3,
        parent: Optional[bpy.types.Object] = None,
    ) -> None:
        af = ht["airfoil"]
        outline = naca_4digit_outline(
            c_from, c_to, float(af["thickness"]), float(af["camber"]), float(af["camberPos"]), points=16
        )
        rings: List[List[Vec3]] = []
        for i in range(6):
            t = i / 5.0
            sp = lerp(float(ht["spanRange"][0]), float(ht["spanRange"][1]), t)
            ch = lerp(float(ht["chordRange"][0]), float(ht["chordRange"][1]), t)
            le = lerp(float(ht["leadingXRange"][0]), float(ht["leadingXRange"][1]), t)
            rings.append([(le - xc * ch, float(ht["planeY"]) + yc * ch, side * sp) for (xc, yc) in outline])
        loft_rings_mesh(
            name=name,
            rings_world_model=rings,
            material=mats["paint_wing"],
            collection=col,
            parent=parent,
            origin_world_model=origin_world,
            closed_cols=True,
            flip=(side < 0),
            cap_ends=True,
        )

    h_frac = float(ht["hingeChordFraction"])
    for side in (1, -1):
        tag = "right" if side > 0 else "left"
        make_hstab_piece(f"hstab_{tag}", side, 0.0, h_frac, (0.0, 0.0, 0.0))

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
        make_hstab_piece(f"elevator_{tag}_mesh", side, h_frac, 1.0, elev_origin, parent=elevator_pivot)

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

    # Vertical fin + rudder
    def make_vfin_piece(
        name: str,
        c_from: float,
        c_to: float,
        origin_world: Vec3,
        parent: Optional[bpy.types.Object] = None,
    ) -> None:
        af = vt["airfoil"]
        outline = naca_4digit_outline(
            c_from, c_to, float(af["thickness"]), float(af["camber"]), float(af["camberPos"]), points=16
        )
        rings: List[List[Vec3]] = []
        for i in range(6):
            t = i / 5.0
            h = lerp(float(vt["heightRange"][0]), float(vt["heightRange"][1]), t)
            ch = lerp(float(vt["chordRange"][0]), float(vt["chordRange"][1]), t)
            le = lerp(float(vt["leadingXRange"][0]), float(vt["leadingXRange"][1]), t)
            rings.append([(le - xc * ch, h, yc * ch) for (xc, yc) in outline])
        loft_rings_mesh(
            name=name,
            rings_world_model=rings,
            material=mats["paint_wing"],
            collection=col,
            parent=parent,
            origin_world_model=origin_world,
            closed_cols=True,
            flip=False,
            cap_ends=True,
        )

    v_frac = float(vt["hingeChordFraction"])
    make_vfin_piece("vfin_fixed", 0.0, v_frac, (0.0, 0.0, 0.0))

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
    make_vfin_piece("rudder_mesh", v_frac, 1.0, rudder_origin, parent=rudder_pivot)

    # Fin-top anti-collision beacon & tailcone white strobe
    beacon_pos = tuple(float(c) for c in profile["lightsModel"]["beacon"])
    strobe_pos = tuple(float(c) for c in profile["lightsModel"]["tailStrobe"])
    make_uv_sphere(
        name="light_beacon",
        center_local=(beacon_pos[0], beacon_pos[1], beacon_pos[2]),
        radii_model=(0.06, 0.048, 0.042),
        material=mats["emissive_nav_red"],
        collection=col,
        u_seg=14,
        v_seg=8,
    )
    make_uv_sphere(
        name="light_strobe_tail",
        center_local=(strobe_pos[0], strobe_pos[1], strobe_pos[2]),
        radii_model=(0.032, 0.032, 0.032),
        material=mats["emissive_white"],
        collection=col,
        u_seg=12,
        v_seg=8,
    )


def _build_wheel_meshes(
    wheel_pivot: bpy.types.Object,
    tag: str,
    radius: float,
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
) -> None:
    """Build lathe tire + hub centered on wheel_pivot with exact -radius bottom vertex (32 segs)."""
    profile = [
        (0.32, -0.42),
        (0.74, -0.46),
        (0.94, -0.30),
        (1.00, 0.00),
        (0.94, 0.30),
        (0.74, 0.46),
        (0.32, 0.42),
    ]
    seg_count = 32  # Divisible by 4 so k=24 hits sin=-1.0, cos=0.0 -> exact y = -radius!
    rings: List[List[Vec3]] = []
    for r_frac, z_frac in profile:
        rr = r_frac * radius
        zz = z_frac * radius * 0.82
        ring: List[Vec3] = []
        for k in range(seg_count):
            ang = (k / seg_count) * 2.0 * math.pi
            ring.append((rr * math.cos(ang), rr * math.sin(ang), zz))
        rings.append(ring)

    loft_rings_mesh(
        name=f"{tag}_tire",
        rings_world_model=rings,
        material=mats["rubber_tire"],
        collection=col,
        parent=wheel_pivot,
        origin_world_model=(0.0, 0.0, 0.0),
        closed_cols=True,
        flip=True,
        cap_ends=True,
    )

    make_tube_between(
        name=f"{tag}_hub",
        p0_local=(0.0, 0.0, -radius * 0.36),
        p1_local=(0.0, 0.0, radius * 0.36),
        r0=radius * 0.36,
        r1=radius * 0.36,
        segments=20,
        material=mats["metal_bare"],
        collection=col,
        parent=wheel_pivot,
    )


def build_landing_gear(
    physics: Dict[str, Any],
    profile: Dict[str, Any],
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
) -> None:
    leaf_cfg = profile["mainGearLeafRoot"]
    root_y = float(leaf_cfg["rootY"])
    root_abs_z = float(leaf_cfg["rootAbsZ"])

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

            top_local_y = -0.43 - nose_pos[1]
            make_tube_between(
                name="nose_strut_tube",
                p0_local=(-0.03, 0.0, 0.0),
                p1_local=(-0.03, top_local_y, 0.0),
                r0=0.030,
                r1=0.035,
                segments=14,
                material=mats["metal_bare"],
                collection=col,
                parent=steer,
            )
            make_uv_sphere(
                name="nose_wheel_fairing",
                center_local=(0.0, radius * 0.16, 0.0),
                radii_model=(radius * 1.72, radius * 0.96, radius * 0.64),
                material=mats["paint_fuselage"],
                collection=col,
                parent=steer,
            )

            wheel_nose = create_joint_pivot(
                name="wheelNose",
                world_pos_model=nose_pos,
                axis_model=(0.0, 0.0, 1.0),
                collection=col,
                parent=steer,
                joint_kind="revolute",
            )
            _build_wheel_meshes(wheel_nose, "wheelNose", radius, mats, col)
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
            make_tube_between(
                name=f"{gear_name}_spring_strut",
                p0_local=(0.0, 0.0, 0.0),
                p1_local=(0.0, local_wheel[1] + 0.05, local_wheel[2]),
                r0=0.050,
                r1=0.038,
                segments=12,
                material=mats["paint_fuselage"],
                collection=col,
                parent=leaf_pivot,
                z_squash=0.38,
            )
            make_uv_sphere(
                name=f"{gear_name}_wheel_fairing",
                center_local=(0.0, local_wheel[1] + radius * 0.16, local_wheel[2]),
                radii_model=(radius * 1.72, radius * 0.96, radius * 0.64),
                material=mats["paint_fuselage"],
                collection=col,
                parent=leaf_pivot,
            )

            wheel_pivot = create_joint_pivot(
                name=wheel_name,
                world_pos_model=pos_model,
                axis_model=(0.0, 0.0, 1.0),
                collection=col,
                parent=leaf_pivot,
                joint_kind="revolute",
            )
            _build_wheel_meshes(wheel_pivot, wheel_name, radius, mats, col)


def build_propeller(
    physics: Dict[str, Any],
    profile: Dict[str, Any],
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
) -> None:
    hub_pos = tuple(float(c) for c in profile["propeller"]["hubModel"])
    hub_world: Vec3 = (hub_pos[0], hub_pos[1], hub_pos[2])

    prop_pivot = create_joint_pivot(
        name="propeller",
        world_pos_model=hub_world,
        axis_model=(1.0, 0.0, 0.0),
        collection=col,
        joint_kind="revolute",
    )

    # Ogive spinner centered on prop hub (+X forward)
    spinner_stations = [
        (0.27, 0.004),
        (0.24, 0.050),
        (0.16, 0.110),
        (0.07, 0.150),
        (-0.03, 0.165),
    ]
    seg_count = 24
    spinner_rings: List[List[Vec3]] = []
    for x_off, rad in spinner_stations:
        ring: List[Vec3] = []
        for k in range(seg_count):
            ang = (k / seg_count) * 2.0 * math.pi
            ring.append((x_off, rad * math.cos(ang), rad * math.sin(ang)))
        spinner_rings.append(ring)

    loft_rings_mesh(
        name="propeller_spinner",
        rings_world_model=spinner_rings,
        material=mats["paint_trim_navy"],
        collection=col,
        parent=prop_pivot,
        origin_world_model=(0.0, 0.0, 0.0),
        closed_cols=True,
        flip=False,
        cap_ends=True,
    )

    # Two twisted airfoil blades matching TRAINER.propDiameter (1.93 m)
    tip_r = float(physics["propDiameterM"]) * 0.5
    outline = naca_4digit_outline(0.0, 1.0, 0.12, 0.03, 0.40, points=10)
    deg = math.pi / 180.0
    for sign in (1, -1):
        tag = "upper" if sign > 0 else "lower"
        blade_rings: List[List[Vec3]] = []
        for i in range(11):
            t = i / 10.0
            r = lerp(0.10, tip_r, t)
            chord_shape = math.sin((min(1.0, t * 1.25) * math.pi) / 1.3)
            tip_taper = (1.0 - (t - 0.92) * 5.0) if t > 0.92 else 1.0
            chord = lerp(0.10, 0.16, chord_shape) * tip_taper
            twist = lerp(38.0, 13.0, t) * deg * sign
            ct, st = math.cos(twist), math.sin(twist)
            ring = []
            for xc, yc in outline:
                px = (xc - 0.40) * chord
                py = yc * chord
                ring.append((py * ct - px * st, sign * r, px * ct * sign + py * st))
            blade_rings.append(ring)

        loft_rings_mesh(
            name=f"propeller_blade_{tag}",
            rings_world_model=blade_rings,
            material=mats["prop_blade"],
            collection=col,
            parent=prop_pivot,
            origin_world_model=(0.0, 0.0, 0.0),
            closed_cols=True,
            flip=(sign < 0),
            cap_ends=True,
        )


def build_cabin_blockout(
    profile: Dict[str, Any],
    mats: Dict[str, bpy.types.Material],
    col: bpy.types.Collection,
) -> None:
    make_box_mesh("cabin_floor", (1.38, 0.035, 0.72), (0.20, -0.30, 0.0), mats["cabin_dark"], col)
    make_box_mesh("cabin_panel", (0.05, 0.38, 0.86), (0.95, 0.24, 0.0), mats["cabin_dark"], col)
    make_box_mesh("cabin_glareshield", (0.20, 0.035, 0.78), (0.90, 0.45, 0.0), mats["cabin_dark"], col)

    for tag, z_seat in (("left", -0.24), ("right", 0.24)):
        make_box_mesh(f"seat_front_{tag}_cushion", (0.44, 0.08, 0.38), (-0.12, -0.06, z_seat), mats["cabin_seat"], col)
        make_box_mesh(f"seat_front_{tag}_back", (0.08, 0.56, 0.38), (-0.33, 0.26, z_seat), mats["cabin_seat"], col)

    make_box_mesh("seat_rear_cushion", (0.42, 0.08, 0.76), (-0.92, -0.06, 0.0), mats["cabin_seat"], col)
    make_box_mesh("seat_rear_back", (0.08, 0.50, 0.72), (-1.12, 0.22, 0.0), mats["cabin_seat"], col)

    yp = tuple(float(c) for c in profile["cabin"]["yokePivotModel"])
    yoke_world: Vec3 = (yp[0], yp[1], yp[2])
    make_tube_between(
        name="yoke_column_tube",
        p0_local=yoke_world,
        p1_local=(0.97, yoke_world[1], yoke_world[2]),
        r0=0.013,
        r1=0.013,
        segments=10,
        material=mats["metal_bare"],
        collection=col,
    )

    yoke_pivot = create_joint_pivot(
        name="yoke",
        world_pos_model=yoke_world,
        axis_model=(1.0, 0.0, 0.0),
        collection=col,
        joint_kind="compound",
    )
    make_box_mesh("yoke_hub", (0.03, 0.05, 0.22), (0.0, -0.02, 0.0), mats["cabin_dark"], col, parent=yoke_pivot)
    make_tube_between(
        name="yoke_horn_left",
        p0_local=(0.0, -0.02, -0.10),
        p1_local=(-0.02, 0.09, -0.11),
        r0=0.014,
        r1=0.013,
        segments=10,
        material=mats["cabin_dark"],
        collection=col,
        parent=yoke_pivot,
    )
    make_tube_between(
        name="yoke_horn_right",
        p0_local=(0.0, -0.02, 0.10),
        p1_local=(-0.02, 0.09, 0.11),
        r0=0.014,
        r1=0.013,
        segments=10,
        material=mats["cabin_dark"],
        collection=col,
        parent=yoke_pivot,
    )


def parse_args() -> argparse.Namespace:
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    parser = argparse.ArgumentParser(description="Build Trainer 180 exterior blockout")
    parser.add_argument("--out-dir", type=Path, default=None, help="Override output directory")
    parser.add_argument("--render-preview", action="store_true", help="Render 1280x720 EEVEE preview PNG")
    return parser.parse_args(argv)


def main() -> None:
    args = parse_args()
    assets_root = os.environ.get("VFS_ASSETS_OUT")
    if not assets_root and args.out_dir is None:
        raise RuntimeError("VFS_ASSETS_OUT is not set and --out-dir was not provided")

    out_dir = args.out_dir if args.out_dir is not None else (Path(assets_root) / "trainer180")
    out_dir.mkdir(parents=True, exist_ok=True)

    spec = load_aircraft_spec()
    physics = spec["physicsBodyFRD"]
    profile = spec["profileModelSpace"]

    reset_scene()
    aircraft_col = ensure_collection("Trainer180_Exterior")
    mats = build_materials()

    build_fuselage(profile, mats, aircraft_col)
    build_wings(profile, mats, aircraft_col)
    build_empennage(profile, mats, aircraft_col)
    build_landing_gear(physics, profile, mats, aircraft_col)
    build_propeller(physics, profile, mats, aircraft_col)
    build_cabin_blockout(profile, mats, aircraft_col)

    glb_path = out_dir / "trainer180_exterior.glb"
    blend_path = out_dir / "trainer180_exterior.blend"

    export_glb(glb_path)
    bpy.ops.wm.save_as_mainfile(filepath=str(blend_path), check_existing=False)
    print(f"Exported GLB:   {glb_path}")
    print(f"Saved Blend:    {blend_path}")

    if args.render_preview:
        preview_path = out_dir / "preview.png"
        render_eevee_preview(preview_path)
        print(f"Rendered PNG:   {preview_path}")


if __name__ == "__main__":
    main()
