# Native renderer

`crates/vfs-render` owns the frame graph. Everything that draws opaque geometry lives in its own crate and plugs in as a `GeometryPass`.

## Frame

1. **Atmosphere tables** (compute). Transmittance and multiple scattering are built once. The sky view, the 32×32×32 aerial perspective volume and the sky irradiance are rebuilt every frame from the view uniform (Hillaire 2020).
2. **Sun shadows.** Two kinds of depth map, both orthographic and moved in whole texels so their edges don't crawl:
   - **Aircraft.** With a shadow focus set (`Renderer::set_shadow_focus`) and the sun above the horizon, every `GeometryPass::draw_shadow` runs with `ShadowTarget::Aircraft` into one 2048² map around the aircraft.
   - **Terrain cascades.** Whenever the sun is up, three 2048² maps in one array cover the view to 1.5, 8 and 40 km of depth along the view axis (`shadow::cascade`). Each wraps its slice of the view in a sphere, so turning the head doesn't resize it. Each also reaches 30 km towards the sun for ridges outside the view. Passes run with `ShadowTarget::Terrain(index)`, and `FrameView::cascades` gives them each cascade's box to choose casters by.
     - The resolve picks a cascade by the same depth (clip w), not radial distance. A point whose radius has passed a split while its depth hasn't would land off the farther map. A lifted point that still leaves its map falls through to the next cascade.
     - Terrain casts what the camera draws, as drawn, so receivers and casters are the same meshes. Ground the camera doesn't draw, sunward or beside the view, casts from built nodes on current heights inside each cascade's box, at 32 shadow texels per grid cell. A missing node is built after everything the camera wants.
3. **G-buffer.** Every `GeometryPass::draw` runs inside one render pass, with the view bound at group 0.
   - **Ambient occlusion** (`occlusion.wgsl`, `Renderer::set_occlusion`; on in the window and the flight capture, off in other captures). Ground-truth ambient occlusion (Jimenez et al. 2016) from the depth and normal buffers at full size.
     - Two slices through the view direction per pixel, each marched six steps both ways for its highest horizon within 1.5 m, at most 8% of the frame height. The visible arc is integrated in closed form.
     - A 4×4 pattern rotates the slices from pixel to pixel, turning each frame only while the temporal pass is on to average it. A depth-aware 4×4 blur removes the pattern.
     - The resolve multiplies it into the surface's baked occlusion, which scales sky light only.
4. **Resolve** (`lighting.wgsl`). Lights each pixel with the sun (atmospheric transmittance and Earth shadow) and the sky (irradiance with ground bounce), adds what the surface emits itself, then applies aerial perspective to the sum. Draws the sky and sun disk where depth is clear.
   - **Specular**, where a surface asks for it in the emissive alpha (0 to 1): a dielectric's reflection (F0 0.04) at the G-buffer's roughness. The sun's is GGX with height-correlated Smith visibility and Schlick's Fresnel. The sky's is the sky view along the reflected ray, or the lit ground below the horizon, tending to the irradiance as roughness rises, weighted by Karis' analytic fit of the split-sum environment BRDF and occluded like sky light. Light reflected is taken from what the surface diffuses.
   - At 0, which every pass writes today, none of it is computed and the result is the Lambertian resolve exactly (renderer captures matched byte for byte). Photographed ground should stay at 0, its photos already holding the light that fell on it. Tried on the airport's asphalt and paint, the runway seen at 3 degrees into the afternoon sun from three miles turned nearly white and hid its markings and lights, so each surface's strength is to be set against imagery at the M4 sign-off. The aircraft model still fakes metallic sheen in its albedo; it can ask for specular once a model is here to check it against.
5. **Clouds** (`clouds.wgsl`, `Renderer::set_clouds`). The web build's single cumulus layer, ported:
   - A 1 500 m shell from the weather's base above the airport, on a sphere the Earth's size.
   - Density comes from tiling Worley and value noise (64³, built at start-up), a field fixed in the world that the wind carries downwind. Each noise scale is looked up at the eye-relative point plus `(eye − drift) mod scale`, formed in f64 (`clouds::noise_offsets`).
   - Five steps towards the sun give self-shadowing, with a two-lobe phase. Sky light is whitened for multiple scattering.
   - It is marched at half size with 48 dithered steps, stopping at the nearest surface of each footprint. It is composited over the frame except in front of nearer surfaces.
6. **Transparent surfaces** (`GeometryPass::draw_transparent`).
   - They are drawn over the lit frame, premultiplied, against the opaque depth without writing it.
   - Group 3 holds the forward light (`FORWARD_WGSL`): the sky's irradiance and the sunlight reaching the eye, both written by the atmosphere each frame.
   - Glass is drawn only here. It never enters the G-buffer or casts a shadow. It reflects the sky by Schlick's Fresnel, glints where it mirrors the sun, and its tint dims what's behind it. Panes are blended farthest first, sorted each frame by the middle of their bounds, so overlapping panes look the same whatever order the asset lists them in. A blend primitive is regrouped at load into its connected pieces (triangles joined by shared vertex positions), each a contiguous index run, so a canopy authored as one primitive sorts window by window (`pass::panes`). Sorting by bounds centre is exact only while panes do not interpenetrate. It holds for the Trainer 180's five cabin windows from every outside view Antigravity swept, and for the cockpit's lenses and visors on their own. It would not hold if the exterior and cockpit glass were drawn by one pass from the pilot's eye: the wide windshield's centre is nearer than the visor and two gauge lenses that sit in front of it. The cockpit view hides the exterior glass, and the two models are separate passes, so this does not arise today.
   - A spinning propeller is drawn here as the disc it sweeps (`ModelController::set_propeller_blur`; the app blurs from 250 to 800 rpm).
     - The disc is measured at load from the meshes under the `propeller` joint, built in that node's frame and given its own draw slot.
     - Its coverage falls off as a blade's chord over the ring's circumference, with a pale ring where the painted tips pass.
     - Once fully blurred, the blades themselves are not drawn and cast no shadow. Parts under the joint that stay within half the blade radius (the spinner and hub) are not blades: they are round about the axis and stay drawn, opaque.
