#!/usr/bin/env python3
"""CPU-only Trainer 180 GLB propeller & BLEND glass inventory and ray-overlap probe.

Implements exact glTF 2.0 binary parsing and rest-pose (`JointValues::default()`)
scene-graph evaluation matching `crates/vfs-model/src/glb.rs` and `pass.rs::swept`,
plus deterministic Möller-Trumbore triangle ray casting from the left-seat cockpit
eye (`crates/vfs-app/src/cockpit.rs`) and rear-quarter chase views (`main.rs`).
"""
from __future__ import annotations

import argparse
from collections import defaultdict, deque
import hashlib
import json
import math
from pathlib import Path
import struct
import sys

GLB_MAGIC = 0x46546C67
GLB_VERSION_2 = 2
CHUNK_JSON = 0x4E4F534A
CHUNK_BIN = 0x004E4942

COMPONENT_UNSIGNED_BYTE = 5121
COMPONENT_UNSIGNED_SHORT = 5123
COMPONENT_UNSIGNED_INT = 5125
COMPONENT_FLOAT = 5126
MODE_TRIANGLES = 4

JOINT_DEFAULT_AXES = {
    "aileronLeft": (-0.08694863, -0.02607781, 0.9958714),
    "aileronRight": (0.08694863, 0.02607781, 0.9958714),
    "flapLeft": (0.0, -0.02617695, 0.9996573),
    "flapRight": (0.0, 0.02617695, 0.9996573),
    "elevator": (0.0, 0.0, 1.0),
    "trimTab": (0.0, 0.0, 1.0),
    "rudder": (-0.302558, 0.953131, 0.0),
    "propeller": (1.0, 0.0, 0.0),
    "wheelNose": (0.0, 0.0, 1.0),
    "wheelLeft": (0.0, 0.0, 1.0),
    "wheelRight": (0.0, 0.0, 1.0),
    "noseSteer": (0.0, 1.0, 0.0),
    "gearLeft": (1.0, 0.0, 0.0),
    "gearRight": (1.0, 0.0, 0.0),
    "noseOleo": (0.0, 1.0, 0.0),
    "yoke": (1.0, 0.0, 0.0),
}


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def v_add(a, b):
    return (a[0] + b[0], a[1] + b[1], a[2] + b[2])


def v_sub(a, b):
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


def v_scale(a, s: float):
    return (a[0] * s, a[1] * s, a[2] * s)


def v_dot(a, b) -> float:
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def v_cross(a, b):
    return (
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    )


def v_len(a) -> float:
    return math.sqrt(v_dot(a, a))


def v_norm(a, fallback=(1.0, 0.0, 0.0)):
    n = v_len(a)
    if n <= 1e-12:
        return fallback
    return (a[0] / n, a[1] / n, a[2] / n)


def r6(val):
    if isinstance(val, float):
        return round(val, 6)
    if isinstance(val, (list, tuple)):
        return [r6(x) for x in val]
    return val


def mat4_identity():
    return [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]


def mat4_mul(a, b):
    out = [[0.0] * 4 for _ in range(4)]
    for r in range(4):
        for c in range(4):
            out[r][c] = (
                a[r][0] * b[0][c]
                + a[r][1] * b[1][c]
                + a[r][2] * b[2][c]
                + a[r][3] * b[3][c]
            )
    return out


def mat4_from_cols(cols16):
    m = [[0.0] * 4 for _ in range(4)]
    for c in range(4):
        for r in range(4):
            m[r][c] = float(cols16[c * 4 + r])
    return m


def mat4_from_trs(t, q_xyzw, s):
    qx, qy, qz, qw = q_xyzw
    ql2 = qx * qx + qy * qy + qz * qz + qw * qw
    if ql2 > 1e-12:
        inv = 1.0 / math.sqrt(ql2)
        qx, qy, qz, qw = qx * inv, qy * inv, qz * inv, qw * inv
    else:
        qx, qy, qz, qw = 0.0, 0.0, 0.0, 1.0

    xx, yy, zz = qx * qx, qy * qy, qz * qz
    xy, xz, yz = qx * qy, qx * qz, qy * qz
    wx, wy, wz = qw * qx, qw * qy, qw * qz

    sx, sy, sz = s
    return [
        [(1.0 - 2.0 * (yy + zz)) * sx, (2.0 * (xy - wz)) * sy, (2.0 * (xz + wy)) * sz, t[0]],
        [(2.0 * (xy + wz)) * sx, (1.0 - 2.0 * (xx + zz)) * sy, (2.0 * (yz - wx)) * sz, t[1]],
        [(2.0 * (xz - wy)) * sx, (2.0 * (yz + wx)) * sy, (1.0 - 2.0 * (xx + yy)) * sz, t[2]],
        [0.0, 0.0, 0.0, 1.0],
    ]


def mat4_inv(m):
    aug = [row[:] + [1.0 if i == j else 0.0 for j in range(4)] for i, row in enumerate(m)]
    for col in range(4):
        pivot = max(range(col, 4), key=lambda r: abs(aug[r][col]))
        if abs(aug[pivot][col]) <= 1e-15:
            raise ValueError("Singular 4x4 matrix")
        aug[col], aug[pivot] = aug[pivot], aug[col]
        div = aug[col][col]
        for j in range(8):
            aug[col][j] /= div
        for r in range(4):
            if r != col:
                factor = aug[r][col]
                for j in range(8):
                    aug[r][j] -= factor * aug[col][j]
    return [row[4:] for row in aug]


def mat4_transform_point(m, p):
    x, y, z = p
    return (
        m[0][0] * x + m[0][1] * y + m[0][2] * z + m[0][3],
        m[1][0] * x + m[1][1] * y + m[1][2] * z + m[1][3],
        m[2][0] * x + m[2][1] * y + m[2][2] * z + m[2][3],
    )


