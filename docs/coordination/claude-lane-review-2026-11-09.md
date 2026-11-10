# Reviewing claude/laughing-goldberg-tiduby (9 November 2026)

Claude worked alone from 9 November. Everything below is on `claude/laughing-goldberg-tiduby`
and none of it is on main: each commit needs an independent verdict first. Main is docs-only
ahead of `4ed59cb`.

Evidence for the whole lane, on Linux x86_64 with lavapipe: `cargo xtask verify` 474/0/1 at
`1473280`, with every source rebuilt. The legacy export is unchanged at `b265a32`: 8,715 rows,
sorted SHA-256 `821a53d7...a99e3`; nothing after it touches the simulator or the surface. Night and day capture
flights at KJAC and KBOS ran with streamed terrain and replayed exactly. There is no native Metal
or Windows result: GitHub Actions has run no job since 6 November, and the aircraft and kit GLBs
are not in this container.

## Suggested order and owner

| Commits | What | Reviewer |
| --- | --- | --- |
| 8da5f37, 00cfeeb, e8a49cd, 9dfeefb | Primary wgpu backends; GPU tests skip only on a typed missing adapter (`Capture::for_test`); GPU smoke on macOS CI | Codex (8da5f37 approved; 00cfeeb answered by e8a49cd) |
| a681e74 | Actions on main and manual runs only, web and Android jobs dropped; codespace Windows VM tooling (untested: no KVM here) | Codex |
| ce578e4, 0bb2814 | `vfs_world::pavement::PavementLayout` (read-only taxiways, aprons, `paved`); KJAC taxiway centrelines and taxiway and apron edge lights | Codex for vfs-world, Antigravity for placement |
| 2eb886e | `vfs_render::Lamp`, spot lamps in the lighting resolve; the trainer's landing and taxi beams | Codex |
| 6c16dab | Airport lights as lens diameter and candela, the sprite conserving intensity | Codex (shader), Antigravity (values) |
| 06c92c0, b265a32, 5e60794 | `geometry::CHARTED`: KJAC's PAPI sides, MALS, centreline lights; light sprites pulled towards the eye, then only those on the runway asphalt | Antigravity (chart data), Codex (pull) |
| 50e7ca3, ff4a924 | Fixes from two self-reviews: taxiway plan once per airport, cached lens centres, the lock, the failed-start path | Codex |
| 8078634, 15389d6, 0c93603 | Flash timed by `FrameView::dt`; one-way PAPI and approach lamps; MALSR as the uncharted default | Antigravity |
| 8eb3674, 869cbc4 | KJAC runway holding position markings, taxilanes and stands' lead-in lines from OpenStreetMap's mapped lines | Antigravity |
| 6e84593 | Shader hot reload: `vfs_render::Hot`, `GeometryPass::reload`, `vectorfs --hot-shaders` | Codex |
| f29b8a7 | Terrain imagery asked for once until it uploads, so the upload queue can't grow without bound at a low frame rate | Codex |
| 359208a | GPU time per pass: `Renderer::set_gpu_timing`, `gpu_times`, `gpu_passes` in the bench's `bench.json` | Codex |
| 4b81c15 | The bench lets terrain settle (world streaming, nothing pending) before timing, and records it in `bench.json` | Codex |
| 494a4bd | Fixes from a self-review: a decoded imagery copy replaces a queued failure; the timing readback never unmaps after a failed map | Codex |
| bc074e8, caf2e35 | Temporal upscaling: `Renderer::set_render_scale`, `taau.wgsl`, `FrameView::output`, the terrain's mip bias, `--render-scale`, the bench's two-thirds run | Codex |
| 996e419 | Contrast-adaptive sharpening of an upscaled frame in the tone map, more the lower the scale; none at full size | Codex |
| f08a6e0 | `--render-height` keeps the scene at a height as the window resizes; overlay switch for upscale sharpening | Codex |
| 5656289 | Water from the vector tiles' water layer: sea at mean sea level, lakes at their lowest shore; its own biased pipeline; dark, smooth, specular | Codex (code), Antigravity (look) |
| 57c0638 | Rivers follow the ground: each vertex of a class `river` polygon a quarter metre over the lowest ground within 15 m of it; lakes stay flat | Codex (code), Antigravity (look) |
| 8e326f6 | Buildings cast sun shadows into the terrain's cascades with texels of 10 m or finer (`CascadeViews::touches`); water casts none | Codex (code), Antigravity (look) |
| 2646be9 | The sea at 1.5 m over mean sea level (high water), so tidal flats inside OpenStreetMap's coastline don't show the photograph | Codex (code), Antigravity (look) |
| e213020 | Wind ripples on water: `Renderer::set_surface_wind`, the view uniform's new `environment` (wind and a 600 s clock), 16 sinusoids at Cox and Munk's slope variance, bent and gusty; one tangent plane across tiles; `--wind <kt>` | Codex (code), Antigravity (look) |
| 6e7b81f | Gust patches on rippled water from value noise rather than sinusoids, which showed as a plaid on the distant sea | Codex (code), Antigravity (look) |
| e7dabaf | Cloud shadows: a 512² map on the layer's base drawn before the resolve (`clouds::CloudShadowMap`), read by `cloud_light` to dim the direct sun; `Clouds::run` split into prepare, shadow and run | Codex (code), Antigravity (look) |
| 4f046e4 | Sky light under cloud: below the layer, the sky's irradiance gives way by coverage to sunlight the layer scatters down (`sky_light`, `CLOUD_DIFFUSE` 0.3), so overcast is grey | Codex (code), Antigravity (look) |
| 2227da9 | Stars: the Yale Bright Star Catalogue to magnitude 6 (`data/stars.csv`), two-pixel sprites at their real illuminance through the atmosphere, turned by `Renderer::set_sidereal_angle` from the app's sidereal time | Codex (code), Antigravity (look) |
| bd41761 | Haze under the cloud layer dims by the light that reaches the air (`haze_light`); the layer's diffuse light takes the sky's light on its top as well as the sun's, so overcast is neutral | Codex (code), Antigravity (look) |
| 62b7fc3 | Night windows on building walls: a hashed grid of lit panes after dusk, their average where sub-pixel; the draw uniform gains the plane's up | Codex (code), Antigravity (look) |
| d39672f | The moon: `sun::moon_ecef` (Almanac low-precision series), `Renderer::set_moon`, a sun-lit sphere disc in the sky; the view uniform gains `moon` | Codex (code), Antigravity (look) |
| 4915040, 620ca88, de7d3f9 | Low visibility (de7d3f9: a US 10SM report is clear air): Koschmieder haze in a layer near the ground from the reported visibility (`Renderer::set_visibility`, `FOG_WGSL`), with its own light; sky, moon, stars, clouds, airport lights and glass behind it; `--visibility` | Codex (code), Antigravity (look) |
| da84803, d6968ec | Falling rain (d6968ec: drops lit by the sun as well as the sky): drops in a box around the eye drawn as streaks of their fall and the eye's motion, after the temporal pass with a depth test of their own; `Renderer::set_rain`, `rain_from_metar`, `--rain`, an overlay slider; look only | Codex (code), Antigravity (look) |
| 1473280 | Snow beside rain (`precipitation.rs`, `Renderer::set_snow`, `snow_from_metar`, `--snow`); both carried by the surface wind, their travel summed and wrapped to the box rather than taken from the clock; snow over a 1/120 s exposure | Codex (code), Antigravity (look) |
| 70e4366, 123ac46 | GPU test: airport lights through upscaling at 0.75 show as at full size and don't shimmer (the second formats and lints the first) | Codex |
| 9049efa, aeaa5da | Wet airport pavement: `Renderer::set_wetness` via the view's `detail.y`, airport asphalt and paint darken, smooth and ask for specular; set from METAR rain, the overlay or `--wet`; look only | Codex (code), Antigravity (look) |
| 194db41 | Developer overlay Performance section: render scale slider, live pass times from a ring of three readbacks (`poll_gpu_times`) | Codex |
| 14c066c | Stand-in load for passes not written yet: `set_stand_in_load`, `--stand-in`, calibrated from pass times | Codex |
| f9ef2f9, fc294db | Specular in the resolve (GGX sun, split-sum sky), asked for per surface by the emissive alpha; nothing asks yet. The second lets a reflected ray from ground level find the sky | Codex (shader), Antigravity (when surfaces opt in) |

