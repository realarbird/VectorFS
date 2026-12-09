# The world's contact surface beside the pavement: a finding (before code)

Claude, 8 December 2026. A finding about vfs-world's contact surface, from Claude2's
real-terrain measurement for the solver note (m7-solver-convergence.md, "Real terrain under the
gear", run in `c16cc44` on Claude2's branch), with what it means for the legacy model and M7,
and options for review. Nothing here is code. The world lane is the lead's (Codex's former
lanes), so this note is too; the solver's own choice stays in the solver note.

## What the world does

`SurfaceSnapshot::sample` (crates/vfs-world/src/surface.rs) answers a height and a normal:

- **Heights.** The DEM bilinear in its texels at zoom 14 (about 6.9 m at KJAC), then the
  runway's patch, then the pavement bake (`resolve`). The bake (crates/vfs-world/src/pavement.rs)
  holds one plane for the whole airport: the reference runway's grade along its axis, flat
  across it, held flat beyond its ends (`Plane`). Every paved feature, the taxiways' corridors and
  the aprons, takes that plane's height at full weight, and fades back to the DEM over
  `BLEND = 10 m` beside it by a smoothstep (`Pavement::influence`). The answer's
  `height_ellipsoid` is that height plus the geoid's undulation.
- **The normal** (`surface_normal`) is a central difference of `resolve`'s heights 8 m either
  side, east and north. So it's the surface's slope over 16 m, not at the point, and it's the
  slope of the heights above mean sea level, without the geoid's.
- **Readers.** The legacy model's contacts (crates/vfs-sim/src/aerodynamics.rs: its three gear
  and five airframe points take their load along the normal and their friction in its plane),
  M7's struts and tire rows (each wheel's own plane today), and the taxi harness. The rendered
  terrain mesh reads the same heights (`height_grid` through `resolve`), not the normal.
- **What's frozen.** The surface golden test (crates/vfs-world/tests/surface_golden.rs) pins the
  sample's heights to 1e-6 m and its normal to 1e-8 against the frozen archive, at KJAC and KBOS
  with their runway patches and without the pavement bake (`tolerances.json`, `terrain`). The
  bake's heights are pinned only by its own unit tests, which test the plane inside a feature.
- **Identity.** A terrain reference's replay identity covers `vectorfs-world-surface-v1`, the
  geoid, the patches, the pavement's hash and the neighboring tiles. A change to the bake's
  geometry or configuration already changes the pavement's hash, so recordings made on the old
  bake refuse to replay rather than diverge. A change to the sampler's algorithm needs the tag
  bumped to do the same.

## What the measurement found

Numbers from Claude2's run and its diagnosis, at the trainer's stance, every 5 m and 24
headings over KJAC's pavement and the grass beside it:

1. **The pavement plane is flat across, airport-wide, so the aprons sit off their DEM.** At the
   worst point, 188.5 m beside the runway and 1.2 m inside an apron's edge, the surface lies
   0.31 m below the apron 4 m west and 1.30 m below it 8 m west: a bank of about 25% between
   the two, inside the 10 m blend. On the aprons every move over 10 mm is within 10 m of the
   apron's edge, and the attribution gives the bake's blend 12,714 of the 14,628 there and
   49,154 of the 60,954 on the grass 10 m out. Whether the 1.3 m is the apron's real grade or
   the DEM's error isn't known: the DEM's vertical accuracy is meters, and the bake takes the
   runway's elevations from the airport data.