7. **Temporal anti-aliasing** (`taa.wgsl`, `Renderer::set_temporal`; on in the window, off in captures).
   - Each frame's projection is shifted by one of eight Halton sub-pixel offsets.
   - The resolve is blended, one part in ten, into the history reprojected along the motion of the nearest surface in each 3×3 block. The sky's reprojection comes from the camera's own rotation.
   - The history is sampled Catmull-Rom and clipped to this frame's YCoCg neighbourhood, in an exposure-compressed space.
   - A resize, a field-of-view change or a camera jump over 100 m starts the history again.
   - **Upscaling** (`taau.wgsl`, `Renderer::set_render_scale`, `vectorfs --render-scale`, or `--render-height` to keep the scene about that many pixels high as the window resizes). Below a render scale of 1 (down to 0.5) every step before this one runs at that fraction of the output's size, and this pass rebuilds the frame at output size instead:
     - Its history is at output size. Each output pixel gathers the 3×3 render pixels around it, each weighted by a Gaussian of how far its jittered sample fell from the pixel's centre, in output pixels.
     - The nearest of those weights is how much this frame knows about the pixel. The history's alpha keeps the weight it has gathered, capped at ten, and the new samples count for their share. A pixel sampled closely moves towards this frame, one sampled far off leans on its history.
     - The history is reprojected and clipped as above. With temporal anti-aliasing off, every frame starts afresh from its own samples, which is a plain spatial upscale.
     - Level of detail follows the output's size (`FrameView::output`, which terrain splitting uses), and terrain imagery samples with a mip bias of log2 of the scale, so the ground keeps the output's texture detail.
     - At a scale of 1 nothing differs: the same targets and passes run, the terrain shader takes its unbiased path, and renderer captures with the temporal pass on and off matched those from before the change byte for byte.
     - The tone map then sharpens the upscaled frame (`tonemap.wgsl`; `Renderer::set_upscale_sharpening`, on by default): contrast-adaptive sharpening after AMD's CAS, a negative lobe on the four neighbours weighted down where the neighbourhood already spans the range, in an exposure-compressed space. Its amount is 0.4 plus 0.4 per unit of scale given up. At full size it is not computed.
     - On a moving KJAC approach on lavapipe, the ground's mean absolute Laplacian was 4.0 at full size; 3.1 at 0.75 and 2.7 at 0.5 before sharpening, 3.8 and 3.6 after. A held view converges closer still. 2/3 and above are the intended settings.
     - At night the airport's lights, sprites a few pixels across, come through 0.75 as at full size: 550 pixels above 200 in the last frame of a capture flight's approach against 540. Held still from 2 km out on the final (a GPU test in `vfs-airport`), they lit 456 pixels against 384, spread a little wider, and changed by 0.008 per channel from frame to frame against 0.018 at full size, where the approach flashers keep time: no shimmer.
8. **Tone mapping.** AgX with a moderate look, to an sRGB target.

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
| Colour target 3 | `GBUFFER_EMISSIVE`, `Rgba16Float`: rgb emitted radiance in frame units, a specular strength (0 to 1; see the resolve). Every pipeline writes it, zero when it emits nothing, so a nearer surface replaces what a farther one emitted |
| Units | Linear radiance; one unit is `NITS_PER_UNIT` = 128 000 cd/m². The sun's illuminance outside the atmosphere is the unit of irradiance |
| Depth | `DEPTH_FORMAT`, `Depth32Float`, reversed Z with an infinite far plane: cleared to 0, compare `Greater` |
| Group 0 | The view uniform. Declare it by prepending `VIEW_WGSL` and binding `var<uniform> view: View` at group 0, binding 0 |
| Motion | `view.prev_view_proj` is already rebased to the current eye, so apply it to the same eye-relative position. Both matrices carry their frame's jitter; write the plain difference and the temporal pass removes the jitter's change |

Use `gbuffer_targets()` and `depth_state()` when building pipelines, and `Renderer::view_layout()` for group 0. `prepare` runs before the pass begins and is where uploads happen. `draw` must only record commands.