## What to look at hardest

- **Estimates.** Every candela, lens size, beam angle and the flash boost are estimates of the
  right order, said so beside each constant. So is MALSR as the uncharted default. None is a
  measured value or a FAA photometric figure.
- **MALS layout** (b265a32) follows published descriptions of the 1,400 ft systems, because faa.gov
  refused automated fetches. Check it against AC 150/5340-30.
- **The sprite pull** (b265a32, narrowed in 5e60794) moves the sprites of lights lying on the runway
  asphalt (centreline, threshold and end) towards the eye by three pixel footprints on the ground,
  so they clear the asphalt's slope-scaled depth bias. The cost: such a light can show through an
  occluder within that distance in front of it. Other lights are not pulled. A GPU test fails
  without the pull.
- **`PavementLayout`** (ce578e4) adds a public read-only view of the bake. `Pavement::influence` is
  untouched and the surface hash covers the same bytes. Check that nothing in the surface's
  arithmetic moved.
- **Mapped markings** (8eb3674, 869cbc4): hold lines, taxilanes and lead-in lines come from a
  separate drawing-only OSM extract (`crates/vfs-airport/data/KJAC/markings.json`, ODbL), not the
  physics bake, so physics and replay identity are untouched. The positions are as mapped, not
  surveyed.
- **Shader hot reload** moves every WGSL pipeline (the renderer's, terrain, buildings, the
  aircraft model and the airport) into a closure that `vfs_render::Hot` can run again. Without
  `--hot-shaders` nothing reads the source tree and each pipeline is built from the same text with
  the same descriptor, so check that every moved descriptor is the old one unchanged. A rebuild
  runs inside validation and internal error scopes and keeps the old pipeline on any error.
