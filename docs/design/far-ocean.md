# Open ocean beyond the scenery region

Proposed by Claude on 28 November 2026. Antigravity approved it the same day with one revision:
cut the far mesh along the z14 grid, for the Earth's curvature (under **Curvature** below). Built in
`crates/vfs-world/src/vector` (the region and the decoding) and `crates/vfs-scenery` (`build_far_sea`).

## The problem

Scenery water comes from the 81 z14 OpenFreeMap tiles round the airport (`VectorRegion::around`,
about 8 km each way). Past them the terrain's photograph shows, and over open sea the photograph's
water is darker and flat. From a coastal approach the join reads as a straight line across the sea
(KBOS 04R in calm air, on the M5 sign-off page). Inland the same edge falls on land, where the
photograph carries on unnoticed; it is the open sea that gives it away.

## Design

A ring of open ocean round the near region: the 3 by 3 z10 OpenFreeMap tiles round the airport
(`VectorRegion::around_with_far_sea`), some 90 km across at Boston's latitude. The ring holds the
9 by 9 z14 tiles with room on every side, as they reach 4.5 z14 tiles, under a third of a z10 tile,
from their middle.

- **Content.** Only `water` features of class `ocean`, and only the water layer of a z10 tile is
  decoded. Lakes and rivers stand at heights the ground decides, which a far mesh would need the
  terrain for; the sea is at sea level. River mouths and lakes beyond the region keep the
  photograph, as now. An ocean marked intermittent or a tunnel is left out, as in the near tiles.
- **Level.** Flat at the level the near region already gives the sea, `SEA_LEVEL_M` (1.5 m over
  mean sea level, about high water, so tidal flats don't show the photograph), with the near sea's
  `WATER_LIFT_M` and on the same geoid, so the two meet level. It needs the geoid alone, not the
  elevation, so a far tile never waits for the ground and is never rebuilt when it refines.
- **Curvature.** A z10 tile is some 29 km across at Boston. A triangle that size, its corners on the
  ellipsoid, sags under it by L²/8R, about 16 m, and a 16 km chord along the near region's edge by
  about 5 m (Antigravity's review). So each far triangle is cut along the z14 grid, each cell a z14
  tile's square, and every vertex is set on the ellipsoid at its own latitude and longitude, facing
  its own up. No piece is then wider than a z14 tile, and between its vertices the sea sags some
  13 cm at most across a cell's diagonal, as a near tile's own sea does.
- **No overlap.** The cells of the near region's z14 tiles are left out of the cut, so the near
  tiles' sea, with its surf and its exact shore, is never drawn twice. The two meet along the
  cells' edges, and a far cell's corners lie exactly where the near tiles' corners do.
- **Drawing.** Through the scenery pass's water pipeline: the same ripples, whitecaps, sun glitter
  and reflections, at the open sea's fetch. No surf: z10 shores are simplified, and surf belongs to
  the near shore.
- **Precision and budgets.** Each z10 tile meshes relative to its own centre, as z14 tiles do, and
  triangulates with earcutr under the same triangle budget. A z10 coast is one polygon round a
  whole bay: round KBOS 2 201 vertices with 24 islands, and 3 013 with 16 over Massachusetts Bay,
  over a near tile's 2 048. So a far polygon may have up to 8 192 vertices
  (`FAR_SEA_POLYGON_VERTICES`) and its tile 160 million ring tests (`FAR_SEA_TOPOLOGY_TESTS`, the
  checks costing the square of the vertices); those two took 65 and 37 ms to mesh. Simplified,
  their islands touch the shore or one another at a shared vertex (twelve times), which a
  building's footprint may not do: in the far sea rings may touch at a vertex but not cross, and
  as earcut merges the shared vertices, the triangulation is held to the polygon by its area and
  its triangles' places, not by its count. A coast over these is left out and counted limited, and
  the photograph shows there, as before.
- **Room on the GPU.** The scenery's GPU budget (96 MiB) gives way farthest first, and Boston's
  buildings fill it (14 tiles waiting at KBOS), so the far sea, the farthest, would never be drawn.
  Far-sea tiles stand ahead of every building tile for room instead (`standing` in pass.rs): KBOS's
  six with sea hold about 360 KB.
- **A newer planet.** OpenFreeMap publishes a new planet now and then. The stream keeps serving a
  cache's tiles from the planet it was filled from, but by design never fills a missing tile from
  it once a newer one is out, and the app never took the newer one: a cache filled before then
  gave no tiles at all for anything new, the far sea's here or a new airport's. The app now takes
  the newer planet for the whole region the first time a tile can't be had for that reason, once
  per region, so its tiles stay of one planet; the region's ledger counts the download again.

## Requests

Nine tiles, 90 to 250 KB each at Boston (the z10 tile there is 93 KB and holds one ocean polygon of
about 1 500 vertices), so a few megabytes at most. As Antigravity recommended, they share one region
with the 81 z14 tiles: one download of 90 tiles, some 10 to 15 MB, well inside OpenFreeMap's 3 000
tiles or 50 MB per download, through the same stream, client, host check, user agent, rate and
concurrency gates, disk cache and region ledger. The region's fingerprint changes with its keys, so
the 90-tile region keeps a ledger of its own. The design note's rule that larger coverage needs a
separately approved source is why this was a proposal: it extends the approved source to nine fixed
z10 tiles, for ocean only.

The stream asks for tiles by how far their middles lie from the aircraft, in z14 tile widths, so
the far tiles come after the near ones at the airport, and the sea under an aircraft out over it
comes first.

## At KBOS

`measure_region KBOS far` (release, idle): the six far tiles with sea mesh 17 044 triangles in
0.14 s, 360 KB on the GPU; the whole 90-tile region meshes in 2.7 s. A calm 04R approach on
lavapipe, given time to settle, shows the bay, the harbour's islands and Massachusetts Bay to the
horizon, where the M5 sign-off frame had a straight edge. That frame was taken 45 s in, with 11 of
the 81 tiles drawn: much of its edge was the mesher's progress rather than the region's.

## Tests

- Clipping: an all-sea far tile covers every cell outside the near region once and no cell inside
  it, its drawn area that of the open cells (`the_far_sea_rings_the_near_tiles_at_their_level`).
- Level and curvature: every far vertex lies at the near sea's 1.75 m; no edge is wider than a
  cell's diagonal, and no triangle's middle sags more than 15 cm; at the near region's corners the
  far and near sea meet within 2 cm in height.
- A coast of 3 000 vertices and an island touching the shore at a vertex mesh in the far sea,
  round the island, and are refused in a near tile (`a_far_coast_may_be_long_and_its_islands_may_touch_it`);
  far tiles stand ahead of buildings for GPU room (`the_far_sea_stands_ahead_of_every_building_for_room`).
- A far tile's lakes, rivers, ponds and intermittent ocean mesh nothing; a z14 tile is no far tile
  (`a_far_sea_tile_draws_only_its_ocean`); the worker builds a far tile round the near region it
  was given (`the_worker_builds_the_far_sea_round_its_near_region`).
- The region: 81 near and 9 far tiles in one region with its own fingerprint, wrapping at the
  dateline and stopping at the pole; zooms 11 to 13 refused; far tiles wanted as themselves
  (`the_far_sea_rings_the_region_in_one_download`); only the water layer decoded
  (`a_far_sea_tile_keeps_its_water_alone`); far tile URLs approved only inside z10's world.

## Not built

Lakes and rivers beyond the region, a larger near region, or water from other zooms. Each would
need heights, budgets or a source decision of its own.