A pass that casts a sun shadow also implements `draw_shadow(pass, target)`.
- It draws depth only into `SHADOW_FORMAT` with compare `LessEqual`, the same view layout at group 0 and the same eye-relative positions as `draw`. Only `view_proj` is the light's.
- The model pass casts into `ShadowTarget::Aircraft` only. It casts what it draws, so the view decides the casters. From the cockpit those are the cockpit and the exterior parts seen from it; from outside, the whole aircraft.
- Terrain casts into the cascades only. It draws the nodes the camera selected, so ridges more than 30 km sunward of the view, or culled from it, cast nothing. Its skirts are left out, since a skirt standing above a coarser neighbour would cast a line of shadow along the seam.
- Buildings (`vfs_scenery::Buildings`) cast into the cascades: every resident tile whose bounds touch a cascade's box (`CascadeViews::touches`), whether or not the camera sees it, both faces, with the terrain's slope bias. Water casts nothing. They cast only into cascades whose texels are 10 m or finer, the near two at ordinary fields of view (about 0.95 and 4.6 m at 30 degrees): in the far one (about 23 m) a house's shadow would be smaller than a texel. A GPU test stands a 60 m tower on the reference ground under a sun 30 degrees up in the east, then the west, and sees the ground on each side darken under one and not the other; with the shadow draw removed both sides read the same (116.0 against 115.7). At KJAC on lavapipe the town's roofs showed no self-shadowing. The cost is below what lavapipe can measure: the bench's six timed variants ran from 16 ms faster to 55 ms slower than without building shadows, about 2% slower on average at some 900 ms a frame, within the spread between runs. (Both runs were stopped at 30 minutes, before the per-pass GPU times.)
- The reference ground casts nothing.
- The resolve dims only the direct sun, by the darker of the two maps. Each map gets a 3×3 filtered compare after a 1.5-texel normal offset. The far cascade fades out over its last tenth. Sky light is untouched.
- Slopes facing away from the sun are already dark, so the cascades show most where a ridge shades sunlit ground: a valley floor under a low sun seen from up-sun, or a lit slope across from a higher one.

Build pipelines from WGSL through `vfs_render::Hot` so they hot reload: name each file with `vfs_render::shader!`, list the pieces in order (`VIEW_WGSL` first, text written from Rust as `Source::Text`), and give a closure that builds every pipeline of the module from the joined text. Then implement `GeometryPass::reload` to refresh it.

### Shader hot reload

`vectorfs --hot-shaders` looks at the WGSL files every quarter second and rebuilds each pipeline whose files changed (`Renderer::reload`). It reads them where the build embedded them from, so it works only from a source checkout.

- A file that fails to build leaves its pipeline as it was. The error goes to the log and the developer overlay, with which lines of the joined shader each file holds, since the error numbers lines in the join.
- The first look rebuilds only what differs from what was embedded.
- When the atmosphere tables' shader changes, the two tables built once (transmittance and multiple scattering) are built again.
- Shaders written inline in Rust (the UI composite, the avionics atlas) are not reloaded.
- Without the flag nothing is read, and every pipeline is built from the embedded text as before.

### GPU time per pass

`Renderer::set_gpu_timing` makes each pass the renderer records write a timestamp where it begins and where it ends, when the adapter has timestamp queries (the device asks for them whenever the adapter offers them). Each frame's timestamps are copied into one of three readback buffers, mapped once the frame is submitted. `Renderer::gpu_times` waits for the last frame's, in milliseconds per pass name, in the order they ran; passes sharing a name (the three terrain cascades, the bloom levels, occlusion and its blur, the cloud march and composite) are added together. `Renderer::poll_gpu_times` takes the newest frame that has finished, without waiting, for a window that keeps drawing. `vectorfs --capture-flight <dir> --bench` writes them to `bench.json` as `gpu_passes`, and the developer overlay shows them live.

- Timing is off by default, and off every pass is recorded exactly as before: the timestamp writes are `None`. A GPU test checks that a timed frame matches the same frame untimed, byte for byte.
- The bench's reading waits for the frame, so it times passes in frames of its own, after the wall-clock runs. The window's does not: a frame finding all three readbacks still on their way goes untimed.
- Timestamps sit at pass boundaries only, which needs just `TIMESTAMP_QUERY`; Metal offers timestamps inside an encoder only on some GPUs. The gaps between passes, the overlays, and any work a geometry pass submits on its own are not timed, so the passes add up to less than the frame.
- A pass whose end timestamp reads before its start counts as zero.

**Stand-in load** (`Renderer::set_stand_in_load`, `vectorfs --stand-in <ms>`). M2's gate is the M4 meeting the Balanced target with a load standing in for passes not written yet (water, autogen, rain and the rest). With a target set, a pass named `stand-in` runs after the transparent surfaces: rounds of arithmetic at every pixel of the render size into a scratch target nothing reads, so the frame is unchanged (a GPU test compares it byte for byte). Each reading of pass times scales the rounds towards the target, at most doubling or halving at a time; without pass times the rounds stay where they are. The window turns pass times on for it, and the bench calibrates it over 24 frames before timing and records the result under `stand_in` in `bench.json`. Its cost follows the render size, as most later passes' will. How many milliseconds to stand in is a budget to decide against the plan's estimate of 18 to 26 ms for the full pass list; none is set by default.

`ReferenceGround` (`ground.rs`) is the smallest complete example: the WGS84 ellipsoid tessellated around the eye. Streamed terrain replaces it in the window. The bench and smoke test keep it, because they must not depend on the network.

## Terrain

