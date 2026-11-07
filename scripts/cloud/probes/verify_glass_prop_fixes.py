#!/usr/bin/env python3
"""Task 2 verification probe for commits 0c15861 and 154e588 against Trainer 180 GLBs.

Reproduces the exact Rust algorithms in `crates/vfs-model/src/pass.rs`:
  1. `swept` and `blade_nodes` (`HUB_FRACTION = 0.5`) on `trainer180_exterior` LOD0/1/2.
  2. `panes` (IEEE-754 f32 `(c + 0.0).to_bits()` position welding + index union-find)
     on `trainer180_exterior` LOD0/1/2 and `trainer180_cockpit.glb`.
  3. `back_to_front` eye-distance sorting of `Pane::centre` vs Möller-Trumbore ray-cast
     near/far pane pairs on the Task 1 port/starboard aft chase views, authored rear-3/4
     view, left-seat views, and a full 360-degree chase orbit sweep (every 5 degrees).
"""
from __future__ import annotations

import argparse
from collections import defaultdict
import json
import math
from pathlib import Path
import struct
import sys

PROBE_DIR = Path(__file__).resolve().parent
if str(PROBE_DIR) not in sys.path:
    sys.path.insert(0, str(PROBE_DIR))

import glass_prop_inventory as inv  # noqa: E402

HUB_FRACTION = 0.5


def f32(val: float) -> float:
    """Round-trips a Python float through IEEE-754 binary32."""
    return struct.unpack("<f", struct.pack("<f", float(val)))[0]


def f32_pos_bits_plus_zero(pos) -> tuple[int, int, int]:
    """Matches Rust `v.position.map(|c| (c + 0.0).to_bits())` on f32."""
    out = []
    for c in pos:
        c32 = f32(f32(c) + 0.0)
        bits = struct.unpack("<I", struct.pack("<f", c32))[0]
        out.append(bits)
    return (out[0], out[1], out[2])


def pass_rs_panes(positions: list[tuple[float, float, float]], indices: list[int]) -> tuple[list[int], list[dict]]:
    """Exact port of `crates/vfs-model/src/pass.rs::panes` (commit 154e588)."""
    def bounds_centre_all():
        if not positions:
            return (0.0, 0.0, 0.0)
        mins = [min(f32(p[k]) for p in positions) for k in range(3)]
        maxs = [max(f32(p[k]) for p in positions) for k in range(3)]
        if all(math.isfinite(mins[k]) and math.isfinite(maxs[k]) for k in range(3)):
            return tuple(f32((mins[k] + maxs[k]) * 0.5) for k in range(3))
        return (0.0, 0.0, 0.0)

    if len(indices) % 3 != 0 or any(i < 0 or i >= len(positions) for i in indices):
        c = bounds_centre_all()
        return list(indices), [{"index_start": 0, "index_end": len(indices), "centre_local_m": c}]

    parent = list(range(len(positions)))

    def root(i: int) -> int:
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    def join(a: int, b: int) -> None:
        ra, rb = root(a), root(b)
        if ra != rb:
            parent[max(ra, rb)] = min(ra, rb)

    welded: dict[tuple[int, int, int], int] = {}
    for i, pos in enumerate(positions):
        key = f32_pos_bits_plus_zero(pos)
        first = welded.setdefault(key, i)
        join(first, i)

    tri_count = len(indices) // 3
    triangles = [indices[3 * t : 3 * t + 3] for t in range(tri_count)]
    for t in triangles:
        join(t[0], t[1])
        join(t[1], t[2])

    pieces: list[tuple[int, list[int]]] = []
    piece_slot: dict[int, int] = {}
    for t in triangles:
        r = root(t[0])
        if r in piece_slot:
            pieces[piece_slot[r]][1].extend(t)
        else:
            piece_slot[r] = len(pieces)
            pieces.append((r, list(t)))

    regrouped: list[int] = []
    out: list[dict] = []
    for _, lst in pieces:
        mins = [float("inf"), float("inf"), float("inf")]
        maxs = [float("-inf"), float("-inf"), float("-inf")]
        for idx in lst:
            p = positions[idx]
            for k in range(3):
                pk = f32(p[k])
                if pk < mins[k]:
                    mins[k] = pk
                if pk > maxs[k]:
                    maxs[k] = pk
        start = len(regrouped)
        regrouped.extend(lst)
        end = len(regrouped)
        centre = tuple(f32((mins[k] + maxs[k]) * 0.5) for k in range(3))
        out.append(
            {
                "index_start": start,
                "index_end": end,
                "index_count": end - start,
                "triangle_count": (end - start) // 3,
                "aabb_min_local_m": tuple(mins),
                "aabb_max_local_m": tuple(maxs),
                "centre_local_m": centre,
            }
        )
    return regrouped, out


