# Terrain-anchored buildings

`vfs-scenery` converts the immutable z14 `VectorTile` buildings from `vfs-world` into
opaque flat-roofed buildings. It changes no DEM, runway contact, collision or physics data.
The application supplies already decoded tiles; this crate has no network or cache client.

## Integration

Create one `SceneryLink::new(Arc<WorldTerrain>)` and retain its returned `Arc`. Register
`Buildings::new(&gpu, renderer.view_layout(), Arc::clone(&link))` once with
`renderer.add_pass`. After draining the vector stream, call `link.want(...)` with a clone
of each currently active tile Arc. The worker processes keys in sorted order. Replace that entire set on airport
or generation changes, including an empty set while the new region loads. Keep Arc identities
stable between frames; replacing an Arc explicitly requests another build. Mixed source
generations, invalid keys and demand above 128 unique tiles fail atomically.

`want` only validates/coalesces handles. One worker performs projection, surface sampling,
polygon validation and meshing. The bounded result queue is consumed by `Buildings::prepare`;
do not create multiple passes for one link. Results are matched to the current per-tile Arc,
so adding another tile cannot strand an unchanged queued result. Removed/replaced inputs cannot
become GPU residents. The worker also computes conservative bounding spheres. The pass uploads at most one completed
mesh per frame, then draws the current residents. `draw` only records GPU commands. All GPU resources stay on the render thread.

The worker checks immutable terrain publications every 100 ms while idle. Its dependency stamp
contains geoid and runway-patch identities and the hashes (including absence) of all ancestors
of each footprint vertex's finest tile and its eight neighbours. This includes buffered vertices,
bilinear border texels, coarse neighbours masked by fine tiles, replacement and tile removal.
Parent-only changes can conservatively rebuild a mesh that already has fine data. Frustum culling
never gates builds or dependency invalidation. Rebuilds replace the previous resident atomically;
an already queued older surface may be presented briefly while its replacement is prepared.

Read `link.status()` for pending/prepared counts, resident GPU bytes/buildings, last build time,
polygon skip counts and errors. Shutdown joins the worker even when its result queue is full;
call `link.shutdown()` before tearing down the application (Drop also joins). Public `build_buildings`
is the synchronous CPU operation for offline tools/tests, not the application render loop.

The app must retain visible attribution: © OpenStreetMap contributors, OpenMapTiles, tiles by
OpenFreeMap, with the links/licensing recorded in the root `NOTICE.md`. Dataset heights and shapes
are approximate. This crate does not claim surveyed airport geometry.

## Geometry and heights

MVT integer coordinates retain their exterior/hole topology before triangulation. Consecutive
and closing duplicates and collinear middle vertices are removed; intersections, backtracking,
touching/nested/outside holes and zero-area rings are rejected per polygon. Exterior and hole
winding is normalized in MVT's Y-down frame. Earcut output must have valid indices, positive
triangle area, the Euler triangle count, exact total polygon area and centroids in the filled region.
Other valid polygons in the same feature/tile remain usable when one polygon is rejected.

Every original footprint vertex, including collinear vertices removed for triangulation, samples
`SurfaceSnapshot::sample`. The lowest MSL height becomes that polygon's foundation. Each corner
converts the common MSL foundation plus its building height back to ellipsoid height with its
sampled geoid separation before conversion to ECEF. A missing/stale surface defers that polygon;
held/display fallback never anchors a building. Finer or replacement terrain triggers a rebuild.
`base_msl <= sample.height_msl` at all footprint vertices. This minimum-foundation convention can
bury lower walls on slopes; it deliberately prevents the highest vertex from floating the building.

Positive finite `render_height` is the roof height above the foundation (capped at 1,000 m).
Nonnegative finite `render_min_height` offsets the wall/floor bottom; a bottom at/above the roof
rejects the polygon. Missing/unusable roof height uses `clamp(3 + 0.18*sqrt(area_m2), 4, 24)`,
raised to at least three metres above a nonzero minimum. `hide_3d=true` skips the feature.

