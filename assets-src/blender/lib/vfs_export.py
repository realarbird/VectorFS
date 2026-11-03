"""Deterministic glTF 2.0 (.glb) export and lightweight EEVEE preview rendering."""

from __future__ import annotations

import math
from pathlib import Path
from typing import Any

import bpy

from .vfs_axes import Vec3, model_to_blender


def _assert_finite_json(owner: str, key: str, val: Any) -> None:
    if isinstance(val, float):
        if not math.isfinite(val):
            raise ValueError(f"Non-finite custom property {owner}.{key} = {val}")
    elif isinstance(val, (int, str, bool)):
        return
    elif hasattr(val, "__iter__"):
        for item in val:
            _assert_finite_json(owner, key, item)


def sanitize_scene_extras() -> None:
    """Strip private build keys (_vfs_*) and verify all remaining custom properties are JSON-finite.

    Guards against Blender 5.2 LTS's export_extras=True crash on non-finite floats.
    """
    for datablock_group in (bpy.data.objects, bpy.data.meshes, bpy.data.materials, bpy.data.scenes):
        for item in datablock_group:
            for key in list(item.keys()):
                if key.startswith("_"):
                    del item[key]
                else:
                    _assert_finite_json(item.name, key, item[key])


def export_glb(output_path: Path) -> None:
    """Export visible scene objects to a deterministic +Y-up glTF 2.0 binary (.glb)."""
    output_path.parent.mkdir(parents=True, exist_ok=True)
    sanitize_scene_extras()

    supported = set(bpy.ops.export_scene.gltf.get_rna_type().properties.keys())
    desired = {
        "filepath": str(output_path),
        "check_existing": False,
        "export_format": "GLB",
        "export_yup": True,
        "use_visible": True,
        "export_apply": True,
        "export_extras": True,
        "export_cameras": False,
        "export_lights": False,
        "export_animations": False,
        "export_texcoords": True,
        "export_normals": True,
        "export_materials": "EXPORT",
    }

    for required in ("filepath", "export_format", "export_yup", "use_visible", "export_extras"):
        if required not in supported:
            raise RuntimeError(f"Blender glTF exporter missing required property '{required}'")

    kwargs = {k: v for k, v in desired.items() if k in supported}
    result = bpy.ops.export_scene.gltf(**kwargs)
    if "FINISHED" not in result:
        raise RuntimeError(f"glTF export did not finish cleanly: {result}")


def render_eevee_preview(
    output_path: Path,
    camera_pos_model: Vec3 = (6.8, 2.3, 6.2),
    target_pos_model: Vec3 = (-0.8, 0.25, 0.0),
    width: int = 1280,
    height: int = 720,
) -> None:
    """Render a quick low-memory 1280x720 EEVEE preview image (excluded from GLB export)."""
    output_path.parent.mkdir(parents=True, exist_ok=True)
    scene = bpy.context.scene

    # Pick EEVEE identifier registered in this Blender build
    enum_items = [it.identifier for it in scene.render.bl_rna.properties["engine"].enum_items]
    if "BLENDER_EEVEE" in enum_items:
        scene.render.engine = "BLENDER_EEVEE"
    elif "BLENDER_EEVEE_NEXT" in enum_items:
        scene.render.engine = "BLENDER_EEVEE_NEXT"

    if hasattr(scene, "eevee") and hasattr(scene.eevee, "taa_render_samples"):
        scene.eevee.taa_render_samples = 16

    # Clean studio sky background
    world = bpy.data.worlds.new("PreviewWorld")
    world.use_nodes = True
    bg = world.node_tree.nodes.get("Background")
    if bg is not None:
        bg.inputs[0].default_value = (0.34, 0.42, 0.52, 1.0)
        bg.inputs[1].default_value = 1.15
    scene.world = world

    preview_col = bpy.data.collections.new("_PreviewRig")
    scene.collection.children.link(preview_col)

    # Key sun & soft fill light
    sun_data = bpy.data.lights.new("PreviewSun", type="SUN")
    sun_data.energy = 3.8
    sun_obj = bpy.data.objects.new("PreviewSun", sun_data)
    preview_col.objects.link(sun_obj)
    sun_obj.rotation_euler = (math.radians(48.0), math.radians(-24.0), math.radians(-38.0))

    fill_data = bpy.data.lights.new("PreviewFill", type="AREA")
    fill_data.energy = 240.0
    fill_data.size = 6.0
    fill_obj = bpy.data.objects.new("PreviewFill", fill_data)
    preview_col.objects.link(fill_obj)
    fill_obj.location = model_to_blender((4.5, -1.2, -5.0))

    # Ground shadow-catcher slab at exact uncompressed wheel touchplane (y_model = -1.38 m)
    ground_mesh = bpy.data.meshes.new("PreviewApronMesh")
    ground_verts = [
        model_to_blender((14.0, -1.38, -14.0)),
        model_to_blender((14.0, -1.38, 14.0)),
        model_to_blender((-14.0, -1.38, 14.0)),
        model_to_blender((-14.0, -1.38, -14.0)),
    ]
    ground_mesh.from_pydata(ground_verts, [], [(0, 1, 2, 3)])
    ground_mat = bpy.data.materials.new("PreviewApronMat")
    ground_mat.use_nodes = True
    g_bsdf = ground_mat.node_tree.nodes.get("Principled BSDF")
    if g_bsdf is not None:
        g_bsdf.inputs["Base Color"].default_value = (0.14, 0.145, 0.15, 1.0)
        g_bsdf.inputs["Roughness"].default_value = 0.85
    ground_mesh.materials.append(ground_mat)
    ground_obj = bpy.data.objects.new("PreviewApron", ground_mesh)
    preview_col.objects.link(ground_obj)

    # Camera tracked to target
    target = bpy.data.objects.new("PreviewTarget", None)
    target.location = model_to_blender(target_pos_model)
    preview_col.objects.link(target)

    cam_data = bpy.data.cameras.new("PreviewCamera")
    cam_data.lens = 42.0
    cam_obj = bpy.data.objects.new("PreviewCamera", cam_data)
    cam_obj.location = model_to_blender(camera_pos_model)
    preview_col.objects.link(cam_obj)
    track = cam_obj.constraints.new(type="TRACK_TO")
    track.target = target
    track.track_axis = "TRACK_NEGATIVE_Z"
    track.up_axis = "UP_Y"
    scene.camera = cam_obj

    scene.render.resolution_x = int(width)
    scene.render.resolution_y = int(height)
    scene.render.resolution_percentage = 100
    scene.render.filepath = str(output_path)
    scene.render.image_settings.file_format = "PNG"

    bpy.ops.render.render(write_still=True)

    # Remove preview rig after rendering so saved .blend stays clean
    for obj in list(preview_col.objects):
        bpy.data.objects.remove(obj, do_unlink=True)
    bpy.data.collections.remove(preview_col)