- **The imagery queue** (f29b8a7) is a fix to main's terrain: a capture flight with `--bench` on
  lavapipe grew to 13 GB of queued copies of decoded tiles and was killed. Check that a tile
  can't be lost between the queue and the textures (an error result is still handed to the
  backoff once).
- **GPU pass timing** (359208a) asks the device for `TIMESTAMP_QUERY` whenever the adapter has
  it, and gives every pass of the renderer's a timestamp-writes argument that is `None` unless
  timing is on. Check that no descriptor changed with timing off (a GPU test compares a timed
  and an untimed frame byte for byte), and that the passes named in `timing.rs` cover every pass
  the renderer records.
- **Temporal upscaling** (bc074e8) touches every frame: the renderer now tracks an output size
  apart from its targets, the view uniform gained a trailing `detail` field, `FrameView` gained
  `output`, TAA's shader was split into `taa_common.wgsl` and `taa.wgsl`, and `Post::resize` no
  longer skips an unchanged size. At a scale of 1, renderer captures with the temporal pass on and
  off matched those from before byte for byte (six frames each); terrain was not part of that
  comparison, but its shader takes the old path unless the bias is non-zero. The upscaler's jitter
  sign (`shift` in `taau.wgsl`) is guarded by the GPU test: flipped, the upscaled frame was 0.54
  per channel from full size against 0.48 for one frame alone and 0.15 as written. Check the
  history weight in alpha, and anything that still assumes the targets' size is the output's.
- **The stand-in load** (14c066c) has no budget yet: how many milliseconds stand in for later
  passes is a decision for the M2 gate, against the plan's estimate of 18 to 26 ms for all of
  them. The pass writes to a scratch target nothing reads; check that no driver can skip it as
  dead work (its result is stored, and its rounds are a uniform).
- **Specular** (f9ef2f9) runs only where a surface's emissive alpha is above 0, and every pass
  writes 0, so frames are unchanged (renderer captures matched byte for byte). Check the branch
  can't change the strength-0 arithmetic, and the Smith and environment-BRDF terms against their
  references. Opting surfaces in is a look decision: on the runway at a grazing approach into the
  sun it was far too bright.
- **Wet pavement** (9049efa) is the first surface to ask for specular. Dry, the airport paint
  test's colours are unchanged. Check the METAR reading against the format (it skips remarks
  and vicinity groups), and that nothing in the simulation reads wetness: it is look only.