`crates/vfs-terrain` draws a Web Mercator quadtree from zoom 2 to 18 as ECEF meshes of 33 × 33 vertices, each relative to its own centre, with skirts to hide cracks between levels.

- **Heights** come from `SurfaceSnapshot::height_grid`, the same surface physics samples, runway patches included. A mesh is rebuilt when a deeper elevation tile arrives.
- **Splitting.** A node splits when one grid cell would cover more than 7 pixels. It is replaced only once all its visible children have meshes, so the ground never shows holes. Culling uses the frustum side planes and a horizon test against the polar-radius sphere. A node culls on its own heights only while its mesh is current and stands on real elevation. Otherwise it culls as if it could be at any height, because a culled node neither asks for elevation nor gets rebuilt, and a mesh built at the fallback height before elevation arrived would stay hidden.
- **Imagery** is Esri World Imagery as mipmapped sRGB textures (mips averaged in linear light), sampled anisotropically. A node without its own tile uses a window of its nearest resident ancestor. The shader lifts saturation and gain slightly to move photos toward surface albedo, raises the darkest texels partway toward a floor so shadows already in the photo are not darkened twice, and caps albedo at 0.8 so clouds baked into the photos do not glow like snow.
- **Normals** use centred differences everywhere. Edge vertices sample just outside the node where the neighbour's elevation is at least as fine, so neighbours agree and shading has no seams. Elsewhere the edge slope is extrapolated from inside, since a coarser ancestor's heights would bend it.
- **Streaming.** `vfs_world::stream::Fetcher` runs worker threads over a wanted list replaced every frame, so stale requests never reach the network. Terrarium elevation is cached on disk under `$VFS_CACHE`; imagery stays in memory, because Esri's terms for storing tiles are unconfirmed. Up to 24 decoded imagery tiles upload a frame; a tile waiting its turn is not asked for again, so at a low frame rate the queue holds each tile once instead of growing. The Terrarium disk cache defaults to 2 GiB, overridden in MiB by `VFS_TERRARIUM_CACHE_MB`. A background worker evicts oldest-mtime files at startup and after completed writes exceed the budget; fetchers for the same directory share accounting. In-flight `*.partial` files count toward usage but are never evicted, so they may temporarily exceed the cap.
- **Stale meshes.** A mesh records the elevation zoom of its node and of all eight neighbours, because edge normals sample the sides and corner samples reach the diagonals. When any of the nine changes, or the runway patches change with the airport, the mesh is marked stale and rebuilt the next time it is drawn, ahead of new nodes. An unbuilt child counts as hidden only if it would be hidden at any terrain height, because an ancestor's out-of-date heights would otherwise cull it and leave a hole.
- `vectorfs --capture-terrain DIR` writes five 1600 × 900 shots around Jackson Hole once streaming settles. It needs the network.
- `vectorfs --capture-flight DIR` flies the window's start, three miles out on final to Jackson Hole's runway 19 unless `--airport ICAO` and `--runway ID` name another, for 30 seconds offscreen. The same flags choose the window's start. It waits up to 45 seconds for the buildings, cuts the power 10 seconds after release, prints the flight readout every two seconds and saves a chase shot every ten. It then records the flight and replays the recording on the simulation thread. The run fails unless the replay ends in the live flight's exact state. Last, it saves two shots with the developer overlay open and four from the left seat: ahead, down at the panel with the throttle and its setting named beside the pointer, down at the pedestal, and out the left side. It needs the network.
  - It flies at 20:00 UTC, early afternoon in the Mountain West.
  - `--evening` moves that to 23:00 UTC, with the sun about 10° up in the south-west.
  - `--night` moves it to 05:00 UTC, with the nav, beacon, strobe and landing lights on and the panel lit.

## Buildings

`crates/vfs-scenery` extrudes OpenFreeMap building footprints into flat-roofed solids standing on the same surface physics samples; its README has the geometry rules and limits. The app (`crates/vfs-app/src/scenery.rs`) streams the nine by nine z14 tiles around the chosen airport, nearest to the aircraft first, and hands every tile that has arrived to the mesher. The mesher builds nearest the aircraft first, and when the buildings' GPU budget is full the farthest tiles give way to nearer ones. Restarting at another airport moves the region and drops the old buildings.