def pass_rs_back_to_front(items: list[tuple[object, tuple[float, float, float]]]) -> list[object]:
    """Exact port of `crates/vfs-model/src/pass.rs::back_to_front`:
    sort descending by `p.length_squared()` (f32), tie-breaking ascending by key `T`.
    `p` is the eye-relative position `(world_pos - eye)`.
    """
    scored = []
    for key, rel in items:
        rx, ry, rz = f32(rel[0]), f32(rel[1]), f32(rel[2])
        d2 = f32(f32(rx * rx) + f32(ry * ry) + f32(rz * rz))
        scored.append((key, d2))
    scored.sort(key=lambda item: (-item[1], item[0]))
    return [k for k, _ in scored]


def verify_propeller_glb(scene: dict, glb_name: str) -> dict:
    nodes = scene["nodes"]
    parents = scene["parents"]
    world = scene["world"]
    meshes = scene["meshes"]

    prop_idx = next((i for i, n in enumerate(nodes) if n.get("name") == "propeller"), None)
    if prop_idx is None:
        return {"glb": glb_name, "swept": None, "blade_nodes": []}

    axis = inv.v_norm(inv.JOINT_DEFAULT_AXES["propeller"], (1.0, 0.0, 0.0))
    to_prop = inv.mat4_inv(world[prop_idx])

    def under(node: int, i: int) -> bool:
        cur = i
        while cur is not None:
            if cur == node:
                return True
            cur = parents[cur]
        return False

    prop_meshes = []
    per_node_details = []
    for i, n in enumerate(nodes):
        mesh_idx = n.get("mesh")
        if mesh_idx is None or mesh_idx >= len(meshes):
            continue
        if not under(prop_idx, i):
            continue
        local = inv.mat4_mul(to_prop, world[i])
        radius = 0.0
        axial_sum = 0.0
        count = 0
        min_along = float("inf")
        max_along = float("-inf")
        for prim in meshes[mesh_idx]["primitives"]:
            for pos in prim["positions"]:
                p = inv.mat4_transform_point(local, pos)
                along = inv.v_dot(p, axis)
                radial_vec = inv.v_sub(p, inv.v_scale(axis, along))
                r = inv.v_len(radial_vec)
                if r > radius:
                    radius = r
                if along < min_along:
                    min_along = along
                if along > max_along:
                    max_along = along
                axial_sum += along
                count += 1
        prop_meshes.append((i, radius, axial_sum, count))
        per_node_details.append(
            {
                "node_index": i,
                "node_name": n.get("name", f"node_{i}"),
                "radius_m": inv.r6(radius),
                "axial_min_m": inv.r6(min_along),
                "axial_max_m": inv.r6(max_along),
                "vertex_count": count,
            }
        )

    swept_radius = max((m[1] for m in prop_meshes), default=0.0)
    total_axial = sum(m[2] for m in prop_meshes)
    total_count = sum(m[3] for m in prop_meshes)
    if swept_radius <= 0.05 or total_count == 0:
        return {"glb": glb_name, "swept": None, "blade_nodes": []}

    centre_prop = inv.v_scale(axis, total_axial / total_count)
    centre_world = inv.mat4_transform_point(world[prop_idx], centre_prop)
    threshold = HUB_FRACTION * swept_radius

    blades_bool = [False] * len(nodes)
    for i, r, _, _ in prop_meshes:
        blades_bool[i] = r > threshold

    for det in per_node_details:
        det["threshold_m"] = inv.r6(threshold)
        det["is_blade"] = blades_bool[det["node_index"]]

    true_blade_names = [nodes[i].get("name", f"node_{i}") for i, b in enumerate(blades_bool) if b]
    non_blade_under_prop = [
        det["node_name"] for det in per_node_details if not det["is_blade"]
    ]

    # Check spinner radius at disc axial plane `centre_prop[0]`
    disc_x = centre_prop[0]
    spinner_cross_section = None
    for i, n in enumerate(nodes):
        if n.get("name") == "propeller_spinner" and n.get("mesh") is not None:
            local = inv.mat4_mul(to_prop, world[i])
            band_r = []
            for prim in meshes[n["mesh"]]["primitives"]:
                for pos in prim["positions"]:
                    p = inv.mat4_transform_point(local, pos)
                    if abs(p[0] - disc_x) <= 0.04:
                        band_r.append(math.hypot(p[1], p[2]))
            spinner_cross_section = {
                "disc_axial_x_prop_m": inv.r6(disc_x),
                "spinner_axial_range_prop_m": [
                    next(d["axial_min_m"] for d in per_node_details if d["node_name"] == "propeller_spinner"),
                    next(d["axial_max_m"] for d in per_node_details if d["node_name"] == "propeller_spinner"),
                ],
                "spinner_approx_radius_near_disc_plane_m": inv.r6(max(band_r)) if band_r else None,
            }

    return {
        "glb": glb_name,
        "swept": {
            "node_index": prop_idx,
            "node_name": nodes[prop_idx].get("name"),
            "axis": inv.r6(axis),
            "centre_prop_frame_m": inv.r6(centre_prop),
            "centre_world_model_m": inv.r6(centre_world),
            "radius_m": inv.r6(swept_radius),
            "hub_threshold_m": inv.r6(threshold),
        },
        "propeller_child_meshes": per_node_details,
        "classified_blade_nodes": true_blade_names,
        "classified_hub_or_spinner_nodes": non_blade_under_prop,
        "any_outside_propeller_marked_blade": any(
            blades_bool[i] and not under(prop_idx, i) for i in range(len(nodes))
        ),
        "spinner_disc_intersection_note": spinner_cross_section,
        "passes_expected_split": (
            sorted(true_blade_names) == ["propeller_blade_lower", "propeller_blade_upper"]
            and non_blade_under_prop == ["propeller_spinner"]
        ),
    }


