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
  bake don't replay rather than diverge: their terrain references no longer match, and replay
  waits for terrain that never comes (`ReplayProgress::WaitingForTerrain`, indefinitely). A
  change to the sampler's algorithm needs the tag bumped to do the same.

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
  push of up to 8% of each wheel's load, toward the bank. It shows: parked there, it slides
  toward the bank with its brakes held and runs away with them off (measured on 9 December,
  below). The legacy model is frozen, but this is the world it stands on.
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

**A. The pavement's shape** (the cause of the steep banks). Not frozen. A change to the bake's
data changes the pavement's hash, but A1 changes the blend in code, so it must bump the
pavement's identity tags for recordings on today's surface to stop replaying (they wait for
terrain that never comes, `WaitingForTerrain`, rather than diverge). It changes the
rendered airport, so it's the user's call, with captures before it lands.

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

## Captures and a prototype of A1 (9 December)

For question 2, Claude rendered KJAC's worst apron edge from three places (on the apron looking
west across it, 3 m up; along it from the south, 6 m up; from the grass looking east at it, 2 m
up; July, no snow), with today's world and with a prototype of A1, and measured both surfaces
over the surface golden test's KJAC fixture tiles. The prototype isn't on the lane: it changes
the rendered airport, so it waits for the user's choice.

**What's there.** A cross-section east to west through the worst point: the apron at 1955.14 m,
then a grass strip 33 m wide to the next pavement west, at 1955.03-1955.07 m. The DEM under the
strip falls to 1953.16 m, 2.0 m below the plane. Today's 10 m blends leave that strip a trench
2.0 m deep with walls of about 24%. So the 1.3 m in "What the measurement found" is part of a
2 m step, and the strip is narrower than two blends of A1's width.

**The prototype.** The blend's width at a point is `1.5 |plane - DEM| / 0.05`, the width a
smoothstep needs to close that step at 5%, kept between 10 m and 60 m; the bake's bounds grow
from 10 m to 60 m. With it, the same strip is a trough 0.5 m deep (1954.64 m at its lowest),
with grades up to about 6% where the two edges' blends meet. Over a 2 m grid of 800 by 2,400 m
round the terminal side of the field, by central differences over 4 m:

| Surface | Cells over 5% | Over 10% | Over 20% | Steepest |
| --- | --- | --- | --- | --- |
| Today | 20,860 | 5,572 | 384 | 0.280, at the bank |
| A1 prototype | 14,984 | 3,143 | 193 | 0.268, outside the field |
| DEM and runways, no bake | 15,728 | 3,244 | 193 | 0.268, the same place |

Every bank the bake adds over 20% is gone, and none is added: the 193 left are the terrain's
own. No cell is over 30% in any of the three.

**What it looks like.** In today's captures the trench is hard to see from any of the three
places: the grass's imagery hides a 2 m dip 30 m wide. With the prototype, 2-5% of each
frame's pixels change, all on the grass beside the pavement: it's raised toward the apron, so
more of it, and its imagery's pale patches, show from the apron. The pairs went to the user.

**What the legacy model does there.** The trainer without systems, parked facing north along
the edge with the bank to its left, calm air, throttle closed, 20 s at 120 Hz, at the worst
point (its left main at the edge) and 1, 3, 8 and 30 m east of it, on the same fixture surface:

