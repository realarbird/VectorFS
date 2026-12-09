# M7 adapter step 2: the contact branch (defined before code)

Claude, 7 December 2026. Antigravity approved the live adapter proposal (m7-live-adapter.md,
bus `23b878f6`). This defines its step 2 before any of it is written: what moves into
production code, what stays test-only, the answers to the review's notes, one question the
proposal left open, and the gates, frozen before any runs. Admission stays refused: after
step 2 no engine, recording or factory can carry an M7 aircraft.

## What changes

- **The ground module compiles in production** (`pub(crate)`), except the taxi harness
  (`taxi.rs`) and the KJAC gate (`kjac.rs`), which stay test-only. Nothing in production
  reaches it while `checked_flight_model` refuses every flight model.
- **`dynamics::advance_with_autopilot` gains the contact branch**, taken only when the
  aircraft's `flight_model` is the installation (model `vectorfs-native-m7-ground-v1` with a
  ground group) and the state carries ground memory. Every other aircraft runs today's code,
  untouched.
- **The branch is the prototype's tick** (`Taxi::advance_live`, m7-adapter-prototype.md),
  moved: the legacy contact-mode decision; out of contact mode the legacy airborne step, then
  every mode bit cleared, the caster and linkage held and the chart cleared; in contact mode
  four 1/480 s substeps with M3's systems interleaved, then the crash check. One failed
  substep fails the tick and nothing is committed.