def verify_panes_glb(scene: dict, glb_name: str, task1_ext_panes: list[dict] | None = None) -> dict:
    nodes = scene["nodes"]
    world = scene["world"]
    meshes = scene["meshes"]
    materials = scene["materials"]
    draw_order = scene["draw_order"]

    blend_items = []
    for node_idx in scene["topological_order"]:
        mesh_idx = nodes[node_idx].get("mesh")
        if mesh_idx is None:
            continue
        nname = nodes[node_idx].get("name", f"node_{node_idx}")
        wmat = world[node_idx]
        for prim in meshes[mesh_idx]["primitives"]:
            mat = materials[prim["material_index"]]
            if mat["alpha_mode"] != "BLEND":
                continue
            draw_idx = draw_order[(node_idx, prim["primitive_index"])]
            regrouped, panes = pass_rs_panes(prim["positions"], prim["indices"])

            pane_records = []
            for p_idx, p in enumerate(panes):
                c_world = inv.mat4_transform_point(wmat, p["centre_local_m"])
                # Build world-space triangles for label classification & ray-casting
                sub_indices = regrouped[p["index_start"] : p["index_end"]]
                tris_world = []
                for t in range(0, len(sub_indices), 3):
                    p0 = inv.mat4_transform_point(wmat, prim["positions"][sub_indices[t]])
                    p1 = inv.mat4_transform_point(wmat, prim["positions"][sub_indices[t + 1]])
                    p2 = inv.mat4_transform_point(wmat, prim["positions"][sub_indices[t + 2]])
                    tris_world.append((p0, p1, p2))
                c_stats = inv.bounds_and_centroids(tris_world)
                label = inv.classify_component_label(nname, p_idx, len(panes), c_stats)
                rec = {
                    "pane_index": p_idx,
                    "draw_order_index": draw_idx,
                    "label": label,
                    "index_range": [p["index_start"], p["index_end"]],
                    "triangle_count": p["triangle_count"],
                    "centre_local_m": inv.r6(p["centre_local_m"]),
                    "centre_world_model_m": inv.r6(c_world),
                    "world_aabb_min_m": c_stats["aabb_min_m"],
                    "world_aabb_max_m": c_stats["aabb_max_m"],
                    "_centre_world_exact": c_world,
                    "_tris_world": tris_world,
                    "_double_sided": mat["double_sided"],
                    "_material": mat["name"],
                    "_node_name": nname,
                }
                if task1_ext_panes is not None and p_idx < len(task1_ext_panes):
                    t1 = task1_ext_panes[p_idx]
                    max_diff = max(abs(c_world[k] - t1["centroid_m"][k]) for k in range(3))
                    rec["matches_task1_inventory"] = (
                        p["triangle_count"] == t1["triangle_count"] and max_diff <= 2e-6
                    )
                    rec["task1_centroid_max_abs_diff_m"] = inv.r6(max_diff)
                pane_records.append(rec)

            blend_items.append(
                {
                    "node_index": node_idx,
                    "node_name": nname,
                    "draw_order_index": draw_idx,
                    "primitive_index": prim["primitive_index"],
                    "material": mat["name"],
                    "total_vertices": len(prim["positions"]),
                    "total_indices": len(prim["indices"]),
                    "regrouped_indices_len": len(regrouped),
                    "pane_count": len(panes),
                    "panes": [
                        {k: v for k, v in r.items() if not k.startswith("_")}
                        for r in pane_records
                    ],
                    "_pane_records": pane_records,
                }
            )
    return {
        "glb": glb_name,
        "blend_draw_count": len(blend_items),
        "draws": [{k: v for k, v in d.items() if not k.startswith("_")} for d in blend_items],
        "_raw_draws": blend_items,
    }