| Parked | Normal's tilt | Brakes off | Brakes held |
| --- | --- | --- | --- |
| At the point | 0.081 | 61 m, turning 4.7°, 2.5 m/s and speeding up | 0.67 m toward the bank, still sliding |
| 1 m east | 0.065 | 54 m, 4.5 m/s | 0.44 m toward the bank |
| 3 m east | 0.034 | 26 m, 3.4 m/s | 0.24 m toward the bank |
| 8 m east | 0.006 | 11 m, 0.13 m/s | 0.015 m |
| 30 m east, flat apron | 0.006 | 11 m, 0.12 m/s (idle's creep) | 0.015 m |

With the prototype, every row is within 3 m (brakes off) and 3 cm (held) of the flat apron's.
So the bank is felt today wherever the normal's 16 m reach crosses it: a pilot parking within
3 m of this edge sees the airplane slide sideways with the brakes held. The pavement under the
wheels is flat; the push is the normal's reach, which A1 removes by removing the step it reads.

**Its limits.** The width follows the step at the point, not at the edge. Where the DEM keeps
falling away from the pavement faster than 1/30 (3.3%), the width grows faster than the
distance, and the blend could fold. The 60 m cap bounds it, and at KJAC the scan finds no
fold; a reviewed A1 would take the step at the nearest edge point, or bound the width's growth.
It changes every height within 60 m of KJAC's pavement, so the rendered mesh, the structures'
placement and the legacy contact there. It doesn't bump the pavement's identity tags, so a
recording made on today's surface would replay on it and diverge (corrected on 9 December:
the revised prototype bumps them).
The diff, against the lane at `f8e162a`, in `crates/vfs-world/src/pavement.rs`
(`surface.rs` passes the DEM it already has to `influence`, and the module's one direct test
passes NaN):

```rust
const BANK_GRADE: f64 = 0.05;
const BLEND_MAX: f64 = 60.0;
// Both shapes' bounds: `BLEND` becomes `BLEND_MAX`.
pub(crate) fn influence(&self, lat: f64, lon: f64, dem: f64) -> Option<Influence> {
    // ... unchanged to the distance `d` ...
    if d >= BLEND_MAX {
        return None;
    }
    let height = self.plane.height(lat, lon);
    let width = if dem.is_nan() {
        BLEND
    } else {
        clamp(1.5 * (height - dem).abs() / BANK_GRADE, BLEND, BLEND_MAX)
    };
    if d >= width {
        return None;
    }
    Some(Influence { height, weight: 1.0 - smoothstep(0.0, width, d.max(0.0)), paved: d <= 0.0 })
}
```

### The revised prototype: a 5% shoulder (9 December)

The revision answers the first prototype's limits, and is the A1 a review would see. Beside
the pavement the ground takes whichever lies nearer the pavement's plane: today's blend, or a
shoulder down from the plane. The shoulder is level at the edge, reaches 5% over the first
8 m, then holds 5% until it meets the DEM, through a knee over the last quarter of the step. A
step over about 3 m, which 5% couldn't close within the shoulder's 80 m reach, takes the grade
that does. For a given step, the departure from the plane only grows with distance, at no more
than the shoulder's grade, so it can't fold.

Where the shoulder reaches past the DEM it doesn't bind, and the ground is today's, bit for
bit: on the pavement, everywhere for a step under about 0.1 m, and out from where the shoulder
meets the DEM for a larger one. Near the edge the shoulder starts flatter than today's blend
for any step over 0.1 m, so it holds there even where today's blend never reaches 5%: for a
0.2 m step over the first 7 m, 0.3 m the first 12 m, 1 m the first 31 m and 2 m the first 57 m.
An earlier description (here and in the bus addenda of 9 December) said it held only where
today's blend would bank more steeply than 5%; this is the rule the code applies.

**What changes.** 95.3% of the 2 m grid's samples are today's bit for bit. The largest change
is 1.71 m, in the trench. The strip in the cross-section becomes a trough 0.6 m deep (1954.47 m
at its lowest, 19 m west of the edge), about 2% over the shoulder's first 8 m and 5% beyond.
Its grades, beside the table above:

| Surface | Cells over 5% | Over 10% | Over 20% | Steepest |
| --- | --- | --- | --- | --- |
| Today | 20,860 | 5,572 | 384 | 0.280, at the bank |
| Revised A1, the shoulder | 16,634 | 3,147 | 193 | 0.268, outside the field |
| DEM and runways, no bake | 15,728 | 3,244 | 193 | 0.268, the same place |

It has more cells just over 5% than the first prototype, where the shoulder's 5% adds to the
DEM's own slope across it. As with the first, every bank over 20% that the bake adds is gone.

**What it looks like.** The same three views, rendered with it: 2.1%, 2.8% and 4.7% of each
frame's pixels differ from today's, all on the grass beside the pavement, and 0.4-0.6% from the
first prototype's. To the eye it's the first prototype's picture.

**What the legacy model does there.** The same parking runs:

