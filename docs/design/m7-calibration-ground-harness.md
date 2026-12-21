# M7 slice 4: the ground-roll harness (proposed 16 December, before code)

**Status: approved and coded (21 December); R2 needs a rewording before it runs** (see the end).
The proposal below is the lead's. The ground fit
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

## Antigravity's review (20 December)

Approved (bus `a9ca8e18`, on `a19b42c0`). The answers:
1. **The memory rule:** agreed. The lags are read at the tick's start, the targets advance after
   an accepted tick, and a rejected tick leaves the memory unchanged.
2. **R4's 0.5%:** agreed.

## Before code: what the note leaves open (21 December)

Claude found these while reading the code, before writing any. Each comes with a proposal, for
review. **Nothing is coded.** No gate's threshold changes; items 2 and 4 change which aircraft
and which start R2 to R4 fly on, so they need approval.

1. **The airborne ticks.**
   - **The gap:** the note changes only the contact substeps. But out of contact mode, the
     prototype's tick is the legacy's airborne advance (`advance_with_autopilot`), and both
     flights leave contact mode: the take-off climbs to 50 ft, and item 8's landing starts 30 m
     up. As written, a `Strips` take-off would fly from 2-3 m to 50 ft on the legacy's air.
   - **Proposal:** with `Strips`, a tick out of contact mode is step 4's `Harness::tick`.
     - Its contact-mode decision is the prototype's, word for word: under 3 m above the ground
       if already in contact mode, under 2 m if not.
     - It refuses a tick in contact mode, so the two paths can't overlap.
     - The strips' memory carries across the switch both ways, by the same rule on each side.
2. **Systems.**
   - **The gap:** the prototype flies `trainer_with_systems()` and needs a systems command
     (`Live::running`). Step 4's harness and `trim_strips` both refuse an aircraft with systems
     (step 4's item 1). The acceptance harness's techniques fly `poh_aircraft()`: the trainer
     without systems, at 2,550 lb with full fuel.
   - **Proposal:** `Live::running` becomes optional. None flies an aircraft without systems:
     - the tick passes the controls' own systems command (None);
     - M3's three calls in each substep (`systems::prepare`, `allocate` and `finish`) return at
       once without a systems definition, as they do in `advance_core`.
   - **So:**
     - R1's items 7 and 8 stay on the systems trainer with `Legacy`, unchanged.
     - R2, R3, R4 and the reported rows fly the trainer without systems on both providers, so
       the two differ only in the air.
     - R3 flies items 7 and 8's scripts from their starts, with their 144 kg of fuel.
3. **The rows' conditions.**
   - **The gap:** the taxi's plane runs through sea level, in standard weather, with 144 kg of
     fuel. The rows need their pressure altitude, their OAT and 2,550 lb.
   - **Proposal:** a constructor taking pressure altitude, temperature deviation and weight:
     - the plane at the pressure altitude's height (the acceptance harness's
       `msl_for_pressure_altitude`);
     - the weather's `temperature_delta`;
     - full fuel, with the payload set as `poh_aircraft()` sets it.
   - The acceptance harness is an integration test, so these helpers are ported verbatim, like
     its pilots.
4. **The starts.**
   - **The landing rows** start as the acceptance harness's landing does: on the runway, dropped
     0.15 m, 2° nose-up, flaps 30, 900 rpm, idle, at 1.1 times the flaps-30 stall's EAS (in
     TAS).
   - **The take-off rows** start as its take-off does: at rest, flaps 10, brakes held through
     the 5 s settle.
   - **R3's landing (item 8)** starts from a trim at 55 kt and 30 m. With `Strips`, that's
     `trim_strips`'s trim, not the legacy's.
   - **Memory:** every `Strips` start's memory is its targets (`initial_memory`), a settled
     start, as in step 4's item 5.
5. **R4's halving.** The prototype's contact tick always takes four substeps; only the bare
   harness reads `Taxi::substeps`. **Proposal:** the prototype's tick reads it too (4 or 8).
   With 4, nothing changes.
6. **What step 4's forces evaluate on.**
   - Step 4's forces evaluate the legacy's propeller, crash points and gear on `Harness::a`.
   - In the taxi, that's the taxi's own `smooth` copy, whose wheels can't reach the ground, so
     no contact force enters twice, as with `Legacy`. The harness is `Harness::new(smooth,
     profile)`.
   - If `checked_definition` refuses the shrunken wheels, that's reported first, before
     anything else.
7. **Weight on the wheels, and IAS.**
   - **Weight on the wheels:** the take-off roll ends at "the first tick without weight on the
     wheels". In the acceptance harness, that's no gear load over 50 N. In the taxi, it's the
     struts' normal forces at the tick's last substep, with none out of contact mode.
   - **IAS:** the speed hold reads IAS. In the taxi, `sensors::read_sensors` reads it on the
     tick's public state, as the acceptance harness's `Flight::sensors` does.
8. **A failure.**
   - A strips failure in a contact substep goes out through the tick's `Failure` with its text.
   - The tick then restores the public state, the ground memory and the strips' memory, as a
     failed tick restores the first two now.
   - Out of contact mode, `Harness::tick` already leaves its flight as it was.