def parse_glb(path: Path) -> dict:
    raw_bytes = path.read_bytes()
    magic, version, total_len = struct.unpack_from("<III", raw_bytes, 0)
    if magic != GLB_MAGIC or version != GLB_VERSION_2 or total_len > len(raw_bytes):
        raise ValueError(f"Invalid GLB header in {path}")
    offset = 12
    json_chunk = None
    bin_chunk = b""
    while offset + 8 <= total_len:
        chunk_len, chunk_type = struct.unpack_from("<II", raw_bytes, offset)
        offset += 8
        data = raw_bytes[offset : offset + chunk_len]
        offset += chunk_len
        if chunk_type == CHUNK_JSON and json_chunk is None:
            json_chunk = json.loads(data.decode("utf-8"))
        elif chunk_type == CHUNK_BIN and not bin_chunk:
            bin_chunk = data
    if json_chunk is None:
        raise ValueError(f"Missing JSON chunk in {path}")
    return {"gltf": json_chunk, "bin": bin_chunk}


def read_accessor_slice(gltf: dict, bin_chunk: bytes, acc_idx: int, elem_size: int):
    acc = gltf["accessors"][acc_idx]
    bv = gltf["bufferViews"][acc["bufferView"]]
    stride = bv.get("byteStride", elem_size)
    start = bv.get("byteOffset", 0) + acc.get("byteOffset", 0)
    count = acc["count"]
    return bin_chunk, start, count, stride, acc


def read_vec3(gltf: dict, bin_chunk: bytes, acc_idx: int):
    buf, start, count, stride, acc = read_accessor_slice(gltf, bin_chunk, acc_idx, 12)
    if acc["componentType"] != COMPONENT_FLOAT or acc["type"] != "VEC3":
        raise ValueError(f"Accessor {acc_idx} is not FLOAT VEC3")
    return [struct.unpack_from("<fff", buf, start + i * stride) for i in range(count)]


def read_indices(gltf: dict, bin_chunk: bytes, acc_idx: int):
    acc = gltf["accessors"][acc_idx]
    ctype = acc["componentType"]
    if ctype == COMPONENT_UNSIGNED_BYTE:
        buf, start, count, stride, _ = read_accessor_slice(gltf, bin_chunk, acc_idx, 1)
        return [buf[start + i * stride] for i in range(count)]
    if ctype == COMPONENT_UNSIGNED_SHORT:
        buf, start, count, stride, _ = read_accessor_slice(gltf, bin_chunk, acc_idx, 2)
        return [struct.unpack_from("<H", buf, start + i * stride)[0] for i in range(count)]
    if ctype == COMPONENT_UNSIGNED_INT:
        buf, start, count, stride, _ = read_accessor_slice(gltf, bin_chunk, acc_idx, 4)
        return [struct.unpack_from("<I", buf, start + i * stride)[0] for i in range(count)]
    raise ValueError(f"Unsupported index componentType {ctype}")


def build_scene_graph(parsed: dict) -> dict:
    gltf = parsed["gltf"]
    bin_chunk = parsed["bin"]
    raw_nodes = gltf.get("nodes", [])
    n_count = len(raw_nodes)
    parents = [None] * n_count
    for p_idx, node in enumerate(raw_nodes):
        for c_idx in node.get("children", []):
            parents[c_idx] = p_idx

    scenes = gltf.get("scenes", [])
    scene_idx = gltf.get("scene", 0)
    if scenes:
        scene_roots = list(scenes[scene_idx if scene_idx < len(scenes) else 0].get("nodes", []))
    else:
        scene_roots = [i for i in range(n_count) if parents[i] is None]

    topo = []
    visited = [False] * n_count
    stack = list(reversed(scene_roots))
    while stack:
        curr = stack.pop()
        if visited[curr]:
            continue
        visited[curr] = True
        topo.append(curr)
        for ch in reversed(raw_nodes[curr].get("children", [])):
            stack.append(ch)
    for idx in range(n_count):
        if not visited[idx] and parents[idx] is None:
            stack.append(idx)
            while stack:
                curr = stack.pop()
                if visited[curr]:
                    continue
                visited[curr] = True
                topo.append(curr)
                for ch in reversed(raw_nodes[curr].get("children", [])):
                    stack.append(ch)

    world = [mat4_identity() for _ in range(n_count)]
    for idx in topo:
        rn = raw_nodes[idx]
        if "matrix" in rn:
            local = mat4_from_cols(rn["matrix"])
        else:
            t = tuple(float(x) for x in rn.get("translation", [0.0, 0.0, 0.0]))
            r = tuple(float(x) for x in rn.get("rotation", [0.0, 0.0, 0.0, 1.0]))
            s = tuple(float(x) for x in rn.get("scale", [1.0, 1.0, 1.0]))
            local = mat4_from_trs(t, r, s)
        p = parents[idx]
        world[idx] = mat4_mul(world[p], local) if p is not None else local

    raw_mats = gltf.get("materials", [])
    materials = []
    for m_idx, rm in enumerate(raw_mats):
        pbr = rm.get("pbrMetallicRoughness", {})
        materials.append(
            {
                "material_index": m_idx,
                "name": rm.get("name", f"material_{m_idx}"),
                "alpha_mode": rm.get("alphaMode", "OPAQUE"),
                "alpha_cutoff": float(rm.get("alphaCutoff", 0.5)),
                "double_sided": bool(rm.get("doubleSided", False)),
                "base_color_factor": [float(x) for x in pbr.get("baseColorFactor", [1.0, 1.0, 1.0, 1.0])],
                "metallic_factor": float(pbr.get("metallicFactor", 1.0)),
                "roughness_factor": float(pbr.get("roughnessFactor", 1.0)),
            }
        )
    fallback_mat_idx = len(materials)
    materials.append(
        {
            "material_index": fallback_mat_idx,
            "name": "default",
            "alpha_mode": "OPAQUE",
            "alpha_cutoff": 0.5,
            "double_sided": False,
            "base_color_factor": [1.0, 1.0, 1.0, 1.0],
            "metallic_factor": 0.0,
            "roughness_factor": 0.5,
        }
    )

    meshes = []
    for mesh_idx, rmesh in enumerate(gltf.get("meshes", [])):
        mname = rmesh.get("name", f"mesh_{mesh_idx}")
        prims = []
        for p_idx, rprim in enumerate(rmesh.get("primitives", [])):
            mode = rprim.get("mode", MODE_TRIANGLES)
            if mode != MODE_TRIANGLES:
                raise ValueError(f"Unsupported primitive mode {mode}")
            positions = read_vec3(gltf, bin_chunk, rprim["attributes"]["POSITION"])
            if "indices" in rprim:
                indices = read_indices(gltf, bin_chunk, rprim["indices"])
            else:
                indices = list(range(len(positions)))
            mat_idx = rprim.get("material", fallback_mat_idx)
            if mat_idx >= fallback_mat_idx:
                mat_idx = fallback_mat_idx
            prims.append(
                {
                    "primitive_index": p_idx,
                    "positions": positions,
                    "indices": indices,
                    "material_index": mat_idx,
                }
            )
        meshes.append({"mesh_index": mesh_idx, "name": mname, "primitives": prims})

    draw_order = {}
    d_cursor = 0
    for node_idx in topo:
        mesh_idx = raw_nodes[node_idx].get("mesh")
        if mesh_idx is None:
            continue
        for prim in meshes[mesh_idx]["primitives"]:
            if prim["positions"] and prim["indices"]:
                draw_order[(node_idx, prim["primitive_index"])] = d_cursor
                d_cursor += 1

    return {
        "nodes": raw_nodes,
        "parents": parents,
        "topological_order": topo,
        "world": world,
        "materials": materials,
        "raw_material_count": len(raw_mats),
        "meshes": meshes,
        "draw_order": draw_order,
    }


