"""Scene initialization, Principled BSDF materials, joint pivots, and Model-space mesh builders."""

from __future__ import annotations

import math
from typing import Callable, List, Optional, Sequence, Tuple

import bpy

from .vfs_axes import Vec3, model_to_blender, normalize3, sub3

UV2 = Tuple[float, float]


def reset_scene() -> bpy.types.Scene:
    """Clear all default factory objects/data blocks and configure SI metre units."""
    for obj in list(bpy.data.objects):
        bpy.data.objects.remove(obj, do_unlink=True)
    for block_collection in (
        bpy.data.meshes,
        bpy.data.materials,
        bpy.data.cameras,
        bpy.data.lights,
        bpy.data.curves,
        bpy.data.images,
        bpy.data.worlds,
    ):
        for block in list(block_collection):
            block_collection.remove(block)
    for col in list(bpy.data.collections):
        bpy.data.collections.remove(col)

    scene = bpy.context.scene
    scene.unit_settings.system = "METRIC"
    scene.unit_settings.scale_length = 1.0
    scene.unit_settings.length_unit = "METERS"
    return scene


def ensure_collection(name: str, parent: Optional[bpy.types.Collection] = None) -> bpy.types.Collection:
    col = bpy.data.collections.get(name)
    if col is None:
        col = bpy.data.collections.new(name)
        target = parent if parent is not None else bpy.context.scene.collection
        target.children.link(col)
    return col


def _srgb_to_linear(c: float) -> float:
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def hex_to_rgba(hex_str: str, alpha: float = 1.0) -> Tuple[float, float, float, float]:
    s = hex_str.lstrip("#")
    r = _srgb_to_linear(int(s[0:2], 16) / 255.0)
    g = _srgb_to_linear(int(s[2:4], 16) / 255.0)
    b = _srgb_to_linear(int(s[4:6], 16) / 255.0)
    return (r, g, b, alpha)


def make_pbr_material(
    name: str,
    base_hex: str,
    roughness: float = 0.45,
    metallic: float = 0.0,
    alpha: float = 1.0,
    coat_weight: float = 0.0,
    emission_hex: Optional[str] = None,
    emission_strength: float = 0.0,
) -> bpy.types.Material:
    """Create a glTF-compatible Principled BSDF material."""
    mat = bpy.data.materials.new(name=name)
    mat.use_nodes = True
    bsdf = mat.node_tree.nodes.get("Principled BSDF")
    if bsdf is None:
        bsdf = mat.node_tree.nodes.new("ShaderNodeBsdfPrincipled")

    bsdf.inputs["Base Color"].default_value = hex_to_rgba(base_hex, 1.0)
    bsdf.inputs["Roughness"].default_value = float(roughness)
    bsdf.inputs["Metallic"].default_value = float(metallic)

    if alpha < 1.0:
        bsdf.inputs["Alpha"].default_value = float(alpha)
        if hasattr(mat, "surface_render_method"):
            mat.surface_render_method = "BLENDED"
        elif hasattr(mat, "blend_method"):
            mat.blend_method = "BLEND"

    if coat_weight > 0.0 and "Coat Weight" in bsdf.inputs:
        bsdf.inputs["Coat Weight"].default_value = float(coat_weight)
    elif coat_weight > 0.0 and "Clearcoat" in bsdf.inputs:
        bsdf.inputs["Clearcoat"].default_value = float(coat_weight)

    if emission_hex is not None and emission_strength > 0.0:
        if "Emission Color" in bsdf.inputs:
            bsdf.inputs["Emission Color"].default_value = hex_to_rgba(emission_hex, 1.0)
        elif "Emission" in bsdf.inputs:
            bsdf.inputs["Emission"].default_value = hex_to_rgba(emission_hex, 1.0)
        if "Emission Strength" in bsdf.inputs:
            bsdf.inputs["Emission Strength"].default_value = float(emission_strength)

    return mat


def _world_model_pos(obj: Optional[bpy.types.Object]) -> Vec3:
    if obj is None:
        return (0.0, 0.0, 0.0)
    stored = obj.get("_vfs_world_model_pos")
    if stored is not None:
        return (float(stored[0]), float(stored[1]), float(stored[2]))
    return (0.0, 0.0, 0.0)