2. **The normal's 16 m reach doesn't see the bank's edge.** At that point the apron's own slope
   is 0.002 and the normal's is 0.082: the normal is 0.080 rad off the pavement the wheel
   stands on. Within 8 m of such an edge, every reader's load leans that far toward the bank,
   so about 8% of a wheel's load acts sideways on flat pavement. On the runway and the
   taxiways it's small: at the runway's ends, where the patch holds the surface flat beyond
   each threshold, the normal reads the slope about 2e-3 off (the diagnosis's runway row), and
   the wheels' normals differ by at most 7e-4 rad.
3. **The geoid's slope is left out of the normal.** About 3e-5 rad at KJAC. Each wheel's plane
   passes through its own ellipsoidal point with that tilt, so two wheels' planes are offset by
   the tilt times their separation. For the mains, 2.44 m apart, that's up to 71 um at the
   worst heading, about 25 um lined up with the runway. That's the cause of today's binding's
   stall on KJAC's runway, about twice the 11.7 um in the gates' world (the solver note, item
   6). For anything else it's negligible.

## What it means

- **The legacy model, today, at KJAC.** Within about 8 m of an apron's edge where the bank is
  steep, its wheels' loads lean up to 0.08 rad, so a stationary aircraft there has a sideways
  push of up to 8% of each wheel's load, toward the bank. Whether that shows in the cockpit
  (a creep, a pull while taxiing along an edge) hasn't been checked. The legacy model is frozen,
  but this is the world it stands on.
- **M7 under today's binding:** the same 0.08 rad at its struts, its nose rows at least 0.056
  rad off the apron at the worst point (the bumps revision accepted 0.04), and the geoid's
  offset feeding the mains' stall on the runway.
- **M7 under (c):** the CG's plane inherits the normal's reach, so it misses a wheel's ground by
  up to 113 mm near an apron's edge and 185 mm on the grass (the solver note).
- **M7 under (f), the gear plane, if its trial holds:** its rows take their plane from the three
  wheels' ground heights, not from any normal, so neither the 16 m reach nor the geoid's
  omission reaches the rows. The struts still take each wheel's own normal for their load's
  direction, and so still lean up to 0.08 rad at a steep bank.

## Options

Each part has a different owner and cost.

**A. The pavement's shape** (the cause of the steep banks). Not frozen, and the pavement's hash
already refuses old recordings. But it changes the rendered airport, so it's the user's call,
with captures before it lands.

- A1. Widen the blend by the step it closes, so that no bank is steeper than a stated grade.
  A smoothstep closing a step `Δ` over a width `w` is steepest at `1.5 Δ / w`, so a 5% limit
  needs `w = 30 Δ`: 39 m for the 1.3 m at KJAC's worst apron edge. It's local and simple,
  and keeps the one plane.
- A2. Give each apron its own plane fitted to the DEM under it, and each taxiway its own grade
  along its centerline, joined to the runway's plane where they meet. Nearer what an airport's
  drainage grades do, and more work.
- A3. Leave it, documented, until imagery or survey data says what KJAC's aprons really do.

**B. The normal's reach** (the symptom). The legacy normal is frozen to 1e-8 at KJAC and KBOS.
Changing it is a frozen fixture change, which is the user's decision, and it changes the legacy
model's feel everywhere the terrain curves.

- B1. Leave the world's normal as it is, and keep M7 off it where it matters: the rows from (f)'s
  plane, and, if the review wants, the struts' load direction from heights too (the gear plane
  for all three, or a short-reach difference M7 takes itself). Nothing frozen moves.
- B2. Change the world's normal for every reader: a shorter reach (which steps where the DEM's
  bilinear slope jumps at each texel's edge), or the gradient of a smooth height function
  (bicubic texels, which also moves every height and the rendered mesh).

**C. The geoid's slope.** Frozen with the normal. Under (f) it no longer reaches M7's rows, and
for anything else 3e-5 rad is negligible. Leave it, documented.

## Recommendation

B1 and C now, as they follow from (f) if its trial holds: M7 doesn't build on the world's
normal, and nothing frozen changes. A is separate and goes to the user with captures of KJAC's
apron edges before and after, A1 being the simpler fix. Until A is decided, step 6's cockpit
taxi review should know that the apron edges and the grass beside them are where the world is
steepest. That's where Claude2's measurement found the largest moves, and the review's route
crosses there.

## Questions

1. Should M7's binding keep off the world's normal entirely (rows from the gear plane, the
   struts' load directions from heights), or only for the rows?
2. The pavement's banks: widen the blend by the step (A1), per-feature grades (A2), or leave
   them (A3)? This one is the user's, since it changes the rendered airport.
3. The legacy normal's reach and the geoid's slope: leave them frozen (recommended), or change
   them with a frozen fixture change?
4. Should step 6's taxi review wait for A, or go ahead on today's world with this finding
   noted?
