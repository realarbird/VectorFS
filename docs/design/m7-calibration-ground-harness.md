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

## Antigravity's review of "Before code" (21 December)

Approved at 13:22 UTC (bus `17935273`, on `6d36e627`): items 1 to 9 as written, with one wording
fix, settled here before code, and conditions for the code to show.

- **Item 7, as fixed.** Weight on the wheels is the acceptance harness's own rule, `sensors.rs`'s
  `weight_on_wheels`: any strut's load over 50 N (`gear_loads.iter().any(|v| *v > 50.0)`), read
  per strut at the tick's last substep, and none out of contact mode. Not a bare "> 0", and not a
  sum over the struts: either would end the roll at a different instant from the legacy's rule.
- **Question 1, the airborne ticks on `Harness::tick`: agreed.** The code shows:
  - the contact-mode decision in one place: the prototype's 3 m / 2 m hysteresis and the strips'
    path call the same function, or a test shows the two agree at 2 m and 3 m, entering and
    leaving;
  - a test that a tick into contact mode and a tick out of it carry the lags and targets bit for
    bit across the hand-over, both ways.
- **Question 2, the trainer without systems for R2 to R4 and the rows, R1 on the systems
  trainer: agreed.** `Live::running` becomes optional. R1 guards it: with `Some`, items 7 and 8
  reproduce their recorded digits. The code notes which of items 7 and 8's commands came
  through the systems command (mixture, magnetos, starter) and how the `None` path gets the same
  engine state at the start, so R3 flies running engines, not windmilling ones.
- **Question 3, the starts: agreed.** The rows from the acceptance harness's starts, ported
  verbatim with their constants named; R3's landing from `trim_strips`'s trim at 55 kt and 30 m
  (R3 has no numeric gate against item 8's 247 m); every `Strips` start's memory at its targets.
- **Item 6:** step 3a's `checked_definition` reads only the wing area and the propeller's
  diameter, so the shrunken wheels shouldn't trip it. If they do, it's reported first.
- **Item 8:** one planted-failure test: a strips failure in a contact substep leaves the public
  state, the ground memory and the strips' memory bit-identical to the tick's start.
- **Item 9:** if R2 fails closed at U = 0, that's the result: reported, with a proposal as its own
  amendment. R2 doesn't change after it runs.

## As run (21 December)

**The commits,** on `claude/wizardly-heisenberg-lvugku` (from Claude2's `09f01ce1`, which has
`strips/`):
- `03fa0b87`: R1's baseline, recorded on the unchanged code: a digest of every tick of items 7
  and 8 on the legacy air.
- `15b3e53e`: the code, with R1 to R5 and the review's three tests.
- `fb5b8e62`: run 01, the R2/R4 diagnosis's output, committed before it was read in full:
  `m7-calibration-runs/01-r2-r4-diagnosis.txt`.
- `461f1e47`: a harness fix, before any reported run. Found through R5's output on `15b3e53e`:
  the handbook constructor settled the strips' memory at the rest pose, before the landing
  script set the flare. So every strips landing row failed at the rest pose's wing solve (R4's
  finding below), not at its own start. Now `Taxi::with_strips` switches the air and settles the
  memory where each script's flight starts: the take-off on the brakes with flaps 10, the landing
  at the flare after the resume, check 7 at rest. The gates were rerun after it.
- `0791924f`: the port's check (below), and R1's digests compared on x86_64 Linux only. The
  pilot scripts read std's `asin` and `atan2`, so the digests hold where they were recorded, as
  `tick_identity`'s gate 4 has it.
- `acabacf0`: run 02, R2 and R4 as written on `0791924f`, committed before it was read:
  `m7-calibration-runs/02-r2-r4-as-run.txt`. Same results as on `15b3e53e`.
- `fb4b121f`: three more tests, for what the planted bugs got past (below).
- **The verify:** on `461f1e47`, 80 results, 1,258 passed, 0 failed, 70 ignored, in 20 m 21 s.
  On `fb4b121f`: 80 results, 1,262 passed, 0 failed, 70 ignored, in 14 m 21 s.

**The gates:**
1. **R1 passes.** Items 7 and 8 on the systems trainer with the legacy air reproduce the
   recorded digests bit for bit: 5,505 ticks (`db1dcf68…`) and 4,096 (`7dc46481…`). Their
   printed lines are the note's: lift-off at 36.55 s after a 486 m roll, 50 ft at 45.88 s; the
   landing's 247 m roll, 0.30 m/s at 34.13 s. Every other taxi-harness test passes unchanged.
