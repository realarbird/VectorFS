# Terrain-anchored buildings

`vfs-scenery` converts the immutable z14 `VectorTile` buildings from `vfs-world` into
opaque buildings, flat-roofed but for small houses, which take pitched roofs. It changes no DEM, runway contact, collision or physics data.
The application supplies already decoded tiles; this crate has no network or cache client.

## Integration

Create one `SceneryLink::new(Arc<WorldTerrain>)` and retain its returned `Arc`. Register
`Buildings::new(&gpu, renderer.view_layout(), Arc::clone(&link))` once with
`renderer.add_pass`. Set `link.set_focus(aircraft_ecef)` each frame to prioritize the aircraft position. With no explicit
focus, the pass supplies its current camera eye. After draining the vector stream, call `link.want(...)` with a clone
of each currently active tile Arc. The worker builds nearest the focus first, with tile keys breaking exact distance ties. Replace that entire set on airport
or generation changes, including an empty set while the new region loads. Keep Arc identities
stable between frames; replacing an Arc explicitly requests another build. Mixed source
generations, invalid keys and demand above 128 unique tiles fail atomically.

`want` only validates/coalesces handles. One worker performs projection, surface sampling,
polygon validation and meshing. The bounded result queue is consumed by `Buildings::prepare`;
do not create multiple passes for one link. Results are matched to the current per-tile Arc,
so adding another tile cannot strand an unchanged queued result. Removed inputs and old-generation results cannot become GPU residents. A same-generation
replacement for a key still in demand keeps the previous resident until the new mesh arrives.
A key removed by stream expiry still disappears until it is supplied again. The worker also computes conservative bounding spheres. The pass uploads one completed
mesh per sixtieth of a second since the last frame, at least one and at most eight a frame
(`vfs_render::Pace`), so a software renderer's slow frames keep up, then draws the current residents. `draw` only records GPU commands. All GPU resources stay on the render thread.

