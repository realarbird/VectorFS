# M7 KJAC contact materials (slice 1)

Claude, 7 December 2026. Test-only, like the rest of M7. flight-model-m7.md ("Ground
acceptance before tuning") asks that KJAC runway, taxi, apron and outside-pavement queries
agree between the contact material resolver and M4's source priorities, with explicit
concrete and dirt validated on synthetic fixtures until an airport has licensed material
data. The explicit materials already are (`ground/material.rs`'s tests: concrete and dirt
carry their own identity and override, inherit nothing across classes, and fail closed
without an identity). This note defines the KJAC queries; it was written, and the checks
below frozen, before any of them ran. Antigravity reviews it.

## The sources

- The runway: `airports::find_airport("KJAC")`'s runways. They carry no material, so the
  world's runway patch is paved by M4's configuration, and the material is inferred.
- The pavement: the offline KJAC bake (`vfs-world/data/pavement/KJAC/pavement.json`,
  OpenStreetMap, ODbL). Each taxiway corridor and apron polygon names its own material,
  inferred or from an OSM surface tag.
- M4's priorities, from `vfs-world/src/surface.rs`: on the runway patch the runway's
  computation stands bit for bit at full weight, so a taxiway crossing it changes nothing;
  pavement paves the runway's shoulder and blend where a taxiway or apron lies; outside
  both, the ground is grass (water at or below sea level, which KJAC has none of).

## The queries

The world's surface is built as the app builds it for KJAC: `SurfaceSnapshot::set_airport`
(runways and the bake) over the fixture tiles of `vfs-world`'s surface golden test, all
resident. Each query takes the world's canonical sample and its `contact_material` and
resolves them with the frozen trainer profile (`material::resolve`). Local metres are east
and north of the bake's origin.

- Runway: along each runway's centreline every 25 m from threshold to end, on the
  centreline and 1 m inside each edge. Expected: asphalt, inferred.
- Taxiway: along each bake corridor's centreline every 5 m. Expected: that corridor's
  material from the bake.
- Apron: a 5 m grid over each bake polygon, the points inside its outer ring and outside
  its holes by more than 1 m. Expected: that polygon's material from the bake.
- Intersections: the taxiway points lying on a runway (more than 1 m inside its edges and
  along its length). Expected: asphalt, and a height, normal, surface and friction equal bit
  for bit to the same query on the runways alone (`set_runways`).
- Outside: a 25 m grid over the airport's extent widened by 300 m, the points more than 65 m
  beyond each runway's ends or sides, and more than 2 m clear of every corridor and
  polygon. Expected: grass, inferred.

Every query must be resident (not stale) and resolve; on each, the material must be the
expected one; an inferred material must keep the world's canonical friction (asphalt 0.78,
grass 0.42) and carry no identity, and an explicit one must carry its identity. Reported:
the number of queries of each kind, any disagreement, and, not gated, whether the bake's
corridors with an OSM surface tag resolve as explicit. The world doesn't yet answer
`contact_material` (the trait's default, None), so every query here is inferred from the
canonical sample, and the tag's provenance is expected to be lost; that is the live
adapter's work, still open.

## Results

Not yet run.
