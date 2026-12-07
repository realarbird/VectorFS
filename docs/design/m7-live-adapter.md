# M7 live adapter: a proposal (slice 1)

Claude, 7 December 2026. A proposal for Antigravity's review and the user's decision. Nothing
here is in production, and the admission guard stays in place. Lifting it is a review
decision; this note proposes when and how. Step 2's tick has a test-only prototype in the
harness, whose checks pass ([m7-adapter-prototype.md](m7-adapter-prototype.md)).

Revised the same day, after review was requested on ef3a249. Section 5 now proposes the mean
contact force for the sensors, on the prototype's measurement. Section 6 now holds the
roughness chart through each contact session, because the first version's airport-anchored
charts were discontinuous.

Slice 1's physical gates have run, test-only, through the taxi harness (`ground/taxi.rs`):
static hold, steering and shimmy, energy, substep halving, bumps and material edges, KJAC
materials and the frame observations. The harness isn't the live path. It runs on its own
analytic ground, records nothing, has no M3 systems and keeps a private copy of the
integrator's state between ticks. The adapter is what lets `SimulationEngine` fly an
opted-in aircraft on the world's surface, record it in v4 and replay it. The remaining slice 1
evidence waits for it: the replay gate, the M4 release measurement and the cockpit taxi review.

## What it would change

### 1. Admission

`validation::checked_flight_model` refuses any `flight_model` today. Proposed: admit exactly
one installation and refuse everything else as now, with the same error.

- The definition: schema version 1, model ID `vectorfs-native-m7-ground-v1` and a known
  revision, a ground group that validates in full (one entry per material, every bound,
  the steering group naming a steering gear by ID), no unknown or partial groups.
- The aircraft: three gears, M3 systems installed (the factory below clones the systems
  trainer).
- The state: ground memory with one entry per gear in the gear's order and IDs, steering
  memory for the named gear, every number finite and within its limit (the caster within its
  stop, the linkage within its travel).

A definition without the ground group, an unknown model ID or revision, memory without a
definition, or a definition without memory stays "flight model evaluator unavailable". The
two contract tests in `tests/flight_model_contract.rs` keep their meaning (their minimal
definition has no ground group) and gain a positive case.

### 2. The factory

`trainer_m7_ground()`: `trainer_with_systems()` with the frozen trainer profile
(`m7-ground-profile-revised.rs`) as its ground definition and the matching initial memory
(tyres sticking, brakes released, the caster and linkage centred). Neither existing factory
changes. The app's explicit development selector comes after review, as the design says.

### 3. The tick

Keep the legacy contact-mode decision as it stands: the CG within 2 m of the canonical
surface under it enters contact mode, and it holds until 3 m (`dynamics::advance_with_autopilot`).

- Out of contact mode: the legacy airborne path, one RK4 step, unchanged. The opted-in
  aircraft's airborne flight should then be bit-identical to the systems trainer's; a gate
  below checks it.
