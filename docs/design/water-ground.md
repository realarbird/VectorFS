# Ground under drawn water (proposal)

Proposed by Claude on 29 November 2026 and approved by Antigravity with revisions, which the
build takes: the floors live in a store of their own (`vfs_world::WaterFloors`) shared by the
scenery and the terrain, outside `SurfaceSnapshot`, so the surface's revision and every pinned
snapshot stay as they were; the terrain applies them to its grid and to the edge samples its
normals read across a node's sides (`mesh::build`'s `padded`), in tile-local units with a box and
an 8 by 8 cell index per tile; every class of drawn water holds its ground; and the 3 m pier rule
is judged per grid point. Nodes coarser than z14 keep their ground. Built on the lane; the Fort
Point view now shows the channel's water along its length. Once the piers' areas were decoded and
drawn as decks of their own, the pier rule went, as the proposal said it would: the sea holds all
its ground under it.

## The problem

The scenery draws water from the vector tiles' polygons (`mesh.rs`): the sea flat at 1.75 m over
mean sea level, a lake flat at its lowest shore, a river a quarter metre over the lowest ground
within 15 m of each vertex. The terrain draws the elevation as it is. Where the elevation stands
above the water drawn over it, the terrain hides the water and the photograph shows instead.

Fort Point Channel, Boston (z14 4958/6060), seen from 150 m (`--capture-airport --airport KBOS
--view fortpoint:42.3460,-71.0480,330,150,-25`), is mostly the photograph's dark green with drawn
water in patches. Terrarium's z14 elevation there is a smooth interpolation that doesn't follow
the channel: its low trench runs some 20 to 30 m west of OpenStreetMap's outline, and over the
channel's polygon (class `river`) the ground is 1.00 m at the 10th percentile, 1.88 m at the
median and 3.70 m at the 90th, with 55% of it above the sea's 1.75 m. The harbour's `ocean`
polygons have 25% of their area above 1.75 m. That is mostly piers built over the water, whose
ground ought to show, and some of it is the same mismatch along the wharves.

Water can't simply be drawn higher. The sea meets the channel at shared vertices, so a channel
lifted to cover its ground would step up from the sea. A river's level per vertex already follows
its lowest nearby ground: lifted to a high percentile of the ground under it, it would buckle
with the elevation's bumps.

## Options

1. **Pull water towards the eye** in its vertex shader, a few metres along each ray. It covers
   bumps seen from above but not at grazing angles (a 2 m bump at 5 degrees is 23 m deep along
   the ray), and it draws water over anything that close behind it: tree crowns and walls by the
   bank, deck sides. Rejected.
2. **Lower the terrain where WorldCover says water.** WorldCover's 10 m classes don't match
   OpenStreetMap's banks, so the terrain would dip into trenches beside the drawn water. It is
   also fetched only near the eye. Rejected.
3. **Hold the drawn ground under drawn water** (proposed). The terrain's height grid
   (`SurfaceSnapshot::height_grid`, which the terrain nodes are built from) is held at or under
   the water's own height, less `WATER_FLOOR_M` (0.1 m), wherever the scenery draws water. The
   levels are the water triangles' own, interpolated, so the ground meets the water where the
   bank is. `sample`, `sample_height` and physics are unchanged: the scenery's river levels
   sample the ground as now (a river level that saw its own lowered floor would sink 0.1 m with
   every build), and nothing flies on water.

## Proposal

- **Water floors.** The scenery worker hands each built near tile's water triangles (positions on
  the ellipsoid, heights over mean sea level), less surf, to a new `WaterFloors` store shared
  with the terrain: per z14 tile, the triangles and a hash of them, replaced whole when the tile
  is built again, dropped when it leaves the region. The far sea stays out: its terrain is deep
  under it already.
- **The height grid.** `height_grid(key, size)` takes, at each grid point inside a floor
  triangle, the lower of the elevation and that triangle's height there less `WATER_FLOOR_M`.
  The triangles are bucketed per z14 tile; a grid point finds its tile's bucket and tests its
  triangles, as the runway patches are tested now. A terrain node's identity takes the hashes
  of the floors it overlaps, as it takes the runway patches', so it is built again when they
  change and not otherwise. A tile built again with the same water keeps its hash, so the
  terrain does not churn.
- **Edges.** A grid point just outside a polygon keeps its ground, so the terrain between it and
  the first point inside slopes from the bank down under the water's edge. That is the bank the
  photograph shows; it rises from under the water rather than standing proud of it.
- **Piers.** Piers mapped as `man_made=pier` lie inside the sea's polygon and their ground would
  be held under the sea. To keep them, the scenery leaves out of the floors any water triangle
  whose middle lies within a pier's area (transportation `pier` polygons, not decoded yet; until
  they are, the floors take the sea only where its ground is within 3 m of the water's height,
  so piers and wharves standing higher keep their ground).
- **Tests.** The height grid under a river triangle is held 0.1 m under the water and unchanged
  outside it; the same triangles rebuilt leave every node's identity alone; `sample_height` is
  unchanged everywhere. A GPU test from 150 m over a channel with its ground 2 m over its water
  sees water, not ground. The Fort Point view is the look check.

## Cost

A height grid point does one bucket lookup and a few triangle tests; the runway patches do the
same. The floors for KBOS's near tiles are some 40 000 triangles at most (the near tiles' water
runs). Memory: a few MiB.

## For review

Whether to hold the ground for every water class or only the sea and rivers. Lakes already lie
at their lowest shore, so their ground can't stand much above them. Also, whether the 3 m pier
rule is acceptable until piers are decoded.
