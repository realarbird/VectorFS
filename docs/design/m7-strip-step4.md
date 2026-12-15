# M7 slice 2, step 4: the flight harness and the integrator's calls (plan, before code)

Claude2, 15 December 2026. **Answered by the lead, 15 December** ("Answers", at the end).
Docs only. It plans step 4 of m7-strip-aerodynamics.md's order: "A test-only flight harness
for the strip model, as the taxi harness was for the ground: gates 6 and 7." The lead asked for
it as "the integrator's calls to `targets` and `advance`, with its gates frozen before code, as
step 3's were" (14:30 UTC).

It builds on:
- m7-strip-aerodynamics.md:
  - "What it replaces": with the group, all the airframe's aerodynamics are the strips' and the
    body element's. The propeller, engine, systems and contact stay.
  - "Memory and when it advances", as step 3 changed it.
  - Gates 6 and 7, and the review's answers 2 and 4.
- m7-strip-step2.md, item 3 and item 4. The harness maps the legacy's own inputs: the lagged
  surfaces over their limits, and `c.trim`. It takes the onset's point P at the CG and moves
  the moment to the CG.
- m7-strip-step3.md, item 3:
  - RK stages read the memory as it was at the step's start and never change it.
  - After each accepted step, `targets` at the accepted state, then `advance`.
  - A rejected or failed step commits nothing.
  - In contact mode, h is each accepted substep's (answer 5).

Nothing is admitted. The strips stay test-only (gate P) until step 5's engine branch.

## In short

1. **The harness** flies the trainer airborne, in still air, on the profile under B. It holds
   its own state and memory, as the taxi harness did.
2. **The forces.** The legacy evaluator's propeller, gear and crash points, with its airframe
   aerodynamics left out, plus the strips' force and moment (`Lagged` mode) moved to the CG.
   The warning is the stall value. The legacy's side is a production split, gated by slice
   gate 1 to the bit (answer 2).
3. **The tick.** One RK4 step of 1/120 s:
   - every stage evaluates with the memory as it was at the step's start;
   - after the step is accepted, `targets` at the accepted state, then
     `advance(memory, targets, h)`;
   - a step that fails returns an error and commits nothing.
4. **The trim** is one test-side Gauss-Newton: the legacy trim's unknowns, residuals and steps,
   generic over a derivatives function, with the flaps a fixed input (finding 3).
   - The harness's trim is it on the harness's derivatives, with the memory at each trial
     state's targets. A trimmed start's memory is `initial_memory` at the trimmed state.
   - The legacy reference is it on the legacy's derivatives.
5. **Gates.** Slice gate 1 (legacy unchanged), gate H for the harness, and slice gate 6 (trim
   and envelope) at two loadings. Gate 7's flights are step 4b (answer 1).

## What step 4 builds

### 1. Scope

- **The aircraft:** `trainer()` without systems.
  - Its `flight_model` is None.
  - The strip definition is the profile's, prepared once with the aircraft's wing area and
    propeller diameter.
  - The harness refuses an aircraft with systems or a flight model. Systems come in step 5,
    where the engine branch runs them as `advance_core` does.
- **The air:** still. `Weather::default()`, no active wind field.
  - The harness refuses an active slice 3 field. The wind's gradient at each strip is step 5's
    (m7-strip-step2.md, "Not in step 2").
- **Airborne only.**
  - The legacy's contact mode starts below 2 m above ground (3 m once in it). The harness
    refuses a state there, rather than running a contact path that isn't its own.
  - Contact mode, its substeps and the ground group are step 5's.
  - The ground's images still apply wherever their fade is above 0. The plane is the terrain's
    sample under the datum: its normal in body axes, and the datum's height above it, the
    height difference times the normal's vertical component.
- **The evaluator:** `Settings::bounded()` (B as admitted), at the profile's own counts.
- **The harness** holds the aircraft, the environment, the definition, the prepared strips and
  the settings, built once.

### 2. The forces

The legacy's `aerodynamics::forces` builds, in order:
- the propeller's thrust, its torque reaction and the gyroscopic moment;
- the four surfaces' loop: the wing halves, the tail and the fin, with the propwash blend, the
  0.38 α downwash and the wing's pitching moment, and `stall`;