def create_joint_pivot(
    name: str,
    world_pos_model: Vec3,
    axis_model: Optional[Vec3],
    collection: bpy.types.Collection,
    parent: Optional[bpy.types.Object] = None,
    joint_kind: str = "revolute",
) -> bpy.types.Object:
    """Create an identity-rotation Empty pivot at an exact VectorFS Model-space world coordinate.

    Keeping rotation=(0,0,0) and scale=(1,1,1) guarantees that Blender's +Y-up glTF export
    emits an identity quaternion on the glTF node, so local node axes equal Model axes.
    """
    for c in world_pos_model:
        if not math.isfinite(c):
            raise ValueError(f"Non-finite coordinate on joint {name}")

    unit_axis: Optional[Vec3] = None
    if axis_model is not None:
        unit_axis = normalize3(axis_model)
        for c in unit_axis:
            if not math.isfinite(c):
                raise ValueError(f"Non-finite axis component on joint {name}")

    parent_world = _world_model_pos(parent)
    local_model = sub3(world_pos_model, parent_world)

    pivot = bpy.data.objects.new(name, None)
    pivot.empty_display_type = "PLAIN_AXES"
    pivot.empty_display_size = 0.04
    collection.objects.link(pivot)

    if parent is not None:
        pivot.parent = parent

    pivot.location = model_to_blender(local_model)
    pivot.rotation_euler = (0.0, 0.0, 0.0)
    pivot.scale = (1.0, 1.0, 1.0)

    if unit_axis is not None:
        pivot["vfs_axis"] = [float(unit_axis[0]), float(unit_axis[1]), float(unit_axis[2])]
    pivot["vfs_joint_kind"] = str(joint_kind)
    # Private build-time tracking key removed prior to export
    pivot["_vfs_world_model_pos"] = [
        float(world_pos_model[0]),
        float(world_pos_model[1]),
        float(world_pos_model[2]),
    ]
    return pivot


def create_mesh_object(
    name: str,
    verts_local_model: Sequence[Vec3],
    faces: Sequence[Sequence[int]],
    material: bpy.types.Material,
    collection: bpy.types.Collection,
    parent: Optional[bpy.types.Object] = None,
    local_offset_model: Vec3 = (0.0, 0.0, 0.0),
    smooth: bool = True,
    vert_uvs: Optional[Sequence[UV2]] = None,
    loop_uvs: Optional[Sequence[UV2]] = None,
) -> bpy.types.Object:
    """Build a Blender Mesh object from vertices specified in Model space relative to the object's origin."""
    verts_blender = [model_to_blender(v) for v in verts_local_model]
    mesh = bpy.data.meshes.new(f"{name}_mesh")
    mesh.from_pydata(verts_blender, [], [tuple(f) for f in faces])
    for poly in mesh.polygons:
        poly.use_smooth = bool(smooth)

    if loop_uvs is not None:
        if len(loop_uvs) != len(mesh.loops):
            raise ValueError(f"Mesh '{name}' loop_uvs count {len(loop_uvs)} != mesh.loops {len(mesh.loops)}")
        uv_layer = mesh.uv_layers.new(name="UVMap")
        flat: List[float] = []
        for u, v in loop_uvs:
            flat.extend((float(u), float(v)))
        uv_layer.data.foreach_set("uv", flat)
    elif vert_uvs is not None:
        if len(vert_uvs) != len(verts_local_model):
            raise ValueError(f"Mesh '{name}' vert_uvs count {len(vert_uvs)} != verts {len(verts_local_model)}")
        uv_layer = mesh.uv_layers.new(name="UVMap")
        flat = []
        for loop in mesh.loops:
            u, v = vert_uvs[loop.vertex_index]
            flat.extend((float(u), float(v)))
        uv_layer.data.foreach_set("uv", flat)

    mesh.update(calc_edges=True)
    mesh.materials.append(material)

    obj = bpy.data.objects.new(name, mesh)
    collection.objects.link(obj)
    if parent is not None:
        obj.parent = parent
    obj.location = model_to_blender(local_offset_model)
    obj.rotation_euler = (0.0, 0.0, 0.0)
    obj.scale = (1.0, 1.0, 1.0)
    return obj


def build_grid_faces(
    rows: int,
    cols: int,
    closed_cols: bool,
    keep: Optional[Callable[[int, int], bool]] = None,
    flip: bool = False,
    cap_ends: bool = False,
) -> List[Tuple[int, ...]]:
    """Generate triangle indices matching trainer.ts gridGeometry / capped winding."""
    faces: List[Tuple[int, ...]] = []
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
            if flip:
                faces.append((a, b, d))
                faces.append((b, e, d))
            else:
                faces.append((a, d, b))
                faces.append((b, d, e))

    if cap_ends and rows >= 2 and cols >= 3:
        last_row = (rows - 1) * cols
        for c in range(1, cols - 1):
            if flip:
                faces.append((0, c + 1, c))
                faces.append((last_row, last_row + c, last_row + c + 1))
            else:
                faces.append((0, c, c + 1))
                faces.append((last_row, last_row + c + 1, last_row + c))
    return faces