def connected_triangle_components(world_verts, indices):
    """Splits a triangle soup into connected components sharing spatial vertex positions (1e-5 m)."""
    tri_count = len(indices) // 3
    if tri_count == 0:
        return []
    pos_to_tris = defaultdict(list)
    tris = []
    for t_idx in range(tri_count):
        i0, i1, i2 = indices[3 * t_idx], indices[3 * t_idx + 1], indices[3 * t_idx + 2]
        p0, p1, p2 = world_verts[i0], world_verts[i1], world_verts[i2]
        tris.append((p0, p1, p2))
        for p in (p0, p1, p2):
            key = (round(p[0], 5), round(p[1], 5), round(p[2], 5))
            pos_to_tris[key].append(t_idx)

    seen = [False] * tri_count
    comps = []
    for start in range(tri_count):
        if seen[start]:
            continue
        seen[start] = True
        q = deque([start])
        comp_tris = []
        while q:
            cur = q.popleft()
            p0, p1, p2 = tris[cur]
            comp_tris.append((p0, p1, p2))
            for p in (p0, p1, p2):
                key = (round(p[0], 5), round(p[1], 5), round(p[2], 5))
                for nb in pos_to_tris[key]:
                    if not seen[nb]:
                        seen[nb] = True
                        q.append(nb)
        comps.append(comp_tris)
    return comps


def bounds_and_centroids(triangles, world_verts=None):
    pts = world_verts if world_verts is not None else [p for tri in triangles for p in tri]
    mins = [min(p[k] for p in pts) for k in range(3)]
    maxs = [max(p[k] for p in pts) for k in range(3)]
    aabb_center = [0.5 * (mins[k] + maxs[k]) for k in range(3)]
    v_mean = [sum(p[k] for p in pts) / len(pts) for k in range(3)]

    area_sum = 0.0
    weighted = [0.0, 0.0, 0.0]
    for p0, p1, p2 in triangles:
        area = 0.5 * v_len(v_cross(v_sub(p1, p0), v_sub(p2, p0)))
        tc = ((p0[0] + p1[0] + p2[0]) / 3.0, (p0[1] + p1[1] + p2[1]) / 3.0, (p0[2] + p1[2] + p2[2]) / 3.0)
        area_sum += area
        for k in range(3):
            weighted[k] += area * tc[k]
    area_centroid = [weighted[k] / area_sum for k in range(3)] if area_sum > 1e-12 else aabb_center
    return {
        "aabb_min_m": r6(mins),
        "aabb_max_m": r6(maxs),
        "centroid_m": r6(aabb_center),
        "vertex_mean_m": r6(v_mean),
        "area_weighted_centroid_m": r6(area_centroid),
        "surface_area_m2": r6(area_sum),
    }


def classify_component_label(node_name: str, comp_idx: int, total_comps: int, stats: dict) -> str:
    if total_comps == 1:
        return node_name
    cx, _, cz = stats["area_weighted_centroid_m"]
    _, _, zmin = stats["aabb_min_m"]
    xmax, _, zmax = stats["aabb_max_m"]
    if zmin < -0.15 and zmax > 0.15 and xmax > 0.35:
        return f"{node_name}#comp{comp_idx}_windshield"
    side = "left" if cz < -0.05 else ("right" if cz > 0.05 else "center")
    station = "front_door" if cx > -0.40 else "rear_cabin"
    return f"{node_name}#comp{comp_idx}_{side}_{station}"