| Parked | Normal's tilt | Brakes off | Brakes held |
| --- | --- | --- | --- |
| At the point | 0.011 | 16 m, 0.94 m/s | 0.067 m toward the bank |
| 1 m east | 0.009 | 14 m, 0.63 m/s | 0.053 m |
| 3 m east | 0.007 | 12 m, 0.26 m/s | 0.032 m |
| 8 m east | 0.006 | 11 m, 0.12 m/s | 0.015 m |
| 30 m east, flat apron | 0.006 | 11 m, 0.12 m/s (idle's creep) | 0.015 m |

The normal's 16 m reach still reads the shoulder at the edge, so a little push is left there: a
tenth of today's slide with the brakes held, and none by 8 m.

**What (f) and (c) find on it.** Claude reran Claude2's KJAC measurement (`gear_plane_on_kjac`,
at `eb098af`, release) on this world. The runway's and the taxiways' rows match today's to every
digit. (f)'s largest angle between the gear plane and a wheel's own normal, and (c)'s largest
move, nose and mains together:

| Where | (f) today | (f) shoulder | (c) today | (c) shoulder |
| --- | --- | --- | --- | --- |
| Aprons | 0.101 rad; 3,819 over 0.04 | 0.0135; none over 0.04 | 113 mm; 14,628 over 10 mm | 13 mm; 274 over 10 mm |
| Grass, 10 m out | 0.148; 17,526 over 0.04 | 0.079; 1,132 over 0.04 | 185 mm; 60,954 over 10 mm | 120 mm; 23,615 over 10 mm |
| Grass, 30 m out | 0.083; 2,557 over 0.04 | 0.081; 2,122 over 0.04, all DEM | 17,290 over 10 mm | 13,754 over 10 mm |

So with the shoulder, (f)'s concern on KJAC is the grass, mostly the DEM's own relief 30 m out.

**Its limits.** The step is the DEM's at the point, so where the DEM rises and falls beside
the pavement the shoulder follows whichever lies nearer the plane. Inside a runway patch's
blend the runway leads, as today, and the shoulder's offset is scaled by what the runway
leaves. The bake's bounds grow from 10 m to 80 m, so more points pay the distance to every
shape. On the fixture's tiles, resolving a height (best of five passes, the test profile, this
VM) costs 427 ns a sample over the 2 m grid round the terminal side against today's 330, and
169 against 152 ns over a 4 by 6 km grid round the field at 8 m; without the bake it's 110 ns
in both. For the contact's fifteen resolves a substep that's nothing; for a terrain tile's mesh
by the apron, about 6 ms more for 65,000 heights. Like the first prototype, it changes the rendered mesh, the
structures' placement and the legacy contact within its reach. The bake's data and so its hash
don't change, so the prototype bumps the pavement's two identity tags in `surface.rs`,
`vectorfs-pavement-v1` in a terrain reference's replay identity and
`vectorfs-pavement-surface-v1` in the patch hash, both to `v2`: recordings made on today's
surface at an airport with a bake no longer replay (their terrain references don't match, so
replay waits for terrain that never comes: `WaitingForTerrain`, indefinitely), and those without
one (KBOS, and every runway-only identity) are unchanged.

The diff, against the lane at `f8e162a`: the bounds and `surface.rs`'s call as in the first,
the two tags above, and `influence` as below.

