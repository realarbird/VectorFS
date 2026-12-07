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