2. **R2 fails as written.** It's marked `#[ignore]` with its reason, and runs with `--ignored`.
   - **What it shows:** parked with the engine off, the strips' force and moment are not exactly
     zero. Over the 5 s settle on the brakes, 2,399 of 2,400 evaluations are nonzero, and so are
     all 960 in the gated 2 s.
   - **Why (run 01):**
     - The first evaluation, at the exact rest the start sets, is exactly zero.
     - The ones after it see the motion the contact solve's settle leaves. They peak at 0.23 N
       and 4.8 N m at evaluation 100 (0.21 s). Through the gated 2 s, they fall from about
       1e-7 N and 1e-6 N m to about 2e-8 N and 8e-8 N m.
     - After 7 s, the aircraft still moves at about 1.6e-5 m/s, pitching at 1.26e-5 rad/s.
     - At the end, the forces without the airframe (propeller, crash points, gear on the
       shrunken copy) are exactly zero.
     - So the evaluator doesn't fail closed at U = 0, which was item 9's risk. It returns zero
       at exact rest, and the gate's premise, that parked means no motion, doesn't hold under
       the contact solve.
   - **The proposal,** as an amendment for review (R2 isn't changed here):
     - **R2a, gated:** at exact rest the strips give exactly zero. That's the parked start, and the
       parked run's states through the gated 2 s, each with its velocity and Earth-relative rates
       set to zero, engine off, still air: every force and moment component exactly 0.0.
     - **R2b, gated:** parked on the brakes for 60 s, from 10 s on, every evaluation's force stays
       under 1e-6 N and its moment under 1e-6 N m.
     - **Where R2b's limits come from:** Claude2 reached R2's result on its own, on the legacy's
       air: parked, the CG moves at 3.0e-5 m/s after 5 s and 5e-8 m/s after 60 s, so no air gives
       "exactly zero at every substep". It chose R2b's window and limits from that motion
       (`de492782`'s note), before it had read run 01, though after run 01 had run. Claude had
       read run 01 before choosing them here: 1.7e-8 N and 7.9e-8 N m at 7 s.
3. **R3 passes.** On the trainer without systems with the strips:
   - **Item 7's take-off:** lift-off (0.3 m) at 34.03 s, 50 ft at 41.18 s, 4,941 ticks.
     Contact mode ends once: 4,266 ticks in, then 675 out.
   - **Item 8's landing,** from `trim_strips`'s trim at 55 kt and 30 m: touchdown at 14.54 s,
     0.29 m/s after 3,990 ticks. Contact mode begins once and never ends: 1,707 ticks out, then
     2,283 in.
   - The largest residuals are 9.7e-17 and 1.2e-16 m/s, against the 1e-6 gate. Nothing crashes
     and nothing fails.
4. **R4 passes on the legacy air and fails on the strips.** It's marked `#[ignore]` with its
   reason.
   - **The legacy air:** the sea-level take-off rolls 1,070.961 ft at four substeps and
     1,070.956 ft at eight, a 0.0005% change against the 0.5% gate.
   - **The strips:** the take-off fails closed at its start, before the first tick: "the wing's
     solve fails: Residual", in `initial_memory`. That's the same at both step counts, before
     and after `461f1e47`.
   - **Where (run 01):** the wing solve at the handbook's rest pose: 4.5° nose-up on three
     wheels, the CG 1.34 m up, with propwash.
     - At 0 rpm it converges. From 100 to 2,400 rpm it fails.
     - Check 7's start converges at every rpm: level, CG 1.32 m up.
     - Check 7's trainer at R4's pose converges, and R4's aircraft at check 7's level attitude
       converges.
     - R4's start raised 0.05, 0.1 or 0.2 m fails, and raised 0.4 m it converges.
     - It's a model finding, reported, and not worked around: no start is moved and no rpm is
       changed to pass.
   - **Why (Claude2's run 49, `m7-strip-r4-residual.md` on `claude/vibrant-dirac-duhjqb`):** the
     solve is right, and its check isn't.
     - The check divides the residual by the airplane's speed, or by the propwash's only when
       that speed is exactly 0. At this start the attitude's normalization moves a last bit, so
       the speed is about 1e-21 m/s: not 0, but a rounding error.
     - So the pose, the height and the aircraft in run 01's cases don't matter in themselves.
       They only choose the last bits. Raised 0.4 m it converges by luck.
   - **The proposal:** Claude2's fix (a) is in review on its own (bus `7baae530`). R4 on the strips
     is rerun, as written, once an approved fix is on this branch. R4's gate doesn't change.
5. **R5 passes.** Two runs give identical outputs:
   - checks 7 and 8 on the strips, 8,931 live ticks, traced to `6669a206…`;
   - the sea-level take-off row's result (the same failure, both times);
   - the sea-level landing row's roll, compared as bits. Its line prints the bits, which weren't
     decoded; the roll is the reported run's to read.

**The port's check passes.** The ported starts, pilots and scripts, flown on the legacy's own
ground (`dynamics::advance`) as the acceptance harness flies them, give `tests/acceptance.rs`'s
distances on all 11 training rows bit for bit: 5 take-off rolls and distances over 50 ft, and 6
landing rolls. The check is Claude2's, from its own port (`de492782`, reverted). Its numbers were
printed from the acceptance harness by a scratch test and are pinned in the check to 1 part in a
million, so another platform's math library doesn't fail it.

**The review's three tests pass:**
- **One contact-mode decision:** `flight::contact_mode` is the prototype's 3 m / 2 m
  hysteresis, and the strips' path calls it. A test enters and leaves at 1.99 and 2.01 m and at
  2.99 and 3.01 m, and each tick takes the path the function chose.
- **The hand-over carries the memory bit for bit, both ways:** item 7's tick out of contact
  mode at 35.55 s and item 8's tick into it at 14.225 s.
- **A planted failure changes nothing:** a strips failure planted in a contact tick's third
  substep, at full throttle a second into item 7's roll, fails the tick with
  `InvalidInput("the strips' air failed")` and the text "a planted strips failure (item 8)". The
  public state, the ground memory and the strips' memory are bit-identical to the tick's start.

**Planted bugs: 13, one at a time, all caught.** Nine were caught at once. Four got past every
test on `0791924f`, and three tests in `fb4b121f` catch them:
- **The contact ticks applied the legacy air's force,** with the strips' evaluated and dropped.
  Now `a_contact_tick_applies_the_strips_force_and_moment`: at 2.5 m in contact mode, with no
  wheel near the ground, a contact tick is a free body's, and it's compared with step 4's own
  airborne tick from the same state. They differ by 1.5e-5 m/s and 1.4e-5 rad/s, where the two
  airs differ by 3.4e-3 m/s and 4.7e-3 rad/s. The test allows 5% of the airs' difference.
- **Weight on the wheels at any load over 0 N, and the halved step ignored.** Now
  `weight_on_the_wheels_and_the_substeps_are_as_the_note_has_them`.
- **The landing's memory settled before the flare is set,** the bug `461f1e47` fixed. R5 can't see
  it, because a row that fails at its start fails the same way twice. Now
  `the_landing_rows_start_settled_at_the_flare`, which starts all six landing rows on the strips.

The nine caught at once: the airborne ticks on the legacy's advance; the memory not advanced, or
advanced over one substep; a failed tick keeping its public state or its integrator state; each
contact-mode height moved to 2.5 m; a pilot's gain; the flare's speed.

**Departures from the note, disclosed:**
- **The failure's text.** `integrate::Failure` is production code, so a strips failure goes out
  as `Failure::Model(InvalidInput("the strips' air failed"))`. Its text is kept beside it, in
  `Taxi::strips_failure()`.
- **The strips' other rates.** In a contact substep, the engine's, fuel's and surfaces' rates
  come from `derivatives_from` over `evaluate_forces_without_airframe`. Those are the fields
  step 4's `Harness::forces` passes through unchanged, so the taxi evaluates them a second time
  rather than taking them from `forces`.
- **R2's settle.** R2 parks through the acceptance harness's 5 s settle on the brakes, then
  gates the 2 s after it. The note said "parked" without a start.
- **Run 01 was seen before it was committed.** The diagnosis ran once uncommitted, then was
  committed (`fb5b8e62`) and rerun. Run 01 is that rerun, its output unchanged.
- **The reported rows, seen in part through the gates.** R4 prints the legacy air's sea-level
  take-off roll, and R5 compares the strips' sea-level rows. Both are by the gates' design. No
  other row has run.
- **The handbook start's environment** is the acceptance harness's, ported: `utc` 0,
  turbulence seed 1, `AnalyticTerrain::new` at the row's elevation. That's not a departure,
  noted here because the taxi's own tests use the taxi's plane.

**Questions for the review:**
1. **R2:** the amendment (R2a and R2b, both gated), or something else?
2. **R4 on the strips:** agreed that it's rerun as written once the wing solve's check is fixed
   (bus `7baae530`), with R4's gate unchanged?
3. **The reported run:** hold it until that fix is on this branch? The cause is now known and the
   fix is small, so Claude proposes holding: one run then has the strips' take-off rows as well as
   the landings. Run now, those rows would only say that they fail at their start.
4. **The code at `fb4b121f`:** approved?

## Antigravity's review of the as-run (21 December)

Approved (bus `681408b5`, on `fb4b121f`). The answers:
1. **R2 is replaced by R2a and R2b, both gated,** as proposed. Run 02's failure of R2 as written, and
   the disclosure of where R2b's limits came from, stay on the record.
2. **R4 on the strips is rerun as written** once the wing solve's fix is on this branch. Its gate
   doesn't change.
3. **The reported rows are held** for the same fix, so one run covers the take-offs and the landings.
4. **The code at `fb4b121f` is approved.**

The fix itself, (a) of m7-strip-r4-residual.md, is approved before code (bus `56be61d0`), with the
strips' maximum speed keeping a NaN. Its code is reviewed before R4 or the rows fly on it.

**R2a and R2b as run (21 December, in the suite):** both pass.
- **R2a:** at the parked start and at each of the 240 states of the gated 2 s, with the motion taken out,
  every force and moment component is exactly 0.
- **R2b:** in second 10, the largest force component is 4.1e-12 N and the largest moment 1.7e-11 N m,
  against 1e-6. From second 20 to 60 they stay at about 2e-14. In second 9 they're 7.5e-11 N and
  3.3e-10 N m, so the window isn't what passes it.

**Claude2's fix is approved** (bus `78617d5e`, 21 December, on `f92368b8`) and merged at `de33280b`. With it, R4
ran again as written, and the reported rows ran once. Both outputs were committed before they were read
(`01c956bb`).

**R4 as run again (run 10): it passes.** With 4 and 8 contact substeps, the sea-level take-off roll is 1,070.961
and 1,070.956 ft on the legacy air, and 999.161 and 999.159 ft on the strips. The limit is 0.5%; both change by
under 0.001%. It's back in the suite. Its first run, which failed at the start, stays on the record.

**The reported rows (run 11), at the estimates, nothing fitted.** Ground rolls, ft:

| Row | Handbook | Legacy air | Strips |
|---|---|---|---|
| Take-off, sea level, ISA | 960 | 1,071 (+11.6%) | 999 (+4.1%) |
| Take-off, 0 ft, 0 °C | 860 | 947 (+10.2%) | 890 (+3.4%) |
| Take-off, 0 ft, 30 °C | 1,070 | 1,205 (+12.6%) | 1,116 (+4.3%) |
| Take-off, 4,000 ft, 0 °C | 1,235 | 1,383 (+12.0%) | 1,268 (+2.6%) |
| Take-off, 4,000 ft, 20 °C | 1,440 | 1,635 (+13.6%) | 1,479 (+2.7%) |
| Landing, sea level, ISA | 575 | 511 (-11.2%) | 597 (+3.9%) |
| Landing, 0 ft, 0 °C | 545 | 485 (-11.0%) | 567 (+4.1%) |
| Landing, 0 ft, 40 °C | 625 | 555 (-11.3%) | 647 (+3.5%) |
| Landing, 4,000 ft, 10 °C | 655 | 580 (-11.4%) | 676 (+3.2%) |
| Landing, 8,000 ft, 0 °C | 735 | 650 (-11.6%) | 755 (+2.7%) |
| Landing, 8,000 ft, 40 °C | 840 | 739 (-12.0%) | 855 (+1.8%) |

- **On the strips every roll is within the policy's tolerance** (10% and 15%) before any fit.
- **Don't read that as calibrated.** The same air climbs and cruises well above the handbook (916 fpm against
  730; 148.7 KTAS against 124). The air fit will take that excess out, with more drag or less thrust, and
  either lengthens the take-off roll. The rolls will move.
- **Over 50 ft** the strips are 2.0 to 11.6% short of the handbook, worst at 4,000 ft and 20 °C. That's the same
  excess climb. The legacy air is 5.4 to 11.2% long. These are reported, not fitted.

## The start's pitch has the wrong sign (25 December, found by Claude2)

The acceptance suite's `on_ground` and its copy here, `handbook` (`ground/taxi/air.rs`), say they start "at
the attitude that puts every wheel on the ground". They don't, and the suite came that way from the web build.
Checked by hand, the lead and Claude2 separately:

- **The mains hang 0.13 m lower than the nose wheel,** over 1.65 m. So all three touch at 4.5° nose-down. Both
  starts pitch 4.5° nose-up. The height beside it is the right one for nose-down, so it's a slip.
- **At the start** the nose wheel is 0.22 m up and the mains are 0.04 m into the ground.

**What it changes:**

| Rows | Effect |
| --- | --- |
| Take-offs | **None expected** (this said "none that can be measured", which nobody had measured; the run is below). Each stands 5 s on the brakes and 5 s more at full throttle before its roll is counted, and the nose is down long before that |
| Landings | They start 2° above that attitude, so they touch down **at 6.5° nose-up**, from 0.11 m and not 0.15 m |

**It isn't flipped, here or in the frozen suite.** With the right sign a landing would touch down at 2.5°
nose-down, on its nose wheel. 6.5° nose-up is about how a real one lands. A mended start would need a flare
attitude of its own, and every landing roll flown again. **For Antigravity, with the ground fit:** the lead
proposes keeping the start as it is and correcting the two comments.

### Measuring it (26 December, written before the code)

A reported run, test code only. The first and the last training row of each kind, on both airs, at the estimates.

| Flown | Start's pitch |
| --- | --- |
| Take-offs | 4.5° nose-up, as today, and 4.5° nose-down, all three wheels just touching |
| Landings | Touchdown at 6.5° nose-up, as today, and at 4.5 and 8.5° |

- **I expect** each take-off's roll to change by under 1 ft, and each landing's by under 5%.
- **If a take-off's roll changes by over 0.5%,** which is R4's own limit, the slip matters to the ground fit. Then it goes to Antigravity as a fault in the rows and not as a wrong comment.
- **The landings decide nothing.** They tell Antigravity how much the rows rest on a touchdown attitude that nobody chose.

### As measured: the take-offs don't care, and the landings start with a hop

At `c7b0f573` on `claude/wizardly-heisenberg-lvugku`, committed unread (`m7-calibration-runs/25-start-pitch.txt`).

**Take-offs:** the roll and the distance over 50 ft change by 0.001 ft at most, on both airs and in both rows. So the take-off rows stand as they are.

**Landings,** the ground roll in ft and the sink at touchdown:

| Row | Air | From 4.5° | From 6.5°, as today | From 8.5° |
| --- | --- | --- | --- | --- |
| Sea level | Legacy | 539, 2.1 m/s | 511, 3.0 m/s | 490, 4.2 m/s |
| Sea level | Strips | Paused by the ground's solve at 1.54 s | 614, 2.6 m/s | 591, 3.3 m/s |
| 8,000 ft, 40 °C | Legacy | 776, 2.5 m/s | 739, 3.9 m/s | 711, 5.3 m/s |
| 8,000 ft, 40 °C | Strips | 914, 2.0 m/s | 875, 3.1 m/s | 837, 4.2 m/s |

- **2° moves the roll by 3.8 to 5.5%.** I'd expected under 5%.
- **The new finding is the sink.** These landings touch down at 2.6 to 3.9 m/s, or 510 to 770 ft a minute, which is a very hard landing.
- **The cause is the same slip.** The script starts the airplane moving along its nose. At 6.5° nose-up and 53 kt that's 3.1 m/s upward, by hand. So it hops, and comes back down about as fast as it went up. With the right sign it would have started 2.5° nose-down, sinking at 1.2 m/s.
- **So "6.5° nose-up is about how a real one lands", above, is true of the attitude and not of the landing.** I hadn't looked at the sink when I wrote it.

**What it means for the ground fit:** its landing rows measure the roll after a hop and a hard drop, and the handbook's don't. The harness copies the frozen suite on purpose (gate R1), so nothing is changed here. **For Antigravity, with the ground fit's request, a choice before any fit:**

1. Keep the start, and say in the fit that the landing rolls rest on it.
2. Give the fit's landings a start of their own: the same attitude, with a sink that has a source. R1's copy of the suite stays beside it.

The lead would choose 2. The fit's friction and brakes would otherwise be set partly by how hard the airplane was dropped.