def inspect_propeller(scene: dict) -> dict:
    nodes = scene["nodes"]
    parents = scene["parents"]
    world = scene["world"]
    meshes = scene["meshes"]
    materials = scene["materials"]

    prop_idx = next((i for i, n in enumerate(nodes) if n.get("name") == "propeller"), None)
    if prop_idx is None:
        return {
            "present": False,
            "joint_node": None,
            "spin_axis_prop_frame": None,
            "pass_rs_swept_all_children": None,
            "blades_only_swept": None,
            "nodes_under_propeller": [],
        }

    prop_raw = nodes[prop_idx]
    raw_axis = prop_raw.get("extras", {}).get("vfs_axis")
    axis = v_norm(raw_axis, JOINT_DEFAULT_AXES["propeller"]) if raw_axis else JOINT_DEFAULT_AXES["propeller"]
    to_prop = mat4_inv(world[prop_idx])

    def is_under_prop(idx: int) -> bool:
        cur = idx
        while cur is not None:
            if cur == prop_idx:
                return True
            cur = parents[cur]
        return False

    under_entries = []
    swept_radius = 0.0
    swept_axial_sum = 0.0
    swept_count = 0
    blades_radius = 0.0
    blades_axial_sum = 0.0
    blades_count = 0

    for idx in scene["topological_order"]:
        if not is_under_prop(idx):
            continue
        rn = nodes[idx]
        nname = rn.get("name", f"node_{idx}")
        pname = nodes[parents[idx]].get("name", f"node_{parents[idx]}") if parents[idx] is not None else None
        mesh_idx = rn.get("mesh")
        if mesh_idx is None:
            under_entries.append(
                {
                    "node_index": idx,
                    "node_name": nname,
                    "parent_node": pname,
                    "mesh_name": None,
                    "primitive_count": 0,
                    "primitives": [],
                    "max_radial_distance_m": None,
                    "min_radial_distance_m": None,
                    "axial_extent_m": None,
                }
            )
            continue

        mesh = meshes[mesh_idx]
        local_to_prop = mat4_mul(to_prop, world[idx])
        node_radials = []
        node_axials = []
        prim_reports = []
        is_spinner = "spinner" in nname.lower()

        for prim in mesh["primitives"]:
            mat = materials[prim["material_index"]]
            p_radials = []
            p_axials = []
            for v in prim["positions"]:
                p = mat4_transform_point(local_to_prop, v)
                along = v_dot(p, axis)
                radial_vec = v_sub(p, v_scale(axis, along))
                rad = v_len(radial_vec)
                p_radials.append(rad)
                p_axials.append(along)
                node_radials.append(rad)
                node_axials.append(along)
                swept_radius = max(swept_radius, rad)
                swept_axial_sum += along
                swept_count += 1
                if not is_spinner:
                    blades_radius = max(blades_radius, rad)
                    blades_axial_sum += along
                    blades_count += 1

            prim_reports.append(
                {
                    "primitive_index": prim["primitive_index"],
                    "draw_order_index": scene["draw_order"].get((idx, prim["primitive_index"])),
                    "material_index": mat["material_index"],
                    "material": mat["name"],
                    "alphaMode": mat["alpha_mode"],
                    "doubleSided": mat["double_sided"],
                    "vertex_count": len(prim["positions"]),
                    "triangle_count": len(prim["indices"]) // 3,
                    "max_radial_distance_m": r6(max(p_radials)) if p_radials else None,
                    "axial_extent_m": (
                        {
                            "min": r6(min(p_axials)),
                            "max": r6(max(p_axials)),
                            "span": r6(max(p_axials) - min(p_axials)),
                            "mean": r6(sum(p_axials) / len(p_axials)),
                        }
                        if p_axials
                        else None
                    ),
                }
            )

        under_entries.append(
            {
                "node_index": idx,
                "node_name": nname,
                "parent_node": pname,
                "mesh_name": mesh["name"],
                "primitive_count": len(mesh["primitives"]),
                "materials": [p["material"] for p in prim_reports],
                "alphaModes": [p["alphaMode"] for p in prim_reports],
                "primitives": prim_reports,
                "max_radial_distance_m": r6(max(node_radials)) if node_radials else None,
                "min_radial_distance_m": r6(min(node_radials)) if node_radials else None,
                "axial_extent_m": (
                    {
                        "min": r6(min(node_axials)),
                        "max": r6(max(node_axials)),
                        "span": r6(max(node_axials) - min(node_axials)),
                        "mean": r6(sum(node_axials) / len(node_axials)),
                    }
                    if node_axials
                    else None
                ),
            }
        )

    def make_swept(radius, ax_sum, count):
        if radius <= 0.05 or count == 0:
            return None
        mean_along = ax_sum / count
        return {
            "node_index": prop_idx,
            "axis": r6(axis),
            "centre_prop_frame_m": r6(v_scale(axis, mean_along)),
            "centre_world_model_m": r6(mat4_transform_point(world[prop_idx], v_scale(axis, mean_along))),
            "radius_m": r6(radius),
            "vertex_count": count,
        }

    return {
        "present": True,
        "joint_node": nodes[prop_idx].get("name", f"node_{prop_idx}"),
        "joint_node_index": prop_idx,
        "joint_origin_world_model_m": r6(mat4_transform_point(world[prop_idx], (0.0, 0.0, 0.0))),
        "spin_axis_prop_frame": r6(axis),
        "pass_rs_swept_all_children": make_swept(swept_radius, swept_axial_sum, swept_count),
        "blades_only_swept": make_swept(blades_radius, blades_axial_sum, blades_count),
        "nodes_under_propeller": under_entries,
    }