The worker checks immutable terrain publications every 100 ms while idle. Its dependency stamp
contains geoid and runway-patch identities and, for the contact-zoom tile under every point it
sampled (buffered vertices, and a river vertex's search 15 m round it, included), the hashes
(including absence) of that tile's rasters from its own down to the first present, and of that
raster's eight neighbours at its zoom: the rasters the sampler reads, its bilinear border texels
included (`SurfaceSnapshot::dem_height`). A finer raster arriving, a replacement or a removal
invalidates; a coarser raster under a present one doesn't, where recording every ancestor of every
neighbour rebuilt tiles on their own final ground each time one arrived. Frustum culling never
gates builds or dependency invalidation. Rebuilds replace the previous resident atomically; an
already queued older surface may be presented briefly while its replacement is prepared.

While the application says the ground is still arriving (`link.set_ground_settling(true)`; the
app does while the world's elevation or terrain has anything pending, until three updates and
0.8 s pass without), a tile's first build goes at once only if it stands on its own contact-zoom
raster (or is a far-sea tile, on none). One on ground that may yet refine, and a built tile whose
ground changed (its old mesh stays drawn), waits until the ground settles or 10 s
(`GROUND_PATIENCE`). In a KBOS capture flight on lavapipe this took the builds for 90 tiles from
213 to about 153 and the wait for them to settle from up to 150 s to about 90; the rest is the
mesher sharing four cores with a software renderer (a build 0.5 s, against 30 ms idle) and ground
that never settles while the capture waits.

Far-sea tiles (zoom 10, `vfs_world::vector::FAR_SEA_ZOOM`) are wanted with the z14 tiles. The worker
builds them with `build_far_sea`: their `ocean` water alone, cut along the z14 grid and leaving out
the cells of the near region set with `link.set_near(...)` (the region's z14 keys; changing it
rebuilds every tile, as a new exclusion mask does), so the two seas never overlap
(docs/design/far-ocean.md). A far tile's mesh is all water, needs only the geoid, and is never
rebuilt as the elevation refines.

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
the surface (`SurfaceSnapshot::sample_height`, as every scenery placement does: the heights and
quality `sample` gives, without the normal and names it also works out). The lowest MSL height becomes that polygon's foundation. Each corner
converts the common MSL foundation plus its building height back to ellipsoid height with its
sampled geoid separation before conversion to ECEF. A missing/stale surface defers that polygon;
held/display fallback never anchors a building. Finer or replacement terrain triggers a rebuild.
`base_msl <= sample.height_msl` at all footprint vertices. This minimum-foundation convention can
bury lower walls on slopes; it deliberately prevents the highest vertex from floating the building.

Positive finite `render_height` is the roof height above the foundation (capped at 1,000 m).
Nonnegative finite `render_min_height` offsets the wall/floor bottom; a bottom at/above the roof
rejects the polygon. Missing/unusable roof height uses `clamp(3 + 0.18*sqrt(area_m2), 4, 24)`,
raised to at least three metres above a nonzero minimum. `hide_3d=true` skips the feature.

Pitched roofs (`pitched_roof` in mesh.rs). The tiles carry no roof shapes or building types,
so a part with four corners each within 15 degrees of square, no holes, no raised base, at most
400 m² and 10 m tall (two and a half storeys; taller, a small building is more often a
flat-roofed three-decker), and no more than four times as long as wide is taken for a house or a shed.
It gets a gable roof, or a hip roof for 30% of them (hashed by feature), the ridge along the
longer sides at the building's height, the pitch hashed between 22 and 40 degrees, and the walls
to the eaves, the roof's rise below. The eaves stand at least 2.4 m up, flattening the pitch
where the height is too low, and under 0.8 m of rise the roof stays flat. A hip's ends slope as
its sides do; on a square it is a pyramid. Roofing is one of six greys, browns, red-brown, slate
and green metal. A house with no mapped colour is sided: its walls take a house palette of white,
cream, pale yellow, light grey, grey-blue, sage and barn red (albedos 0.1 to 0.62), lighter than
the masonry palette other buildings take.

Flat roofs of 1 000 m² or more are dressed (`dressed_roofs` and `rooftop_plant` in mesh.rs): from
the air a town is mostly roofs, and the big ones, bare, read as cardboard. The roof lies 0.9 m under
the building's height behind a parapet, the walls standing on to the height; the parapet has no
thickness, its inner face facing the roof in the walls' colour a little darker, with no windows,
culled from outside. The roof takes rooftop plant, one box for each 1 000 m² up to six, 2 to 5 m
across and 1.2 to 2.5 m tall, grey, along the footprint's longest side and 2 m clear of its edges
and of each other; a building 30 m tall or more has its lifts' overrun too, a 7 by 5 by 3.5 m box
in its walls' colour, tried first at the footprint's middle. A box is tried at six hashed places
and kept at the first where it fits, and only wholly inside its tile, so a building across two
tiles never shows half a box. Buildings under three parapets tall, 2.7 m, have neither. Dressing
takes what room the tile has left under its triangle limit (`MAX_TILE_TRIANGLES`, less 8 192 for
the water, bridges and piers that follow): the tile's footprints are estimated at 3.5 triangles a
vertex, then buildings across the tile's edges are dressed first, so the tiles either side agree,
then the biggest roofs, each while it fits. Over the 162 cached z14 tiles round KBOS and KJAC it
dresses 3 507 roofs with 8 188 boxes of plant, adding 8% to the tiles' triangles (2.26 to 2.45
million) and 7% to what they hold on the GPU (130.7 to 139.8 MiB); no tile loses a building to the
limit. The first version dressed roofs from 200 m² (13 512 of them, +16% on the GPU): a parapet
takes two triangles for every edge of its footprint, however small the roof, and round KBOS,
where the scenery's GPU budget (`MAX_RESIDENT_BYTES`, 96 MiB) already held only 77 of the 90 tiles,
it held 69. Estimates, all of it: the tiles carry no roof detail. A building across tiles whose
halves differ in area about the threshold, or in a tile with no room left, can still be dressed on
one side only.

Far off, a tile is built at less detail (`Detail::Far`, mesh.rs), so the GPU budget holds the
whole region: with every tile built in full, round KBOS it held 74 to 79 of the 90, the farthest
left to the photograph. 87% of the 162 cached tiles' 2.43 million triangles are in buildings under
6 m, houses, sheds and garages some 20 triangles each, a pixel or two tall from 3 km. A tile whose
nearest point lies 3 km from the focus (the aircraft; for `--capture-airport`, the view) is built
with each house's pitched roof flat, halfway up it, in its roofing's colour, no footprint under
40 m², no roof dressed, and only main roads (tertiary and up) for their traffic at night: the
road decals and side streets' traffic are drawn from tiles within 2.5 km alone. Over the 162
cached tiles that is 80.1 MiB on the GPU against 128.1 (buildings and water 69.2 against 104.7,
roads 3.3 against 15.8). The mesher works out each wanted tile's detail as the focus moves and
builds it again when it crosses (`detail_for`), crossing back only 300 m past the line, and the
pass draws the old mesh meanwhile. Estimates, all of it.