def evaluate_camera_back_to_front_vs_rays(camera: dict, pane_records: list[dict], opaque_groups) -> dict:
    eye = camera["_eye"]
    # Compute `pass::back_to_front` order of `(draw_idx, pane_idx)` for this eye
    btf_inputs = []
    key_to_label = {}
    key_to_dist = {}
    for rec in pane_records:
        key = (rec["draw_order_index"], rec["pane_index"])
        rel = inv.v_sub(rec["_centre_world_exact"], eye)
        btf_inputs.append((key, rel))
        key_to_label[key] = rec["label"]
        key_to_dist[key] = inv.v_len(rel)

    btf_keys = pass_rs_back_to_front(btf_inputs)
    btf_rank = {key: rank for rank, key in enumerate(btf_keys)}  # 0 = drawn FIRST (farthest)

    # Adapt pane_records for `inv.cast_screen_overlaps`
    pane_entries = []
    label_to_key = {}
    for rec in pane_records:
        key = (rec["draw_order_index"], rec["pane_index"])
        label = rec["label"]
        label_to_key[label] = key
        meta = {
            "pane_id": label,
            "draw_id": f"{rec['_node_name']}[draw {rec['draw_order_index']}]",
            "node_name": rec["_node_name"],
            "draw_order_index": rec["draw_order_index"],
            "material": rec["_material"],
            "aabb_min_m": rec["world_aabb_min_m"],
            "aabb_max_m": rec["world_aabb_max_m"],
            "double_sided": rec["_double_sided"],
        }
        pane_entries.append((meta, rec["_tris_world"]))

    ray_res = inv.cast_screen_overlaps(camera, pane_entries, opaque_groups)

    # Check every ray-cast near -> far sequence (both all-ray and unoccluded-by-opaque)
    pair_stats = defaultdict(lambda: {"raw_pixels": 0, "unoccluded_pixels": 0, "witness": None})
    for seq_entry in ray_res["distinct_connected_pane_overlaps"]:
        seq = seq_entry["near_to_far_panes"]
        raw_px = seq_entry["raw_pane_ray_pixels"]
        vis_px = seq_entry["unoccluded_by_opaque_pixels"]
        # Every ordered pair `(near_label, far_label)` along the ray requires `far_label` drawn BEFORE `near_label`
        for idx_a in range(len(seq)):
            for idx_b in range(idx_a + 1, len(seq)):
                near_lbl, far_lbl = seq[idx_a], seq[idx_b]
                st = pair_stats[(near_lbl, far_lbl)]
                st["raw_pixels"] += raw_px
                # Note: if 3 panes hit and opaque blocks the 3rd, `distinct_connected_pane_overlaps`
                # records the 2-pane visible prefix separately only if its seq_key differs; let's check witness
                if seq_entry.get("unoccluded_by_opaque") or vis_px > 0:
                    # Only count visible pair if both panes appear in witness visible hits or 2-pane seq
                    if len(seq) == 2:
                        st["unoccluded_pixels"] += vis_px
                    else:
                        vis_hits = [h["pane_id"] for h in seq_entry["near_to_far_hits"]]
                        if near_lbl in vis_hits and far_lbl in vis_hits:
                            st["unoccluded_pixels"] += vis_px
                if st["witness"] is None:
                    st["witness"] = {
                        "sample_pixel": seq_entry["sample_pixel"],
                        "near_to_far_hits": seq_entry["near_to_far_hits"],
                    }

    checked_pairs = []
    inverted_visible_pairs = []
    inverted_occluded_only_pairs = []
    for (near_lbl, far_lbl), st in sorted(
        pair_stats.items(), key=lambda kv: (-kv[1]["unoccluded_pixels"], -kv[1]["raw_pixels"], kv[0])
    ):
        near_key = label_to_key[near_lbl]
        far_key = label_to_key[far_lbl]
        far_drawn_first = btf_rank[far_key] < btf_rank[near_key]
        rec = {
            "ray_near_pane": near_lbl,
            "ray_far_pane": far_lbl,
            "raw_ray_pixels": st["raw_pixels"],
            "unoccluded_pixels": st["unoccluded_pixels"],
            "near_centre_eye_dist_m": inv.r6(key_to_dist[near_key]),
            "far_centre_eye_dist_m": inv.r6(key_to_dist[far_key]),
            "far_drawn_before_near": far_drawn_first,
            "witness": st["witness"],
        }
        checked_pairs.append(rec)
        if not far_drawn_first:
            if st["unoccluded_pixels"] > 0:
                inverted_visible_pairs.append(rec)
            else:
                inverted_occluded_only_pairs.append(rec)

    return {
        "camera": ray_res["camera"],
        "back_to_front_draw_order_farthest_first": [
            {
                "draw_pane_key": list(k),
                "label": key_to_label[k],
                "centre_eye_dist_m": inv.r6(key_to_dist[k]),
            }
            for k in btf_keys
        ],
        "ray_near_far_pairs": checked_pairs,
        "all_unoccluded_pairs_ordered_correctly": len(inverted_visible_pairs) == 0,
        "inverted_unoccluded_pairs": inverted_visible_pairs,
        "inverted_occluded_only_pairs": inverted_occluded_only_pairs,
    }


