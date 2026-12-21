# M7 slice 4: the ground-roll harness (proposed 16 December, before code)

**Status: a proposal, docs only.** It's the lead's, for Antigravity's review. The ground fit
needs it (m7-calibration-fit.md, section 2: "a harness that doesn't exist yet"), and so does the
check of the distances over 50 ft that follows both fits (m7-calibration.md). It's test-only,
like every harness before it.

## 1. What it measures

On the strips' air with slice 1's ground, by the handbook's techniques, as the acceptance
harness flies them on the legacy (`crates/vfs-sim/tests/acceptance.rs`):
- **the take-off ground roll and the distance over 50 ft** (`short_field_takeoff`):
  - flaps 10, brakes held through a settle, then full throttle for 5 s;
  - the brakes released, elevator neutral to 51 KIAS, then a speed hold for 56 KIAS;
  - a runway hold on the wheels and a wing leveler in the air;
  - the roll is measured to lift-off, the first tick without weight on the wheels, and the
    distance to 50 ft above the start;
- **the landing ground roll** (`short_field_landing_roll_ft`): from the end of the flare, by
  page 4-26's technique, to rest.

The rows' conditions are each row's own: pressure altitude, OAT and the 2,550 lb weight.

## 2. What exists, and what's missing

- **Slice 1's taxi harness** (`crates/vfs-sim/src/ground/taxi.rs`) already flies a take-off
  and a landing on M7's ground. That's the adapter prototype's items 7 and 8
  (m7-adapter-prototype.md, "Results of the take-off and landing").
  - Lift-off came after a 486 m roll, against the legacy model's 454 m, all of the difference
    rolling resistance.
  - The landing rolled 247 m, against the legacy's 267 m.
  - It takes its aerodynamic and propulsive force and moment from the legacy evaluator, on a
    view whose wheels can't reach the ground.
- **Step 4's flight harness** (`strips/flight.rs` on Claude2's branch) gives the strips' air as
  `Harness::forces`: the legacy's forces without its airframe (the propeller, the crash points
  and the gear), plus the strips' force and moment in `Lagged` mode, moved to the CG. It flies
  airborne only.
- **Both models have ground effect.** The legacy's is by each surface's height
  (`aerodynamics.rs`). The strips' is by ground images with the fade (m7-strip-fade.md).
- **What's missing:** the taxi harness's tick with the strips' air in place of the legacy's.

## 3. The design: one switch in the taxi harness

**An air provider,** `Legacy` (today's, the default) or `Strips` (step 4's `Harness::forces`).
It's the only change to the taxi harness's tick:
- **With `Legacy`,** nothing changes: the same calls in the same order. Gate R1 checks that.
- **With `Strips`,** the force and moment the tick adds to the contact solve's come from step
  4's forces at each substep's state, in the same frame and at the same point.
  - The strips' memory (the lags) is read as it was at the tick's start, at every substep.
  - The targets advance once the tick is accepted. That's step 4's item 4 rule, applied to the
    taxi harness's substeps in place of its RK stages.
  - A tick the contact solve rejects leaves the memory unchanged, as it leaves the ground's.

**The pilots:** the acceptance harness's laws (speed hold, runway hold, wing leveler), ported
into the test module with their constants unchanged and named. The acceptance harness is an
integration test, so the crate can't call its support module. The take-off and landing
scripts' events are the acceptance harness's, word for word.

**The outputs:** per flight, the roll, the distance over 50 ft (take-off), the lift-off and
50 ft speeds, the touchdown speed and sink (landing), the time at rest, and the contact solve's
largest residual. Each run's output is committed before it's read.

## 4. Gates, frozen before code

1. **R1, the legacy provider changes nothing.** With `Legacy`, every existing taxi-harness test
   and gate passes unchanged. The prototype's items 7 and 8 reproduce their recorded numbers
   (the 486 m roll, 45.88 s to 50 ft, the 247 m landing roll, at rest at 34.13 s) to their last
   printed digit.
2. **R2, no air, no force.** With `Strips`, parked with the engine off in still air, the
   provider's aerodynamic and propulsive force and moment are exactly zero at every substep.
3. **R3, the take-off and landing fly.** With `Strips`, on the prototype's items 7 and 8
   scripts:
   - every substep solves inside the residual gate (1e-6 m/s);
   - nothing crashes;
   - contact mode ends once on the take-off, and begins once and never ends on the landing;
   - the strips' evaluation fails closed, as under B, and reports any failure.
4. **R4, the contact step converges.** The handbook-technique take-off at the POH's sea-level
   row, at the contact step and at half of it: the ground roll agrees to 0.5%. That's the
   halving gate's spirit, at a roll's scale.
5. **R5, deterministic.** Two runs give byte-identical outputs.

**Reported, not gated:** each training row's ground roll on both providers, beside the
handbook's, at the estimates. These are the ground fit's starting residuals, not a target.

## 5. What this doesn't do

- It doesn't fit anything. The ground fit's parameters, bounds and priors come in its amendment
  to m7-calibration-fit.md.
- It doesn't change the taxi harness's ground model, contact solve, tire, brake or material, or
  any of slice 1's gates.
- It doesn't touch production. The live contact branch (`ground/live.rs`) stays on the legacy's
  air until the strips are admitted there, in their own step.

## 6. The order

1. This note, reviewed.
2. The code on a branch from Claude2's (it needs `strips/`), with R1-R5 as tests, before any
   reported run. Then fmt, clippy `-D warnings` and a full verify.
3. One reported run at the estimates. Its output is committed before it's read.

## Questions for the review

1. **The memory rule:** the lags read at the tick's start through the substeps, the targets
   after acceptance. Agreed, or should the strips' memory advance per substep?
2. **R4's 0.5%:** is that tight enough for a roll the fit will read at ±10%, or too tight for
   the contact step?