- **Water** (5656289) adds triangles to the buildings' meshes as one run at the end, marked in
  the normal's spare component; buildings keep every value (KBOS's fixture keeps its 2 914 building
  triangles). Check the sea level choice (2646be9 raised it from mean sea level to 1.5 m, a
  mid-latitude high water, against KBOS's photographed tidal flats), lakes at their lowest
  shore, and the depth bias against the terrain's drape. Rivers (57c0638) follow the ground
  instead: check the 15 m search against shores mapped along cut banks, and rivers whose bed the
  elevation shows (tidal reaches with bathymetry), which would be drawn down in their beds.
- **Building shadows** (8e326f6) give every resident tile an origin slot, so a tile the
  camera doesn't see can still cast. Check the caster test (`CascadeViews::touches`), the 10 m
  texel limit that leaves the far cascade out, both faces drawn with the terrain's slope bias, and
  that the G-buffer pipelines only moved into a shared closure. The cost on lavapipe was within the
  bench's run-to-run spread; nobody has measured it on a hardware GPU.
- **Wind ripples** (e213020) add a field to the view uniform every pass shares, and grow the
  scenery draw uniform to 48 bytes (its stride now rounds up to the alignment). Check the calm path
  is the old one (the GPU test compares calm frames within one build only), the ripple plane's
  arithmetic across seams (unit test), the per-wave filtering against shimmer on a hardware GPU
  with the temporal pass, and the look of 15 kt over KBOS against photographs. 6e7b81f replaces the gust sinusoids
  with a lattice-hash value noise; check the hash and that the noise stays smooth across cells.
- **Cloud shadows** (e7dabaf) change the frame order: the clouds' drift and uniforms now move
  before the resolve (`Clouds::prepare`), so the march and the shadow share one frame's state.
  Check the map plane's snapping (texels fixed in the world), that a clear sky leaves the resolve
  alone (zero reach; the GPU test compares byte for byte), the edge fade, and how cloud shadows
  read at KJAC. 4f046e4 greys the sky light under the layer; check `CLOUD_DIFFUSE` (0.3, an
  estimate) against overcast photographs, and that the haze is still the clear sky's.
  bd41761 dims that haze under the layer and adds the sky's light to the layer's own; check the
  eye-height weighting (the air the eye looks through is taken as mostly near it).
- **Stars** (2227da9) bring in third-party data: the Yale Bright Star Catalogue from NASA
  HEASARC's public table, converted to a CSV with its source in its header. Check the catalogue's
  terms suit the repository, the magnitude-to-illuminance constant (2.54 µlux at V = 0), the
  sidereal turn's sign (the Sirius test pins it end to end) and that precession is left out. In the
  KJAC night flight no star reaches one display level: the exposure is already at its −13 EV floor
  (counting black pixels changed nothing; tried and dropped). Stars to magnitude 4 would need a floor
  near −20 EV, part of the open night-tone decision. Fixed
  (manual) exposure never marks itself initialised, so the temporal pass weights its frames as if
  unexposed; that predates this lane and only shows in tests.
- **Night windows** (62b7fc3) write emissive light from every wall once the sun is down. Check
  the dusk ramp (0 to 6 degrees under the horizon), that day frames take no new path, the switch to
  the average where bays are under four pixels, and the 40 nit estimate against night photographs.
- **The moon** (d39672f): check the lunar series' coefficients against the Astronomical Almanac
  (two eclipse dates pin it to a few tenths of a degree), the disc's normal and phase, and that
  moonlight on the ground is left out on purpose (far under the night floor).
- **Low visibility** (4915040, 620ca88) touches every pass that draws into the frame (`fog_through`).
  Check that nothing changes at the clear atmosphere's 50 km (the GPU test compares byte for byte),
  the haze's own light (sun straight through the haze above versus scattered), the layer top the app
  picks, and the lights' dimming against Allard's law for lamps in fog.
- **Rain** (da84803) is drawn after the temporal pass, into the frame the post chain reads, so it
  is the first thing drawn at output size past the resolve (the upscaled target gains
  `RENDER_ATTACHMENT`). Check the manual depth test at render scale below 1, the streak opacity
  (0.6, at least a quarter of a pixel and a half: a look, well above a drop's true share), and that
  `CLOUD_DIFFUSE` moving to `cloud_shadow.wgsl` changes nothing in the resolve. A KJAC capture
  flight in moderate rain and 5 km haze replayed exactly. Its streaks were darker than the sunlit
  haze until d6968ec added the sun's light to the drops. The
  capture's still frames show straight-down streaks, since the eye doesn't move between them.
- **Snow** (1473280) renames the rain module to `precipitation` (the timed pass too) and moves
  both kinds onto the surface wind. Check the travel sum (wrapped to the box, a stall capped at a
  quarter second), the snow exposure (1/120 s, a stand-in for the eye following a flake), the
  flake size and opacity, and `snow_from_metar` (RASN falls as both; snow doesn't wet the
  pavement). A KJAC capture flight in snow 0.7, 3 km haze and a 10 kt wind replayed exactly. Its
  flakes drift as short dashes, but looking towards the afternoon sun through the sunlit haze they
  show darker than the haze, as backlit flakes against a bright sky do; under an overcast they
  show light. The capture flies the default weather (scattered cloud, sun), which snow rarely
  falls from; whether backlit flakes should glow instead is for the look review.
- **The dropped CI jobs** (a681e74): web and Android are slated for removal at M1, but the user has
  not confirmed dropping them from CI.

## Not verified

- Native Metal and Windows rendering, frame times and the Windows VM tooling.
- The landing beam on the real Trainer 180 model, and the cockpit view.
- How any of this looks against imagery at ground level: that is the M4 visual sign-off.