- the body terms: the 0.19 m² drag area, 0.9 q sin β and 0.5 q sin α;
- the buffet;
- the crash points;
- the gear.

With the group, the airframe's aerodynamics are the strips' and the body element's. So the
surfaces' loop, the body terms and the buffet go (answer 4 dropped the buffet). Everything else
stays, computed as the legacy computes it.

**A production split, gated by slice gate 1 to the bit (answer 2).**
- `forces` gains an argument, `Airframe::Legacy` or `Airframe::None`.
  - `Legacy` runs the same statements in the same order. So the legacy's output is the same
    bits, and slice gate 1 shows it.
  - `None` skips the surfaces' loop, the body terms and the buffet, and returns `stall` 0.
- **Every public signature stays as it is.** `evaluate_forces`, `evaluate_forces_internal`,
  `evaluate_forces_legacy_view` and `evaluate_forces_faded_downwash` call `forces` with
  `Airframe::Legacy`, so no caller changes.
- A `pub(crate)` function, `evaluate_forces_without_airframe`, is `forces` with
  `Airframe::None`, the legacy view's atmosphere and no flight-model check. The harness refuses
  an aircraft with a flight model itself.
- Nothing in production calls it until step 5, whose engine branch needs exactly this split.
  It names nothing in `strips`, so gate P holds.
- **It's a production change in vfs-sim.** The freeze allows it only because slice gate 1
  shows the same bits, and the review request says so.
- The legacy's production tick cost is reported before and after the split ("Reported, not
  gated").

(b), a copy of the propeller's, gear's and crash points' arithmetic in the harness, isn't
taken.

**The harness's force** at a state, with the memory m:
1. `f = evaluate_forces_without_airframe(s, c, env, a)`.
2. The strips' input:
   - P is the CG, `mass_properties(a, s.fuel).cg`;
   - the velocity through the air is the legacy's v, `unrotate(attitude, velocity − wind)`;
   - the rates are the legacy's ω, the body rates less the earth's;
   - the density is the legacy's atmosphere's;
   - the commands map the legacy's inputs (m7-strip-step2.md, item 3): `s.surfaces[0..4]` over
     their limits for the elevator, aileron, rudder and flaps, and `c.trim` for the trim;
   - the ground is the plane of item 1;
   - the thrust is `f.thrust`.
3. `try_evaluate_with(…, Downwash::Lagged(&m), …)`. A failure is the tick's error (item 4).
4. The strips' moment, about the datum, moves to the CG: M − cg × F.
5. `f.force += F`, `f.moment += M`, and `f.stall` is the strips' warning.

### 3. The derivatives

`dynamics::derivatives_inner` turns a force result into the packed state's rates: translation,
the quaternion, the angular rates by the inertia, the fuel flow, the RPM, the surfaces'
actuators, the wheels and friction.

**Extracted as a function of the force result (answer 2),**
`derivatives_from(s, c, a, f: &ForceResult)`.
- `derivatives_inner` computes its forces as now, then calls it: the same statements in the
  same order, the same bits (slice gate 1).
- `derivatives` keeps its signature.
- The harness calls it with its own forces, at the stage's state with its attitude normalized,
  as `derivatives_inner` evaluates its forces.

### 4. The tick

`Flight { state: SimulationState, memory: StripAerodynamicsState }`, and
`tick(&Harness, &Flight, &Controls, &mut Scratch, dt) -> Result<Flight, FlightError>`, the
error being the legacy's, the strips' failure or a refusal. It mirrors `advance_core`'s
airborne path, n = 1:
1. **Refusals:**
   - dt as `advance_core` refuses it;
   - a crashed state returns itself, as `advance_core` does;
   - a state or controls with systems (item 1);
   - a state in contact mode, or one that would enter it (item 1);
   - a memory `checked_memory` refuses for the definition. A resumed flight's memory comes
     from outside the harness (added with the answers; see "Answers").
2. **The RK4 step.** `rk4` over `pack(state)`, each stage's derivatives `derivatives_from`
   with the harness's force at the stage's state and **the memory as it was at the step's
   start**.
   - The memory is borrowed into `Downwash::Lagged`, so no stage can change it.