An L, six such corners, takes a cross-gabled roof. A cut from its inner corner along either side
meeting it, on across the footprint, leaves a main wing, a strip the L's whole length, and a side
wing whose end is the cut; of the two cuts, the one leaving the larger main wing that's no more
than four times as long as wide is taken. The main wing is gabled as a house is. The side wing
takes the main roof's pitch, its ridge running from a gable over its far end to the cut, standing
as far above the eaves as the main roof does that far in from them. Where the cut lies along the
main wing's eaves, the side wing is never the wider: its ridge, lower or level, runs on into the
main roof until its slopes meet the main one in two valleys, half the side wing's width in from
the eaves. Where the cut lies across the main wing's end, the side wing is flush with one of its
long sides, its slope there running on from the main one, and its roof abuts the main gable. The
main roof's face over the cut is open where the side wing's roof meets it, and the wall the cut
reaches is split there, so the roof and walls stay closed edge to edge. `MeshStats::pitched`
counts both shapes: 147 of the 188 parts of the KBOS fixture tile, 50 of them Ls. These are
estimates, not data.

Roofs and floors are triangulated around holes; courtyard walls face into the courtyard.
Ground-level bottoms (`render_min_height=0`) omit floors because they are buried in the surface;
only their base perimeter is open. Raised bottoms retain floor caps and form closed solids. Every triangle is clipped against the owning tile's
XY rectangle, interpolating its ECEF edges; a wall's footprint edge is cut to it first, so both
of the wall's triangles keep their foot corners (the shader reads a wall's foot from its
triangle's first vertex). Coplanar shared-boundary walls belong to the tile
with that boundary at its minimum X/Y, avoiding duplicated buffered faces (the final southern
row keeps its outer wall). No artificial
wall is added along the tile boundary: neighbouring tiles continue a crossing building. Their
independently sampled foundations/heights can still differ; cross-tile feature stitching is future
work. Roof shapes beyond the houses' (above), facade textures, trim, impostors and LODs are
outside this pass.

Vertices occupy 20 bytes: f32x3 position, snorm8x4 normal and linear unorm8x4 colour.
The shader normalizes the decoded normal and uses constant roughness 0.9. Exact packed vertex
bytes are indexed on the worker when vertex plus index bytes beat the unindexed payload.
Indices are u16, in chunks of at most 65,536 vertices each (`BuildingIndices::chunks`): a chunk's
indices count from its first vertex, and each chunk's part of a draw binds the vertex buffer from
there (not a base vertex, which WebGL2 lacks). A new chunk starts at a triangle whose new vertices
would take its chunk past 65,536, and stores again any vertex it shares with the chunk before.
Larger meshes had taken u32 indices: round KBOS and KJAC 31 dense tiles held 22.5 MiB of them, and
chunking took the 162 cached tiles from 139.8 to 128.3 MiB on the GPU, under the 130.7 they held
before the roof dressing. An odd u16 draw count has one padding index for four-byte upload
alignment, excluded from the draw count.

Vertex positions are f32 offsets from an f64 tile-centre ECEF origin. Per-frame origin minus eye
is computed in f64 before upload. The G-buffer uses unit ECEF face normals, roughness 0.9,
linear neutral albedo and AO 1. Optional `#rgb`, `#rrggbb` and six common named colours are converted
from sRGB and clamped to [0.04,0.65]; roofs/floors are darker. Motion is current minus previous NDC
using the renderer's rebased previous view matrix and the same current-eye-relative world position.
Depth uses reversed Z / Greater, and faces use CCW/back culling, per `docs/rendering.md`.

## Streetlamps

`place_lamps` (`lamps.rs`) puts streetlamps along a tile's `transportation` lines of class
motorway, trunk, primary, secondary, tertiary and minor, and along car parks' aisles (class
service, `service` parking_aisle: 40 m apart, 9 m up, 15 000 lm, either side 9 m out), not in
tunnels, wherever at least six building footprints stand within 100 m; rural roads stay dark. Each class has a spacing (70, 45,
45, 50 and 60 m), a height (13 down to 8 m), a light output (25 000 down to 8 000 lm) and a
set-back from the line (8 down to 5 m); primary and secondary lamps alternate sides, others keep
one side per street. A street is sodium orange or LED white (40 % sodium), picked by a hash of the
feature, and each lamp's photocell switches it on at its own sun elevation between -4.5 and -2
degrees. A lamp stands where its road crosses a global grid of its spacing, on the axis the road
runs more along, so the tiles either side of a seam agree on it whatever pieces of the road they
hold, and only the tile its place on the road lies in keeps it. The building count around a place
scales up by how little of the 100 m disc the tile covers, as a tile holds only its own buildings.
A bridge's lamps stand on its deck (below), never under the ground there. Lamps wait, counted in `LampStats::missing_surface`, until the elevation under them has
loaded, and the tile's surface stamp covers their ground. A lamp is 36 bytes in the tile's GPU
budget.