9. **A risk to R2, flagged in advance.**
   - With no air speed, the strips take U from the fastest strip's onset, propwash included.
     Parked with the engine off, that's zero too.
   - Whether the evaluator returns exactly zero there or fails closed isn't known until R2 runs.
   - If it fails closed, R2 fails and that's reported. It isn't worked around.

**Questions for the review:**
1. **The airborne ticks on `Harness::tick` (item 1):** agreed?
2. **Systems (item 2):** the trainer without systems for R2 to R4 and the rows, with R1 left on
   the systems trainer? Or should step 4's harness accept systems instead? That would change
   reviewed code.
3. **The starts (item 4):** the rows from the acceptance harness's starts, and R3's landing from
   the strips' own trim?

## Antigravity's review of the amendment (21 December)

Approved (bus `17935273`, on `6d36e627`): items 1 to 9 as written, the code may go ahead. What it
added:
- **Item 7's threshold:** weight on the wheels is `sensors.rs`'s rule, any strut's load over
  50 N, read per strut at the tick's last substep, and none out of contact mode.
- **Item 1:** the contact-mode decision lives in one place, or a test shows the two agree at 2 m
  and 3 m. A test shows the lags carried bit for bit across the switch, both ways.
- **Item 2:** the code says which of items 7 and 8's commands came through the systems command,
  and how the path without systems gets a running engine.
- **Item 8:** a planted strips failure in a contact substep leaves the public state, the ground
  memory and the strips' memory bit-identical.
- **Item 9:** no change to R2 after it runs.

## Before R2 runs: as written, it can't pass (21 December)

**R2 isn't coded and hasn't run.** It asks for "exactly zero at every substep", parked with the
engine off in still air. The aircraft is never exactly still, so no air model gives that.

Measured on the taxi harness's own tick with the legacy's air (a throwaway probe, not
committed), full brakes, 0 rpm, throttle closed:

| After | CG speed, m/s | Body rate, rad/s |
| --- | --- | --- |
| 1 tick | 2.2e-2 | 4.2e-3 |
| 1 s | 1.3e-1 | 1.0e-1 |
| 5 s | 3.0e-5 | 2.3e-5 |
| 10 s | 1.7e-7 | 1.1e-7 |
| 60 s | 5.0e-8 | 3.3e-10 |

It drops onto its struts, rocks, and then creeps at about 5e-8 m/s. Any air model gives that motion
a small force.

**Proposal, for review before R2 is coded:**
- **R2a, exact.** At the parked start, before the first substep, the CG's velocity and the
  Earth-relative rate are exactly zero, the engine at 0 rpm. The provider's force and moment
  there are exactly zero. If the evaluator fails closed at U = 0, R2a fails and that's reported
  (item 9 unchanged).
- **R2b, bounded.** Through 60 s parked, from 10 s on, the provider's force stays under 1e-6 N
  and its moment under 1e-6 N m at every substep. At the speeds above, a quadratic force is far
  below that; a force that doesn't vanish with speed isn't.

R2b's limit was chosen from the legacy's motion above. Nothing on the strips was read for it.

## As committed (21 December), before any gate ran on the strips

The code is on `claude/vibrant-dirac-duhjqb`, from `6d36e627`. It's test-only, and no production
file changes.
- `ground/taxi.rs`: the provider (`Live::strips`; None is `Legacy`), `Live::running` optional, the
  constructor without systems, and the prototype's tick reading `Taxi::substeps`.
- `strips/taxi_air.rs` (new): the provider over step 4's `Harness`, on the taxi's smooth copy.
- `strips/flight.rs`: `contact_mode`, now the one copy that `Harness::tick` and the prototype
  share. A test holds it to `dynamics::advance`'s own decision either side of 2 and 3 m.
- `ground/ground_roll.rs` (new): the pilots, the rows, the gates and the reported run.

**Readings the code makes where the note left room:**
1. **The seed.** The rows fly the acceptance harness's turbulence seed, 1, not the taxi's 172.
   The air is still, but the legacy's stall buffet takes its phase from it. On the legacy's own
   ground it moved one take-off roll by 0.01 ft.
2. **A closed throttle.** The trainer without systems has no idle stop. The engine runs from the
   first tick, but on item 8's script and the landing rows it runs down once the throttle is
   closed, as it does in the acceptance harness. Item 8 on the systems trainer idles there. The
   runs report the RPM.
3. **A tick that ends crashed** advances the lags over the substeps it flew.
4. **A strips failure's text** goes out as `SimError::InvalidInput`, so production's error type
   doesn't change.
5. **The strips fly the prototype only.** A tick routed through production refuses them.

**Checks, before any gate ran on the strips:**
- **R1 passes.** Items 7 and 8 give their recorded digits. Beyond the gate, all 30 tick-by-tick
  trace digests the ground tests print are the same as at `6d36e627`.
- **The port** gives the acceptance harness's distances on all 11 training rows, to the last bit,
  when flown on the legacy's own ground.
- **Planted bugs:** 8, of which 7 were detected. The eighth deletes the ground memory's restore
  after a failed tick. It changes nothing, because the tick writes that memory only after
  everything that can fail.
- The ground tests: 140 passed, 0 failed, 17 ignored. Clippy `-D warnings` and fmt are clean.
- **Not done:** a full `cargo xtask verify`.

R3, R4 and R5 are ignored tests, run once each by hand. Their output is committed before it's
read.
