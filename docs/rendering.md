# Native renderer

`crates/vfs-render` owns the frame graph. Everything that draws opaque geometry lives in its own crate and plugs in as a `GeometryPass`.

## Frame

1. **Atmosphere tables** (compute). Transmittance and multiple scattering are built once. The sky view, the 32×32×32 aerial perspective volume and the sky irradiance are rebuilt every frame from the view uniform (Hillaire 2020).
2. **G-buffer.** Every `GeometryPass::draw` runs inside one render pass, with the view bound at group 0.
3. **Resolve** (`lighting.wgsl`). Lights each pixel with the sun (atmospheric transmittance and Earth shadow) and the sky (irradiance with ground bounce), then applies aerial perspective. Draws the sky and sun disk where depth is clear.
4. **Tone mapping.** AgX with a moderate look, to an sRGB target.

## Coordinates

- **World space** is ECEF axes translated so the eye is at the origin, in metres. Subtract the eye from ECEF positions in f64, then convert to f32.
- **Normals** in the G-buffer are in ECEF axes. The resolve rotates them to east-north-up with `view.ecef_to_local`.
- **The atmosphere** uses a sphere of radius 6360 km tangent to the ellipsoid under the eye. Heights are above the ellipsoid.

## Contract for geometry crates

| Item | Value |
| --- | --- |
| Colour target 0 | `GBUFFER_ALBEDO`, `Rgba8UnormSrgb`: rgb base colour, a ambient occlusion |
| Colour target 1 | `GBUFFER_NORMAL`, `Rgba16Float`: xyz unit normal in ECEF axes, w perceptual roughness |
| Colour target 2 | `GBUFFER_MOTION`, `Rg16Float`: current minus previous NDC position |
| Depth | `DEPTH_FORMAT`, `Depth32Float`, reversed Z with an infinite far plane: cleared to 0, compare `Greater` |
| Group 0 | The view uniform. Declare it by prepending `VIEW_WGSL` and binding `var<uniform> view: View` at group 0, binding 0 |
| Motion | `view.prev_view_proj` is already rebased to the current eye, so apply it to the same eye-relative position |

Use `gbuffer_targets()` and `depth_state()` when building pipelines, and `Renderer::view_layout()` for group 0. `prepare` runs before the pass begins and is where uploads happen. `draw` must only record commands.

`ReferenceGround` (`ground.rs`) is the smallest complete example: the WGS84 ellipsoid tessellated around the eye. Streamed terrain replaces it in the window. The bench and smoke test keep it, because they must not depend on the network.

## Terrain

`crates/vfs-terrain` draws a Web Mercator quadtree from zoom 2 to 18 as ECEF meshes of 33 × 33 vertices, each relative to its own centre, with skirts to hide cracks between levels.

- **Heights** come from `SurfaceSnapshot::height_grid`, the same surface physics samples, runway patches included. A mesh is rebuilt when a deeper elevation tile arrives.
- **Splitting.** A node splits when one grid cell would cover more than 7 pixels. It is replaced only once all its visible children have meshes, so the ground never shows holes. Culling uses the frustum side planes and a horizon test against the polar-radius sphere.
- **Imagery** is Esri World Imagery as mipmapped sRGB textures (mips averaged in linear light), sampled anisotropically. A node without its own tile uses a window of its nearest resident ancestor. The shader lifts saturation and gain slightly to move photos toward surface albedo.
- **Streaming.** `vfs_world::stream::Fetcher` runs worker threads over a wanted list replaced every frame, so stale requests never reach the network. Terrarium elevation is cached on disk under `$VFS_CACHE`; imagery stays in memory, because Esri's terms for storing tiles are unconfirmed. The disk cache has no size bound yet.
- **Stale meshes.** A mesh built before its elevation arrived is marked stale and rebuilt the next time it is drawn, ahead of new nodes. An unbuilt child counts as hidden only if it would be hidden at any terrain height, because an ancestor's out-of-date heights would otherwise cull it and leave a hole.
- `vectorfs --capture-terrain DIR` writes five 1600 × 900 shots around Jackson Hole once streaming settles. It needs the network.
- `vectorfs --capture-flight DIR` flies the window's start, three miles out on final to runway 19, for 30 seconds offscreen. It cuts the power after 10 seconds, prints the flight readout every two seconds and saves a chase shot every ten. It needs the network.

## Checks

- `vectorfs --smoke` clears and reads back a frame, then renders midday and sunset shots and checks the zenith is blue, the ground is lit and far less blue than the sky, and the sunset horizon is warm. Windows CI runs it on the software DX12 adapter.
- `vectorfs --capture-sky DIR` writes eight fixed 1280×720 shots, from 2 km at midday to 40 km in the stratosphere.

## Overlays

`OverlayPass` layers draw after tone mapping, in display space, onto the sRGB output. The UI (`vfs-ui`) and detached instrument views use it. Register them with `Renderer::add_overlay`.
