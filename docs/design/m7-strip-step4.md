# M7 slice 2, step 4: the flight harness and the integrator's calls (plan, before code)

Claude2, 15 December 2026. **A draft for the lead's review.** Docs only: no code, and no runs.
It plans step 4 of m7-strip-aerodynamics.md's order: "A test-only flight harness for the strip
model, as the taxi harness was for the ground: gates 6 and 7." The lead asked for it as "the
integrator's calls to `targets` and `advance`, with its gates frozen before code, as step 3's
were" (14:30 UTC).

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
   The warning is the stall value.
3. **The tick.** One RK4 step of 1/120 s:
   - every stage evaluates with the memory as it was at the step's start;
   - after the step is accepted, `targets` at the accepted state, then
     `advance(memory, targets, h)`;
   - a step that fails returns an error and commits nothing.
4. **The trim** is the legacy trim's seven unknowns and residuals, on the harness's
   derivatives, with the memory at each trial state's targets. A trimmed start's memory is
   `initial_memory` at the trimmed state.
5. **Gates.** Slice gate 1 (legacy unchanged), gate H for the harness's tick, and slice gate 6
   (trim and envelope). Gate 7's flights are step 4b (question 1).

## What step 4 builds

### 1. Scope

- **The aircraft:** `trainer()` without systems, the legacy comparison's.
  - Its `flight_model` is None.
  - The strip definition is the profile's, prepared once with the aircraft's wing area and
    propeller diameter.
  - The harness refuses an aircraft with systems. Systems come in step 5, where the engine
    branch runs them as `advance_core` does.
- **The air:** still. `Weather::default()`, no active wind field.
  - The harness refuses an active slice 3 field. The wind's gradient at each strip is step 5's
    (m7-strip-step2.md, "Not in step 2").
- **Airborne only.**
  - The legacy's contact mode starts below 2 m above ground (3 m once in it). The harness
    refuses a state there, rather than running a contact path that isn't its own.
  - Contact mode, its substeps and the ground group are step 5's.
  - The ground's images still apply wherever their fade is above 0, from the terrain under the
    datum.
- **The evaluator:** `Settings::bounded()` (B as admitted), at the profile's own counts.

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

**Proposed (a): a production split, gated by slice gate 1.**
- `forces` gains an argument, `Airframe::Legacy` or `Airframe::None`.
  - `Legacy` is every existing caller's, and its code path is the same statements in the same
    order. So the legacy's output is the same bits, and slice gate 1 shows it.
  - `None` skips the surfaces' loop, the body terms and the buffet, and returns `stall` 0.
- A `pub(crate)` function, `evaluate_forces_without_airframe`, returns it.
- Nothing in production calls it until step 5, whose engine branch needs exactly this split.
  It names nothing in `strips`, so gate P holds.

**Or (b): a copy in the harness** of the propeller's, gear's and crash points' arithmetic.
- No production change.
- But it's a second copy of the legacy's propeller and gear that the harness's results lean on,
  and step 5 would replace it with (a) anyway.

**The harness's force** at a state, with the memory m:
1. `f = evaluate_forces_without_airframe(s, c, env, a)`.
2. The strips' input:
   - P is the CG, `mass_properties(a, s.fuel).cg`;
   - the velocity through the air is the legacy's v, `unrotate(attitude, velocity − wind)`;
   - the rates are the legacy's ω, the body rates less the earth's;
   - the density is the legacy's atmosphere's;
   - the commands map the legacy's inputs (m7-strip-step2.md, item 3): `s.surfaces[0..4]` over
     their limits for the elevator, aileron, rudder and flaps, and `c.trim` for the trim;
   - the ground is the terrain's plane under the datum, its normal in body axes;
   - the thrust is `f.thrust`.
3. `try_evaluate_with(…, Downwash::Lagged(&m), …)`. A failure is the tick's error (item 4).
4. The strips' moment, about the datum, moves to the CG: M − cg × F.
5. `f.force += F`, `f.moment += M`, and `f.stall` is the strips' warning.

### 3. The derivatives