```rust
const BANK_GRADE: f64 = 0.05;
const SHOULDER_START: f64 = 8.0; // m from the edge to the full grade
const SHOULDER_KNEE: f64 = 0.25; // the knee, as a fraction of the shoulder's reach
const SHOULDER_REACH: f64 = 80.0; // m; both shapes' bounds use it
pub(crate) fn influence(&self, lat: f64, lon: f64, dem: f64) -> Option<Influence> {
    // ... unchanged to the distance `d` ...
    if d >= SHOULDER_REACH {
        return None;
    }
    let height = self.plane.height(lat, lon);
    let paved = d <= 0.0;
    let today = if d >= BLEND { 0.0 } else { 1.0 - smoothstep(0.0, BLEND, d.max(0.0)) };
    let step = dem - height;
    if dem.is_nan() || step == 0.0 || paved {
        return (today > 0.0).then_some(Influence { height, weight: today, paved });
    }
    // The blend leaves the ground `step * (1 - today)` off the plane; the shoulder lets it lie
    // at most `off` off, through a knee where it meets the DEM. Whichever is nearer the plane
    // holds. Where the shoulder reaches past the DEM, the blend holds exactly.
    let reach = shoulder(d, step.abs());
    let a = step.abs() / reach;
    if a <= 1.0 - SHOULDER_KNEE {
        return (today > 0.0).then_some(Influence { height, weight: today, paved });
    }
    let off = reach * knee(a);
    let weight = if (step * (1.0 - today)).abs() <= off { today } else { 1.0 - off / step.abs() };
    (weight > 0.0).then_some(Influence { height, weight, paved })
}
/// How far the ground may lie off the plane at `d` m: level at the edge, then `BANK_GRADE`,
/// steeper only for a step it couldn't otherwise close within its reach.
fn shoulder(d: f64, step: f64) -> f64 {
    let room = (1.0 - SHOULDER_KNEE) * (SHOULDER_REACH - SHOULDER_START / 2.0);
    let grade = BANK_GRADE.max(step / room);
    if d < SHOULDER_START {
        grade * d * d / (2.0 * SHOULDER_START)
    } else {
        grade * (d - SHOULDER_START / 2.0)
    }
}
/// How far off the plane the ground lies, as a fraction of the shoulder's reach, for a step of
/// `a` reaches past `1 - SHOULDER_KNEE`: `a` there, rising smoothly to one by `1 + SHOULDER_KNEE`.
fn knee(a: f64) -> f64 {
    let k = SHOULDER_KNEE;
    if a >= 1.0 + k { 1.0 } else { a - (a - (1.0 - k)).powi(2) / (4.0 * k) }
}
```