The light model is vfs-render's `lamp_pools` (`PoolLamp`, `lamp_spread`, `peak_candela` and
`lamp_pools.wgsl`), which the airport's apron floodlights share. Each lamp is drawn twice,
additively: the fixture as a sprite in the transparent pass (0.5 m lens, the airport's sprite
profile), giving off its intensity towards the eye by `lamp_spread`, and its light on the surfaces
it reaches in the renderer's lamp light pass (`Buildings::draw_lamp_light`), which reads the
G-buffer: each pixel's surface within five lamp heights of the foot gives back its own albedo's
share of the lamp's illuminance, `I(c) cos i / d²`, fading out over the last two fifths. The spread
is a share of the peak by the angle from straight down: 0.35 straight down, the peak 65 degrees out
(as a street fixture throws its light along the road), 0.1 at the horizontal, 0.01 from 15 degrees
up: about 3% of the light goes up. Its peak intensity puts the fixture's lumens below the
horizontal. So from above a lit street is mostly its light on the ground, as with real full
cut-off fixtures. Under a minor road's lamp the ground has about 10 lux and, at a typical 0.12
albedo, gives off about 0.4 cd/m²; street lighting practice asks 4 to 10 lux and 0.3 to 0.6
cd/m² of residential streets. The spread and outputs are estimates.

## Trees

