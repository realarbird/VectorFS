# Open ocean beyond the scenery region (proposal)

Proposed by Claude on 28 November 2026, for review. Nothing here is built.

## The problem

Scenery water comes from the 81 z14 OpenFreeMap tiles round the airport (`VectorRegion::around`,
about 8 km each way). Past them the terrain's photograph shows, and over open sea the photograph's
water is darker and flat. From a coastal approach the join reads as a straight line across the sea
(KBOS 04R in calm air, on the M5 sign-off page). Inland the same edge falls on land, where the
photograph carries on unnoticed; it is the open sea that gives it away.

## Proposal

A second, fixed region for open ocean only: the 3 by 3 z10 OpenFreeMap tiles round the airport,
some 90 km across at Boston's latitude, which holds the 9 by 9 z14 region with room on every side.

- **Content.** Only `water` features of class `ocean`. Lakes and rivers stand at heights the
  ground decides, which a far mesh would need the terrain for; the sea is at sea level. Rivers'
  mouths and lakes beyond the region keep the photograph, as now.
- **Level.** Meshed flat at the level the near region already gives the sea, `SEA_LEVEL_M`
  (1.5 m over mean sea level, about high water, so tidal flats don't show the photograph), on the
  same geoid, so the two meet level.
- **No overlap.** Each far polygon is clipped to outside the near region's rectangle in Web
  Mercator (four half-plane cuts, keeping the parts above, below, west and east of it), so the
  near tiles' sea, with its surf and its exact shore, is never drawn twice. The two meet along
  the rectangle's edge, at one level.
- **Drawing.** Through the scenery pass's water pipeline: the same ripples, whitecaps, sun glitter
  and reflections. No surf: z10 shores are simplified, and surf belongs to the near shore.
- **Precision.** Each z10 tile meshes relative to its own centre, as z14 tiles do, and triangulates
  with earcutr under the same vertex and topology budgets.

## Requests

Nine tiles, 90 to 250 KB each at Boston (the z10 tile there is 93 KB and holds one ocean polygon of
about 1 500 vertices), so a few megabytes at most: one more bounded download well inside
OpenFreeMap's 3 000 tiles or 50 MB per download. It goes through the same client as the z14
region: the same host check, user agent, rate and concurrency gates, cache and region ledger,
counted as its own fixed region. The design note's rule that larger coverage needs a separately
approved source is why this is a proposal: it extends the approved source to a second, small,
fixed region at z10, for ocean only.

## Tests

- Clipping: a far polygon covering the near rectangle comes back as its four outer parts, with
  no area inside the rectangle and the outer area unchanged.
- Level: far and near sea vertices along the rectangle's edge lie at one height.
- A tile with no ocean meshes nothing; a failed or refused tile leaves the photograph.
- The ledger: the far region's requests are counted, bounded, and never retried into a hidden
  second download.

## Not proposed

Lakes and rivers beyond the region, a larger near region, or water from other zooms. Each would
need heights, budgets or a source decision of its own.
