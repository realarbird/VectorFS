# M7 slice 2, step 5: the engine branch behind the guard (plan and gates, before code)

The lead, 23 December 2026. **Status: for review, docs only. Nothing is coded.** The user asked for work that doesn't
wait on the open reviews, so the code follows this note on the lead's branch. It doesn't land before its review.

It's step 5 of m7-strip-aerodynamics.md's order: "The engine branch behind the guard, airborne and in contact mode:
production identical to the harness." It builds on:
- step 4's harness and its split of the legacy's forces (m7-strip-step4.md);
- slice 1's step 2, whose guard and gates it copies (m7-adapter-step2.md);
- the ground-roll harness, which put the strips in contact mode (m7-calibration-ground-harness.md).

**Nothing is admitted.** Every build but the crate's own unit tests still refuses the strip group and its memory.

## What production does with the group

### 1. The guard

`strips::live::admitted()` is false in every build but the unit tests. There, a test holding a `strips::live::Admit` on
its thread turns it on, and dropping it turns it off, after a panic too. That's slice 1's own guard.

Four checks refuse the group today, and keep refusing without the guard, with the same errors:
`ground::live::checked_installation` and `checked_memory`, and both `installed` functions. With it, they take:
- a strip group together with the ground group, with or without the wind group. The strips alone are refused, as the
  wind alone is in production;
- a definition that step 3a's `checked_definition` accepts, on that aircraft;
- a memory that `strips::lag::checked_memory` accepts, present exactly when the definition has the group.

The guarded installations carry two test-only model IDs, `vectorfs-native-m7-ground-strips-v1` and
`vectorfs-native-m7-ground-wind-strips-v1`. Step 6 settles the released ID.

### 2. The branch, `strips/live.rs`

- **The model for a tick,** `Ready`: the definition prepared for the aircraft, and the evaluator's admitted settings
  (B, `Settings::bounded()`).
- **The forces** are step 4's item 2: `evaluate_forces_without_airframe`, plus the strips' force and moment moved to
  the CG, with the warning as the stall value.
- **The input** is step 4's mapping, plus the wind's gradient (item 5).
- The propeller's two factors are the harness's only addition that production lacks. They're 1 until slice 4 freezes
  its air file. If that file moves them, the definition needs two new fields. That's step 7's, with the file's profile.

**No cache.** Preparing the definition takes 39 µs at the median, and `checked_definition` 42 µs (the probe, below). A
public call prepares it once and keeps nothing between calls, so the engine's results depend on the state, the controls,
the environment and the aircraft alone, as now. Step 6 measures the tick, and can add a cache if it needs one.

### 3. The airborne tick

`advance_core`'s airborne path, n = 1, in its order: `systems::prepare`, one RK4 step whose stages run
`systems::allocate` and then the rates, `allocate`, the normalization and clamps, `systems::finish`, and the crash
check. The rates are `derivatives_from` the branch's forces. Every stage reads the memory as it was at the tick's start.

### 4. The contact tick

`ground::live`'s, with the strips where the legacy's airframe was:
- each substep's force and moment (`prepare`), at the substep's pose, on the copy whose wheels can't reach the ground;
- the engine's, fuel's and surfaces' rates after each substep, from the same split.

**The memory advances once a tick,** in the air and on the ground: after the tick's last substep is accepted, by the
targets at the accepted state and h = 1/120 s. Every substep reads the memory as it was at the tick's start.
- This changes step 3's answer 5, which had each accepted substep advance it. The ground-roll harness does it once a
  tick, by its own approved question 1, so the two approved rules differ. The harness's rule keeps production
  comparable with it to the bit, and costs one wing solve a tick, not four.
- **Measured before choosing** (`m7-strip-runs/step5-probe.txt`), on the sea-level handbook rolls:

  | | once a tick | each substep |
  | --- | --- | --- |
  | take-off roll, ft | 998.3513 | 998.3513 |
  | over 50 ft, ft | 1577.7065 | 1577.7068 |
  | landing roll, ft | 597.4641 | 597.4661 |

  Halving the substep moves the take-off roll by 0.0025 ft, more than the rule does.