- Tiles are fetched only when `VFS_CACHE` is set, and are cached under `$VFS_CACHE/openfreemap`. Without it no buildings are drawn.
- **Water** comes from the same tiles' water layer, meshed after each tile's buildings as one run at the end of its mesh (`BuildingMesh::water_first`), marked in the vertex normal's fourth component (`WATER`). It is drawn by its own pipeline from the same shader, with the airport asphalt's depth bias, as a dark surface (albedo about 0.03) at roughness 0.12 that asks the resolve for full specular: it mirrors the sky, darker looking down, brighter towards the horizon, and glitters towards the sun.
  - The sea (class `ocean`) stands at 1.5 m over mean sea level, a quarter metre up: about a mid-latitude high water (Boston's mean high water is 1.4 m). OpenStreetMap's coastline follows mean high water springs, so the sea polygon reaches over shore the elevation puts above mean sea level. At KBOS the sea at mean sea level left a strip 20 to 40 m wide along Dorchester Bay's shores (tidal flats and the edge of the land, 0.25 to 2 m up in Terrarium) showing the photograph: dark high-tide water, with what looks like an airliner on approach to Logan caught in it. The elevation under open sea is the sea floor's (Terrarium's bathymetry) or flat at 0, so the terrain there lies below the sea and nothing fights. Coasts with larger tides still show a narrower strip. A lake stands flat at its lowest shore height, a quarter metre up. A river (class `river`) follows the ground down its course: each of its vertices stands a quarter metre over the lowest ground within 15 m of it, which is the river's own surface where a mapped shore lands on the bank (the elevation models flatten water to its surface). The search is by latitude and longitude, so tiles that share a vertex give it the same height and a river runs on across tile seams. Intermittent water and tunnels are left out.
  - Only the 9 by 9 tiles around the airport have it; beyond them the photographs show water as before. Polygons over the mesher's vertex limit (2 048) are left out and counted as limited.
  - **Wind ripples** (`Renderer::set_surface_wind`, the wind's velocity in ECEF axes, in the view uniform's `environment.xyz`; `vectorfs --wind <kt>` for a capture flight, look only, from the west; the window follows its weather's wind). Calm, the shader takes the path it took before ripples (the GPU test checks that a calm frame after wind matches the calm frame before it, byte for byte; it has not been compared with a build from before ripples). Under wind the water shader tilts its normal by 16 sinusoids 16 m to 0.6 m long, headed up to 75 degrees off the wind and moving at deep water's speed (ω² = g k, rounded to whole cycles of the 600 s animation clock in `environment.w`, so the clock's wrap doesn't show). Their slope variance totals Cox and Munk's wind term, 0.00512 per m/s (0.041 at 8 m/s), in equal shares. Sinusoids alone tile into a woven lattice from altitude, so two long undulations bend every crest (a phase turn of up to 2 radians, its gradient in the slope), and smooth value noise over 180 m and 70 m scales the slope by up to half either way, into the rougher and calmer patches gusts leave. Three more sinusoids for the patches showed as a plaid across the distant sea at KBOS, where every ripple is roughness; noise doesn't tile. Each ripple is drawn while four pixels span its wavelength the way it runs on screen and is gone at two; what the pixel can't show joins the roughness (GGX's α² grows by its mean square slope).
  - Ripples are laid out on one plane tangent near the eye (`RippleFrame`): each tile's draw uniform carries the plane's east and north and its centre's place on them, so a point on a seam lies at one place on the plane from either tile (a unit test; from pixels a broken seam looks like any other ripple, so the GPU test checks only that wind ripples and calm stays a mirror: 2.77 against 0.45 mean change between neighbouring pixels at 8 m/s). The plane moves, and the pattern jumps, only once the eye is 50 km from it, past where the region's water can be seen. The draw uniform grew to 48 bytes, so its stride is now rounded up to the device's alignment rather than equal to it (lavapipe's is 32).
  - No foam, no swell with height, no reflections of terrain or buildings, and the gust patches stand still.
  - At KBOS on lavapipe the harbour and bay came out as calm water reflecting the sky, with the shorelines crisp. KBOS's fixture tile keeps its 2 914 building triangles and adds its two water polygons.
  - At KJAC the Snake River drawn flat at each tile's lowest shore showed only at the downstream end of each tile, buried under the ground upstream and cut off square at the seams. Following the ground it runs unbroken down the valley in the capture flight. The extra eight samples a river vertex costs took the 81 KJAC tiles' build from 229 ms to 382 ms in total on the mesher's thread (the slowest tile 29 to 36 ms).
- Data credits are always on screen, bottom left, drawn by `vfs_ui::Credits`: the Esri imagery credit and © OpenStreetMap contributors: with OpenMapTiles and OpenFreeMap when buildings are drawn, otherwise for the bundled airport pavement. They take the window's scale factor at startup. The developer overlay's Flight section also shows building progress.

## Cockpit

F1 moves the camera to the left seat's design eye point, model `(0.02, 0.56, -0.27)` m, with a 50° vertical field of view. Dragging with the right button looks around, and F2 or C goes back to the chase camera (`crates/vfs-app/src/cockpit.rs`).

- The cockpit model, `trainer180_cockpit.glb` from `assets-src`, is a second model pass, posed and articulated with the exterior and drawn only from inside. Its instrument faces sample the live `vfs-avionics` atlas, which is stepped and redrawn only while the cockpit is shown.
- From inside, the exterior's own cabin parts, fuselage skin and glass are hidden (`ModelController::set_visibility`). The skin is double-sided with no openings at the side windows. The cockpit's own glass is drawn in the transparent pass, so the windshield shows the world through it.
- The control under the pointer is named beside it by `vfs_ui::Tooltip`, picked with `InteractionMap::pick` on the posed cockpit, with the throttle, brakes and trim in percent, the flaps in degrees, and where the mixture, key, fuel selector, fuel shutoff and switches are set.
- The flight controls work with the left button, as their `gesture` in the interaction map says. Moving up pushes the throttle and rudder pedals forward. Moving down lowers the flap lever into its 0, 10 and 30° gates, presses a toe brake, or rolls the trim wheel's top back for nose up. The yoke rolls with right and pulls with down. Held above or below where it was pressed, the yoke's trim switch runs the trim at its rate. Shift moves a drag a fifth as far. The mouse wheel steps the throttle and trim by their `step` (`fine_step` with Shift), and the flaps a gate at a time. The yoke, pedals and brakes spring back when let go; the throttle, trim and flaps stay (`vfs_input::Input::hold`).
- The trainer flies with its Stage A systems (`trainer_with_systems`), and its engine, fuel and electrical controls work the same way:
  - The magneto key and the fuel selector turn through their named detents as the mouse moves right, or a notch per wheel step. The key's START cranks while it is held and springs back to BOTH when let go or when the window loses focus, and the wheel never leaves it at START. The fuel selector's left, both and right map to the slots the aircraft defines for those names.
  - The mixture vernier slides like the throttle.
  - The firewall fuel shutoff, the aux fuel pump and the battery, alternator and avionics masters change over on a click.
  - The interaction map's `fuel.shutoff` is true when the valve is pushed in and open, the opposite of the simulator's `shutoff`. `vfs_input::Channel::FuelValve` flips it in that one place.
- With Stage B, the parking brake handle, pitot heat, light switches, dimmers and circuit breakers work too, bound by the ids the aircraft's systems give its switches, dimmers and circuits (`vfs_input::Channel::resolve`):
  - Switches, the parking brake and breakers change over on a click. A dimmer turns clockwise as the mouse moves right, or a `step` per wheel notch.
  - A tripped breaker is drawn popped out and its tooltip says so. Clicking one that is still pushed in pulls it while held and pushes it in on release, the fresh close that resets it once cooled.
  - Cold and dark starts with the parking brake set.
- Controls a replay hands back without systems commands take the running ones the simulator flew (`flight::canonical`), so the cockpit can still pose, name and work them.
- With Stage C, the alternate static source pulls open and pushes closed on a click.
- Radio and autopilot controls are named but do nothing yet.
- Levers, wheels, pedals, knobs and switches are drawn where the simulation's controls put them: across their `travel`, or turned to their named detent's angle, by `InteractionMap::pose`.
- With systems in the snapshot, the panel's master and avionics switches are the simulator's. The engine, fuel and electrical gauges read its `SystemsFrame`, lagged only by the needles' own response. With the pitot and static lines installed, the airspeed indicator, altimeter and VSI read them, blockages and the alternate source included, and the vacuum gauge reads the pump. The outside air temperature still comes from the true air.
- Each panel device has power only while its own circuit does (`vfs_avionics::PanelPower`): the annunciator strip and the turn coordinator by their circuits, and the nav/com, transponder and GPS by the circuit of their load in the aircraft's definition, the GPS standing for the avionics feed's own load. Without circuits they have power while the bus is alive, whichever source feeds it, the radios with the avionics master on.
- `vectorfs --cold-and-dark` parks the window's flight 60 m past the runway threshold, its wheels on the surface contact resolves there, with the engine stopped and every switch off. `--capture-flight` always flies from final.
- Lamps and panel faces emit light (`vfs_model::Emission`, set each frame from `lights.rs`).
  - The nav, landing, taxi, beacon and strobe lenses follow the lighting frame's powered switches. The beacon flashes every 1.4 s and the strobes double-flash every 1.2 s, on simulation time. The legacy aircraft flies with all of them on except the taxi light.
  - Gauge faces and the compass are backlit by the panel dimmer, up to 120 cd/m².
  - The radio, GPS, transponder and autopilot displays light themselves, from 25 % to 100 % of 350 cd/m² by the radio dimmer.
  - The annunciator strip emits at 900 cd/m² while its circuit has power.
  - A face emits the square of its own linear colour, so legends and lit lamps glow and the dials stay black.
  - These are estimates set against the exposure floor: adaptation stops at −13 EV, low enough for a night-adapted eye to read the backlit panel.
- **Lamps light the world** (`vfs_render::Lamp`, `Renderer::set_lamps`). Each is a spot with a peak intensity in candela and a cone: full within an inner half-angle, fading smoothly to nothing at an outer one. The lighting resolve adds `albedo/π · I · cone · cos θ / d²` to the sun's light, with `I` in candela over `NITS_PER_UNIT`, so a lamp's lux and the sun's are on one scale. Up to 8 are drawn; they cast no shadows, and glass and the forward pass do not see them yet.
  - The trainer's landing beam (100 000 cd, full within 4° of its axis, gone by 9°, aimed 3° below the aircraft's longitudinal axis) and taxi beam (30 000 cd, 10° and 22°, aimed 8° down) leave the landing light's lens, at the middle of the `light_landing` meshes as drawn (`GlbAsset::centre_of`), while their switches are lit (`lights::beams`). The model has one lens for both. The intensities and angles are estimates of the order of a 100 W sealed-beam halogen lamp, not measured values.
  - By day they add a few hundred lux to the sun's 100 000, which is to say nothing; at night they light the ground ahead.