- In contact mode: four 1/480 s substeps through the contact integrator in place of the
  legacy relax and RK4. Each substep runs M3's `systems::prepare`, the integrator's substep
  (with the harness's `prepare` for its loads), the engine, fuel and control surfaces
  advanced over the substep, then `systems::allocate` and `finish`. That keeps M3's rule that
  systems memory advances once after each accepted physical substep. The adapter runs the
  integrator's substep loop itself so the systems can interleave, and the tick stays atomic:
  one failed substep discards all four.
- The crash check stays: the CG within 0.4 m of the surface under it.

One change from the harness: it holds the engine, fuel and control surfaces over the whole
1/120 s tick and advances them once afterwards. Per substep is M3's contract, so the adapter
would advance them every 1/480 s. That's a different discretization of the same equations,
so the harness's gates rerun through the adapter (section 10). The prototype reran them,
and they print the harness's values (m7-adapter-prototype.md). It costs time. On the cloud
VM the prototype's tick takes 0.56 to 0.79 ms at the median, against the harness's 0.24 to
0.42 ms. That's still about half the legacy contact-mode tick it replaces, at 1.45 to 1.50 ms
(m7-preliminary-timing.md).

### 4. State

The integrator's state is rebuilt from the accepted public state at the start of every tick
and written back at its end, with no copy carried between ticks. That makes a resume from any
accepted state continue bit for bit.

- Pose, velocity and wheel spin: from `SimulationState` (the body rate converted between
  inertial and ECEF-relative, as the harness's `probe` does).
- The caster angle and rate, the linkage angle and each wheel's tyre-stick and brake-hold
  modes: `FlightModelState.ground`, committed only for an accepted tick.
- The legacy bristle-friction words aren't used in the contact branch and are carried
  unchanged, so the 25 packed words stay finite and the legacy encoding is untouched.
- The integrator's wheel rotation angles: nothing in slice 1 reads them (no force depends on
  a wheel's angle), so they start each tick at zero and aren't stored.
- The roughness chart's origin (section 6): chosen when contact mode begins, held in the ground
  memory through it, and cleared when it ends. `GroundHandlingState` gains that field, so a
  resume from any accepted state uses the same chart.
- Out of contact mode the caster and linkage hold their angles and every mode bit clears; on
  entering contact mode at 2 m, the contact branch runs with the wheels clear, the linkage
  following the pedals and driving the caster, until the wheels reach the ground.

### 5. Forces outside the contact

The harness takes the aerodynamic and propulsive force from the legacy evaluator, with the
gear masked so none of its contact force enters, and with the tail's downwash faded in from
rest (`evaluate_forces_faded_downwash`, test-only today). The fade becomes part of the
`vectorfs-native-m7-ground-v1` equations for the opted-in aircraft only. Above 2 m/s true
airspeed it multiplies by exactly 1.0, so airborne forces don't change; the airborne gate
checks that.

`sensors::read_sensors` and `systems` also call `evaluate_forces`, which the guard refuses for
an M7 state. The systems take only the fuel flow from it. The sensors take the slip ball and
load factor from its force. Proposed, revised after measuring both candidates on the prototype
(m7-adapter-prototype.md, "Question 1, measured"): the tick's mean force on the airframe, which
is what the integrator applied over the four substeps. That's the masked aerodynamic and
propulsive force, the struts' support, and the tyres' and brakes' impulses divided by the
substep. The first proposal was the struts' support alone, without the tyres' reactions. On the
prototype it keeps the ball centred in a 5 kt turn (0.17 degrees where the turn's kinematics
give 4.29) and at touchdown (0.36 degrees where the legacy model shows 14). The mean reads 4.54
and 13.06. Its cost is the ball's jitter on rough grass: 0.54 degrees RMS from tick to tick,
against 0.023. The load factor is nearly the same either way. That choice is still a review
question. The cockpit's ball already follows the slip through a 0.18 s lag, so through the mean
it wanders about a quarter of its radius on rough grass at 15 kt, and no new damping is
proposed (m7-adapter-prototype.md, "What the cockpit shows of the jitter").

### 6. The ground under each wheel

Each wheel binds as in the harness: the strut stands on the roughened surface, and the tyre's
rows lie on the canonical surface under it. The canonical height and normal come from the
world's `TerrainSampler`. The material comes from `contact_material`, or is inferred from the
canonical sample when that returns none.

- `RecordingTerrain` (the engine's capture wrapper) doesn't forward `contact_material` today,
  so a world that answered it would be hidden. It must forward it and log the answer's
  identity.
- The world answers `contact_material` nowhere yet, so every material is inferred and the
  OSM-tagged taxiways lose their provenance (m7-kjac-materials.md). Proposed (`vfs-world`):
  `SurfaceSnapshot` answers it from the pavement bake where a feature carries an explicit
  surface tag, with a content identity covering the bake and the runways, and leaves it
  inferred elsewhere. The runway patch keeps M4's priority, so no material changes on a
  runway. Defined and built in m7-world-materials.md: explicit only where every feature
  paving the point is tagged with one material, so 81 of KJAC's 123 tagged taxiway points.
- Roughness needs a metre chart. Its phase comes from the recorded environment seed, as the
  definition says. The field is valid within 25 km of its chart's origin, and
  m7-roughness-field.md requires one immutable chart shared by the wheels and a resumed
  recording. Revised proposal: the chart is chosen when contact mode begins and held, in the
  ground memory, until it ends. Its origin is the node of a 0.1 degree latitude and longitude
  lattice nearest the CG at that tick, so the same cell always gets the same bumps. The
  amplitude fades to zero over the chart's last 1 km, and beyond that the ground is smooth.
  No wheel can touch while out of contact mode (the CG is at least 2 m up), so the chart never
  changes under a wheel. A touchdown anywhere has at least 17 km of chart around it, and the
  world needs no new answer. The binder and its distortion bound are in m7-roughness-chart.md
  (test-only): the chart's scale stays within 7.8e-6 of 1 out to 25 km at every latitude,
  against the field's 0.5% margin.

  The first version of this proposal anchored each chart at the nearest airport. That's
  discontinuous. Two airports 10 km apart switch charts halfway between them, inside both
  charts, and the bumps jump. A global lattice of blended charts avoids the jump but breaks
  the field's caps. Blending independent unit fields with weights w gives an RMS of
  sqrt(sum w²): 71% midway between two charts and 50% where four meet. Normalizing the blend
  restores the RMS, but it raises the worst-case height bound by up to √2 between two charts
  and 2 where four meet. That's 4.04 or 5.71 sigmas against the definition's cap of 3, and the
  worst-case blended grade on dirt goes from 0.0306 to 0.0433, past its cap of 0.04
  (m7-roughness-field.md).

### 7. A failed tick

A substep whose solve misses the residual gate in 48 sweeps fails the tick. The step returns a
typed error (a new `SimError` variant carrying the substep and the residual), publishes
nothing, keeps the previous accepted state and consumes no input event. That's the design's
rule. The engine pauses with a reason, as it does for unavailable terrain, rather than
retrying. Hard touchdowns don't reach it on the prototype: ten drops from 1 to 8 m/s, level,
mains first, one wing down and crabbed, solve every tick, the largest residual 8.4e-8 m/s
(m7-hard-landings.md).

### 8. Frames

`SimulationSnapshot.flight_model` carries `FlightModelFrame { model_id, ground }`, with
`ground` from `Taxi::observe`'s derivation at the accepted state and the tick's actual
controls (m7-frame-observations.md). It's derived only, and the legacy snapshot fields keep
their values.

### 9. Recording v4

- Header version 4, physics model `vectorfs-native-m7-ground-v1`, valid only with the
  admitted installation. Versions 2 and 3 keep their validators and bytes.
- The aircraft digest already covers the definition, so the profile, materials and roughness
  parameters are in it.
- The body gains a list of material references beside the terrain references: each distinct
  answer `contact_material` gave in a tile, with its identity and the first probe that got
  it. It's a separate list because a terrain reference stands for a whole tile, which can
  hold several materials. Serde's default and skipped when empty, so v2 and v3 bodies are
  byte-identical. The terrain set digest covers it, so a changed material fails replay closed,
  like a changed tile. (The first version of this note put an optional material identity on
  each terrain reference.)
- The initial state carries the ground memory, the roughness chart's origin with it.

### 10. Gates before any live claim

Frozen before any run, like the harness's:

- Airborne: an opted-in flight that never enters contact mode is bit-identical to the
  systems trainer's.
- Legacy: the 13 comparison tests still emit the corpus's 8,715 checkpoints with its sorted
  SHA-256, and the v2 and v3 replays pass.
- Replay: identical inputs replay bit for bit, including a resume with wheels turning, a
  material crossing and bumps. A pause, unavailable terrain or a failed solve consumes no
  memory and no input. A changed material, roughness definition or chart fails closed.
- The harness's gates rerun through the adapter on an analytic world: static hold, steering,
  shimmy, energy and bumps, with their frozen windows.
- Performance: a release flight on the user's M4 (taxi, take-off, pattern, landing), with
  the 120 Hz tick at p50, p95 and p99, the ground solve's own cost, and allocations.

## Order

Each step gets focused tests, a full verify and Antigravity's review before the next:

1. The forwarding of `contact_material` through `RecordingTerrain`, and the material
   references in the body, with v2 and v3 bytes unchanged and any material refused until v4.
   Behind the guard, so no flight changes. On the branch for review: nothing in production
   asks for a material yet, so no recording changes.
2. The contact branch inside `advance_with_autopilot` and the state mapping, with admission
   still refused in production and a test-only constructor for the airborne, harness-rerun
   and failed-tick gates.
3. Recording v4 and the replay gate, defined in full before any v4 code (m7-replay-gate.md).
4. Lifting the guard for the one installation, the factory and the frames, once the gates
   above pass. This step is the decision.
5. The world's explicit materials from the bake (`vfs-world`), and the roughness chart's
   binder with its distortion proof (`vfs-sim`). Both are on the branch for review, ahead of
   the steps before them, since neither changes a flight until the contact branch asks:
   m7-world-materials.md and m7-roughness-chart.md.
6. The app's development selector, then the M4 measurement and the user's cockpit taxi
   review.

## Questions for review

1. The sensors' contact force: the tick's mean, now proposed on the prototype's measurement,
   or the smooth support only (section 5)? And does the ball's jitter on rough ground need
   damping before the display? (Measured since: the cockpit's ball already lags the slip by
   0.18 s, which leaves it wandering about a quarter of its radius on rough grass; section 5.)
2. Per-substep engine, fuel and surfaces in contact mode, which differs from the harness
   (section 3)?
3. A roughness chart chosen when contact mode begins, at the nearest 0.1 degree lattice node,
   and held in the ground memory (section 6, revised)? The airport-anchored version was
   discontinuous, and a blended lattice breaks the height and grade caps.
4. A failed solve pausing the engine with a reason, the same as unavailable terrain
   (section 7)?
5. The order above, and the guard lifted only at step 4, after the gates pass?