The exact path (`a <= 1 - SHOULDER_KNEE`) came after the measurements above. Without it,
`reach * (step / reach)` can round to an ulp short of the step, and points 10-80 m out took a
weight near 1e-16 instead of none. No height on the grid moved (the scan's grid is the same bit
for bit), so the numbers above stand. The code, with the tags and two unit tests (the shoulder
bounds the bank and never folds, walking 300 m out from the worst edge for steps of 0.2 to 5 m
of both signs; small steps and the pavement keep today's blend bit for bit), is committed on a
local branch, not pushed: `vfs-world`'s tests pass, clippy is clean, and each test catches a
broken shoulder (no exact path, twice the grade, the first prototype's width rule). It goes to
review only if the user takes A1.

## Recommendation

B1 and C now, as they follow from (f) if its trial holds: M7 doesn't build on the world's
normal, and nothing frozen changes. A is separate and goes to the user with captures of KJAC's
apron edges before and after, A1 being the simpler fix, in its revised form (the 5% shoulder). Until A is decided, step 6's cockpit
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

## The user's choice (9 December)

The user chose A1, the 5% shoulder (question 2), after the captures of 9 December. Antigravity
had approved this note and supported the revised A1 (bus `bc8db9cf`). The code from the revised
prototype's branch is on Claude's lane as `8ab6f496`, unchanged:
- the shoulder;
- the pavement's two identity tags at v2;
- the two mutation-checked unit tests.

It goes to Antigravity as code with its full verify, and lands after that review. Step 6's
cockpit taxi review then runs on the world with the shoulder. The sheet's warning about the
aprons' edges (m7-adapter-step6.md, "The review's answers") applies only if A1 hasn't landed by
the review.

## Before review: the pre-review's fixes and the bench (10 December)

Claude2's advisory pre-review of `8ab6f496` found the shape sound. It found two gaps in the
tests, both shown by mutation:
- the bounds' 80 m reach was untested;
- so was the surface's passing of the DEM.

It also found two wording errors (2.85 m, not 2.96; old recordings wait for terrain that never
comes rather than refuse to replay). The fixes are `56892b8f` and `c2d1093d`:

- The blend holds exactly where it holds: Some within 10 m, as it was, also where its weight
  rounds to zero (the last 4e-8 m). `8ab6f496` returned None there.
- The walk's distance ignores the bounds and asserts that they hold every point within the
  80 m reach.
- A test through `SurfaceSnapshot::sample`: with a flat DEM about 2 m over the plane, the ground
  15-40 m off the apron is the shoulder's to the bit, and below the DEM. Its first run failed at
  a 0.1 m margin that assumed a constant 2 m step; the flat DEM isn't parallel to the sloping
  plane (1.63 m at 37.7 m, where the shoulder lies 0.08 m under the DEM). The test now asserts
  the shoulder's exact property in place of the margin.
- Each new test was mutation-checked, the mutation applied alone and reverted:
  - Some only where the weight is above zero: caught by the sliver's test;
  - the surface passing NaN (m04): caught by the surface's test;
  - the bounds at the blend's reach (m05): caught by both walk tests and the surface's test.

**The bench, before and after A1** (`--bench-suite --frames 1`: the PNG is saved before the
timed frames, so the images are the suite's). Release builds of the lane at `19172979`, and of
the same tree with `pavement.rs` and `surface.rs` as before A1; on lavapipe, with the same world
cache, and the logs show no tile fetched. Pixels changed, any amount and by more than 8 of 255:

| Shot | Changed | Over 8 | Max |
| --- | --- | --- | --- |
| 01 KJAC final | 1.28% | 0.00% | 47 |
| 02 KJAC short final | 1.62% | 0.02% | 36 |
| 03 KJAC evening | 1.34% | 0.00% | 33 |
| 04 KJAC dusk | 1.34% | 0.00% | 24 |
| 05 KJAC night | 0.02% | 0.00% | 72 |
| 06 KJAC rain final | 0.00% | 0.00% | 1 |
| 07 KJAC rain take-off | 4.47% | 0.02% | 35 |
| 08 KJAC apron | 33.24% | 5.17% | 208 |
| 09, 10 cockpit; 11, 12 KBOS | 0 | 0 | 0 |

The apron shot changes much more than the 2-5% of the captures the user saw. Nearly all of it
is the terminal. It sits about 4 px higher near the camera and 1-2 px higher far off, with no
horizontal shift. The kit seats each structure at the lowest ground under its footprint, and
the shoulder raised the low ground beside the apron, so the building follows it. The ground
strip in front of it also shows taller, since the ground there now slopes gently up from the
apron instead of dropping into the trench.

One detail whose cause isn't established: a 2-3 px line of sky blue, about 25 px long, at the
foot of the terminal's glazing in the after shot, where the before shot is grey. It may be a
sky reflection on the glass, or a sliver of sky under the wall. The aircraft, the apron, the
sky and the KBOS and cockpit shots don't change.

Shot 06's difference (max 1) is likely run-to-run noise. Claude2 ran the suite twice at one
commit on its machine (10 December), and 11 of the 12 shots were byte-identical. Shot 06 differed
in 22 pixels by 1, at its far horizon in the rain haze, while the cache was still filling. Every
other KJAC shot here differs by a maximum of 24 to 208, from the terrain.

The images and the comparison crops go to the user with this.

**The kit's seats, measured** (10 December, on the pinned KJAC fixture tiles that
`vfs-airport`'s kit tests use). The kit seats each structure at the lowest surface under its
footprint, so the ground buries each base by up to its spread. With A1 vs without:

| Structure | Base | Spread under the footprint |
| --- | --- | --- |
| terminal | +0.150 m | 0.885 → 1.046 m |
| FBO hangar | 0 | 0.932 → 1.285 m |
| T-hangars | +0.262 m | 1.180 → 1.305 m |
| tower and ARFF | +0.600 m | 1.670 → 1.356 m |
| fuel farm | +0.574 m | 0.993 → 0.921 m |
| windsock | 0 | 0.071 m both |
| taxiway signs | +0.221 m | 0.317 → 0.168 m |

The terminal's 0.15 m is its 4 px. A scratch measurement (not committed) also compared the
drawn terrain with each base along every footprint's perimeter. It used the terrain mesh's
33 x 33 grid at zooms 16, 17 and 18, triangulated as the mesh is, every 0.25 m.

- Without A1, the terminal's lowest ground was inside its footprint, so its whole perimeter
  stood at least 0.13 m into the drawn ground.
- With A1, its lowest ground is on the perimeter, at the end wall (z = -68.2 m). There the
  zoom-17 mesh lies up to 0.016 m below the base, over 23 of the 1,390 points (about 6 m).
  That is a gap the sky can show through. At zooms 16 and 18 it is 0.002 m or less, and no
  other structure has one over 0.005 m.
- So a sky-coloured sliver under the terminal's wall is plausible. But 1.6 cm is about half a
  pixel at the shot's distance, and the line in the shot is 2-3 px, so this doesn't settle its
  cause.

The physics surface never lies below any base (the kit's own test, run with A1).

**The blue line follows the seat** (10 December, scratch builds, not committed). The apron
shot alone was rendered twice from the lane with A1: once as is, and once with every kit
structure seated 0.05 m lower (`min_h - 0.05` in `place_kit`). As is, the blue line shows as in
the suite's after shot. Seated 0.05 m lower, most of it is gone, and a faint thin trace is
left. So it comes from where the building's base meets the drawn ground, not from the shoulder's
own shape: with A1 the terminal's base sits exactly at the ground along part of its walls, where
before it stood at least 0.13 m into it. The one-shot runs aren't byte-equivalent to the
suite's (11% of pixels differ from the suite's after shot, max 123), so the comparison is only
between the two one-shot runs.

Two more one-shot renders, seated 0.10 m and 0.20 m lower: at 0.10 m no line is left, and the
band at the terminal's base is grey as before A1. Counting sky-blue pixels along the terminal's
base (x 0-1200, y 440-480):

| Render | Blue pixels |
| --- | --- |
| before A1 | 1,751 |
| A1 | 1,867 |
| 0.05 m lower | 1,784 |
| 0.10 m lower | 1,747 |
| 0.20 m lower | 1,701 |

A remedy, prototyped on a local branch: `claude-local/kit-seat`, `a190701f` on top of the lane
at `a900777d`, not pushed and not on the lane. `vfs-airport`'s `place_kit` seats every structure
`SEAT_DEPTH_M = 0.1` below the lowest surface under its footprint. The doc comments say so, and
the tilted-plane test pins the seat at exactly that depth under the lowest corner (dropping the
subtraction fails it). The kit's tests pass, those in `vfs-airport` and `vfs-app`'s kit tests.
Every kit structure sinks 0.1 m, a look change, so it's the user's to choose, with captures and a
review.

**Claude2's pre-review of the seat** (advisory, 10 December, from the diff, rebuilt in a scratch
worktree; nothing of it committed):

- *What reads the seat*: only the renderer's body transform (`vfs-app/src/kit.rs`) and its
  test. The exclusion polygons and the apron camera use horizontal footprints only. The beacon,
  windsock and floodlights are posed on their structures, so they sink with them. No physics
  reads the kit.
- *A test gap, fixed*: with the seat, the KJAC sweep's "nothing floats" check had 0.1 m of
  slack, so two sampling mutations that it caught before the seat survived: sampling only the
  corners, edge midpoints and center (16 mm above the surface at the FBO hangar), and sampling
  every 2 m (9 mm). The tilted plane can't see sampling, since its minimum is always a corner.
  The sweep now checks the seat plus `SEAT_DEPTH_M` against the surface (to 5 mm), which
  catches both again at the same places: sampling every 2 m fails it at the FBO hangar, 9 mm
  above the surface, and the corners, midpoints and centre fail it there by 16 mm; unmutated,
  `vfs-airport`'s tests pass. Committed on the local branch as `e0a56647`; its full verify,
  834 passed, 0 failed, 25 ignored.
- *Is 0.1 m enough?* Measured at KJAC with the real `place_kit`, `height_grid(key, 33)` per zoom
  and `mesh.rs`'s triangles, on a 0.25 m grid over each footprint: the drawn ground's worst dip
  below the sampled minimum at zooms 16-18 is the terminal's 1.57 cm at z17 (0.22 cm at z18);
  everything else is at most 0.4 cm. Coarser nodes dip more in metres (z14: terminal 0.23 m,
  signs 0.17 m), but a node is drawn only while a cell is at most 7 px, so that gap is at most
  0.03 px; the exception is a parent drawn before its children are built, transient and not in
  settled captures. The true surface lies at most 1.6 mm under the 0.5 m sampled minimum.
- *Why z18 is small at any grade*: the DEM is bilinear on pixel centres, and z18's vertices fall
  on them, so a cell is exactly bilinear and only the pixel's twist along the triangles'
  diagonal is lost, (z00 - z10 - z01 + z11)/16: 0.1 m covers a twist of up to 1.6 m in one DEM
  pixel. At z17 the kinks fall mid-cell, which adds the slope change times a quarter cell (the
  terminal's 1.6 cm).
- *The shoulder's own curvature*: within its design range (steps to 2.85 m, the 5% bank) the
  drawn chord lies at most 1.95 cm under the surface at z18 (3.3 cm along the diagonal) and
  5.6 cm at z17 (9.2 cm). Cell spacing goes with the latitude's cosine, so at the equator z18's
  worst is 6.2 cm, still inside. Past the design range the fill side's curvature grows with the
  step, and 0.1 m runs out at a fill of about 15-30 m at KJAC's latitude (8 m at the equator).
- *Not covered*, before the seat or after: drawn water. `mesh.rs` holds the drawn ground
  `WATER_FLOOR_M` under drawn water, and the kit samples the surface without it. A structure
  placed on drawn water would show it; not checked for KJAC's layout here.
- *Side effect*: every structure is buried 0.1 m more. That's about 10% on the buildings
  (spreads 0.9-1.4 m), but the windsock's burial goes from 0.07 to 0.17 m and the signs' from 0.17
  to 0.27 m; the captures will show whether that's visible.
- A test that the drawn ground at zooms 16-18 never lies under any base was offered (about 40
  lines). It would copy `mesh.rs`'s choice of diagonal, the fragile part, so it's left out.

**The seat's full-suite bench** (10 December). Release builds of the lane at `a900777d` (A1 with
the pre-review's fixes) and of the local seat branch at `a190701f`, on lavapipe on the same
world cache, run back to back: lane, seat, lane again (`--bench-suite --frames 1`). The two lane
runs gave all 12 PNGs byte for byte, and both match the 9 December A1 run byte for byte too, so
the pre-review's fixes change no pixel and the bench here repeats exactly; every difference
below is the seat's. Pixels changed, by any amount and by more than 8 of 255:

| Shot | Changed | Over 8 | Max |
| --- | --- | --- | --- |
| 01 KJAC final | 1.24% | 0.00% | 12 |
| 02 KJAC short final | 1.30% | 0.00% | 36 |
| 03 KJAC evening | 1.34% | 0.00% | 11 |
| 04 KJAC dusk | 1.54% | 0.00% | 16 |
| 05 KJAC night | 0.00% | 0.00% | 52 |
| 06 KJAC rain final | identical | | |
| 07 KJAC rain take-off | 2.77% | 0.01% | 26 |
| 08 KJAC apron | 59.29% | 3.55% | 179 |
| 09-12 (cockpit, KBOS) | identical | | |

In the apron shot 83% of the changed pixels differ by 1 across the whole frame, sky included;
the changes over 8 lie in the building band (rows 232-492), the structures' edges moving down
with the seat. In shots 01 and 02 99% of the changed pixels differ by 1. The terminal's base:
1,747 blue pixels with the seat, against 1,867 with A1 and 1,751 before it, and the band at its
foot is grey again, as before A1. The figures (the terminal's base zoomed, and the building band;
before A1, A1, A1 with the seat) were sent to the user.

**The user's choice (10 December): A1 with the seat.** Shown the terminal's foot zoomed (before
A1, A1, A1 with the seat), the user chose to land both. On the lane after A1 as `b6822667`
(the seat, its message updated for the choice) and `9cf2f2c0` (the sweep's check, `e0a56647`
unchanged), cherry-picked from the local branch. A1 is approved (`30d87154`); the seat goes to
Antigravity's review, and the two land on main together once it's approved.