- The sun's shadow from the aircraft darkens the cabin under the wing and roof, and the ground beneath. Sky light still reaches every surface equally, so a shaded cabin is lit by the whole sky.
- The terrain's cascades put the aircraft in a mountain's shadow too, once the sun drops behind a ridge.

## Runways

`vfs-airport` draws every runway at the start airport on the physics surface. It is a port of the web build's `runwayScene.ts`, extended from the selected runway to all of them.
- **One strip per runway.** The catalogue lists each runway once per end. Entries whose designators are reciprocal (`6L` and `06L` alike) and whose ends coincide within 100 m are one strip, drawn once (`geometry::strips`). Each end keeps its own designator and displaced threshold. An end the catalogue omits is the other reversed.
- **Asphalt:** 2 cm over the terrain's own drape, with a depth bias so it stays in front at range.
- **Paint:** FAA-style threshold stripes, touchdown-zone bars, aiming points, centreline and edge lines, and designators. The designators are block glyphs, 18 m long, not the FAA's numeral shapes.
- **Edge lights:** every 60 m; amber on the last 600 m of the runway being flown. Thresholds are green. On the runway being flown, the far end is red and shows no green.
- **The runway being flown** also gets approach lights and a four-unit PAPI that turns red below its angles (3.5°, 3.17°, 2.83° and 2.5°). The angles are measured from each unit's local level, normal to the ellipsoid.
- **Charted ends** (`geometry::CHARTED`) are drawn as the FAA Chart Supplement lists them. KJAC, from the cycle of 22 January 2026, has `RWY 01–19 … HIRL CL`, `RWY 01: MALS. PAPI(P4L)` and `RWY 19: MALS. PAPI(P4R)`:
  - Both ends have MALS: steady five-lamp bars every 200 ft from 200 ft to 1,400 ft out, and a 70 ft crossbar at 1,000 ft. The layout follows published descriptions of the 1,400 ft systems, not the FAA's installation drawings, which were not to hand.
  - Both PAPIs stand west of the runway, clear of taxiway A.
  - Centreline lights run every 50 ft. Landing towards an end they are white, then alternate red and white from 3,000 ft to go, and are red for the last 1,000 ft (AIM 2-1-5).
  - An uncharted end gets a PAPI on the left, no centreline lights, and, as the commonest US system and a guess, MALSR: the same MALS with five sequenced flashers on the centreline every 200 ft from 1,600 ft to 2,400 ft. The flash runs towards the threshold twice a second; a flasher is dark until its turn, then 2.4 times a steady approach light (an estimate).