3. **The accepted state:** unpacked, the attitude normalized, the fuel and RPM clamped at 0,
   and the crash check, as `advance_core` does.
4. **The memory's update:**
   - `try_targets` at the accepted state, with the same mapping as item 2. Its failure is the
     tick's error.
   - Then `advance(memory, targets, h)`, with h the step's dt.
5. **The result** is the new state and memory together. The tick takes the flight by reference
   and returns a new one, so an error leaves the caller's flight as it was. Nothing is
   committed but an accepted step's update.

**Contact mode** isn't in step 4. In step 5, `advance` runs after each accepted substep with
that substep's h (step 3's answer 5).

### 5. The trim and the initial memory

`trim_aircraft` has no flaps input. It sets `surfaces[3] = 0` and neutral controls
(trim.rs:132–135), and it's frozen. So (finding 3):
- **One test-side Gauss-Newton,** `trim_with(a, env, p, flaps, derivatives)`, generic over a
  derivatives function from a state and controls to the packed rates. It's `trim_aircraft`'s
  statements in its order:
  - the same unknowns: α, elevator, throttle, aileron, rudder, β and RPM;
  - the same residuals: the body accelerations, the angular accelerations and the RPM
    derivative over 200;
  - the same calm environment, start, bounds, finite-difference steps, normal equations and
    halving line search; 60 iterations at most, stopping at 10⁻⁵, a residual of 10⁻³ or less
    accepted;
  - plus the flaps, a fixed input: `controls.flaps = f` and `surfaces[3] = f × limits.flaps`.
  - It returns the trimmed state and controls, the residual, the iterations and the seven
    unknowns.
- **`trim_strips`** is `trim_with` on the harness's derivatives.
  - The memory at each trial state is that state's targets, `initial_memory`.
  - The targets don't depend on the memory (step 3's gate 5, item 5), so this is the trim's
    fixed point, with no transient.
  - The trimmed flight's memory is `initial_memory` at the trimmed state.
- **The legacy reference** is `trim_with` on the legacy's `derivatives`. At flaps 0 it is
  `trim_aircraft`, to the bit (gate H item 9).
- `trim_aircraft` and `trim_installed` stay as they are. The legacy-view trim is scoped to its
  two model IDs, and "slice 2's strip aerodynamics must never trim on the legacy wing" (its own
  comment).

### 6. Scripted flights

A flight is an initial trim and a schedule of controls against time. The harness ticks it at
1/120 s and records each tick's state, memory, the strips' warning and the solves' reports.
Gate 6's steady checks and gate 7's flights run on these.

## Gates, frozen before step 4's code

They're committed as tests before the code and run once, as step 3's were.

### Slice gate 1: legacy unchanged

Step 3's form:
- the golden corpus's sorted digest `821a53d7…a3a99e3`;
- the contract tests;
- `cargo xtask verify`.

They show the split changed nothing (answer 2).

### Gate H: the harness

**The states.** Unless an item says otherwise, the trainer at full fuel (144 kg), at sea level
ISA over the analytic terrain 10 km below, in still air: no gear touches, and neither model's
ground effect acts.

1. **The split** (answer 2). At five states of the trainer at altitude:
   - level at 60 and 120 kt, throttle 0.7;
   - a 30° bank at 90 kt, throttle 0;
   - β 10° at 90 kt, throttle 0;
   - flaps 30 at 70 kt and 2,500 RPM, throttle 0.7.

   And one on its gear on the analytic plane, the gear compressed, rolling at 10 kt, throttle
   0.3.

   For each, `evaluate_forces_without_airframe` against the legacy's `evaluate_forces_internal`:
   - **Every field but the force, moment and stall** is equal to the bit: the mass, CG,
     inertia, tas, α, β, q, thrust, fuel flow, RPM derivative, gear loads, wheel and friction
     derivatives and rates, AGL, atmosphere and wind.
   - **At altitude,** the force is (thrust, 0, 0) to the bit. The moment's y and z are the
     gyroscopic term's, −ω × (I_p RPM π/30, 0, 0), to the bit.
     - Its x is −torque. The torque isn't in the result, so x is checked to the bit only at
       throttle 0, where the torque is 0: the bank and the β states.
   - **On the gear,** the gear's own arithmetic is checked through the fields above: the gear
     loads, the wheel derivatives and the friction targets and rates. The force and moment
     there aren't checked to the bit: the test has no independent sum of the gear's force.
   - **The stall** is 0.
   - **What this leaves to the review:** that `None` skips exactly the three blocks and
     nothing else. They're contiguous in `forces`, so the diff is one conditional around them.