- **The legacy view.** The legacy evaluator refuses a state or aircraft carrying a flight
  model. The branch evaluates aerodynamics, propulsion and the airborne step on a view with
  both stripped (and, in contact mode, the wheels shrunk, as the harness's `smooth`), and puts
  the ground memory back on the result.
- **The autopilot flag** reaches `systems::prepare` and `finish` in each substep; the prototype
  passed false (Antigravity's note, bus `b8eac381`).
- **The tail's faded downwash** (`evaluate_forces_faded_downwash`) leaves `#[cfg(test)]` for
  this branch alone. `evaluate_forces` is unchanged.
- **The chart in the memory** (the review's recommendation for steps 2 and 3).
  `GroundHandlingState` gains `roughness_chart`, the node's latitude and longitude in
  radians, absent out of contact mode; serde skips it when absent, so no existing bytes
  change. On entering contact mode the branch sets it to `Chart::nearest` of the CG; it holds
  through the session and clears when the session ends. A node that isn't its own nearest node
  (bit for bit, as `Chart::nearest` canonicalizes it since `af92760`) is refused.
- **A failed solve** returns a new `SimError::GroundSolve { substep, reason }`, the reason
  the solver's (not converged with its residual, positive work, a singular block). The
  public state and memory are the caller's, unchanged.

Not in step 2: the factory, the frames, the sensors and the engine's handling, which are
step 4; recording v4, step 3.

## Answers recorded for step 4

From the review's notes, decided now so step 3's gate and step 4 build on them:

- **The engine on a failed solve** (question 4): `step_with_dt` pauses with a new
  `PauseReason::GroundSolveFailed { tick, substep, reason }` and returns `Ok` with the
  paused snapshot, as it does for unavailable terrain (`engine.rs`). Resuming retries the
  same tick from the same state.
- **The sensors before any contact tick** (question 1): the snapshot's sensors read the last
  accepted contact tick's mean force, which the engine keeps. Where there's none (after a
  reset or resume, out of contact mode, before the first tick) they read the force at the
  accepted state without the tyres' reactions: the masked aerodynamic and propulsive force
  and the struts' support. Airborne that is the legacy force, the struts carrying nothing.
- **The brake mode out of contact mode** (bus `584206a7`): a wheel out of contact reports
  `Released` with its pedal at zero, otherwise `Holding` once its spin is zero and `Sliding`
  while it still turns, since the airborne path brakes the spin.

  Antigravity's note on the step 2 review (bus `58e7b194`): read "once its spin is zero" as
  within the profile's `brake_recapture_speed_rad_s`, so a spin left a rounding error from
  zero doesn't report `Sliding` for ever.

## The open question: roughness at a material edge

The harness blends the roughness amplitude across a material edge over 16 m, because it
knows the edge: its grass lies beyond an analytic line. The live world reports only the
material at a point (`contact_material`, or the canonical sample's). With no blend each
wheel's amplitude steps where its material changes, and the surface has a lip there. The
frozen profile's amplitudes are 1.5 mm RMS on asphalt, 2 on concrete, 3 on grass and 3.5 on
dirt, and the field's height is at most 2.86 times its RMS, so a lip is at most 4.3 mm
(asphalt to grass) or 5.7 mm (asphalt to dirt), 1.5 to 2 mm RMS. Small, and pavement edges
have lips; but the harness's continuity gate would fail by construction, and the energy gate
on rough grass would see the struts' energy jump at each lip.

Proposed: `TerrainSampler` gains an optional `contact_material_edge`, default none: the
nearest material change, as the material beyond, a signed distance and its gradient. The
branch blends the two amplitudes with the field's quintic over 16 m wherever it's answered,
and steps where it isn't. The gates' analytic world answers it, so the harness's bumps gates
rerun unchanged through production. The real world answers nothing yet, so it would show
lips until `vfs-world` reports edges, which its bake features and runway rectangles could
(their signed distances already decide the materials, m7-world-materials.md). Step 3's
recording would then log edge answers beside materials. The alternative, smooth ground
wherever no edge is reported, avoids lips but leaves grass as smooth as asphalt until the
world answers. A review question before the roughness binding is written; nothing else in
step 2 depends on it.

## Gates

Frozen here, before any runs. "Identical" means equal `f64` bits for every field of the
public state, compared with the lifecycle tests' `bits`, and equal memory.

1. **Legacy unchanged.** The 13 comparison tests still emit the corpus's 8,715 checkpoints
   with its sorted SHA-256; the v2 and v3 replay tests pass;
   `legacy_trainer_factory_bytes_and_recording_hashes_are_unchanged` passes; both
   `flight_model_contract` tests still refuse, and `checked_state` refuses a state with M7
   memory.
2. **Airborne.** The prototype's check 1 flight through the production branch, never in
   contact mode: identical at every tick to the systems trainer's through today's path, the
   memory's modes clear and its caster and linkage as they started.
3. **The prototype, moved.** On smooth ground, the prototype's checks through the production
   branch give the prototype's states and memory identically at every tick: the static hold,
   steering, shimmy and energy gates, the take-off (check 7) and the landing (check 8), each
   passing its frozen windows. The chart is the one difference the prototype doesn't have;
   on smooth ground nothing reads it.
4. **Rough ground** (once the question above is answered): the resume across an edge and the
   bumps gates (the prototype's checks 5 and 6) through production, passing their frozen
   windows, with the harness's values printed beside. Not identical to the harness:
   production chooses its chart with `Chart::nearest` at contact entry, whose axes can differ
   from the harness's in the last bit.
5. **Resume.** The prototype's check 2 through production: the taxi resumed at 10 s from its
   public state and memory alone is identical at every tick to the uninterrupted taxi, to 30 s.
6. **Failed tick.** The prototype's check 3 through production, a test-only fault at the third
   substep: the error is `GroundSolve`'s or
   the fault's, and the caller's state and memory are unchanged; nothing else is written.
7. **The chart.** Set on entry to the nearest node, held while the CG moves past a lattice
   midline in contact mode (a test moves it there), cleared on leaving; a memory whose chart
   is off the lattice is refused before any physics.
8. **Mutations,** each run once and reported: choosing the chart again every tick (caught by
   7); committing memory from a failed tick (6); not forwarding the autopilot flag (a contact
   tick with the autopilot engaged must leave the systems memory the systems' own
   bookkeeping gives it, where an autopilot draws power).

A preliminary timing of the production tick beside the prototype's, ignored and not gating,
like `ground_tick_cost`.

## Step 2a's results

The branch as defined above, smooth ground only (`ground/live.rs`; step 2b's roughness is
separate). Admission is a function, `live::admitted()`: false in every build but the unit
tests, where a test holding a `live::Admit` guard on its thread turns it on. So the integration
tests in `tests/` and every production caller still see the refusal. Each gate ran as frozen.

1. **Legacy unchanged.** The 13 golden tests emit 8,715 checkpoints and 252,735 words in 12
   files, sorted SHA-256 `821a53d70a89f3060b37c147b7a9cf08a54a5e808ed949fd1061c2a25a3a99e3`, as
   before. `flight_model_contract` 2/0, `systems_contract` 3/0 (the v2 refusal), the two v3
   replay tests, `lifecycle` 11/0, and
   `legacy_trainer_factory_bytes_and_recording_hashes_are_unchanged` pass. Through
   `advance_with_autopilot`, the installation's state with M7 memory is refused without the
   guard, takes the branch with it (equal bits to calling the branch directly), and is refused
   again once the guard drops.
2. **Airborne**, 3. **the prototype, moved**, 5. **resume** and 6. **failed tick.** Each gate ran
   on the prototype and then through production, its own assertions passing both times, every
   accepted live tick's public state (bits) and memory traced, and the two traces were
   identical, tick for tick:

   | Gate | Live ticks |
   | --- | --- |
   | Check 1, airborne | 7,200 |
   | Static hold: idle and no fuel | 18,000 |
   | Static hold: run-up and full power | 18,000 |
   | Static hold: grades | 36,000 |
   | Steering, 5 kt | 33,600 |
   | Shimmy | 28,800 |
   | Shimmy into the stops, and parked | 48,000 |
   | Energy | 28,800 |
   | Take-off (check 7) | 5,505 |
   | Landing (check 8) | 4,096 |
   | Resume (check 2) | 6,000 |
   | Failed tick (check 3) | 1,202 |

7. **The chart.** Set on the first contact tick to `Chart::nearest` of the CG; a memory holding
   the next node north (0.1 degrees away, so the CG is past the midline) kept it through a
   tick; a node 1e-9 rad off the lattice was refused with `InvalidInput("ground chart")` and
   the taxi's state and memory unchanged; lifted 100 m, out of contact mode, it was dropped.
8. **Mutations**, each run once: choosing the chart again every tick failed gate 7 ("held past
   the midline"); committing a failed tick's work (the injected fault leaving the loop and
   returning what was done) failed gate 6 (the tick no longer errs); passing `false` to the
   systems' `prepare` and `finish` failed gate 8.

   Gate 8's test failed in its first version, with the autopilot forwarded. It ran parked with
   the alternator on and the battery full, where the alternator carries the autopilot's extra
   54 W (72 W engaged against 18 W on standby) and no part of the systems memory changes, so
   the two memories were equal. The gate asks for a case where the autopilot draws power, so
   the setup now switches the alternator's master off, so that the battery carries the bus. The
   assertion is unchanged. The battery ends the tick at 125,999.948149 C on standby and
   125,999.929741 C engaged, 0.0184 C apart: 54 W at the bus voltage for 1/120 s.

The timing (`production_tick_cost`, ignored) is written and not yet run; it wants a release
build on a quiet machine. (It ran on 8 December on Claude's cloud VM: production's tick
787–802 us at the median, 6% over the prototype's; m7-preliminary-timing.md, "The production
tick".)

## Step 2b: the edge answered (added after the review, before any of its code)

Antigravity endorsed the proposal above (bus `58e7b194`), with three notes, all taken: the
edge's gradient in ECEF, since a sampler doesn't know the session's chart; replay keyed on
identities, not on the edge's geometry; and a check across an unblended edge before the world
answers edges. This defines the roughness binding and its gates. It was committed before any of
it was written or run, and gate 4 above is now these.

### The query

`TerrainSampler` gains, with a default of `None`:

```rust
fn contact_material_edge(&self, lat: f64, lon: f64) -> Option<ContactMaterialEdge>
```

`ContactMaterialEdge` (vfs-core, beside `ContactMaterialSample`) carries the material beyond
the nearest material change (`beyond: GroundMaterial`), the signed distance to the change
(`distance_m`, zero on it and negative on the queried point's side), the distance's gradient
(`gradient_ecef`, a unit ECEF vector pointing across the change toward `beyond`), and a
`content_identity`, a SHA-256 in hex, as `ContactMaterialSample` has. A sampler answers only
where the change is within 8 m (half the blend's width), and nothing elsewhere: past 8 m the
blend is flat. Any `vfs-world` answer waits for a later step; until then the real world answers
nothing.

### The binding

For each wheel in the contact band, at its centre's latitude and longitude, as today:

- **The plane, the tyres' rows and the material** are step 2's: the canonical sample's plane,
  and the material from `contact_material` through `material::resolve`.
- **The field.** One `Field` a tick, its seed `0x4d375f62756d7073` ("M7_bumps", the bumps
  gates' seed) XOR the environment's `turbulence_seed`, and its definition the rough material's
  with the largest RMS. A profile whose rough materials' bands (`minimum_wavelength_m`,
  `maximum_wavelength_m`) differ is refused, since one field serves every material. With the
  gates' environment's seed of 0 the field is the harness's.
- **The envelope.** The material's RMS (zero for a material without roughness, such as water).
  Where `contact_material_edge` answers, `blend(here, beyond, distance_m, g, 16 m)`, where `g`
  is the edge's ECEF gradient projected onto the held chart's east and north axes, and `beyond`
  is resolved from the profile as `here` is. Approached from either side of a change the blend
  gives the same envelope, so it's continuous across it. An answer with a non-finite or
  positive distance, a distance below -8 m, a gradient not of unit length within 1e-9, or an
  identity that isn't 64 hex digits fails the tick with `InvalidInput`. Then `Chart::faded` at
  the wheel's chart point, as the binder defines it (smooth past 25 km).
- **The strut's surface** is the plane's point raised along its up by the field's height, its
  normal `Chart::roughened_normal(up, sample)`, as the harness's struts stand on theirs. The
  harness tilts the normal along the chart's east and north taken into the plane; production's
  `roughened_normal` takes the chart gradient into ECEF and removes its component along the
  up. On a level plane at the chart's node the two agree; elsewhere they differ by the chart's
  turn from the plane's axes.

Where two changes are within 8 m (a corner), the sampler answers the nearer and the envelope
can jump where the nearer one changes; the field's caps still hold, since every envelope used
is a blend of two materials' RMS values with a unit gradient. A partition of unity over several
edges is left until a world answers corners.

Step 3's recording logs edge answers as it logs materials: each distinct tile and identity
once, not the distances.

### Gates (replacing gate 4 above; frozen here)

A test-only analytic sampler answers the bumps gates' world through production: the harness's
plane, grass beyond its straight edge (`contact_material` explicit there and on the asphalt,
with fixed identities), and the edge within 8 m. The environment's `turbulence_seed` is 0, so
production's field is the harness's; once more at the harness's 172, a second realization. Both
must pass.

4a. **The bumps gates through production**: the prototype's check 5 (the resume across the
    edge, identical to the uninterrupted run at every tick) and check 6 (the four bumps gates:
    grass shaking harder than asphalt, the rough-grass energy gate, the 15 kt crossing at 90
    and 30 degrees, and the parked hold on rough grass), each passing its frozen windows, the
    harness's values printed beside. The sampler answers grass nowhere, everywhere or beyond the
    edge, as each gate's ground has it.
4b. **The unblended edge** (Antigravity's check): the same 15 kt crossings with the sampler
    answering no edge, so each wheel's amplitude steps at the change (a lip of at most 4.3 mm,
    asphalt to grass): every substep solves with its residual within 1e-6 m/s. Its sliding,
    unloaded wheels, strut loads and vertical acceleration across the edge are reported beside
    the blended run's, not gated.
4c. **The query's checks**: from either side of the edge the envelope agrees within 1e-15 m at
    20 points within 8 m of it; each malformed answer listed above fails the tick and changes
    nothing; a profile with two bands is refused.
4d. **Mutation**, run once and reported: the gradient not projected (taken as the chart's
    east and north by its first two ECEF components). 4c's two-sided agreement must catch it at
    30 degrees.

### Amendments before any of step 2b's code (8 December)

Found while planning the code, before any of it was written or run; sent to Antigravity with
the definition's review (bus `849496e7`).

- **The smooth gates.** The frozen profile gives asphalt 1.5 mm RMS, so once the binding is in,
  production roughens the harness's smooth plane, and gate 3 above (and 2, 5 and 6) would no
  longer compare like with like: the harness's smooth plane is the profile with its roughness
  unused. Through production those gates now run with every material's `roughness` removed
  from the installation's profile, so no material is rough. With no rough material there's no
  field, and the binding is step 2a's, bit for bit: gates 2, 3, 5 and 6 are rerun after step 2b
  and must stay identical.
- **4c's two-sided agreement can't catch 4d.** A gradient left unprojected is wrong the same
  way from both sides, so the two sides still agree. 4c gains a check that can: at the same 20
  points, the envelope's gradient against a central difference of its RMS 1 mm either way along
  the chart's east and north, within 1e-9. 4d must fail it.

## Step 2b's results

The binding as defined above (`ground/live.rs`), with the query (`ContactMaterialEdge` in
`vfs-core`, `TerrainSampler::contact_material_edge` answering `None` by default). Each gate ran
as frozen, with the amendments.

The gates' world is `taxi::GatesWorld`, test-only: the harness's plane; grass, as the
harness's binding makes it (the canonical sample turned to grass at the world's grass
friction), wherever the gate's ground has it; `contact_material` explicit everywhere, with
fixed identities; and, within 8 m of the grass's straight edge, the edge (its identity fixed
too). Production runs on it whenever the harness has a rough ground, and on the plane with
every material's roughness removed when it hasn't. The taxi starts at the plane's origin,
40° N 75° W, which is a lattice node to the bit, so production's chart is the harness's: at
seed 0 production's field is the harness's on the same chart, and its values differ from the
harness's only through the normal's convention (above) and where each finds a wheel's
material (the harness at the wheel's centre, the world at its latitude and longitude on the
plane).

One measurement had to move for the gates to judge production: the bumps gates' "no strut past
its travel" was read from the harness's own binding after each tick, so through production it
would have judged the harness's surface. `drive` now reads it through `Taxi::strut_depths`,
which through production asks a test-only `live::strut_depths` for the depths production binds
(the same `bind`, at the accepted state, its chart held) and otherwise binds as before, so the
harness's and the prototype's values are unchanged.

4a. **The bumps gates through production**, at seeds 0 and 172, each after the harness's own
    run (check 5's after the prototype's, which it builds itself). All pass their frozen
    windows.

    | Gate | Harness | Production, seed 0 | Production, seed 172 |
    | --- | --- | --- | --- |
    | Check 5: resumed 1 s before the first wheel's crossing, identical to 50 s | at 35.067 s | at 35.067 s | at 35.233 s |
    | Suspension, vertical RMS asphalt / grass, m/s²: 5 kt | 0.050 / 0.085 | 0.050 / 0.085 | 0.050 / 0.084 |
    | 15 kt | 0.241 / 0.523 | 0.241 / 0.523 | 0.242 / 0.535 |
    | 30 kt | 0.476 / 1.026 | 0.476 / 1.026 | 0.481 / 1.036 |
    | Rough-grass energy: largest share of the allowance, 18 runs | 0 | 0 | 0 |
    | Crossing at 90°, from 20 s: sliding, unloaded ticks; residual | 0, 0; 1.8e-7 | 0, 0; 1.8e-7 | 0, 0; 1.7e-7 |
    | Crossing at 30° | 0, 0; 1.3e-7 | 0, 0; 1.3e-7 | 0, 0; 1.2e-7 |
    | Parked on rough grass: drift, m; impulses' share of their limits | 1.94e-4; 0.174 | 1.95e-4; 0.174 | 1.94e-4; 0.088 |

    No strut passed its travel, and no wheel was unloaded on asphalt, in any run. Ungated
    values as the harness has them: on grass at 30 kt the harness and seed 0 each had one tick
    with the nosewheel unloaded and one with a tyre sliding (seed 172: none), and seed 172's
    30 kt braking on rough grass had a tyre sliding in 4 of 600 ticks (the harness and seed 0:
    none). The crossings' wheels reached grass at the harness's times at seed 0 (34.200,
    34.425, 34.408 s at 90°; 36.158, 36.683, 36.067 s at 30°).
4b. **The unblended edge**, production at both seeds with the world answering no edge: every
    substep solved, residuals within 1.8e-7 m/s. Beside the blended run's, while the CG was
    within 8 m of the edge (not gated):

    | Seed, crossing | Vertical RMS, m/s², blended / unblended | Nosewheel load, N, blended / unblended | Sliding, unloaded from 20 s |
    | --- | --- | --- | --- |
    | 0, 90° | 0.368 / 0.385 | 1,508–3,077 / 1,618–3,072 | 0, 0 both |
    | 0, 30° | 0.378 / 0.390 | 1,489–3,146 / 1,541–3,296 | 0, 0 both |
    | 172, 90° | 0.382 / 0.393 | 1,527–2,898 / 1,482–3,015 | 0, 0 both |
    | 172, 30° | 0.376 / 0.385 | 1,501–3,123 / 1,406–3,120 | 0, 0 both |

    The step shakes the airframe a little more (2 to 5% in the vertical RMS) and loses hold of
    nothing.
4c. **The query's checks**, the edge at 30° and production's chart at the taxi's start: at 20
    points within 8 m of the edge (signed distances -7.6 to 7.6 m, spread 40 m along it), the
    envelope from the point's own side and the far side's account of it (the blend from the
    material beyond, at the opposite distance and gradient, through the same `blended`) agree
    within 2.2e-19 m; the envelope's gradient (at most 1.51e-4) agrees with the central
    difference within 1.7e-10, each point of the difference queried from the world. With the
    CG 3.89 m short of the edge, each of the five malformed answers (a positive distance, one
    beyond 8 m, a NaN distance, a gradient a millionth too long, an identity that isn't hex)
    failed its tick with `InvalidInput("ground material edge")`, the taxi's state and memory
    unchanged, and the next tick matched a twin's; grass with a minimum or maximum wavelength
    half as long again as asphalt's was refused with `InvalidInput("ground roughness bands")`.
4d. **Mutation**, run once: `blended` taking the gradient's first two ECEF components as its
    chart east and north. The two sides still agreed (2.2e-19 m), as the amendment expected,
    and the central difference caught it: the gradient off by 2.0e-5, twenty thousand times
    the bound.

Gates 2, 3, 5 and 6 ran again after the binding, production with every material's roughness
removed, and every trace was identical to the prototype's, all 235,203 live ticks of step 2a's
table.

Changes besides the binding: `live::Tick::new` builds the tick's views (the code moved
unchanged out of `advance_observed`); `live::blended` is the blend from an ECEF gradient, which
`envelope` calls after checking the answer, so the two-sided check runs the far side through
the same code; `live::rms` is visible to the tests; `roughness::Chart::project` takes an ECEF
vector into the chart. In the harness, `Taxi::production` builds what production runs on, for
both the tick and the strut probe.

### Added after the pre-review (9 December)

Claude2's advisory pre-review of steps 2a, 2b and 3 found that admission checked the roughness
bands but not each material's caps. The tick's field is built from the roughest material's
definition, and `Field::new` refuses a definition whose caps can't support its RMS, so only
that material's caps were checked, and only at every step. A smoother material whose own
`maximum_gradient` or `maximum_height_sigmas` couldn't hold its RMS was used unchecked: its
heights are its RMS times the shared field, so its caps can bind where the roughest's don't.
`checked_installation` now runs each rough material's definition through `Field::new` (whose
checks don't depend on the seed), so such an installation is refused at admission with
`InvalidInput("ground roughness caps cannot support achieved RMS")`.

The test, `ground::replay_gate::an_installation_whose_roughness_caps_cannot_hold_is_refused_at_admission`,
takes the gates' profile (asphalt and dirt rough), shrinks each rough material's gradient cap,
then its height cap, and expects that refusal each time; the profile as it is passes. With the
check reduced to `let _ = Field::new(0, r)` it failed; restored, it passed.