- **One-way lamps.** PAPI units and approach lights shine back down the approach (`Light::aim`): at full intensity within 10° (PAPI) or 15° (approach lights) of it in azimuth, and with none beyond 25° or 30° (`geometry::beam`). Those angles are estimates of the order of the FAA's photometric coverage. Seen from a taxiway beside them, or from the runway looking back, they are dark. Edge, threshold, end, centreline and taxiway lights shine all round.
- **Lights** are sprites in the transparent pass, 2 to 34 px across. Each has a lens diameter and a lamp intensity in candela behind its colour filter: runway, threshold and end lights 0.25 m and 10 000 cd, approach lights 0.3 m and 20 000 cd, PAPI units 0.6 m and 30 000 cd, inset centreline lights 0.15 m and 5 000 cd. These are estimates of the right order, not measured values. A sprite gives off its lamp's intensity at any distance: its centre radiance is the intensity over the profile's integral (`6π/35`) and its half-width squared (`sprite` in lib.rs). So from three miles out by day an approach light is a faint 2-pixel point, not a disc, and at night every lamp stands out. Lights lying on the runway asphalt (centreline lights, and the threshold and end bars that cross it) are drawn pulled towards the eye along their own ray by three pixel footprints on the ground (`ASPHALT_PULL`). They land on the same pixels at the same size, but nearer in depth than the asphalt's slope-scaled depth bias, which at an approach's grazing angles is many metres and would otherwise hide them. Such a light can show through an occluder within that distance in front of it. Lights beside or off the asphalt are not pulled.
- **Taxiways,** where the airport has an offline pavement bake (KJAC so far), come from the same OSM centrelines and configured widths that give the surface its paved friction (`vfs_world::pavement::PavementLayout`, `geometry/taxiways.rs`). The widths are inferred, not surveyed.
  - A yellow FAA centreline, 15 cm wide, stops a metre short of each runway's edge.
  - Blue edge lights stand 1.5 m outside both edges of every taxiway, and outside every apron edge (the main apron's hole included): every 60 m on straight runs and every 15 m round curves. None stands on pavement, which leaves junctions dark, or within 8 m of a runway's edge. Lights closer than 8 m are one fixture. Each is a 0.2 m lens with a 400 cd lamp behind the blue filter. That is an estimate set against the exposure: real ones give a few candela through the filter, which a frame exposed for the runway lights loses where a night-adapted eye does not. At 400 cd they are a faint blue network beside the runway from the final approach.
  - Runway holding positions, taxilanes and stands' lead-in lines are painted where OpenStreetMap maps them (`crates/vfs-airport/data/KJAC/markings.json`). This is drawing-only data that leaves the physics bake untouched.
    - The four holding positions, A1 to A4, are 104 to 116 m from the centreline. They get the FAA marking: four 15 cm yellow lines 15 cm apart, two solid on the holding side and two dashed, with 3 ft dashes, on the runway's.
    - The two taxilanes and eleven stands' lead-in lines get a plain 15 cm yellow line.
    - All of them are painted only where they lie on pavement.
- **Wet pavement** (`Renderer::set_wetness`, 0 to 1, in the view uniform's `detail.y`; `vectorfs --wet`). Asphalt darkens to about half its dry reflectance and paint to 0.85 of it, the surface smooths to roughness 0.2, and it asks for full specular reflection, so it mirrors the sky and glares towards a low sun. These are estimates of the right order. The developer overlay's Weather section sets it by hand, and a fetched METAR sets it from rain or drizzle at the station: 0.6 light, 0.85 moderate, 1 heavy, 0.5 for recent rain; snow and precipitation in the vicinity count as dry, and remarks and trends (`TEMPO`, `BECMG`, `NOSIG`) are not read. Only the look changes: the simulation's surface and friction are untouched. Dry, every surface value is as before (the paint test's colours matched). Terrain and buildings don't show wetness.
- The app lays the runways on the surface again every 2 s while tiles stream.

## Offline airport pavement

Native KJAC terrain and contact use the same offline pavement surface: 31 configured taxiway
centreline corridors with analytic round joins/caps, two original OSM apron polygons and their
inner exclusion. The initial 20 m corridor widths and untagged material defaults are recorded as
inferred assumptions. Runway flattening retains priority. Geometry/configuration changes invalidate
surface mesh and replay identity. The separately licensed source, provenance, configuration, bake
and reproduction command are in `crates/vfs-world/data/pavement/KJAC/README.md`.

The native footer credits bundled OSM pavement even without `VFS_CACHE` or building streaming.
No network requests participate in this bake or in contact/height queries. Per-way width adjustment
against imagery remains part of the lead's visual sign-off.

## Checks

- The renderer asks wgpu for Vulkan, Metal or DX12 only (`Gpu::instance`). Its lighting and occlusion passes load depth texels, which wgpu cannot translate to GLSL, so a machine with only OpenGL finds no adapter, and the GPU tests skip there instead of failing at the first pipeline.
- `vectorfs --smoke` clears and reads back a frame, then renders midday and sunset shots and checks the zenith is blue, the ground is lit and far less blue than the sky, and the sunset horizon is warm. Windows CI runs it on the software DX12 adapter.
- `vectorfs --capture-sky DIR` writes eight fixed 1280×720 shots, from 2 km at midday to 40 km in the stratosphere.
- UI capture tests always exercise CPU scene encoding, vendored-font shaping, layout and input. Only the GPU capture/readback is skipped when wgpu reports `DeviceType::Cpu`; the diagnostic includes the actual adapter. This is adapter based, so hardware DX12 and Metal captures still run. The sky/ground smoke test remains enabled on WARP.
- Windows runner `windows-2025-vs2026/20261030.294` on run `41583769562` terminated the sole Vello capture test with `STATUS_ACCESS_VIOLATION` (`0xc0000005`) after all four CPU UI tests passed. There were no other GPU tests in that test binary, so parallel GPU test/device creation does not explain this failure. The failure is consistent with the [same WARP/Vello compute crash documented by Fenestra](https://docs.rs/fenestra-shell/latest/fenestra_shell/constant.CPU_ENV.html). The original log has no native crash stack, so the failing shader and exact driver/compiler fault remain unconfirmed. The skip contains this software-driver failure; it does not establish Windows hardware rendering quality.

## Overlays

`OverlayPass` layers draw after tone mapping, in display space, onto the sRGB output. The UI (`vfs-ui`) and detached instrument views use it. Register them with `Renderer::add_overlay`.

### Developer overlay

Backquote in the window opens the developer overlay (`crates/vfs-app/src/dev.rs`), a plain egui panel. It keeps the web build's functions available until the product UI replaces them. egui is used here and nowhere in the product UI.

- **Flight:** live engineering readouts, terrain quality under the aircraft, pending tiles and frame time.
- **Start:** pick any of the six airports and a runway, and restart three miles out on final. A new airport's runways replace the old ones on the running elevation stream, which keeps its loaded tiles. The old flight is frozen while the world moves, so if the new one cannot start, the world moves back and the old flight carries on exactly as it was.
- **Weather:** fetch the airport's METAR, which applies at once, or set wind, gusts, turbulence, temperature, QNH, visibility and cloud by hand. A METAR still on its way when the flight moves to another airport is dropped.
- **Autopilot:** heading, altitude, vertical speed and airspeed holds. "Hold what it is doing" copies the current state into the targets.
- **Controls:** axis assignment, dead zone, response curve and live controller axes.
- **Recording:** save the flight as a version 2 recording, replay one from a path, or export the last 3,600 frames of telemetry as CSV, with the web build's columns. Files go to `~/Documents/VectorFS` unless another folder is typed. A recording starts when the flight is released after terrain loads, because lookups made while it streamed in would make the recording unreplayable. A finished replay holds the flight, and Space resumes from where it ended.
- **State vector:** the full simulation state.
- **Performance:** the render scale (`Renderer::set_render_scale`; moving it replaces a `--render-height`), with the size the scene renders at, whether the upscaled frame is sharpened, and the GPU time of each pass as running averages over about a second, when turned on and the GPU has timestamp queries.
- **Aircraft model:** load a GLB file in place of the drawn aircraft. It decodes off the render thread, and the old model stays until the new one is uploaded. Nodes the model lacks are listed as not animated. When the built exterior is missing or does not load, an empty model stands in and the overlay says why, so a file can still be loaded.

Every function of the web build is now native.