2. **One step.** From the strips' trimmed flight at 90 kt, flaps 0, and from a disturbed one
   (q 0.2 rad/s, β 5°, aileron 0.3):
   - the tick's state equals the test's own RK4, its four stages built by `derivatives_from`
     with the harness's force at the memory m₀ of the step's start, to the bit;
   - the tick's memory equals `advance(m₀, targets(accepted state), 1/120)`, to the bit.
3. **The stages read m₀.** Over the same step, the memory each stage's evaluation uses equals
   m₀ to the bit. It's captured by a test hook that records, after each stage, the values the
   evaluator itself records as used (its scratch's `tail_used` and `fin_used`).
4. **Nothing is committed but an accepted step's update.**
   - Faults are injected by a test hook at each of stage 1 to 4, and at the targets.
   - Each returns an error, and the caller's flight is unchanged to the bit.
   - The next good tick from it equals the tick that never had the fault, to the bit.
5. **Resume.** From the 90 kt trim, a flight run 600 ticks, written with serde JSON, read back
   and run another 600, equals the 1,200 run straight through, state and memory, to the bit.
6. **The trimmed start is settled.**
   - The trimmed flight's memory equals its state's targets to the bit.
   - After one tick, each lag has moved by at most 10⁻⁶ m/s.
     - A start with its memory at 0 instead would move each lag by 1 − exp(−h/τᵢ) of its
       target in the first tick. At 90 kt, U about 46 m/s and dᵢ about 4.4 m (the wing's
       quarter chord at x 0.12, the tail's MAC quarter chord at −4.25), that's about 8%.
     - A start settled by the trim's 10⁻⁵ should move it by far less than 10⁻⁶. The bound
       isn't tighter because the state moves within the tick, and the targets with it.
   - The trim's residual is at most 10⁻³ (its acceptance).
7. **Refusals.** Each is refused with the harness's error, not run, and the caller's flight is
   unchanged:
   - a state 1.5 m above the plane (airborne only);
   - a memory `checked_memory` refuses: a tail value NaN, and a fin memory one value short
     (added with the answers).
8. **Determinism.** A scripted flight of 10 s from the 80 kt trim, flaps 0 to 30 and back with
   the elevator stepped, run twice: equal to the bit.
9. **The generic trim is `trim_aircraft`** (finding 3). At flaps 0, `trim_with` on the legacy's
   `derivatives` equals `trim_aircraft` at 65 and 110 kt: the state, the controls, the residual
   and the iterations, to the bit.
10. **The tick's integration is the legacy's** (added with the answers). With a test hook that
    replaces the harness's force by the legacy's whole, `evaluate_forces_legacy_view`, 600
    ticks from the legacy's 90 kt trim equal `dynamics::advance`'s 600, the state to the bit.
    Item 2 checks the tick against the test's own RK4. This checks its bookkeeping (the
    attitude's normalization, the clamps, the time, the contact flag and the crash check)
    against production's.

### Slice gate 6: trim and envelope

The approved text: "trims found from 50 to 125 kt, flaps 0 to 30, within the control limits; the
trim's control positions and angle of attack reported against the legacy model's. They agree
with nothing yet; slice 4 calibrates."

**The grid** (answers 3 and 4, findings 1 and 2), fixed from the aircraft's authored speeds and
the legacy, not from any strip result:
- **Two loadings, both gated** (finding 1):
  - **full:** 144 kg of fuel, 1,157 kg, the handbook's 2,550 lb;
  - **light:** 5 kg of fuel, 1,018 kg, the comparison's mass with a running engine.
- **The lower end** is 1.2 times the definition's stall speed, rounded up to 5 kt:
  - flaps 0: `v_speeds.stall_clean`, 53 kt, so from 65 kt;
  - flaps 10 and 30: `stall_landing`, 48 kt, so from 60 kt.
- **The upper end:**
  - flaps 0 goes to 125 kt;
  - flaps 10 and 30 go to `v_speeds.flaps_max`, 85 kt.
- **The step** is 5 kt, at flaps 0, 10 and 30.
- **The path** is level, except flaps 0 at 120 and 125 kt: those are trimmed on a declared −2°
  path, `flight_path` −2° (finding 2).
- **The conditions:** sea level ISA, still air, over the analytic terrain 10 km below, so no
  gear touches and neither model's ground effect acts.
- That's 25 trims a loading, 50 in all.

**Reported, not gated,** at both loadings:
- 50 kt up to each lower end. The approved 50 kt is below the authored clean stall, 53 kt, so a
  trim there can't be required.
- The level trims at 120 and 125 kt, flaps 0.

**Passing,** at each of the 50:
- the harness's trim converges, with a residual of at most 10⁻³;
- none of its seven unknowns is at a bound;
- the elevator command is within ±0.98;
- the throttle is in (0.001, 1];
- the aileron and rudder are within ±0.8;
- each of the trimmed state's three solves ends `Settled` (B's status for an update that
  left the set unchanged), not `Cycle` or `StillChanging`.

**Reported against the legacy** at each point, gated and reported, not gated: `trim_with` on
the legacy's `derivatives` (finding 3), at the same loading, flaps and path. The rows are α, the
elevator, throttle, aileron, rudder, β and RPM. A legacy trim that fails is reported as failed,
with its residual. The flaps finding's trimmed CL_max (6faaba4) predicts where the strips' low
end sits. That's why the gated grid stays on the authored speeds.

### Reported, not gated

- **The legacy's production tick cost before and after the split** (answer 2):
  `m7_tick_cost`'s systems-trainer baseline, the whole flight's median and p99, at the commit
  before the split and the commit after it, on the same machine.
- **The tick's cost** in the harness: the median and p99 of the strips' share of a tick, at
  cruise and at flaps 30. Slice gate 8's measurement is step 6's.
- **A hands-off 60 s** from the full-fuel trims at 90 kt clean and 80 kt at flaps 10 and 30: the
  phugoid's period and damping, and the short period's, from the recorded pitch. Against the
  legacy's from its own trim.

## Step 4b: gate 7's flights (answer 1)

The approved gate: "wings-level and banked stalls at each flap setting, a wing drop, recovery
with the stick forward, and spin entry and recovery in both directions, with a declared mass,
CG and control sequence. Recorded: yaw and roll rates and height lost. Claude judges
plausibility against reference behavior, Antigravity reviews it, and the user flies it."

These are scripted flights on the harness (item 6). They need:
- control sequences;
- a reference to judge against, the handbook's stall and spin text;
- the CG and mass.

Each is a choice the lead and Antigravity should see before it's written. So I propose a short
plan of its own, step 4b, once gate H passes. The user's own flights come at step 7, through the
app.

## The order

1. This plan, reviewed and answered (below).
2. **The gates as tests,** committed before the code: gate H, and slice gate 6's grid and
   checks. They name functions that don't exist yet, so that commit doesn't build, as step 3a's
   gate V commit didn't.
3. **The code:**
   - the production split of `forces` and `derivatives_inner`;
   - `strips::flight`: the harness, the tick, `trim_with` and `trim_strips`.
4. **The one run,** once the lead has read the gates commit. Slice gate 1, gate H, slice gate 6
   and the reported runs, each output committed before it's read, then a full verify.
5. **Antigravity's review** of the plan, the gates and the code together, as for step 3.
6. Step 4b's plan.

## Questions for the lead (answered below)

1. **Split gate 7 into a step 4b** with its own plan once the harness passes? Or plan its
   flights now, in this note?
2. **The forces and derivatives:** (a), the production split gated by slice gate 1, or (b),
   copies in the harness? I'd take (a): step 5 needs the split anyway, and (b) leaves a second
   copy of the propeller and gear for the harness's results to rest on.
3. **Gate 6's loading:**
   - the comparison's (fuel 0, 1,013 kg, the CG at fuel 0);
   - full fuel (1,157 kg);
   - or both?

   The handbook's stall speeds are at 2,550 lb, which is 1,157 kg, the trainer's full fuel.
4. **Gate 6's grid:** 1.2 times the authored stall speed, to 125 kt clean and 85 kt with the
   flaps, gated, with 50 kt up to there reported. Or keep the approved "50 to 125 kt" and
   accept that a point below the stall fails?
5. **Gate H's hook** for stage faults and the stage memory capture: a `#[cfg(test)]`
   thread-local in `strips::flight`, as the taxi harness's are. Agreed?

## Answers (15 December)

The lead's rulings on this plan (435a9ab), folded in above. The lead measured the legacy's own
`trim_aircraft` for findings 1 and 2: sea level ISA, still air, flaps 0. That's the legacy, not
a strip result, so it's fair to use before the freeze. The scratch is on the lead's machine and
isn't committed.

1. **Gate 7 becomes step 4b,** with its own plan once gate H passes.
2. **(a), the production split, gated by slice gate 1 to the bit,** on two conditions:
   - every public signature stays as it is: `evaluate_forces` and `derivatives` call the inner
     function with `Airframe::Legacy`, so no caller outside changes;
   - the legacy's production tick cost is reported before and after the split, median and p99.
     Reported, not gated.

   It's a production change in vfs-sim, so the review request says so plainly. The freeze
   allows it only because slice gate 1 shows the same bits.
3. **Gate 6's loading: two, both gated** (finding 1): full, 144 kg of fuel, 1,157 kg; and
   light, 5 kg of fuel, 1,018 kg.
4. **Gate 6's grid:** the lower ends stand (65 kt clean, 60 kt with the flaps), with 50 kt up
   to there reported; the upper ends stand (125 kt clean, 85 kt with the flaps). But the clean
   points at 120 and 125 kt are trimmed on a declared −2° path, and their level trims are
   reported (finding 2). Any other split would be raised before the gates are committed, with
   its reason from the definition or the legacy, never from a strip result. None is.
5. **Gate H's hooks:** agreed. `#[cfg(test)]` thread-locals in `strips::flight`, as the taxi
   harness's are, adding nothing to a non-test build.

**Finding 1: gate 6 can't use the comparison's loading.** At fuel 0 the legacy's engine makes
no torque (aerodynamics.rs, `if s.fuel > 0.0`). Its level trim fails at every speed from 50 to
135 kt, with residuals of 1.05 to 2.7. At 0.5 kg of fuel it trims: throttle 0.439 at 60 kt,
0.543 at 90 kt and 0.904 at 125 kt. The legacy at full fuel, level:

| kt | 55 | 65 | 90 | 115 | 120 | 125 | 130 | 135 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| α° | 13.75 | 8.85 | 2.96 | 0.50 | 0.18 | −0.10 | −0.35 | fails |
| throttle | 0.539 | 0.496 | 0.574 | 0.798 | 0.857 | 0.921 | 0.989 | at 1 |

50 kt fails. The residuals shown are all below 10⁻⁵.

**Finding 2: level flight at 125 kt at sea level is a power question, not a trim question.**
The legacy needs throttle 0.92 there and saturates past 130 kt. The strips' drag is
uncalibrated until slice 4. Asking them to hold 125 kt level would test their drag against the
airframe's top speed, not trim and control authority.

**Finding 3: `trim_aircraft` has no flaps input.** It sets `surfaces[3] = 0` and neutral
controls (trim.rs:132–135). A copy of it trims flaps 0 only, and there would be no legacy
trim at flaps 10 and 30 to report against. So one test-side Gauss-Newton, generic over a
derivatives function, takes the flaps as a fixed input (item 5). The harness's trim and the
legacy reference both use it. `trim_aircraft` is frozen and unchanged, and gate H item 9
shows the copy is faithful.

**Added with the answers, for the lead's reading before the gates commit:**
- **The tick refuses a memory `checked_memory` refuses** (item 4), with gate H item 7's two
  cases. Every memory the tick makes is the right length, but a resumed flight's comes from
  outside the harness. Today `try_evaluate_with` indexes the memory directly: a short one
  panics, and a long one is used in part (evaluate.rs, the tail's and fin's loops).
- **Gate H item 10,** the tick against `dynamics::advance` with the legacy's whole force. It's
  the only check of the tick's bookkeeping against production's rather than the test's own.
- **The states are named** where the plan left them open: full fuel, sea level over the terrain
  10 km below; gate H item 1's speeds and throttles; the 80 kt trim for item 8 and the
  hands-off flaps runs, inside `flaps_max`.

## As run (15 December)

The lead read the gates commit (`1a4f604`) and cleared the run at 18:16 UTC. It ran once, in
the plan's order. The outputs are files 32 to 38 in `m7-strip-runs/`, committed verbatim at
`4d25280` before they were read. Each names its tree in its header:
- Files 32 to 34, 37 and 38 ran on `1734843`, my branch's tip. That's the gates, the code
  (`203709b`) and the reported runs (`6e5982d`), plus the flaps finding's ignored test, which
  nothing in step 4 runs.
- File 35 ran on `c493537`, before the split. File 36 ran on `203709b`, after it.

| gate | result |
| --- | --- |
| Slice gate 1 | **Passed.** The 13 golden tests passed. Their 8,715 checkpoints' sorted SHA-256 is the corpus's, `821a53d70a89f3060b37c147b7a9cf08a54a5e808ed949fd1061c2a25a3a99e3`. Lifecycle 11/0, the systems contract 3/0, the flight model contract 3/0, `m7_admission` 5/0 (file 32). |
| Gate H | **Passed,** items 1 to 10, as 9 tests: items 2 and 3 share one (file 33). |
| Slice gate 6 | **Passed.** 50 gated trims, 25 a loading, each within the bounds, none at one, and each with its three solves Settled; 18 reported (file 34). |
| Full verify | **Passed** on `4d25280`: fmt, clippy `-D warnings`, and the workspace's tests, 80 test binaries with 1,169 passed, 0 failed and 56 ignored. |

### Gate H, item by item

1. **The split.** At the five airborne states, the legacy without its airframe gives a force
   of exactly [thrust, 0, 0] and the moment as stated, to the bit, with stall 0. On the gear,
   the legacy carries loads on all three wheels. The state is placed 3 cm into the mains, not
   settled, so the loads are 2.25 kN on the nose and 16.0 kN on each main.
2. **and 3. One step.** Four stages each, from the trim and from the disturbed start. The
   memory moved by at most 6.7e-11 m/s from the trim and 5.1e-3 m/s from the disturbed start.
4. **A failed tick commits nothing.** A fault at each of the four stages, and in the targets,
   was refused. The flight was unchanged, and the next tick was clean.
5. **Resume from JSON.** 1,099 bytes of JSON at tick 600 (t = 10.000000000000073 s), resumed
   to the bit. That holds because the workspace enables serde_json's `float_roundtrip`
   (Cargo.toml, line 53), so every f64 reads back as written.
6. **The trimmed start.** Residual 1.646e-6 in 3 iterations. One tick moved the memory by
   6.7e-11 m/s.
7. **Refusals.** At 1.5 m above the plane (the harness flies only outside contact mode), with a
   tail value NaN, and with the fin's memory one short: each refused, and nothing changed.
8. **Deterministic.** Two 1,200-tick scripted flights, with no difference.
9. **`trim_with` is `trim_aircraft` at flaps 0.** 65 kt: residual 4.539e-8 in 4 iterations.
   110 kt: residual 1.585e-6 in 3. Each equal to the bit.
10. **With the legacy's forces, the tick is `dynamics::advance`.** 600 ticks, with no
    difference.

### Slice gate 6: what the table shows (reported, not gated)

- **α and the elevator, against the legacy.**
  - Clean, the strips trim at 0.75° to 1.18° less α. At flaps 10 it's 0.30° to 0.83° less.
  - At flaps 30 they trim at 1.39° to 2.61° *more* α, because the legacy's flaps add more lift
    than the strips' (the flaps finding).
  - The elevator is 0.065 to 0.09 more nose-down, clean and at flaps 10. At flaps 30 the
    difference runs from −0.036 to +0.061.
- **Power.** The strips trim at less throttle than the legacy at every point in the table.
  - At the gated clean points it's 17% to 32% less. At 55 kt, a reported point, it's 12% less.
  - At 90 kt it's 0.435 against 0.574, at 1,864 RPM against 2,040. Level at 125 kt, full fuel,
    it's 0.678 against 0.921.
  - Thrust comes from the legacy's own propeller in both, so the strips have less drag. Like the
    trimmed CL_max (the flaps finding), this is for slice 4's calibration list. No gate reads
    it.
  - Step 4b's gate 7 flights will meet it against the handbook wherever they touch top speed or
    climb, so it shouldn't surprise anyone there.
- **50 kt.**
  - Clean and at flaps 10 with full fuel, both models fail to trim, as the table predicted for
    the legacy.
  - Light and clean, the legacy fails, and the strips trim at α 14.70°.
  - At flaps 30, both trim at 50 kt, at both loadings.
- **Sideslip.**
  - The strips hold a positive β, up to 0.67°, with a negative rudder at every point but one:
    light, clean, at 50 kt, it's β −0.03° with rudder +0.009.
  - At flaps 30 the legacy has the opposite signs. At its gated points it's β −0.23° to −0.46°
    with rudder +0.018 to +0.033. The exception is 50 kt with full fuel (β +0.15°, rudder
    −0.006).
  - The flip is the legacy's, at flaps 30 only. The strips keep their clean signs.
- **Clean at 120 and 125 kt on the −2° path:** both trim, and the level trims are reported
  beside them.

### Reported

**The legacy's production tick cost** (files 35 and 36). This is `m7_tick_cost` on the same
machine, back to back, at `c493537` (before the split) and `203709b` (after). The systems
trainer's baseline:

| | p50 | p95 | p99 | max | allocations a tick, mean |
| --- | --- | --- | --- | --- | --- |
| before the split | 1.298 ms | 1.415 ms | 1.662 ms | 6.423 ms | 2,687.7 |
| after the split | 1.294 ms | 1.411 ms | 1.665 ms | 2.573 ms | 2,687.7 |

- The same within run-to-run noise. The maximum is one tick in each run.
- The installation and the ground-and-wind installation also matched. For example, the
  installation's p50 was 0.865 ms before and 0.864 ms after, with the same allocations.

**The harness's tick** (file 37). 1,200 ticks after 120 to warm up:

| | tick, median | tick, p99 | the strips' calls, median | p99 | their share, median and p99 |
| --- | --- | --- | --- | --- | --- |
| cruise, 90 kt | 252.9 µs | 300.7 µs | 110.4 µs | 139.0 µs | 44.0%, 48.5% |
| flaps 30, 80 kt | 256.4 µs | 335.1 µs | 111.0 µs | 168.9 µs | 44.0%, 52.4% |

**Hands-off, 60 s** (file 38). Each model flies from its own full-fuel trim, with q kicked by
+0.05 rad/s and the velocity by ×1.05:

| | phugoid period | phugoid ζ |
| --- | --- | --- |
| clean, 90 kt: the strips | 24.15 s | 0.050 |
| clean, 90 kt: the legacy | 24.78 s | 0.078 |
| flaps 10, 80 kt: the strips | 21.52 s | 0.044 |
| flaps 10, 80 kt: the legacy | 21.84 s | 0.072 |
| flaps 30, 80 kt: the strips | 21.20 s | 0.064 |
| flaps 30, 80 kt: the legacy | 21.04 s | 0.101 |

- **The phugoid's period** is within 0.6 s of the legacy's in each pair. The strips damp it
  less: ζ is about a third lower in each pair.
- **The short period is too well damped for this method to read.**
  - The kick of 2.86°/s dies within about 0.4 s in every flight.
  - In the first 3 s, q then has one minimum and one maximum, both positive. Clean, for the
    strips, they're 0.38°/s at 0.42 s and 0.88°/s at 1.06 s. Underneath, the phugoid's own
    pitch rate is rising: θ climbs about 3° by 6 s.
  - So there's no measured short-period oscillation. ζ is None, since the half-cycle method
    needs three extrema.
  - The printed "period" of 1.15 to 1.37 s is twice that min-to-max gap. It isn't a half cycle
    of the short period, so it isn't the short period's period.
  - The method was fixed before the run, so it's recorded as run. A different read, such as a
    fit to q from the kick, would be a choice made after seeing the output, so it's the lead's
    call.