`place_trees` (`trees.rs`) stands trees in a tile's woods: the vector tiles' `landcover`
polygons of class wood (subclass wood or forest). A tree stands at each point of a global grid
14 m across, about one to 200 m², jittered within its cell by a hash of the cell. It is kept if
the point falls inside a wood and inside the tile, so the tiles either side of a seam agree on
them and none is placed twice. It stays clear of roads (half their class's width plus 2 m), of
aeroways (60 m from a runway's or taxiway's line, and out of their areas), of buildings (4 m
round their bounds), of water, and of a loaded airport kit's structures (their exclusion masks,
which replace OSM's buildings there).
It stands on the sampled ground, waits for it as a lamp does (`TreeStats::missing_surface`),
and the tile's surface stamp covers its ground.
- **Kind:** a tree is a conifer or a broadleaf. The share of conifers is 0.3 at sea level, rising
  smoothly to all of them from 1 500 m. The woods by the sea in New England are mostly broadleaf,
  KJAC's valley mostly lodgepole pine, spruce and fir. Within 100 m of water's edge a wood is a
  riparian one, at most 0.55 conifers, as cottonwoods, aspens and willows line the Snake River's
  banks (`TreeStats::riparian`). A tile knows only the water in its buffer, so near a seam water
  further off on the next tile doesn't count.
- **Species** (`SPECIES`, `Tree::species`), nine of them: spruce and fir, pine, eastern white
  pine, Douglas fir and hemlock among conifers; aspen, birch, cottonwood and willow, maple and oak
  among broadleaves. Each sets the crown's radius as a share of the height (0.17 to 0.40) and the
  foliage's green. Each is picked by weight: spruce and fir lead the conifers towards the tree line
  (0.66 of them at 2 500 m), western pines and Douglas fir lower down, and in the lowlands, below
  300 to 900 m, eastern white pine and hemlock lead (white pine 0.37 of the conifers at sea level,
  spruce 0.16); by water six in ten broadleaves are cottonwoods, the rest aspens in the mountains
  and birches below; elsewhere aspens take over from 1 000 to 1 800 m (0.8 of the broadleaves),
  and below maples (0.4), oaks (0.3) and birches (0.3) share the woods. Maples and oaks are apart
  so they can turn apart in autumn (docs/design/seasons.md). Estimates.
- **Size:** conifers stand 14 to 26 m and broadleaves 10 to 20 m, as wide as their species. Both stand lower toward the tree line, down to
  half their height between 2 700 and 3 300 m. Each has its own shade of green and its own turn.
- **Budget:** a tile keeps at most 32 768 trees, conifers first; past that its remaining woods
  are left bare. A tree is 32 bytes in the tile's
  GPU budget.

The numbers are estimates.

They are drawn instanced (`Buildings::draw_trees`, `vs_tree` and `fs_tree` in `scenery.wgsl`)
from two unit shapes (`tree_shapes`), into the G-buffer and the sun's cascades:
- A conifer is a short trunk under two stacked seven-sided cones, 38 triangles. A broadleaf is a
  taller trunk under an eight-sided ellipsoid crown, 58.
- A tile lying more than 1.5 km off draws its trees in simple shapes, in the G-buffer and the
  cascades alike: one six-sided cone (6 triangles) or a four-sided crown (8), with no trunks.
- Each is scaled by its height and crown, turned, and stood on its foot along the tile's up.
- Foliage normals lean towards the sky so a crown lights as a soft mass, and its lower and inner
  parts are darkened by the G-buffer's occlusion.
- Trees cast only into the sun's cascades with texels of 2 m or less, the nearest; coarser
  ones would hold a crown's shadow in a texel. Casting into all three had cost twice the G-buffer.
- Trees draw out to 4 km from the eye. Over the last quarter they dissolve in a per-pixel dither,
  which the temporal pass smooths. Past that, the photograph's canopy carries the wood.

## Roads

`place_roads` (roads.rs) turns a tile's transportation lines into road segments, laid on the
ground as decals by vfs-render's decal stage (`vs_road` and `fs_road` in scenery.wgsl).

- Each line is clipped to the tile (each tile owns its part of a road) and cut into segments of
  at most `ROAD_STEP_M` (25 m), whose ends stand on the ground (`SurfaceSnapshot::sample_height`);
  every elevation tile under them is a dependency, as for buildings. A segment whose ground
  isn't loaded is left out and counted (`RoadStats::missing_surface`).
- Each segment is an instance: its ends relative to the tile's centre, its paved half width,
  how far along its road it starts (for dashes) and its look (`RoadSegment::kind`: rank,
  markings, unpaved, one way against its line).
- The shader draws each as a box `ROAD_BOX_M` (4 m) above and below its line, from half its
  width before its start to half past its end, by its back faces. At each pixel it finds the
  G-buffer's surface and lays the road there if it lies within the capsule of the half width
  about the line and within the box, faces up (normal within about 45 degrees of the tile's up)
  and asks for no mirror (the emissive alpha water and glass set). So roads follow whatever the
  terrain draws, at any level of detail, and never cover a pond, a roof or a wall.
- Classes, with paved width both ways and one way, and markings (US practice; estimates):

| Class | Width (two-way / one-way) | Markings two-way / one-way |
| --- | --- | --- |
| motorway | 22 / 11 m | double yellow, white edges / lanes |
| trunk | 14 / 9 m | double yellow, white edges / lanes |
| primary | 13 / 8 m | double yellow, white edges / lanes |
| secondary | 11 / 7 m | double yellow, white edges / lanes |
| tertiary | 9 / 6 m | dashed yellow / lanes |
| minor | 7.5 / 5.5 m | none |
| busway, raceway | 7 / 4 m, 10 m | none |
| service | driveway 3.5, parking aisle 6, alley 4.5, else 5 m | none |
| track | 3 m, unpaved unless mapped paved | none |
| path: footway, sidewalk, crossing | 2 m of concrete | none |
| path: cycleway | 2.5 m of asphalt | none |
| path: path, bridleway, none given | 1.5 m, unpaved unless mapped paved | none |
| path: pedestrian | 4 m of paving | none |
| rail, transit (not tram) | 3.4 m of ballast | sleepers 2.6 by 0.25 m every 0.6 m, rails at 1.435 m gauge |
| transit: tram | 2 m | its rails alone, over the street |

- One-way roadways (`oneway` 1 along the line, -1 against it) take 3.3 m lanes centred on the
  line, as many as fit in the width less 0.6 m, white dashed lines between them, a yellow edge
  on the left and a white one on the right. Lines are 0.12 m wide, a double centre line's two
  0.3 m apart, edge lines 0.4 m in from a two-way road's paved edge; dashes are 3 m in every 12.
- Unpaved ways (`surface` unpaved, or a track not mapped paved) are dirt, unmarked.
- In rain (the view's wetness) asphalt and dirt darken to 0.55 of their albedo, paint to 0.85,
  as the airport's pavement does, and the renderer's wet decal stage (`fs_road_wet`) makes them
  smooth (roughness 0.2) and mirroring, keeping the lower roughness and the higher mirror share
  of what is there, so water and glass stay as they are. A tramway's rails are the street's.
- A bridge's road lies on its deck (`roads::bridges`; `RoadStats::bridges`), drawn after the
  ground's roads of its class. The scenery's water lies on the photograph and hid its bridges, so
  a bridge has a deck of its own: 8 m over the water it crosses (the tile's water polygons the
  mesh draws; the elevation flattens a river to its surface and the sea to its floor or 0, taken
  as 0) and 0.2 m over the ground elsewhere, rising and falling at 5 % at most, so it ramps up
  from its banks. Each point's deck is the highest of its own and every same-class bridge sample's
  within 160 m less 5 % of the way between them. A tile carries its lines only 64 of its 4 096
  units past its edges, some 30 m, so the samples come from the tile's own bridges and its eight
  neighbours' (`build_scenery`'s `neighbours`), each tile's cut and sampled inside itself with its
  own water: two tiles find one height where a bridge crosses between them, and the worker builds
  a tile again when a neighbour its bridges looked to (`BuildingMesh::neighbours`) arrives or
  changes. Where the deck stands more than 0.3 m over the ground a slab 1.5 m deep lies under it,
  a metre wider than the road each side, mitred at bends, with the buildings ahead of the water
  (`MeshStats::decks`): concrete, with no windows' share, which the shader takes for no panes. A
  bridge over a road or a railway stays on the ground, as the photograph shows it; all estimates.
  At KBOS 1 498 bridge lines lie on decks and 2 629 deck pieces stand raised, at no measurable
  cost to the tiles' builds. Tunnels are left to the photograph (`RoadStats::brunnels`); steps,
  platforms, indoor corridors and ferries aren't on the ground; piers stand on decks of their own
  (Water, piers and floors, below). Segments inside an airport kit's exclusion masks are left out
  (`RoadStats::excluded`).
- Paths come first in the buffer, then roads from minor to motorway, so a main road's markings
  run on through a junction, then railways, so a level crossing's rails cross the asphalt, then
  crosswalks.
- Crosswalks: where a paved street (minor or larger) ends within the half width and 2 m of the
  line of a main road (tertiary or larger) of a higher class than its own (a road ending on one
  of its own class is more often one way of it continuing into the next), in a built-up place
  (the streetlamps' test, six buildings within 100 m), a crosswalk `CROSSWALK_M` (3 m) wide lies
  across the street's mouth, `CROSSWALK_SETBACK_M` (1 m) and its half width back from the main
  road's edge along the street's own line, however it bends, as long as the street is wide; the
  main roads' pieces are bucketed by 128-unit cell for the search: white bars `CROSSWALK_BAR_M` (0.6 m) wide every 1.2 m, from kerb to kerb, the
  asphalt between untouched (`RoadStats::crosswalks`, and `rural_junctions` left without).
  Behind it, `STOP_GAP_M` (1.2 m) further up the street, a stop line `STOP_LINE_M` (0.6 m) wide
  crosses the lanes coming to the junction: the right half of a two-way street (traffic keeps
  right), all of a one-way street coming to it, none of one leaving it (`RoadStats::stop_lines`).
  A street mapped as one way right across a main road has a mouth each side of the crossing.
- At night the segments carry traffic (`vs_traffic` in scenery.wgsl): on residential streets and
  main roads, cars at a spacing and speed by class, measured on the road's distance along its
  line so streams run on across segments, on the right each way or all one way across the lanes
  of a one-way road (`RoadSegment::oneway`), each a headlight and a tail light drawn as the
  streetlamps' fixtures are. Residential streets' from tiles within 2.5 km, main roads' within
  8 km (instance ranges by rank, `traffic_ranges` in pass.rs).
- On the KBOS fixture tile `place_roads` lays 702 segments, 4 crosswalks and 4 stop lines in
  about 1 to 1.8 ms, on the mesher's thread. It was 6.6 ms when it sampled the ground with
  `SurfaceSnapshot::sample`, some 10 µs a point for the normal and the two names it also works
  out, before `sample_height`, and 9.2 ms before a line's pieces shared the sample at the point
  between them. For the whole tile's build, see [Meshing time](#meshing-time).
- Dashes and sleepers are measured along the line past a segment's ends, so where the next
  segment's cap covers one's end they run on in step.
- Segments per tile are capped at 60 000; past that the tile's remaining roads keep the
  photograph (`RoadStats::limited`).
- Roads are drawn from tiles within 2.5 km of the eye and fade out from 1.5 km, and where a road
  spans under a few pixels.

## Water, piers and floors

- **Water** (`mesh.rs`, after every building in the tile's mesh, `BuildingMesh::water_first`):
  each water polygon but intermittent ones and tunnels, triangulated, and every class a quarter
  metre over its level so the terrain's drape stays under it: the sea flat on a level of 1.5 m over
  mean sea level (about a mid-latitude high water), drawn at 1.75 m; a lake flat on its lowest
  shore; a river at each vertex on the lowest ground within 15 m, so it falls along its course, but never
  under the sea's level (near the sea that ground is often the sea floor).
- **Surf** along the sea's shores, a strip 40 m into the water, on edges that are shores (not ones
  the tile's clipping made), with a beach, sand or rock from the landcover layer mapped within 5 m
  out or 30 m in of the edge for waves to break on (a quay's or a seawall's gets none,
  `MeshStats::quays`), and not sheltered: a shore is judged in pieces of at most 100 m by a
  three-ray fan (straight out and ±30°), and a piece whose median ray meets a shore or a pier
  within 300 m, in the tile or the neighbours the fetch reaches into, gets none (`MeshStats::surf`,
  `MeshStats::sheltered`), nor does one with other water mapped as its own polygon just past it,
  where the sea meets a river or a basin (`MeshStats::joined`).
- **Piers** (`piers`, from the vector tiles' pier areas, `VectorTile::piers`): the water's polygons
  don't leave them out, so each is a flat deck 1.5 m over the higher of the ground's median round
  its outline and the sea's drawn surface, its sides a metre under the lowest ground there (by the
  coast, under the sea), with no windows. **Docks** mapped as lines (`pier_lines`, class `pier`) are decks
  3 m wide a metre over the same, laid by the bridges' deck code (`decks`) in the piers' colour.
  Both are counted in `MeshStats::piers`.
- **Floors** (`BuildingMesh::floors`, vfs-world's `WaterFloors`): every water triangle drawn, surf
  left out, with the water's surface at its corners, goes to the floors as the tile's mesh goes to
  the pass (`SceneryLink::with_floors`), and its tile's floors go when the tile leaves; the terrain
  holds its drawn ground a tenth of a metre under them (docs/design/water-ground.md).

## Bounds

| Resource | Ceiling / behavior |
| --- | --- |
| Active immutable tile handles / GPU residents | 128; excessive demand fails atomically |
| Original vertices per polygon, including holes | 2,048; skip polygon |
| Original vertices attempted per tile | 65,536; skip polygons beyond budget |
| Charged intersection/containment tests per tile | 8,000,000; skip polygons beyond budget |
| Emitted triangles per tile after clipping | 131,072; roll back the exceeding polygon |
| Streetlamps per tile | 16,384 (`MAX_TILE_LAMPS`); the tile's remaining roads stay dark (`LampStats::limited`) |
| Completed CPU results | Two plus one active worker mesh; backpressure, shutdown-aware |
| GPU vertex/index payload | 96 MiB across residents, and device max-buffer-size per tile |
| GPU upload | At most one bounded result per frame |

Counts are ceilings, not upfront reservations. Vertex stride is 20 bytes; before indexing, a
maximum-size mesh has 7,864,320 live vertex bytes. Vec capacity, metadata, dependency hashes, queued results and
input Arcs are additional CPU memory. `BuildingMesh::bytes()` accounts owned capacities and
strings, not allocator overhead or process RSS. This is not a process-memory guarantee.
The pass admits a nearer tile by evicting farther residents, farthest first, only if the full
admission can fit. It keeps bounded metadata for deferred tiles, then requests one CPU rebuild
when a focus/demand change makes that tile eligible. Unchanged focus cannot evict a nearer tile
for a farther one. Normal capacity pressure sets `deferred_tiles`, not `gpu_error`; an individual
tile exceeding capacity/device limits reports an error. No network refetch is involved. One pathological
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

## Vertex hashing dependency

`foldhash =0.2.0`, Zlib, published 2025-08-23 19:14:01 UTC, checked against crates.io on
2026-11-28. It exceeds the agreed 14-day minimum and is not yanked. Its archive SHA-256 is
`77ce24cb58228fbb8aa041425bb1050850ac19177686ea6e0f41a70416f56fdb`, as already locked: hashbrown
and glifo depended on it, so the lockfile gains no package, only this crate's use of it.
`indices::compact` and the mesher's point positions hash with `foldhash::fast::RandomState`,
seeded per process as std's is, and nothing built depends on its order. Licence text is preserved
in `foldhash-Zlib.txt` alongside this file. Source: https://crates.io/api/v1/crates/foldhash/0.2.0
and https://github.com/orlp/foldhash .

## Verification

Source the lane environment, then run `cargo test --locked -p vfs-scenery -- --nocapture`.
The tests use local geoid/KBOS fixtures, no live HTTP. They cover open buried bases/closed raised floors and outward normals,
courtyard holes, collinear low vertices, defaults/minimums/hide/colours, buffered clipping,
single-owner boundary walls, invalid/large input, absent/refined/replaced/neighboring terrain, dateline/polar dependencies,
atomic generations, demand coalescing and shutdown with queued results. KBOS asserts two building
features, 188 polygon parts and 2,914 clipped roof/wall triangles; base is at/below all sampled vertices.
Timings are printed observations, not hardware-independent thresholds. Index regressions cover
chunk boundaries and padded uploads, and a GPU test draws a two-chunk tile's second chunk in place; worker/residency tests cover explicit focus, atomic
eviction planning and GPU rebuilding after the focus moves.

The hardware G-buffer test runs under the shared heavy-job lock, skips missing/software adapters,
and captures a synthetic building through the actual renderer. When `VFS_ASSETS_OUT` is set it writes
`scenery-captures/building.png`; this synthetic fixture has no OSM data. Full workspace verification
is `cargo xtask verify`. Native Windows rendering/performance still needs Windows hardware evidence.

## Reproduce the region memory measurement

Under the shared heavy-job lock, source the lane environment and run:

```sh
cargo run --locked -p vfs-scenery --example measure_region -- KBOS
```

This explicitly offline command reads the existing 81-tile cache. A missing tile or a cache
entry requiring online validation fails instead of fetching. It prints per-tile hashes,
triangles, unique vertices, padded index bytes, GPU payload, skip counts, build time and a hash of
everything built (`content`: vertices, indices, lamps, trees, road segments and the stats, by
std's hasher, so comparable between builds with one toolchain) as CSV. Totals
compare cached DEM placement with a controlled 100 m MSL root plus the airport's runway
patches; the latter exposes geometry even when an edge DEM raster is absent. Cached DEMs
are read from the configured Terrarium cache without network access. Timings are CPU meshing
observations and do not measure frame time, upload time, total VRAM or process RSS. With `far`
after the airport (`-- KBOS far`) it measures the 90-tile region with its far sea, the z10 tiles
built by `build_far_sea` round the near tiles; the cache must already hold them, as a flight in
the app leaves it.

### Meshing time

Measured 28 November 2026 on the shared cloud machine (dev profile, which is optimised), each
tile built on one thread, in two sittings whose load differed, so compare within each:

- Sampling the ground with `sample_height` rather than `sample` (2c63292): the KBOS fixture tile
  from 26 to 36 ms to 9 to 12 ms, the 81 cached KBOS tiles from 13.6 s to 4.8 to 5.7 s (three
  runs each).
- The changes below, after that: the fixture tile from 8.4 to 6.5 ms, the 81 tiles from 4.4 to
  3.4 s (best of five each).

On the fixture the build went from 38.1 to 22.5 million instructions (callgrind) for the same
meshes; `content` is unchanged on all 162 builds of the region (two surfaces). What changed:

- `indices::compact`, a third of the build, hashed every vertex with SipHash into a table that
  grew as it went: it is now sized up front and hashed with foldhash.
- `dependency_keys` inserted a point's elevation tile and its eight neighbours for every point
  sampled; it now keeps the tiles whose neighbourhoods are in (`Dependencies`), and takes a point
  a unit or more inside a contact-zoom tile to be on it without the trigonometry
  (`contact_tile`, `points_inside_a_tile_are_on_its_contact_tile`).
- A building's corner and roof points are each converted to ECEF once (walls took every corner
  top and bottom twice), kept by their exact inputs.
- `peak_candela` (vfs-render) integrated the fixture's spread over 512 steps for every lamp; the
  integral is worked out once.

What is left is mostly the ground's samples (`resolve` and the geoid, some 1 500 instructions
each), the deterministic trigonometry of `to_ecef`, and triangulation.

### Measured KBOS payload (M4, 4 November 2026)

All 81 cached region tiles were read offline, using 171 cached DEM rasters plus airport runway
patches. The packed/indexed GPU payload totals **80,064,088 bytes (76.355 MiB)** across
1,684,264 triangles and 114,920 polygon parts. A 96 MiB resident cap leaves 20,599,208 bytes
(19.645 MiB) of payload headroom. Controlled 100 m placement of the same tile hashes totals
79,442,808 bytes (75.763 MiB). Both runs report 33 invalid polygons, zero limit skips and zero
missing-surface skips; the topology/height validation is unchanged. These figures describe this
source generation and cached surface, not arbitrary future regions or total driver VRAM.

With streetlamps (21 November 2026, the same cache), the cached total is 81,959,792 bytes
(78.163 MiB) against 80,842,992 bytes (77.098 MiB) with lamp placement left out: the lamps add
1.07 MiB, and 6.37 s against 6.32 s of debug-build meshing for the 81 tiles, under 1%.

The pinned single-tile KBOS fixture retains all 188 parts and uses 125,824 GPU bytes, compared
with 438,840 bytes before (71.33% less). Ground-level floors account for the triangle reduction
from 3,657 to 2,914; roof/wall topology is retained. Its latest observed opt1 CPU build was
7.58 ms including packing/indexing. A fixed 480x320 hardware capture differs from the original
by at most one RGB code value (mean absolute channel difference 0.0261/255). Both indexed
rendering and a constrained-budget focus/eviction/rebuild test passed on Apple M4 Metal.