`dynamics::derivatives_inner` turns a force result into the packed state's rates: translation,
the quaternion, the angular rates by the inertia, the fuel flow, the RPM, the surfaces'
actuators, the wheels and friction.

**Proposed (a): extract it as a function of the force result,**
`derivatives_from(s, c, a, f: &ForceResult)`.
- The legacy's `derivatives_inner` calls it with its own forces: the same statements, the same
  bits (slice gate 1).
- The harness calls it with its forces.

**Or (b): a copy in the harness,** with (b)'s cost as in item 2.

(a) and (b) go together: either both production splits or both copies.

### 4. The tick

`Flight { state: SimulationState, memory: StripAerodynamicsState }`, and
`tick(&Flight, &Controls, env, a, &Prepared, &mut Scratch, dt) -> Result<Flight, SimError>`. It
mirrors `advance_core`'s airborne path, n = 1:
1. **Refusals:**
   - dt as `advance_core` refuses it;
   - a crashed state returns itself, as `advance_core` does;
   - a state in contact mode, or one that would enter it (item 1).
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

`trim_strips(a, env, &InitialCondition, &Prepared)` is the legacy's `trim_aircraft` on the
harness's derivatives:
- **The same unknowns:** α, elevator, throttle, aileron, rudder, β and RPM.
- **The same residuals:** the body accelerations, the angular accelerations and the RPM
  derivative over 200.
- **The same Gauss-Newton iteration,** bounds, steps and acceptance: 60 iterations at most,
  stopping at 10⁻⁵, a residual of 10⁻³ or less accepted.
- **The memory at each trial state** is that state's targets, `initial_memory`.
  - The targets don't depend on the memory (step 3's gate 5, item 5), so this is the trim's
    fixed point, with no transient.
- **The trimmed flight's memory** is `initial_memory` at the trimmed state.

`trim_installed` stays as it is: the legacy-view trim is scoped to its two model IDs, and "slice
2's strip aerodynamics must never trim on the legacy wing" (its own comment).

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

Under (a) these show the split changed nothing.

### Gate H: the harness

1. **The split** (under (a)). At five states of the trainer at altitude:
   - level at 60 and 120 kt;
   - a 30° bank;
   - β 10°;
   - flaps 30 at 2,500 RPM.

   And one on its gear on the analytic plane, the gear compressed.

   For each, `evaluate_forces_without_airframe` against the legacy's `evaluate_forces_internal`:
   - **Every field but the force, moment and stall** is equal to the bit: the mass, CG,
     inertia, tas, α, β, q, thrust, fuel flow, RPM derivative, gear loads, wheel and friction
     derivatives and rates, AGL, atmosphere and wind.
   - **At altitude,** the force is (thrust, 0, 0) to the bit. The moment's y and z are the
     gyroscopic term's, −ω × (I_p RPM π/30, 0, 0), to the bit.
     - Its x is −torque. The torque isn't in the result, so x is checked to the bit only at
       throttle 0, where the torque is 0. One state each at throttle 0 and 0.7.
   - **On the gear,** the gear's own arithmetic is checked through the fields above: the gear
     loads, the wheel derivatives and the friction targets and rates. The force and moment
     there aren't checked to the bit: the test has no independent sum of the gear's force.
   - **The stall** is 0.
   - **What this leaves to the review:** that `None` skips exactly the three blocks and
     nothing else. The diff is three conditionals in `forces`.
2. **One step.** From a trimmed flight at 90 kt, flaps 0, and from a disturbed one (q 0.2
   rad/s, β 5°, aileron 0.3):
   - the tick's state equals the test's own RK4, its four stages built by `derivatives_from`
     with the harness's force at the memory m₀ of the step's start, to the bit;
   - the tick's memory equals `advance(m₀, targets(accepted state), 1/120)`, to the bit.
3. **The stages read m₀.** Over the same step, the memory each stage's evaluation uses equals
   m₀ to the bit. It's captured by a test hook that records `Downwash::Lagged`'s values per
   stage.