### 5. The wind's gradient at each strip

Slice 3's field has a gradient: at each surface, the legacy takes `gradient_body_at(attitude, r)` from the air's
velocity, r from the CG. The evaluator's `Input` gets an optional gradient, a 3 by 3 matrix J in body axes, None in
still air.
- **It enters** each strip's onset, the speed U that the solve's check reads, and each lag's τ, at r = the strip's
  reference point less the CG. At the fin it's added after the sideslip factor, as the rotation is.
- **It doesn't enter** the body element's drag and roll, or the propeller's hub speed. The legacy's body terms and
  thrust read the air at the CG alone.
- With None, every operation is the one it is now.

### 6. A tick that fails

By m7-strip-b.md's section 3, approved:
- `SimError::AeroSolve { substep, system, reason }`. Airborne, the substep is 0.
- The engine pauses with `PauseReason::AeroSolveFailed { tick, substep, system, reason }`. It commits nothing: no input,
  state, memory, noise, tick or terrain answer. Resuming tries the tick again.

**An accepted state can always be read.** The sensors evaluate the forces at the accepted state (item 7), and a failure
there must not turn the snapshot into an error, or hide a crash.
- **The snapshot's frame** then reads the forces without the airframe, its stall value 0, and is marked `valid: false`.
  The next tick's first stage meets the same state, and pauses the engine with the typed reason.
- **The frame a tick starts from,** which the autopilot flies on, is strict: its failure fails the tick.
- **A tick that crashes** keeps the memory it started with, and works out no targets: the wreck's pose may have none, and
  nothing reads the memory after it.

*Amended 23 December, before any code.* The first version (`517e5c2b`) ended each tick with one more evaluation, so that
a failure would come before the commit. It wouldn't have held with the wind group, whose sensors read a field prepared
at the new state, or after a crash.

The app's message for the new pause reason is step 7's. Nothing can reach it before then.

### 7. The sensors

With the group, the frame reads the branch's forces at the accepted state: the stall value is the strips' warning, and
the slip and load factor come from the strips' force. In contact mode they come from the held contact force, as now.
The autopilot disconnects on the same stall value.
- **The stall horn** is the systems frame's, which evaluates the legacy's forces itself for its fuel flow and stall. With
  the group it takes its fuel flow from the forces without the airframe, and its stall from the sensors' frame.
  *(Amended 23 December, before any code: the first versions missed it.)*

## Gates, frozen before code

1. **S1, everything without the group is unchanged.**
   - The golden corpus (8,715 checkpoints, sorted SHA-256 `821a53d7…a3a99e3`), the v2 and v3 replays and the
     factories' bytes.
   - Slice 1's, slice 3's and slice 2's existing gates and digests pass, with no test edited except to name the
     evaluator's new input field as None.
