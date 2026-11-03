"""Deterministic glTF 2.0 (.glb) export and lightweight multi-angle EEVEE preview rendering."""

from __future__ import annotations

import math
from pathlib import Path
from typing import Any, Optional, Sequence, Tuple

import bpy

from .vfs_axes import Vec3, model_to_blender

CameraViewSpec = Tuple[Path, Vec3, Vec3, float]
InteriorLightSpec = Tuple[Vec3, float, float]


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


def render_eevee_views(
    views: Sequence[CameraViewSpec],
    width: int = 1280,
    height: int = 720,
    ground_y_model: Optional[float] = -1.38,
    bg_rgba: Tuple[float, float, float, float] = (0.34, 0.42, 0.52, 1.0),
    bg_strength: float = 1.15,
    sun_energy: float = 3.8,
    interior_lights_model: Optional[Sequence[InteriorLightSpec]] = None,
) -> None:
    """Render one or more low-memory EEVEE camera angles and tear down the temporary rig cleanly."""
    if not views:
        return

    scene = bpy.context.scene
    enum_items = [it.identifier for it in scene.render.bl_rna.properties["engine"].enum_items]
    if "BLENDER_EEVEE" in enum_items:
        scene.render.engine = "BLENDER_EEVEE"
    elif "BLENDER_EEVEE_NEXT" in enum_items:
        scene.render.engine = "BLENDER_EEVEE_NEXT"

    if hasattr(scene, "eevee") and hasattr(scene.eevee, "taa_render_samples"):
        scene.eevee.taa_render_samples = 24

    world = bpy.data.worlds.new("PreviewWorld")
    world.use_nodes = True
    bg = world.node_tree.nodes.get("Background")
    if bg is not None:
        bg.inputs[0].default_value = bg_rgba
        bg.inputs[1].default_value = float(bg_strength)
    scene.world = world

    preview_col = bpy.data.collections.new("_PreviewRig")
    scene.collection.children.link(preview_col)

    sun_data = bpy.data.lights.new("PreviewSun", type="SUN")
    sun_data.energy = float(sun_energy)
    sun_obj = bpy.data.objects.new("PreviewSun", sun_data)
    preview_col.objects.link(sun_obj)
    sun_obj.rotation_euler = (math.radians(48.0), math.radians(-24.0), math.radians(-38.0))

    fill_data = bpy.data.lights.new("PreviewFill", type="AREA")
    fill_data.energy = 260.0
    fill_data.size = 6.0
    fill_obj = bpy.data.objects.new("PreviewFill", fill_data)
    preview_col.objects.link(fill_obj)
    fill_obj.location = model_to_blender((4.5, 0.8, -5.0))

    rim_data = bpy.data.lights.new("PreviewRim", type="AREA")
    rim_data.energy = 180.0
    rim_data.size = 5.0
    rim_obj = bpy.data.objects.new("PreviewRim", rim_data)
    preview_col.objects.link(rim_obj)
    rim_obj.location = model_to_blender((-5.5, 2.2, 4.8))

    extra_light_blocks = [sun_data, fill_data, rim_data]

    if interior_lights_model:
        for idx, (lpos, lenergy, lradius) in enumerate(interior_lights_model):
            pt_data = bpy.data.lights.new(f"PreviewCabinPt_{idx}", type="POINT")
            pt_data.energy = float(lenergy)
            pt_data.shadow_soft_size = float(lradius)
            pt_data.color = (0.98, 0.96, 0.93)
            pt_obj = bpy.data.objects.new(f"PreviewCabinPt_{idx}", pt_data)
            pt_obj.location = model_to_blender(lpos)
            preview_col.objects.link(pt_obj)
            extra_light_blocks.append(pt_data)

    ground_mesh = None
    ground_mat = None
    if ground_y_model is not None:
        ground_mesh = bpy.data.meshes.new("PreviewApronMesh")
        ground_verts = [
            model_to_blender((16.0, ground_y_model, -16.0)),
            model_to_blender((16.0, ground_y_model, 16.0)),
            model_to_blender((-16.0, ground_y_model, 16.0)),
            model_to_blender((-16.0, ground_y_model, -16.0)),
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

    target = bpy.data.objects.new("PreviewTarget", None)
    preview_col.objects.link(target)

    cam_data = bpy.data.cameras.new("PreviewCamera")
    cam_data.clip_start = 0.03
    cam_data.clip_end = 4000.0
    cam_obj = bpy.data.objects.new("PreviewCamera", cam_data)
    preview_col.objects.link(cam_obj)
    track = cam_obj.constraints.new(type="TRACK_TO")
    track.target = target
    track.track_axis = "TRACK_NEGATIVE_Z"
    track.up_axis = "UP_Y"
    scene.camera = cam_obj

    scene.render.resolution_x = int(width)
    scene.render.resolution_y = int(height)
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "PNG"

    for out_path, cam_pos, tgt_pos, lens_mm in views:
        out_path.parent.mkdir(parents=True, exist_ok=True)
        if lens_mm < 0.0:
            cam_data.type = "ORTHO"
            cam_data.ortho_scale = float(-lens_mm)
        else:
            cam_data.type = "PERSP"
            cam_data.lens = float(lens_mm)
        cam_obj.location = model_to_blender(cam_pos)
        target.location = model_to_blender(tgt_pos)
        bpy.context.view_layer.update()
        scene.render.filepath = str(out_path)
        bpy.ops.render.render(write_still=True)

    for obj in list(preview_col.objects):
        bpy.data.objects.remove(obj, do_unlink=True)
    bpy.data.collections.remove(preview_col)
    bpy.data.cameras.remove(cam_data)
    for lb in extra_light_blocks:
        bpy.data.lights.remove(lb)
    if ground_mesh is not None:
        bpy.data.meshes.remove(ground_mesh)
    if ground_mat is not None:
        bpy.data.materials.remove(ground_mat)
    bpy.data.worlds.remove(world)


def render_eevee_preview(
    output_path: Path,
    camera_pos_model: Vec3 = (6.8, 2.3, 6.2),
    target_pos_model: Vec3 = (-0.8, 0.25, 0.0),
    width: int = 1280,
    height: int = 720,
    lens_mm: float = 42.0,
) -> None:
    """Render a quick low-memory 1280x720 EEVEE preview image (excluded from GLB export)."""
    render_eevee_views(
        views=[(output_path, camera_pos_model, target_pos_model, lens_mm)],
        width=width,
        height=height,
    )