4. **Nothing is committed but an accepted step's update.**
   - Faults are injected by a test hook at each of stage 1 to 4, and at the targets.
   - Each returns an error, and the caller's flight is unchanged to the bit.
   - The next good tick from it equals the tick that never had the fault, to the bit.
5. **Resume.** A flight run 600 ticks, written with serde JSON, read back and run another 600,
   equals the 1,200 run straight through, state and memory, to the bit.
6. **The trimmed start is settled.**
   - The trimmed flight's memory equals its state's targets to the bit.
   - After one tick, each lag has moved by at most 10⁻⁶ m/s.
     - A start with its memory at 0 instead would move each lag by 1 − exp(−h/τᵢ) of its
       target in the first tick. At 90 kt, U about 46 m/s and dᵢ about 4.4 m (the wing's
       quarter chord at x 0.12, the tail's MAC quarter chord at −4.25), that's about 8%.
     - A start settled by the trim's 10⁻⁵ should move it by far less than 10⁻⁶. The bound
       isn't tighter because the state moves within the tick, and the targets with it.
   - The trim's residual is at most 10⁻³ (its acceptance).
7. **Airborne only.** A state 1.5 m above the plane is refused with the harness's error, not
   run.
8. **Determinism.** A scripted flight of 10 s, flaps 0 to 30 and back with the elevator
   stepped, run twice: equal to the bit.

### Slice gate 6: trim and envelope

The approved text: "trims found from 50 to 125 kt, flaps 0 to 30, within the control limits; the
trim's control positions and angle of attack reported against the legacy model's. They agree
with nothing yet; slice 4 calibrates."

**The grid, fixed now from the aircraft's own authored speeds,** not from any strip result:
- **The lower end** is 1.2 times the definition's stall speed, rounded up to 5 kt:
  - flaps 0: `v_speeds.stall_clean`, 53 kt, so from 65 kt;
  - flaps 10 and 30: `stall_landing`, 48 kt, so from 60 kt.
- **The upper end:**
  - flaps 0 goes to 125 kt;
  - flaps 10 and 30 go to `v_speeds.flaps_max`, 85 kt.
- **The step** is 5 kt, at flaps 0, 10 and 30.
- **The conditions:** sea level ISA, still air, at the loading in question 3.
- **Below the gated range:** 50 kt to the lower end is run too, and reported, not gated. The
  approved 50 kt is below the authored clean stall, 53 kt, so a trim there can't be required.

**Passing,** at every grid point:
- the harness's trim converges, with a residual of at most 10⁻³;
- none of its seven unknowns is at a bound;
- the elevator command is within ±0.98;
- the throttle is in (0.001, 1];
- the aileron and rudder are within ±0.8;
- each of the trimmed state's three solves ends `Settled` (B's status for an update that
  left the set unchanged), not `Cycle` or `StillChanging`.

**Reported against the legacy's `trim_aircraft`** at the same point, not gated: α, the
elevator, throttle, aileron, rudder, β and RPM. The flaps finding's trimmed CL_max (6faaba4)
predicts where the strips' low end sits. That's why the gated grid stays on the authored speeds.

### Reported, not gated

- **The tick's cost** in the harness: the median and p99 of the strips' share of a tick, at
  cruise and at flaps 30. Slice gate 8's measurement is step 6's.
- **A hands-off 60 s** from each flaps' 90 kt trim, or 80 kt at flaps 30: the phugoid's period
  and damping, and the short period's, from the recorded pitch. Against the legacy's from its
  own trim.

## Step 4b: gate 7's flights (question 1)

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

1. This plan, reviewed and answered.
2. **The gates as tests,** committed before the code: gate H, and slice gate 6's grid and
   checks. Under (a), the split's test names functions that don't exist yet, so that commit
   doesn't build, as step 3a's gate V commit didn't.
3. **The code:**
   - under (a), the production split of `forces` and `derivatives_inner`;
   - `strips::flight`: the harness, the tick and the trim.
4. **The one run.** Gate H, slice gate 6 and the reported runs, each output committed before
   it's read, then a full verify.
5. **Antigravity's review.**
6. Step 4b's plan.

## Questions for the lead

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