Roofs and floors are triangulated around holes; courtyard walls face into the courtyard.
Interior footprints form closed solids. Every triangle is clipped against the owning tile's
XY rectangle, interpolating its ECEF edges. Coplanar shared-boundary walls belong to the tile
with that boundary at its minimum X/Y, avoiding duplicated buffered faces (the final southern
row keeps its outer wall). No artificial
wall is added along the tile boundary: neighbouring tiles continue a crossing building. Their
independently sampled foundations/heights can still differ; cross-tile feature stitching is future
work. Roof shapes, facade textures/windows, trim, night emission, vegetation, impostors and LODs
are outside this pass.

Vertex positions are f32 offsets from an f64 tile-centre ECEF origin. Per-frame origin minus eye
is computed in f64 before upload. The G-buffer uses unit ECEF face normals, roughness 0.9,
linear neutral albedo and AO 1. Optional `#rgb`, `#rrggbb` and six common named colours are converted
from sRGB and clamped to [0.04,0.65]; roofs/floors are darker. Motion is current minus previous NDC
using the renderer's rebased previous view matrix and the same current-eye-relative world position.
Depth uses reversed Z / Greater, and faces use CCW/back culling, per `docs/rendering.md`.

## Bounds

| Resource | Ceiling / behavior |
| --- | --- |
| Active immutable tile handles / GPU residents | 128; excessive demand fails atomically |
| Original vertices per polygon, including holes | 2,048; skip polygon |
| Original vertices attempted per tile | 65,536; skip polygons beyond budget |
| Charged intersection/containment tests per tile | 8,000,000; skip polygons beyond budget |
| Emitted triangles per tile after clipping | 131,072; roll back the exceeding polygon |
| Completed CPU results | Two plus one active worker mesh; backpressure, shutdown-aware |
| GPU vertex payload | 64 MiB across residents, and device max-buffer-size per tile |
| GPU upload | At most one bounded result per frame |

Counts are ceilings, not upfront reservations. Vertex stride is 40 bytes; a maximum-size mesh
has 15,728,640 live vertex bytes. Vec capacity, metadata, dependency hashes, queued results and
input Arcs are additional CPU memory. `BuildingMesh::bytes()` accounts owned capacities and
strings, not allocator overhead or process RSS. This is not a 64 MiB process-memory guarantee.
GPU-budget failures retain existing residents and expose a diagnostic; reducing/changing the
wanted set retries blocked tiles. There is no hidden eviction/refetch loop. One pathological
bounded upload can still cost more than a frame budget; upload subdivision is future work.

## Exact triangulation dependency

`earcutr =0.5.0`, ISC, published 2025-05-29 20:54:51 UTC, checked against crates.io on
2026-11-03 local time. It exceeds the agreed 14-day minimum and was not yanked. Its archive
SHA-256 is `afc28d89ac6cb489f679fcf51aaa62b4667bb0fb73a30f1d4d23949069707c07`.
Only this package is new; itertools 0.14.0 and num-traits 0.2.19 were already locked.
The exact pin and rationale were sent to Claude before use, as required by the handoff's
approved triangulation option. Licence text is preserved in `earcutr-ISC.txt` alongside this file.

The crate supports holes and avoids another private triangulator. It does not guarantee correct
repair of invalid input: our bounded topology checks and independent output checks remain necessary.
Sources: https://crates.io/api/v1/crates/earcutr/0.5.0 ,
https://docs.rs/crate/earcutr/0.5.0/source/README.md and https://github.com/mapbox/earcut .

## Verification

Source the lane environment, then run `cargo test --locked -p vfs-scenery -- --nocapture`.
The tests use local geoid/KBOS fixtures, no live HTTP. They cover closed walls/outward normals,
courtyard holes, collinear low vertices, defaults/minimums/hide/colours, buffered clipping,
single-owner boundary walls, invalid/large input, absent/refined/replaced/neighboring terrain, dateline/polar dependencies,
atomic generations, demand coalescing and shutdown with queued results. KBOS asserts two building
features, 188 polygon parts and 3,657 clipped triangles; base is at/below all sampled vertices.
Timings are printed observations, not hardware-independent thresholds.

The hardware G-buffer test runs under the shared heavy-job lock, skips missing/software adapters,
and captures a synthetic building through the actual renderer. When `VFS_ASSETS_OUT` is set it writes
`scenery-captures/building.png`; this synthetic fixture has no OSM data. Full workspace verification
is `cargo xtask verify`. Native Windows rendering/performance still needs Windows hardware evidence.
