# M7 world contact materials: the pavement bake's surface tags (adapter step 5)

Claude, 7 December 2026. The live adapter proposal's step 5 names two pieces: the world's
explicit materials from the bake (`vfs-world`) and the roughness chart's binder (`vfs-sim`,
m7-roughness-chart.md). This note defines the first. The world answers `contact_material`
nowhere yet, so the two KJAC taxiways whose OpenStreetMap ways carry a `surface` tag resolve
as inferred asphalt and lose their provenance (m7-kjac-materials.md). The checks below were
frozen before any ran.

Nothing in production asks the world for a material until the adapter's contact branch, so
this changes no flight, recording or frame. It runs ahead of the proposal's review, like
step 1, and goes to Antigravity with it.

## The rule

`SurfaceSnapshot::contact_material(lat, lon)` answers an explicit material when all of these
hold, and none otherwise, so the evaluator infers the material from the canonical sample as
it does today:

- The position is finite and within the surface's range (the same test as
  `replay_identity`).
- The snapshot has an airport's pavement bake.
- At least one bake feature paves the point: its signed distance is at most zero, the test
  that makes the canonical surface asphalt there.
- Every feature that paves it is explicit (not inferred: the bake's validator already
  requires its `surface` tag to name its material) and they all name the same material,
  asphalt or concrete. An inferred feature overlapping a tagged one, or two tagged features
  that disagree, leave the point inferred.
- No runway paves it: within the runway's half width and its 45 m overruns. The runway patch
  keeps M4's priority, so nothing changes on a runway, where the material stays inferred.

The answer: the material, `inferred: false`, and a content identity. The identity is a
SHA-256 over a domain tag, the material's name, the runway patches as `replay_identity`
digests them (each patch's hash and every value's bits) and the bake's hash. So it covers the
bake's every byte and the runways that decide the priority. It's the same for every point of
one material in one surface configuration, and it's computed when the configuration is set,
so a query hashes nothing.

The surface's sample, readiness, replay identity and patch hash don't change: the runway
test is a flag set beside `resolve`'s existing arithmetic, and the patches' digest moves into
a helper `replay_identity` calls in the same order.

## Checks

1. KJAC as baked (`vfs-sim`, `ground/kjac.rs`, a new test beside the gate, over the gate's
   own query points: runway, taxiway centrelines, apron grid, intersections and outside).
   The expected answer comes from the bake by the test's own geometry: explicit, with the
   paving features' one material, where no runway's paved rectangle holds the point and
   every bake feature whose edge it's inside is tagged, and they agree; none elsewhere.
   Points within 0.5 m of a feature's edge or 2 m of a runway's paved rectangle are skipped
   and counted, as the test's frame and the world's can round differently there (the
   runway's frame uses the runway's mid latitude, the test's the bake's origin). Every
   answer must agree, at least one point must be explicit, and every explicit answer must
   carry a 64-digit lowercase hex identity, one for each material. The existing gate runs
   unchanged and must still pass; its unchecked report gives how many of the 123 tagged
   taxiway points now resolve explicit.
2. The rule's cases (`vfs-world`, on KJAC's runways and fixture-free flat tiles, with the
   bake edited in the test as `geometry_configuration_and_replay_identities_include_pavement`
   does). One untagged corridor made explicit concrete (its material and a matching
   `surface` tag): a point paved by it alone, clear of the runways, answers concrete,
   explicit; a point of it paved also by an inferred feature answers none; with a second
   corridor overlapping it made explicit asphalt, a point paved by both answers none; a
   point of it inside a runway answers none; a point 5 m beyond its edge, in the blend,
   answers none. The same surface with the runways only, and positions that aren't finite
   or are beyond the surface's range, answer none.
3. The identity: lowercase hex, 64 digits; the same at every point of one material in one
   snapshot and different between asphalt and concrete; unchanged by inserting a tile and
   in a clone (a publication); changed by a bake edit (a corridor's width, as in the
   existing identity test) and by a runway's elevation; the same in a second snapshot built
   the same way.
4. Nothing else moves: on the KJAC surface with the bake, a SHA-256 over `sample` (every
   field, by bits), `ready` and `replay_identity` at the gate's query points, and the patch
   hash, printed by check 1's test, is the same on the code before this change (the test run
   once with `vfs-world` as it was) and after. The existing surface and pavement tests pass
   unchanged.

## Results

Every check passes. The code is `SurfaceSnapshot::contact_material` (`vfs-world`,
`surface.rs`) with `Pavement::explicit_material`; checks 2 and 3 are the tests at the foot of
`surface.rs`, and checks 1 and 4 are `kjac_tagged_taxiways_answer_explicit_materials` in
`vfs-sim`'s `ground/kjac.rs`. `Pavement::parse` becomes `pub(crate)` for the surface's tests.

1. KJAC as baked: of the gate's 10 217 query points, 80 answer explicit asphalt, 9 753 answer
   none, as expected, and 384 are skipped near an edge; no disagreements. Every explicit
   answer carries one identity (`cdf00941...6053`). The gate passes unchanged, and its report
   now has 81 of the 123 tagged taxiway points resolving explicit (one of them lies within
   0.5 m of an edge, so check 1 skips it). The other 42 all lie where an untagged taxiway or
   the apron also paves the point, none on a runway (a scratch count, not committed). That's
   the rule as frozen: an untagged feature's inferred asphalt over a tagged one leaves the
   point inferred. Whether a tag should outrank an inference there is a question for review;
   the rule wasn't changed after the result.
2. The rule's cases: a point of the concrete corridor alone answers concrete, explicit, where
   the canonical surface is asphalt; the asphalt corridor alone answers asphalt; the corridor
   with the untagged apron, with the disagreeing corridor, on the runway and 5 m beyond its
   edge answer none; so do the runways without a bake, the bake cleared by `set_runways`,
   and positions that aren't finite or are out of range. One difference in construction
   from the frozen text, which edits one of KJAC's own corridors: the test keeps KJAC's
   bake header and replaces its features with three laid out in the runway patch's own
   frame (the concrete corridor across the runway's middle, the apron over one end of it,
   the asphalt corridor parallel to the runway 100 m off it, crossing the other end), so
   every case lies well clear of every edge. The cases and their expected answers are the frozen ones.
3. The identity: 64 lowercase hex digits, one for concrete at six points and another for
   asphalt at two; unchanged by a tile, a publication and a rebuild; changed by the
   corridor's width and by a runway's elevation.
4. The surface's digest over the gate's points is `d3ed5abe...8f53` both on the code before
   this change and after. Before it, check 1 failed as it should: 80 points expected
   explicit, none answered.

Mutations caught: answering on a runway (check 2's runway case); letting an untagged feature
make no claim (check 2's apron case, and check 1); and an identity without the runways
(check 3's runway case).