def sweep_chase_orbit(pane_records: list[dict], opaque_groups, step_deg: int = 5) -> dict:
    total_views = 0
    views_with_unoccluded_overlap = 0
    views_with_unoccluded_inversion = []
    views_with_raw_inversion_only = []
    total_unoccluded_overlap_pixels = 0
    inverted_unoccluded_pixels = 0

    for yaw_deg in range(-180, 180, step_deg):
        cam = inv.make_chase_camera(
            f"chase_orbit_yaw_{yaw_deg:+04d}deg", float(yaw_deg), 8.0, 14.0, width=320, height=180
        )
        res = evaluate_camera_back_to_front_vs_rays(cam, pane_records, opaque_groups)
        total_views += 1
        vis_px_here = sum(p["unoccluded_pixels"] for p in res["ray_near_far_pairs"])
        if vis_px_here > 0:
            views_with_unoccluded_overlap += 1
            total_unoccluded_overlap_pixels += vis_px_here
        if res["inverted_unoccluded_pairs"]:
            inv_px = sum(p["unoccluded_pixels"] for p in res["inverted_unoccluded_pairs"])
            inverted_unoccluded_pixels += inv_px
            views_with_unoccluded_inversion.append(
                {
                    "yaw_deg": yaw_deg,
                    "eye_model_m": res["camera"]["eye_model_m"],
                    "inverted_pairs": res["inverted_unoccluded_pairs"],
                }
            )
        elif res["inverted_occluded_only_pairs"]:
            views_with_raw_inversion_only.append(
                {
                    "yaw_deg": yaw_deg,
                    "eye_model_m": res["camera"]["eye_model_m"],
                    "occluded_inverted_pairs": res["inverted_occluded_only_pairs"],
                }
            )

    return {
        "orbit_parameters": {
            "distance_m": 14.0,
            "pitch_deg": 8.0,
            "yaw_step_deg": step_deg,
            "resolution": [320, 180],
            "total_views_tested": total_views,
        },
        "views_with_unoccluded_two_pane_overlap": views_with_unoccluded_overlap,
        "total_unoccluded_pair_pixels_across_orbit": total_unoccluded_overlap_pixels,
        "inverted_unoccluded_pair_pixels_across_orbit": inverted_unoccluded_pixels,
        "views_with_unoccluded_centre_sort_inversion": views_with_unoccluded_inversion,
        "views_with_opaque_occluded_only_inversion": views_with_raw_inversion_only,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--storage", type=Path, default=Path(".cache/runtime"))
    parser.add_argument(
        "--task1-inventory",
        type=Path,
        default=Path("docs/cloud/handoffs/antigravity-glass-prop-inventory.json"),
    )
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()

    storage = args.storage.resolve()
    manifest = {
        r["path"]: r
        for r in json.loads((storage / "manifests" / "assets.json").read_text(encoding="utf-8"))
    }
    task1 = json.loads(args.task1_inventory.read_text(encoding="utf-8"))
    task1_ext_panes = task1["blend_material_and_pane_inventory"]["trainer180_exterior.glb"][
        "blend_nodes_and_primitives"
    ][0]["connected_panes"]

    glb_rels = {
        "exterior_lod0": "assets-out/trainer180/trainer180_exterior.glb",
        "exterior_lod1": "assets-out/trainer180/trainer180_exterior_lod1.glb",
        "exterior_lod2": "assets-out/trainer180/trainer180_exterior_lod2.glb",
        "cockpit": "assets-out/trainer180/trainer180_cockpit.glb",
    }

    verified_files = {}
    scenes = {}
    for key, rel in glb_rels.items():
        p = storage / rel
        sha = inv.sha256_file(p)
        expected = manifest[rel]["sha256"]
        if sha != expected:
            raise ValueError(f"SHA-256 mismatch for {rel}: {sha} != {expected}")
        verified_files[p.name] = {
            "path": rel,
            "bytes": p.stat().st_size,
            "sha256": sha,
            "matches_manifest": True,
        }
        scenes[key] = inv.build_scene_graph(inv.parse_glb(p))

    # Check 1: blade_nodes across exterior LOD0, LOD1, LOD2
    check1_propeller = {
        "trainer180_exterior.glb": verify_propeller_glb(scenes["exterior_lod0"], "trainer180_exterior.glb"),
        "trainer180_exterior_lod1.glb": verify_propeller_glb(
            scenes["exterior_lod1"], "trainer180_exterior_lod1.glb"
        ),
        "trainer180_exterior_lod2.glb": verify_propeller_glb(
            scenes["exterior_lod2"], "trainer180_exterior_lod2.glb"
        ),
    }

    # Check 2: pass::panes on exterior LOD0/1/2 and cockpit
    ext_lod0_panes = verify_panes_glb(scenes["exterior_lod0"], "trainer180_exterior.glb", task1_ext_panes)
    ext_lod1_panes = verify_panes_glb(scenes["exterior_lod1"], "trainer180_exterior_lod1.glb")
    ext_lod2_panes = verify_panes_glb(scenes["exterior_lod2"], "trainer180_exterior_lod2.glb")
    cockpit_panes = verify_panes_glb(scenes["cockpit"], "trainer180_cockpit.glb")

    lod0_pane_recs = ext_lod0_panes["_raw_draws"][0]["_pane_records"]
    cockpit_all_single_piece = all(d["pane_count"] == 1 for d in cockpit_panes["draws"])

    # Check 3: back_to_front vs ray-cast near/far pairs on Task 1 views + 360-deg orbit
    ext_opaque = inv.extract_opaque_mesh_groups(scenes["exterior_lod0"])
    authored_rear_fov_y = math.degrees(2.0 * math.atan((36.0 * 9.0 / 16.0) / (2.0 * 42.0)))
    named_chase_cams = [
        inv.make_chase_camera(
            "chase_port_aft_quarter (distance=14m, yaw=+45deg, pitch=8deg)", 45.0, 8.0, 14.0
        ),
        inv.make_chase_camera(
            "chase_starboard_aft_quarter (distance=14m, yaw=-45deg, pitch=8deg)", -45.0, 8.0, 14.0
        ),
        inv.make_lookat_camera(
            "authored_exterior_rear_three_quarter (eye=[-7.5, 2.35, -5.4] -> [-0.70, 0.25, 0.0])",
            (-7.5, 2.35, -5.4),
            (-0.70, 0.25, 0.0),
            authored_rear_fov_y,
        ),
    ]
    named_chase_results = [
        evaluate_camera_back_to_front_vs_rays(cam, lod0_pane_recs, ext_opaque) for cam in named_chase_cams
    ]
    orbit_sweep = sweep_chase_orbit(lod0_pane_recs, ext_opaque, step_deg=5)

    # Also check left-seat combined cockpit + exterior glass (when exterior glass is not hidden)
    cockpit_pane_recs = [
        rec for d in cockpit_panes["_raw_draws"] for rec in d["_pane_records"]
    ]
    # Offset exterior draw_order_index in combined list only to give unique keys
    combined_recs = [dict(r, draw_order_index=r["draw_order_index"]) for r in cockpit_pane_recs] + [
        dict(r, draw_order_index=1000 + r["draw_order_index"]) for r in lod0_pane_recs
    ]
    cockpit_opaque = inv.extract_opaque_mesh_groups(scenes["cockpit"])
    ext_cockpit_hidden = ("cabin_", "seat_", "yoke", "fuselage_lining", "fuselage_skin")
    combined_opaque = cockpit_opaque + inv.extract_opaque_mesh_groups(
        scenes["exterior_lod0"], hidden_prefixes=ext_cockpit_hidden
    )
    cockpit_cams = [
        inv.make_cockpit_camera("cockpit_ahead (yaw=0.0, pitch=-0.05)", 0.0, -0.05),
        inv.make_cockpit_camera("cockpit_up_visors (yaw=0.10, pitch=+0.38)", 0.10, 0.38),
        inv.make_cockpit_camera("cockpit_left (yaw=-1.30, pitch=-0.15)", -1.30, -0.15),
    ]
    cockpit_combined_results = [
        evaluate_camera_back_to_front_vs_rays(cam, combined_recs, combined_opaque) for cam in cockpit_cams
    ]

    report = {
        "targets_reviewed": {
            "commit_a": "0c15861edeb6db61246ffd3d1820d4170e4fe300",
            "commit_b": "154e5887e84107bd543b10e51c30df756e2ed982",
            "inventory_baseline": "8761d26a3c94a068cec0dec437c7dfedbc075528",
        },
        "verified_glb_files": verified_files,
        "check_1_blade_nodes_lod0_lod1_lod2": {
            "all_lods_pass": all(v["passes_expected_split"] for v in check1_propeller.values()),
            "lods": check1_propeller,
        },
        "check_2_pass_panes": {
            "exterior_lod0_five_panes_match_task1": (
                ext_lod0_panes["draws"][0]["pane_count"] == 5
                and all(p["matches_task1_inventory"] for p in ext_lod0_panes["draws"][0]["panes"])
            ),
            "cockpit_all_15_draws_single_piece": (
                cockpit_panes["blend_draw_count"] == 15 and cockpit_all_single_piece
            ),
            "trainer180_exterior_lod0": {k: v for k, v in ext_lod0_panes.items() if not k.startswith("_")},
            "trainer180_exterior_lod1": {k: v for k, v in ext_lod1_panes.items() if not k.startswith("_")},
            "trainer180_exterior_lod2": {k: v for k, v in ext_lod2_panes.items() if not k.startswith("_")},
            "trainer180_cockpit": {k: v for k, v in cockpit_panes.items() if not k.startswith("_")},
        },
        "check_3_back_to_front_vs_raycast": {
            "task1_rear_quarter_views_all_unoccluded_pairs_correct": all(
                r["all_unoccluded_pairs_ordered_correctly"] for r in named_chase_results
            ),
            "task1_rear_quarter_views": named_chase_results,
            "chase_360deg_orbit_sweep": orbit_sweep,
            "left_seat_combined_cockpit_plus_exterior_views": cockpit_combined_results,
        },
    }

    encoded = json.dumps(report, indent=2) + "\n"
    if args.output:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(encoded, encoding="utf-8")
    else:
        sys.stdout.write(encoded)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
