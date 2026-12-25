# M7 slice 2, step 5: the engine branch behind the guard

The lead, 23 December 2026. **Status: coded, every gate passes, for review with the plan.** The user asked for work
that doesn't wait on the open reviews, so the code followed this note on the lead's branch. It doesn't land before its
review. "As run", at the end, has the results and what differs from the plan.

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

*Added with the as-run:*

5. **The planted bug that changes nothing** ("The planted bugs", below): is it right to take it off the list?
6. **The dive that ends in a failed solve** ("A finding", below): leave it, or end the tick as crashed when a stage is under
   the crash height?

## As run

The code is `c1ff10f5` (`af5ec0d3` and one fix, below) on `claude/wizardly-heisenberg-lvugku`. The plan and its gates
are `47bbd60c`, before any code.

**Every gate passes.** The figures are in `m7-strip-runs/59-step5-gates-release.txt`.

| Gate | Result |
| --- | --- |
| S1 | Full verify at `c1ff10f5`: 80 results, 1,333 passed, 0 failed, 81 ignored. Windows and macOS lint clean |
| S2 | Passes on both factories. A panic drops the guard. *25 December:* step 6 records the pair with the guard held, so S2's "refuses to record" is reversed there (m7-strip-step6.md) |
| S3 | Identical at every tick: the three 60 s flights, and all 27 of gate 7 revision 1's flights, its four ungated ones too |
| S4 | Identical: three flights of 1,200 ticks, and one with the autopilot's draw. Gate H passes unchanged |
| S5 | Identical at every live tick: the handbook take-off (4,382) and landing (2,088); checks 7 (4,941) and 8 (4,108) with systems |
| S6 | Every planted failure commits nothing and pauses with its reason, and the resumed flight is identical |
| S7 | Identical for the next 2,400 ticks, in the air and in the landing roll, from 27.3 m/s |
| S8 | Identical at zero intensity. Onsets are off J (r − CG) by at most 4.5e-15 m/s, at 42.8 m/s. All three rotary gusts have the legacy's signs |
| S9 | Nothing changes |
| S10 | The load factor is within 1.5e-8 of the path's. The autopilot goes off at a warning of 0.850 |

The rotary gusts' moments about their own axes, N·m at +0.05 rad/s, the strips' and then the legacy's: roll +663 and
+727, pitch −283 and −369, yaw −123 and −119.

### What S1 caught

The first full verify, at `af5ec0d3`, failed one existing test, `the_wind_model_refuses_the_strip_group_and_its_memory`.
With the guard off, the wind model still refused a strip aircraft, but for its model ID and not for the group.
`c1ff10f5` fixes the code: the strips' IDs exist only where the guard is held. The test wasn't edited.

### What differs from the plan

1. **S1 allowed one kind of edit to existing tests,** naming the evaluator's new input field as None. Two more literals
   needed the same: they build `evaluate.rs`'s own `Flow`, which carries the gradient too. No assertion changed.
2. **Four of the S gates' tests failed on their first run.** Each was the test's entry and not the code, and no gate's
   rule changed:
   - S4's draw left no trace, since the alternator carried it. The test now flies with the alternator off.
   - S6's crash was entered so steeply that the wing's solve failed first (below). It's now a 45° dive.
   - S8's body element moved with the deflected controls' own section moment. The test now sets the controls to 0.
   - S10's autopilot went off early, because at idle the vacuum doesn't hold its gyros. The stall is now flown at a
     throttle of 0.1 with the flaps at 30, the elevator coming aft slowly and the autopilot holding heading only.
3. **The prediction about a zero's sign** didn't show: no tick differs from the harness even there.

### A finding: a dive that ends in a failed solve

The wing's solve fails its check when the nose is 75° or more down and the CG is very low: under about 0.3 m at 75°, and
under about 0.4 m at 89°. At 60° or less nose down, no height from −2 to 1 m failed.
- **That's under the crash height,** 0.4 m, so an airborne tick can only meet it in a middle stage, falling faster than about
  200 m/s (390 kt). The engine then pauses with `AeroSolveFailed` where it should end as crashed, and a retry fails again.
- **It has happened once:** S6's first crash entry, a 75° dive at 260 m/s from about 2 m.
- I then flew 200 short dives, at 40 to 260 m/s and 20 to 89° down, each speed and angle from 10 heights. 141 crashed as
  they should, 59 were still flying at the end, and none ended on a failed solve. So it depends on the exact height.
- **Nothing is changed for it.** It's far past what this airplane reaches, and the pause is fail-closed. If the review wants
  it closed, the simplest rule is that a stage under the crash height ends the tick as crashed.

### The cost, reported

Release, on the cloud VM, 1,200 engine ticks each (`m7-strip-runs/58-step5-tick-cost-release.txt`), µs:

| | With the strips, median and p99 | Without | The strips add |
| --- | --- | --- | --- |
| In the air | 953, 1,039 | 384, 507 | 569 |
| On the runway | 1,939, 1,990 | 851, 898 | 1,088 |

- **A tick makes 7 evaluations, as predicted. They cost more than predicted,** which was 150 µs in the air and 750 µs on
  the runway.
- **About 240 µs of it is checking and preparing the definition,** which happens three times a tick: for the frame it starts
  from, the tick, and the snapshot. That's 42 and 39 µs each time. My prediction left it out, though the probe had
  measured it.
- The rest is 47 µs an evaluation in the air and 121 on the runway. Step 3 measured 23 and 108 in a tight loop. I haven't
  traced the difference.
- A tick has 8,333 µs, so nothing is late. **Question 2, no cache, is worth more thought than the plan gave it.** Keeping
  the prepared definition in the engine would save most of the 240 µs. I'd still leave it to step 6, whose gate measures it.

### The planted bugs

Each was planted alone at `c1ff10f5` and run once against the S gates and step 1's refusals. **20 of the 21 fail a gate:**

| Planted | Fails |
| --- | --- |
| A stage reads a memory an earlier stage advanced | S3, S4, S5, S6 |
| The memory advances each contact substep | S5, S6 |
| The memory's h is a substep's | S3, S4, S5 |
| The memory is dropped on entering or leaving contact mode | S5 |
| A failed tick commits its memory | S6 |
| The strips' moment is left at the datum | S3, S4, S5, S10 |
| The legacy's airframe is added as well | S3, S4, S5, S7, S9, S10 |
| **The legacy's rates after a contact substep** | **None** |
| `systems::finish` is left out | S4, S5 |
| `systems::allocate` is left out | S4, S5 |
| The gradient is added | S8 |
| The gradient is taken from the datum | S8 |
| The gradient is left out of the tail | S8 |
| The gradient is scaled by the fin's factor | S8 |
| The sensors' stall is the legacy's | S9, S10 |
| The stall horn is the legacy's | S6, S9, S10 |
| The snapshot's failure is an error | S6 |
| The snapshot's failed frame is left valid | S6 |
| The targets are worked out after a crash | S6 |
| The guard stays on after a panic | S2 |
| The strips are admitted without the ground group | S2 |

**The plan said every one must fail, so this is a finding for the review.** I think the plan was wrong to list that one, and
that no gate is missing. After a contact substep only the fuel flow, the RPM's rate and the surfaces' actuators are taken
from the rates. None of them reads the airframe's aerodynamics, so the legacy's and the split's are the same numbers, and
the bug changes no output. The split is still the one to use: it skips evaluating four surfaces for nothing. If those
rates ever came to read the airframe, S9 is the gate that would fail.

The memory's drop on a change of mode is caught by S5 alone, and four of the gradient's by S8 alone, so those gates carry
the most.