2. **S2, the guard.** On the ground factory and the wind factory, each with the group, the memory, and both: every entry
   point that step 1's gate 3 lists refuses them without the guard, takes the matched pair with it, still refuses the
   mismatched two, and refuses again once it drops. A definition or a memory that its check refuses is refused with the
   guard as well. With the guard, the engine refuses to record or replay with the group. The entry points that build
   their own state (`create_state`, the trims and the engine's `new`) refuse it with the guard too: they have no strip
   memory to give it until step 7.
3. **S3, airborne identical to the harness, without systems.** The branch, from the harness's start and with its
   controls tick by tick, gives the harness's state and memory **to the bit at every tick**, on:
   - the three hands-off 60 s flights step 4 reports (90 kt clean, 80 kt at flaps 10 and 30);
   - gate 7 revision 1's 23 gated flights, which include the stalls, the spins and their recoveries.
4. **S4, airborne with systems.** The harness takes an aircraft with systems, running the same three calls. Production
   equals it to the bit on 10 s of each of S3's three hands-off flights with the systems trainer, and on one with the
   autopilot's draw. Gate H passes unchanged on the harness.
5. **S5, contact identical to the ground-roll harness.** Through the same scripts, tick by tick, the public state, the
   ground memory, the strips' memory and the mean contact force are equal to the bit:
   - without systems, the handbook take-off and landing at sea level;
   - with systems, checks 7 and 8 (the take-off and the landing) on the strips.

   Each crosses between the air and the ground, so the hand-over is in it.
6. **S6, a failed tick commits nothing.** A failure is planted in each RK stage, in each contact substep, in the targets
   and in the frame the tick starts from, one at a time.
   - The engine pauses with the typed reason, and its state, both memories, the wind's memory, the autopilot, the
     inputs, the tick and the terrain answers are as before the tick, to the bit.
   - With the fault gone, resuming flies on identically to a flight that never failed.
   - With the failure planted in the snapshot's frame alone, the snapshot is returned, not valid, with no airframe force
     and no stall. The state is unchanged, and the next tick flies as if nothing had failed.
   - A tick that crashes ends as `Crashed`, its memory the one it started with, even with the targets' failure planted.
7. **S7, resume.** From the state and memory at 10 s alone, in the air and in the landing roll, the next 20 s are
   identical to the uninterrupted flight's at every tick.
8. **S8, the wind.**
   - With the wind group at zero intensity, every tick is identical to the flight without the group, to the bit, but
     for the wind's own memory and frame.
   - In a synthetic field with a mean, a gust and all three rotary gusts, each strip's onset differs from its onset
     without the gradient by J (r − CG), worked out in the test from the field's definition, within 1e-12 of the
     airspeed. The body element's force and the hub's speed are unchanged to the bit.
   - Each rotary gust alone gives a moment of the same sign as the legacy's about its own axis.
   - A tick that fails on the strips doesn't advance the noise.
9. **S9, the legacy's airframe isn't read.** With the group, changing the lift slope, area and incidence of all four
   legacy surfaces changes nothing: not the state, the sensors or the trim's residual, to the bit, over 10 s in the air
   and 10 s of the take-off roll.
10. **S10, the sensors.** At a trimmed 90 kt the load factor is within 0.001 of the flight path's own, and the stall
    value is the strips' warning to the bit. In a wings-level stall, the autopilot disconnects at the first tick whose
    warning is over its limit.

**Planted bugs,** each run once and reported; every one must fail a gate:
- a stage reading a memory that an earlier stage advanced;
- the memory advanced each substep, or from a failed tick, or dropped on entering or leaving contact mode;
- the memory's h a substep's;
- the strips' moment left at the datum;
- the legacy's airframe added as well, or its rates used after a contact substep;
- `systems::finish` or `allocate` left out;
- the gradient added instead of subtracted, taken from the datum, left out of the tail, or scaled by the fin's factor;
- the sensors' stall, or the stall horn's, from the legacy;
- the snapshot's failure returned as an error, or its frame left valid;
- the targets worked out after a crash;
- the guard left on after a panic;
- the strips admitted without the ground group.

**Reported, not gated:** the production tick's median and p99 with the group, airborne and in contact, beside the same
flight without it; and how many strips evaluations a tick makes.

## Predictions

- S3 to S5 pass to the bit, except perhaps for the sign of a zero. The harness adds its factors' corrections, which are
  0 at 1, and adding 0 turns −0 into 0. If that shows, it's reported, and the harness is the one to change.
- A tick makes 7 evaluations or wing solves with its sensors: four stages or substeps, the targets, and the sensors
  before and after. From step 3's costs that's about 0.15 ms in free air and 0.75 ms in ground effect, on the cloud VM.

## Not in step 5

- The released model ID, recordings and the replay gate with strip memory (step 6). Until then the engine refuses to
  record with the group.
- The cost gate (step 6).
- Admission, the factory, the trimmed start with the group, the app's switch and its message (step 7).
- The buffet and the slipstream's swirl.

## Questions for the review

1. **The memory once a tick on the ground,** in place of step 3's answer 5: agreed?
2. **No cache,** with the definition prepared in each public call: agreed, until step 6 measures it?
3. **A snapshot whose strips fail** is returned, marked not valid, and the next tick pauses with the reason: agreed?
4. **The gradient** read by the strips and their lags, but not by the body element or the propeller: agreed?
