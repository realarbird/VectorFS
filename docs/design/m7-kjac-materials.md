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

Every query agrees with its source; none is stale and every one resolves.

| Queries | Count | Material | Disagreements |
| --- | --- | --- | --- |
| Runway (01 and 19, the same strip each way) | 462 | asphalt, inferred, friction 0.78 | 0 |
| Taxiway centrelines | 921 | asphalt, as the bake | 0 |
| Aprons | 3 595 | asphalt, as the bake | 0 |
| Taxiways on the runway | 8 | asphalt; height, normal, surface and friction those of the runways alone, bit for bit | 0 |
| Outside the pavement | 5 231 | grass, inferred, friction 0.42 | 0 |

Not gated: the 123 taxiway points on the two corridors with an OSM surface tag resolve as
inferred asphalt, not explicit, as expected while the world leaves `contact_material` at its
default. Their material agrees; their provenance waits for the live adapter, which must
also carry the bake's material identity into the recording.

Since m7-world-materials.md (7 December), the world answers `contact_material` from the bake,
and the gate, unchanged, passes with 81 of the 123 tagged points resolving explicit. The other
42 lie where an untagged taxiway or apron also paves the point, which that note's rule leaves
inferred.

The bake's materials are all asphalt (29 taxiways and 2 aprons inferred, 2 taxiways
tagged), and the world's canonical surface has no concrete, so a concrete feature would
resolve as inferred asphalt; the test reads each feature's material from the bake and would
report that disagreement. A mutation is caught: the same queries on the world without its
pavement find 916 of the 921 taxiway points and all 3 595 apron points grass.

The test is `ground/kjac.rs`, in `vfs-sim` with `vfs-world` as a development dependency
(`vfs-world` already takes `vfs-sim` the same way for its golden tests).