def extract_opaque_mesh_groups(scene: dict, hidden_prefixes=()):
    """Collects non-BLEND primitives with precomputed AABBs so raycasts can also report opaque occlusion."""
    nodes = scene["nodes"]
    parents = scene["parents"]
    world = scene["world"]
    meshes = scene["meshes"]

    def is_hidden(idx: int) -> bool:
        cur = idx
        while cur is not None:
            nname = nodes[cur].get("name", "")
            if any(nname.startswith(pref) for pref in hidden_prefixes):
                return True
            cur = parents[cur]
        return False

    groups = []
    for node_idx in scene["topological_order"]:
        if is_hidden(node_idx):
            continue
        rn = nodes[node_idx]
        mesh_idx = rn.get("mesh")
        if mesh_idx is None:
            continue
        mesh = meshes[mesh_idx]
        wmat = world[node_idx]
        for prim in mesh["primitives"]:
            mat = scene["materials"][prim["material_index"]]
            if mat["alpha_mode"] == "BLEND":
                continue
            world_verts = [mat4_transform_point(wmat, v) for v in prim["positions"]]
            if not world_verts:
                continue
            bmin = tuple(min(p[k] for p in world_verts) for k in range(3))
            bmax = tuple(max(p[k] for p in world_verts) for k in range(3))
            idx = prim["indices"]
            tris = [
                (world_verts[idx[3 * t]], world_verts[idx[3 * t + 1]], world_verts[idx[3 * t + 2]])
                for t in range(len(idx) // 3)
            ]
            groups.append((bmin, bmax, mat["double_sided"], tris))
    return groups


def inspect_blend_panes(scene: dict, asset_label: str):
    nodes = scene["nodes"]
    world = scene["world"]
    meshes = scene["meshes"]
    materials = scene["materials"][: scene["raw_material_count"]]

    blend_materials = [m for m in materials if m["alpha_mode"] == "BLEND"]
    blend_mat_indices = {m["material_index"] for m in blend_materials}

    blend_draws = []
    pane_components = []

    for node_idx in scene["topological_order"]:
        rn = nodes[node_idx]
        mesh_idx = rn.get("mesh")
        if mesh_idx is None:
            continue
        mesh = meshes[mesh_idx]
        nname = rn.get("name", f"node_{node_idx}")
        wmat = world[node_idx]

        for prim in mesh["primitives"]:
            if prim["material_index"] not in blend_mat_indices:
                continue
            mat = scene["materials"][prim["material_index"]]
            world_verts = [mat4_transform_point(wmat, v) for v in prim["positions"]]
            indices = prim["indices"]
            tris = [
                (world_verts[indices[3 * t]], world_verts[indices[3 * t + 1]], world_verts[indices[3 * t + 2]])
                for t in range(len(indices) // 3)
            ]
            stats = bounds_and_centroids(tris, world_verts)
            draw_idx = scene["draw_order"].get((node_idx, prim["primitive_index"]))

            comps = connected_triangle_components(world_verts, indices)
            comp_summaries = []
            for c_idx, c_tris in enumerate(comps):
                c_stats = bounds_and_centroids(c_tris)
                c_label = classify_component_label(nname, c_idx, len(comps), c_stats)
                comp_record = {
                    "pane_id": f"{asset_label}:{c_label}",
                    "draw_id": f"{asset_label}:{nname}[prim {prim['primitive_index']}]",
                    "asset": asset_label,
                    "node_index": node_idx,
                    "node_name": nname,
                    "primitive_index": prim["primitive_index"],
                    "draw_order_index": draw_idx,
                    "component_index": c_idx,
                    "component_label": c_label,
                    "material": mat["name"],
                    "double_sided": mat["double_sided"],
                    "triangle_count": len(c_tris),
                    **c_stats,
                }
                comp_summaries.append({k: v for k, v in comp_record.items() if k != "asset"})
                pane_components.append((comp_record, c_tris))

            draw_entry = {
                "node_index": node_idx,
                "draw_order_index": draw_idx,
                "node_name": nname,
                "mesh_name": mesh["name"],
                "primitive_index": prim["primitive_index"],
                "material_index": mat["material_index"],
                "material": mat["name"],
                "alphaMode": mat["alpha_mode"],
                "doubleSided": mat["double_sided"],
                "baseColorFactor": r6(mat["base_color_factor"]),
                "vertex_count": len(world_verts),
                "triangle_count": len(tris),
                "connected_component_count": len(comps),
                **stats,
            }
            if len(comps) > 1:
                draw_entry["connected_panes"] = comp_summaries
            blend_draws.append(draw_entry)

    return {
        "blend_materials": [
            {
                "material_index": m["material_index"],
                "name": m["name"],
                "alphaMode": m["alpha_mode"],
                "doubleSided": m["double_sided"],
                "baseColorFactor": r6(m["base_color_factor"]),
                "metallicFactor": r6(m["metallic_factor"]),
                "roughnessFactor": r6(m["roughness_factor"]),
            }
            for m in blend_materials
        ],
        "blend_nodes_and_primitives": blend_draws,
        "_pane_tris": pane_components,
    }


def ray_aabb_hit(origin, inv_dir, bmin, bmax, max_t=float("inf")) -> bool:
    tmin = 0.0
    tmax = max_t
    for k in range(3):
        if math.isinf(inv_dir[k]):
            if origin[k] < bmin[k] or origin[k] > bmax[k]:
                return False
        else:
            t1 = (bmin[k] - origin[k]) * inv_dir[k]
            t2 = (bmax[k] - origin[k]) * inv_dir[k]
            if t1 > t2:
                t1, t2 = t2, t1
            if t1 > tmin:
                tmin = t1
            if t2 < tmax:
                tmax = t2
            if tmin > tmax:
                return False
    return tmax > 1e-5


def ray_triangle_intersect(origin, direction, tri, double_sided: bool):
    p0, p1, p2 = tri
    e1 = v_sub(p1, p0)
    e2 = v_sub(p2, p0)
    h = v_cross(direction, e2)
    det = v_dot(e1, h)
    if double_sided:
        if abs(det) <= 1e-10:
            return None
    else:
        if det <= 1e-10:
            return None
    inv_det = 1.0 / det
    s = v_sub(origin, p0)
    u = inv_det * v_dot(s, h)
    if u < -1e-6 or u > 1.0 + 1e-6:
        return None
    q = v_cross(s, e1)
    v = inv_det * v_dot(direction, q)
    if v < -1e-6 or u + v > 1.0 + 1e-6:
        return None
    t = inv_det * v_dot(e2, q)
    if t <= 1e-4:
        return None
    return t


def nearest_opaque_hit(origin, direction, inv_dir, opaque_groups, max_t: float) -> float:
    best = max_t
    for bmin, bmax, dbl, tris in opaque_groups:
        if not ray_aabb_hit(origin, inv_dir, bmin, bmax, best):
            continue
        for tri in tris:
            t = ray_triangle_intersect(origin, direction, tri, dbl)
            if t is not None and t < best:
                best = t
    return best


def make_cockpit_camera(name: str, yaw_rad: float, pitch_rad: float, width=320, height=180):
    eye = (0.02, 0.56, -0.27)
    fov_y_deg = 50.0
    sy, cy = math.sin(yaw_rad), math.cos(yaw_rad)
    sp, cp = math.sin(pitch_rad), math.cos(pitch_rad)
    fwd_body = (cp * cy, cp * sy, -sp)
    right_body = (-sy, cy, 0.0)
    up_body = v_cross(right_body, fwd_body)

    def body_to_model(b):
        return (b[0], -b[2], b[1])

    forward = v_norm(body_to_model(fwd_body))
    right = v_norm(body_to_model(right_body))
    up = v_norm(body_to_model(up_body))
    return {
        "name": name,
        "eye_model_m": r6(eye),
        "forward_model": r6(forward),
        "right_model": r6(right),
        "up_model": r6(up),
        "fov_y_deg": fov_y_deg,
        "grid_size": [width, height],
        "_eye": eye,
        "_forward": forward,
        "_right": right,
        "_up": up,
        "_fov_y_rad": math.radians(fov_y_deg),
        "_w": width,
        "_h": height,
    }


def make_lookat_camera(name: str, eye, target, fov_y_deg: float, width=320, height=180):
    world_up = (0.0, 1.0, 0.0)
    forward = v_norm(v_sub(target, eye))
    right = v_norm(v_cross(forward, world_up))
    up = v_norm(v_cross(right, forward))
    return {
        "name": name,
        "eye_model_m": r6(eye),
        "target_model_m": r6(target),
        "forward_model": r6(forward),
        "right_model": r6(right),
        "up_model": r6(up),
        "fov_y_deg": r6(fov_y_deg),
        "grid_size": [width, height],
        "_eye": eye,
        "_forward": forward,
        "_right": right,
        "_up": up,
        "_fov_y_rad": math.radians(fov_y_deg),
        "_w": width,
        "_h": height,
    }


def make_chase_camera(name: str, yaw_deg: float, pitch_deg: float = 8.0, distance_m: float = 14.0, width=320, height=180):
    # Matches crates/vfs-app/src/main.rs::Chase::inputs on a level aircraft at heading 0:
    # Model +X = North, +Y = Up, +Z = East (starboard/right).
    yaw = math.radians(yaw_deg)
    pitch = math.radians(pitch_deg)
    behind = (-math.cos(yaw), 0.0, -math.sin(yaw))
    eye = (
        behind[0] * math.cos(pitch) * distance_m,
        math.sin(pitch) * distance_m,
        behind[2] * math.cos(pitch) * distance_m,
    )
    return make_lookat_camera(name, eye, (0.0, 1.0, 0.0), 48.0, width=width, height=height)


def cast_screen_overlaps(camera: dict, pane_entries: list, opaque_groups=None) -> dict:
    eye = camera["_eye"]
    fwd = camera["_forward"]
    right = camera["_right"]
    up = camera["_up"]
    tan_half = math.tan(0.5 * camera["_fov_y_rad"])
    w = camera["_w"]
    h = camera["_h"]
    aspect = w / h

    prepared = [
        (meta, tris, tuple(meta["aabb_min_m"]), tuple(meta["aabb_max_m"]), meta["double_sided"])
        for meta, tris in pane_entries
    ]

    draw_seq_counts = defaultdict(int)
    draw_seq_unoccluded = defaultdict(int)
    draw_seq_witness = {}
    pane_seq_counts = defaultdict(int)
    pane_seq_unoccluded = defaultdict(int)
    pane_seq_witness = {}
    same_pane_multi_layer_pixels = defaultdict(int)

    for py in range(h):
        along = (1.0 - 2.0 * (py + 0.5) / h) * tan_half
        for px in range(w):
            across = (2.0 * (px + 0.5) / w - 1.0) * tan_half * aspect
            direction = v_norm(
                (
                    fwd[0] + right[0] * across + up[0] * along,
                    fwd[1] + right[1] * across + up[1] * along,
                    fwd[2] + right[2] * across + up[2] * along,
                )
            )
            inv_dir = tuple(1.0 / d if abs(d) > 1e-12 else math.copysign(float("inf"), d) for d in direction)

            # Use each connected pane's nearest entry hit `t_entry` for pane-to-pane ordering,
            # while separately counting multi-wall hits within the same closed 3D slab/curved shell.
            pane_entries_hit = []
            for meta, tris, bmin, bmax, dbl in prepared:
                if not ray_aabb_hit(eye, inv_dir, bmin, bmax):
                    continue
                pane_ts = []
                for tri in tris:
                    t = ray_triangle_intersect(eye, direction, tri, dbl)
                    if t is not None:
                        pane_ts.append(t)
                if not pane_ts:
                    continue
                pane_ts.sort()
                dedup_ts = [pane_ts[0]]
                for t in pane_ts[1:]:
                    if t - dedup_ts[-1] > 2e-4:
                        dedup_ts.append(t)
                if len(dedup_ts) >= 2:
                    same_pane_multi_layer_pixels[meta["pane_id"]] += 1
                pane_entries_hit.append((dedup_ts[0], meta))

            if len(pane_entries_hit) < 2:
                continue
            pane_entries_hit.sort(key=lambda item: item[0])

            max_pane_t = pane_entries_hit[-1][0]
            t_opaque = (
                nearest_opaque_hit(eye, direction, inv_dir, opaque_groups, max_pane_t + 1e-4)
                if opaque_groups
                else float("inf")
            )

            pane_order = [meta["pane_id"] for _, meta in pane_entries_hit]
            pane_detail = [
                {
                    "pane_id": meta["pane_id"],
                    "draw_id": meta["draw_id"],
                    "node_name": meta["node_name"],
                    "draw_order_index": meta["draw_order_index"],
                    "material": meta["material"],
                    "distance_t_m": r6(t),
                    "hit_point_model_m": r6(v_add(eye, v_scale(direction, t))),
                }
                for t, meta in pane_entries_hit
            ]
            seq_key = tuple(pane_order)
            pane_seq_counts[seq_key] += 1
            visible_panes = [(t, m) for t, m in pane_entries_hit if t < t_opaque]
            if len(visible_panes) >= 2:
                vis_key = tuple(m["pane_id"] for _, m in visible_panes)
                pane_seq_unoccluded[vis_key] += 1
                if vis_key not in pane_seq_witness:
                    pane_seq_witness[vis_key] = {
                        "sample_pixel": [px, py],
                        "ray_direction_model": r6(direction),
                        "unoccluded_by_opaque": True,
                        "near_to_far_hits": [d for d, (t, _) in zip(pane_detail, pane_entries_hit) if t < t_opaque],
                    }
            if seq_key not in pane_seq_witness:
                pane_seq_witness[seq_key] = {
                    "sample_pixel": [px, py],
                    "ray_direction_model": r6(direction),
                    "unoccluded_by_opaque": len(visible_panes) == len(pane_entries_hit),
                    "near_to_far_hits": pane_detail,
                }

            # Node/primitive draw-call level (nearest hit per distinct draw_id)
            by_draw = {}
            for t, meta in pane_entries_hit:
                did = meta["draw_id"]
                if did not in by_draw or t < by_draw[did][0]:
                    by_draw[did] = (t, meta)
            if len(by_draw) >= 2:
                sorted_draws = sorted(by_draw.values(), key=lambda item: item[0])
                d_key = tuple(m["draw_id"] for _, m in sorted_draws)
                draw_seq_counts[d_key] += 1
                vis_draws = [(t, m) for t, m in sorted_draws if t < t_opaque]
                if len(vis_draws) >= 2:
                    vd_key = tuple(m["draw_id"] for _, m in vis_draws)
                    draw_seq_unoccluded[vd_key] += 1
                if d_key not in draw_seq_witness:
                    draw_seq_witness[d_key] = {
                        "sample_pixel": [px, py],
                        "ray_direction_model": r6(direction),
                        "near_to_far_hits": [
                            {
                                "draw_id": m["draw_id"],
                                "node_name": m["node_name"],
                                "draw_order_index": m["draw_order_index"],
                                "material": m["material"],
                                "distance_t_m": r6(t),
                                "hit_point_model_m": r6(v_add(eye, v_scale(direction, t))),
                            }
                            for t, m in sorted_draws
                        ],
                    }

    return {
        "camera": {k: v for k, v in camera.items() if not k.startswith("_")},
        "distinct_draw_overlaps": [
            {
                "near_to_far_draws": list(seq),
                "raw_pane_ray_pixels": count,
                "unoccluded_by_opaque_pixels": draw_seq_unoccluded.get(seq, 0),
                **draw_seq_witness[seq],
            }
            for seq, count in sorted(draw_seq_counts.items(), key=lambda kv: (-kv[1], kv[0]))
        ],
        "distinct_connected_pane_overlaps": [
            {
                "near_to_far_panes": list(seq),
                "raw_pane_ray_pixels": count,
                "unoccluded_by_opaque_pixels": pane_seq_unoccluded.get(seq, 0),
                **pane_seq_witness[seq],
            }
            for seq, count in sorted(pane_seq_counts.items(), key=lambda kv: (-kv[1], kv[0]))
        ],
        "same_connected_pane_multi_hit_pixels": dict(sorted(same_pane_multi_layer_pixels.items())),
    }


def cast_panoramic_sphere_from_eye(eye, pane_entries: list, az_steps=360, el_steps=180) -> dict:
    prepared = [
        (meta, tris, tuple(meta["aabb_min_m"]), tuple(meta["aabb_max_m"]), meta["double_sided"])
        for meta, tris in pane_entries
    ]
    pane_seq_counts = defaultdict(int)
    pane_seq_witness = {}

    for ei in range(el_steps):
        el = -0.5 * math.pi + math.pi * (ei + 0.5) / el_steps
        cel, sel = math.cos(el), math.sin(el)
        for ai in range(az_steps):
            az = -math.pi + 2.0 * math.pi * (ai + 0.5) / az_steps
            direction = (cel * math.cos(az), sel, cel * math.sin(az))
            inv_dir = tuple(1.0 / d if abs(d) > 1e-12 else math.copysign(float("inf"), d) for d in direction)

            hits = []
            for meta, tris, bmin, bmax, dbl in prepared:
                if not ray_aabb_hit(eye, inv_dir, bmin, bmax):
                    continue
                best_t = None
                for tri in tris:
                    t = ray_triangle_intersect(eye, direction, tri, dbl)
                    if t is not None and (best_t is None or t < best_t):
                        best_t = t
                if best_t is not None:
                    hits.append((best_t, meta))

            if len(hits) < 2:
                continue
            hits.sort(key=lambda item: item[0])
            key = tuple(m["pane_id"] for _, m in hits)
            pane_seq_counts[key] += 1
            if key not in pane_seq_witness:
                pane_seq_witness[key] = {
                    "yaw_deg": r6(math.degrees(az)),
                    "pitch_deg": r6(math.degrees(el)),
                    "ray_direction_model": r6(direction),
                    "near_to_far_hits": [
                        {
                            "pane_id": m["pane_id"],
                            "draw_id": m["draw_id"],
                            "node_name": m["node_name"],
                            "draw_order_index": m["draw_order_index"],
                            "distance_t_m": r6(t),
                            "hit_point_model_m": r6(v_add(eye, v_scale(direction, t))),
                        }
                        for t, m in hits
                    ],
                }

    return {
        "eye_model_m": r6(eye),
        "angular_grid": {"azimuth_steps": az_steps, "elevation_steps": el_steps},
        "distinct_connected_pane_overlaps": [
            {
                "near_to_far_panes": list(seq),
                "sample_rays": count,
                **pane_seq_witness[seq],
            }
            for seq, count in sorted(pane_seq_counts.items(), key=lambda kv: (-kv[1], kv[0]))
        ],
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--storage",
        type=Path,
        default=Path(".cache/runtime"),
        help="Runtime storage root populated by scripts/cloud/restore.py --only assets",
    )
    parser.add_argument("--output", type=Path, help="Optional JSON output file path")
    args = parser.parse_args()

    storage = args.storage.resolve()
    manifest_path = storage / "manifests" / "assets.json"
    manifest_records = json.loads(manifest_path.read_text())
    manifest_by_path = {r["path"]: r for r in manifest_records}

    ext_rel = "assets-out/trainer180/trainer180_exterior.glb"
    cockpit_rel = "assets-out/trainer180/trainer180_cockpit.glb"
    ext_path = storage / ext_rel
    cockpit_path = storage / cockpit_rel

    ext_sha = sha256_file(ext_path)
    cockpit_sha = sha256_file(cockpit_path)
    if ext_sha != manifest_by_path[ext_rel]["sha256"]:
        raise ValueError(f"SHA-256 mismatch on {ext_rel}")
    if cockpit_sha != manifest_by_path[cockpit_rel]["sha256"]:
        raise ValueError(f"SHA-256 mismatch on {cockpit_rel}")

    ext_scene = build_scene_graph(parse_glb(ext_path))
    cockpit_scene = build_scene_graph(parse_glb(cockpit_path))

    ext_prop = inspect_propeller(ext_scene)
    cockpit_prop = inspect_propeller(cockpit_scene)

    ext_blend = inspect_blend_panes(ext_scene, "trainer180_exterior.glb")
    cockpit_blend = inspect_blend_panes(cockpit_scene, "trainer180_cockpit.glb")

    ext_panes = ext_blend.pop("_pane_tris")
    cockpit_panes = cockpit_blend.pop("_pane_tris")
    combined_panes = cockpit_panes + ext_panes

    ext_opaque = extract_opaque_mesh_groups(ext_scene)
    cockpit_opaque = extract_opaque_mesh_groups(cockpit_scene)
    ext_cockpit_hidden = ("cabin_", "seat_", "yoke", "fuselage_lining", "fuselage_skin")
    combined_opaque = cockpit_opaque + extract_opaque_mesh_groups(ext_scene, hidden_prefixes=ext_cockpit_hidden)

    cockpit_cams = [
        make_cockpit_camera("cockpit_ahead (Look { yaw: 0.0, pitch: -0.05 })", 0.0, -0.05),
        make_cockpit_camera("cockpit_panel (Look { yaw: 0.12, pitch: -0.40 })", 0.12, -0.40),
        make_cockpit_camera("cockpit_up_visors (Look { yaw: 0.10, pitch: +0.38 })", 0.10, 0.38),
        make_cockpit_camera("cockpit_left (Look { yaw: -1.30, pitch: -0.15 })", -1.30, -0.15),
    ]

    authored_rear_fov_y = math.degrees(2.0 * math.atan((36.0 * 9.0 / 16.0) / (2.0 * 42.0)))
    chase_cams = [
        make_chase_camera(
            "chase_port_aft_quarter (distance=14m, yaw=+45deg -> eye at -X,-Z port aft, pitch=8deg)",
            45.0,
            8.0,
            14.0,
        ),
        make_chase_camera(
            "chase_starboard_aft_quarter (distance=14m, yaw=-45deg -> eye at -X,+Z starboard aft, pitch=8deg)",
            -45.0,
            8.0,
            14.0,
        ),
        make_lookat_camera(
            "authored_exterior_rear_three_quarter (eye=[-7.5, 2.35, -5.4] port aft -> [-0.70, 0.25, 0.0])",
            (-7.5, 2.35, -5.4),
            (-0.70, 0.25, 0.0),
            authored_rear_fov_y,
        ),
    ]

    report = {
        "restore_verification": {
            "archive": "vectorfs-authored-assets.tar.gz",
            "verified_restored_file_count": len(manifest_records),
            "manifest_file": "manifests/assets.json (restored from archive FILE-MANIFEST.json)",
            "glb_files": {
                "trainer180_exterior.glb": {
                    "path": ext_rel,
                    "bytes": ext_path.stat().st_size,
                    "sha256": ext_sha,
                    "manifest_sha256": manifest_by_path[ext_rel]["sha256"],
                    "matches_manifest": True,
                },
                "trainer180_cockpit.glb": {
                    "path": cockpit_rel,
                    "bytes": cockpit_path.stat().st_size,
                    "sha256": cockpit_sha,
                    "manifest_sha256": manifest_by_path[cockpit_rel]["sha256"],
                    "matches_manifest": True,
                },
            },
        },
        "coordinate_frame": "VectorFS Model space at rest (JointValues::default): +X forward, +Y up, +Z right, metres",
        "propeller_joint_inventory": {
            "trainer180_exterior.glb": ext_prop,
            "trainer180_cockpit.glb": cockpit_prop,
        },
        "blend_material_and_pane_inventory": {
            "trainer180_exterior.glb": ext_blend,
            "trainer180_cockpit.glb": cockpit_blend,
        },
        "screen_overlap_raycast": {
            "left_seat_eye_cockpit_glb_only": {
                "frustums": [cast_screen_overlaps(cam, cockpit_panes, cockpit_opaque) for cam in cockpit_cams],
                "full_sphere_from_eye": cast_panoramic_sphere_from_eye((0.02, 0.56, -0.27), cockpit_panes),
            },
            "left_seat_eye_combined_cockpit_plus_exterior_glass": {
                "note": "Included in case exterior glass is enabled alongside cockpit glass from the left seat (cockpit.rs::exterior_visibility(true) currently sets exterior glass=false; cockpit.glb itself contains no windshield/window canopy glass).",
                "frustums": [cast_screen_overlaps(cam, combined_panes, combined_opaque) for cam in cockpit_cams],
                "full_sphere_from_eye": cast_panoramic_sphere_from_eye((0.02, 0.56, -0.27), combined_panes),
            },
            "rear_quarter_chase_exterior_glb": [
                cast_screen_overlaps(cam, ext_panes, ext_opaque) for cam in chase_cams
            ],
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
