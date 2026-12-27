# M7 slice 4, step 3: the fitting tool (proposed 16 December, before code)

**Status: approved on 20 December (bus `a267e1e9`), and its "Before code" section, at the end, on
21 December (`23924758`).** It's the lead's. It's item 3 of m7-calibration.md's order: "The fitting
tool, test-only (an ignored test or an `xtask`, decided in its own note), with the air fit run and
frozen, then the ground fit with the air frozen."

This note decides how the tool is built and what it must show before any real fit runs.
- The real fit doesn't run until slices 2 and 3 are done (m7-calibration.md, "When"), the
  tolerance policy is approved (m7-calibration-policy.md, bus `85f8723b`), and the holder's
  selection hash is committed (step 2).
- The tool's code and its own gates (section 6) can come before that. They use synthetic data
  and runs already recorded, never a handbook row the fit hasn't been given.

## 1. Where the tool lives: an ignored test in vfs-sim

The tool is `crates/vfs-sim/src/strips/fit.rs`, `#[cfg(test)]`. Its runs are `#[ignore]` tests,
run by hand in release. Each output is committed to `docs/design/m7-calibration-runs/` with its
command, commit, host, start and end lines, before it's read. That's the strips runs'
discipline.

Why not an `xtask`:
- The tool needs crate-internal code: the strips' `Harness`, `trim_strips`, and the legacy
  propulsion split from step 4. An `xtask` would need those made public.
- As a test it is test-only by construction: nothing in production can call it.

## 2. What's fitted

### The air fit

The rows: m7-calibration.md's training subset, through the acceptance reference
(`crates/vfs-sim/tests/acceptance.rs`, `reference_c172s::poh` and the old `held_out`):
- the stall speeds at flaps 0, 10 and 30;
- the full-throttle climbs (2 POH rows, 7 old held-out rows);
- the cruise rows at 8,000 ft (2) and the old held-out cruise rows (11). Each gives its RPM,
  or its speed for a full-throttle row, and its fuel flow;
- the static RPM range;
- the glide.

Each row is measured by its channel's method in m7-calibration-policy.md, section 1.
- **A row with a policy tolerance** enters with residual (prediction − observation) / u, where u
  is the larger of the tolerance and the row's reading uncertainty (policy, section 4).
- **A range row** (static RPM 2,300-2,400) enters as 0 inside the range, and outside it as the
  distance to the range over half its width.
- **The service ceiling and any other row with no tolerance in the policy** is reported, not
  fitted.

The parameters, each a change from its current estimate, and each bounded:

| # | Parameter | Estimate (provenance) | Bound | Prior σ |
| --- | --- | --- | --- | --- |
| A1 | Wing profile drag factor, attached flow | 1 (Report 824's sections) | 0.8 to 2.5 | 0.5 |
| A2 | Tail and fin profile drag factor, attached flow | 1 (the profile's tail section) | 0.8 to 2.5 | 0.5 |
| A3 | Body element drag area | 0.19 m² (the legacy's estimate) | 0.10 to 0.60 m² | 0.15 m² |
| A4 | Wing section cl_max factor | 1 (Report 824) | 0.85 to 1.15 | 0.08 |
| A5 | Flaps' cl_max increment factor | 1 (Report 661, the user's choice) | 0.7 to 1.3 | 0.15 |
| A6 | Propeller thrust coefficient factor | 1 (the original VectorFS propeller fit, estimated) | 0.8 to 1.2 | 0.1 |
| A7 | Propeller power coefficient factor | 1 (the same) | 0.8 to 1.2 | 0.1 |
| A8 | Engine induction exponent | 0.94 (`engine_loss`, estimated) | 0.7 to 1.2 | 0.15 |
| A9 | Engine pumping fraction | 0.1 (the same) | 0 to 0.2 | 0.05 |

Why the drag bounds are wide:
- Step 4b's R1 put the strips at 916 fpm against the handbook's 730, and at 148.7 KTAS at
  8,000 ft against 124.
- At a fixed power, the speed goes as the drag coefficient's cube root. Closing that speed gap
  alone needs about 1.7 times the parasite drag.
- Report 824's sections are smooth models. Rough or riveted wings and gaps typically add a large
  fraction.
- The bounds let the fit find where the drag goes. The priors keep it from putting it all in one
  place without evidence.

**Held at their estimates, with the reason (question 1):**
- **The lift slope, the zero-lift angle and the tail's incidence.** m7-calibration.md lists
  them, but no training row observes α or the trim's elevator. They'd move only by the prior,
  and the fit would report a direction it can't see. Slice 4's assessments (gate 5) read them
  instead.
- **The stall's shape past the peak.** No training row reads it. Step 4b's findings (the
  stall's weak roll damping) go to the assessments, not the fit.
- **The engine's `rpm_efficiency_loss` (70).** Its only effect is at high altitude and low RPM,
  where no training row sits.
- **Fuel flow's coefficients** (question 2). The fuel flow rows then constrain power only.

### The ground fit, with the air frozen

The rows: the take-off and landing ground rolls (POH and the old held-out rows). The distances
over 50 ft follow from both fits and are checked afterward, not fitted (m7-calibration.md).

The parameters:
- **G1:** the tires' rolling resistance in slice 1's tire model;
- **G2:** the brakes' torque capacity (230 N·m per main wheel in the trainer's definition);
- **G3:** the pavement's dry friction, within the range its provenance states.

Each gets its estimate, bound and prior in the ground fit's amendment.

**It needs a harness that doesn't exist yet:** a take-off and landing roll with the strips' air
and slice 1's ground in one flight (step 4's harness is airborne only). That harness gets its
own note, with gates, before the ground fit's amendment.

## 3. How the parameters act: an overlay, never the legacy's definition

The trainer's definition and the legacy's code don't change (calibration gate 1). The fitted
values are a separate parameter file. The tool applies it as an overlay, to a copy, on the
strips' path only:
- **Profile drag (A1, A2):** cd′(α) = cd(α) · (1 + (k − 1) w(α)).
  - w is 1 over the attached range, from the polar's negative peak to its positive peak.
  - It falls by smoothstep to 0 over the next 10° past each peak.
  - So the separated flow's drag, the flat plate's in a spin, stays at the table's.
- **cl_max (A4):** cl′(α) = cl(α) · (1 + (k − 1) s(α)).
  - s rises by smoothstep from 0, where cl first reaches 0.6 cl_max, to 1 at the positive peak.
  - It falls back by smoothstep to 0 over the next 10°.
  - So the peak scales, while the linear range and the deep stall don't.
- **The flaps' increment (A5):** each `cl_max_increment` point's increment times k.
- **The body drag area (A3):** `BodyElementDefinition::drag_area_m2`, replaced.
- **Propulsion (A6-A9):**
  - The strips' path calls the legacy's propeller and engine equations through step 4's split,
    with ct times A6, cp times A7, and the two `engine_loss` fields replaced.
  - The legacy's path doesn't take the factors.
  - Multiplying by 1.0 is exact in IEEE arithmetic, so at the estimates the strips' path
    reproduces today's propulsion bit for bit. Gate F2 checks it.

**The parameter file:** JSON, with each parameter's value and its estimate, bound and σ, plus
the commit and run that produced it. "Frozen" means committed with its SHA-256 recorded
(calibration gate 2).

## 4. The algorithm

The objective is a bounded least squares with a pull toward each estimate. That's
m7-calibration.md's, and its review's answer 3:

  Φ(p) = Σᵢ rᵢ(p)² + Σⱼ ((pⱼ − p0ⱼ) / σⱼ)²

- **Method:** projected Levenberg–Marquardt, in f64, written in the test module. There's no new
  crate: the system is at most 9 by 9, solved by Cholesky on Jᵀ J + λ D, with D the diagonal of
  Jᵀ J.
- **The Jacobian:** central differences with step hⱼ = 10⁻³ times parameter j's bound width.
  Every row evaluation is a converged trim or flight, so its result is a smooth function of p.
  Gate F6 checks that.
- **The bounds:** after each step, every parameter is clamped into its bound. A parameter at a
  bound whose gradient points out of it is held there for that step.
- **λ:** starts at 10⁻³, ×10 on a rejected step, ÷10 on an accepted one.
- **It stops** at the first accepted step whose relative decrease in Φ is under 10⁻⁹, or after
  40 iterations. Both are reported.
- **Deterministic:**
  - the start at the estimates;
  - the rows evaluated in the reference file's order, one thread;
  - every sum in a fixed order;
  - no time or randomness.

## 5. The report

Each run reports:
- **every row:** its provenance (figure, page, row), the observation, the prediction, u, the
  residual and the channel;
- **every parameter:** its start, end, bound (marked where active), σ, and its prior term's
  share of Φ;
- **Φ** split into its data and prior parts, with the iterations and the stop reason;
- **identifiability:** the scaled Jacobian's singular values at the end, with the parameter
  combination along each of the two smallest;
- **the intermediate forces** at each trim, as a diagnostic: the strips', propeller's and body's
  contributions beside the legacy's (m7-calibration.md).

## 6. The tool's gates, frozen before its code

1. **F1, the legacy unchanged.** This is calibration gate 1: the corpus (8,715 checkpoints, its
   sorted SHA-256 `821a53d7…a3a99e3`), the v2 and v3 replays, the factories' bytes and the
   legacy acceptance suite.
2. **F2, the overlay at the estimates is the identity, bit for bit.** At every state gate H
   evaluates (`strips/gate_h.rs`) and every trim step 4's report prints (`strips/report4.rs`),
   the strips' forces and moments and the propulsion's thrust, torque and fuel flow equal the
   un-overlaid path's.
3. **F3, the evaluator measures what was measured.** At the estimates, its sea-level climb at 74
   KIAS and its full-throttle level speed at 8,000 ft, at run 42's conditions, match run 42's
   printed values (916 fpm, 148.7 KTAS) to their last printed digit.
4. **F4, deterministic.** Two runs from the same inputs give byte-identical reports and
   parameter files.
5. **F5, the optimizer finds a known answer.**
   - The observations are replaced by the model's own predictions at p*, with each parameter
     at its estimate plus 0.3 times the distance to its upper bound, and the prior's weight set
     to zero.
   - Every parameter must come back within 1% of its bound width, and every row's residual
     under 10⁻³.
   - A parameter that doesn't come back is an identifiability finding. The parameter set is
     reconsidered in review before any real fit. Bounds and steps aren't tuned to pass.
6. **F6, the derivatives are smooth.** At the estimates, the central-difference Jacobian at hⱼ
   and at hⱼ/2 agree to 1%, relative, in every entry larger than 10⁻⁶ of its column's largest.
7. **F7, the bounds hold.** Every iterate in F5's run and in the real fit is inside every bound.

F1-F7 run on the tool's commit, before the selection hash exists. **The real air fit**, on the
training rows, runs once after step 2's hash. Its report and frozen file are calibration gate 2.
The ground fit then follows its own amendment.

## 7. What this doesn't decide

- the candidates file and the selection (step 2), and who holds them (the user chose
  Antigravity, 16 December);
- the ground roll harness (its own note);
- how the calibrated parameters reach production, when slice 2's strips are admitted there;
- anything about the held-out evaluation, which stays m7-calibration.md's protocol.

## Questions for the review

1. **Hold the lift slope, zero-lift angle, tail incidence and post-stall shape at their
   estimates,** since no training row observes them? Or fit them with the prior and report
   them as unobserved?
2. **Fuel flow:** keep its two coefficients fixed, so the fuel rows constrain power only, as
   proposed? Or add a fuel-flow factor (estimate 1, bound 0.8 to 1.2, σ 0.1)? A factor would
   let the fuel rows be met without touching the propeller.
3. **The table's bounds and σ:** are these acceptable, in particular the wide drag bounds that
   R1's gap calls for?
4. **An ignored test, not an `xtask`:** agreed?

## Antigravity's review (20 December)

Approved (bus `a267e1e9`, on `cb56c768`). The answers:
1. **The unobserved parameters:** held at their estimates, as proposed.
2. **Fuel flow:** its coefficients stay fixed, as proposed.
3. **The bounds and σ:** accepted, the wide drag bounds included, with F5 guarding
   identifiability before any real fit.
4. **An ignored test:** agreed.

## Before code: what the note leaves open (21 December)

Claude found these by reading the code the tool sits on, before writing any of it. Each comes
with a proposal. **Nothing is coded, and no row has been evaluated on the strips for it.** What
the strips are already known to give on the training rows is slice 2's: run 42's sea-level climb
and top speed at 8,000 ft, and the 1 g stall speeds (m7-strip-step4b.md, the flaps finding).

No bound, prior, tolerance or gate threshold changes. Items 1, 2 and 3 change how a row is
evaluated, so they need approval before F5 and F6 run.

1. **The full-throttle level speed is a bisection today, and F6 can't pass on one.**
   - **The gap:** `maximum_level_flight` halves 80 to 150 KTAS 14 times on whether the trim
     converges, so its answer moves in steps of about 0.004 kt. The Jacobian's step for A1 is
     0.0017, which moves the speed by a few hundredths of a knot at most, so the steps alone are
     around a tenth of the difference. F6 asks for 1%.
   - **Proposal:** the same quantity, solved directly: a level trim with the throttle fixed at 1
     and the true airspeed an unknown in its place. At the estimates it must agree with the
     bisection to 0.01 kt on every full-throttle row, checked before F6 runs.
2. **Trims stop at a residual of 1e-5, and the Jacobian reads differences near it.**
   - **The gap:** `trim_with` stops at the first iterate under 1e-5 (m/s² and rad/s²). A row's
     RPM can then be off by around 0.01 RPM, against differences of about 1 RPM for A1 and less
     for the smaller terms.
   - **Proposal:** the tool carries on from `trim_strips`'s answer with Newton steps on the same
     seven equations until the residual stops falling. `trim_strips` itself doesn't change. The
     report prints each row's final residual.
3. **The static RPM needs no ground flight, and on the strips it can't have one.**
   - **The gap:** the acceptance harness runs the engine up on the brakes for 10 s. On the strips
     that starts at the handbook's rest pose with the propeller turning, where the wing's solve
     fails (m7-calibration-ground-harness.md, "As run", R4).
   - **Proposal:** the static RPM is the propeller and engine's balance at zero airspeed, full
     throttle, sea level ISA. No airframe or ground term enters the RPM's equation. So the tool
     solves that balance on `evaluate_forces_without_airframe`. At the estimates it must agree
     with the acceptance harness's run-up to 2 RPM, checked first.
4. **Which rows are full throttle.**
   - **The gap:** acceptance.md says every 2,700 RPM row is measured as a maximum level speed.
     Its code does that for the four old held-out rows, but trims `poh::CRUISE_8000FT`'s 2,700
     RPM row at its speed and reads the RPM.
   - **Proposal:** acceptance.md's rule. All five 2,700 RPM rows enter as a speed (±1 kt) and a
     fuel flow. Their RPM is reported beside 2,700, not fitted, as section 2 has it.
5. **The climbs and the glide are flown,** as the policy says, by the acceptance harness's
   pilots (25 s to settle and 20 s measured; the glide 30 s and 60 s). A strips tick costs 0.25 ms
   (step 4's run 37), so all ten flights take about 15 s, and a Jacobian about 5 minutes. That's
   affordable, so nothing is replaced by a steady trim. The pilots are the ones ported for the
   ground harness, which fly the acceptance harness's field rows bit for bit.
6. **The stall rows, where the strips fail closed.**
   - **The gap:** the method scans α from 0° to 24° for the greatest trimmed lift, and skips an α
     whose pitching moment the elevator can't zero. The strips can also fail closed past the
     stall. Skipping those would understate the lift without a word.
   - **Proposal:** a failure is counted and printed with its α. The row has a value only if no
     evaluation failed from 0° to 2° past its greatest lift. Otherwise the row has failed.
7. **A row that fails.**
   - **The gap:** the bounds allow 2.5 times the profile drag. There, a cruise row's speed may
     need more than full throttle, and its trim doesn't exist. The note doesn't say what the fit
     does.
   - **Proposal:** a trial step where any row fails is rejected, as if Φ had risen. A failure at
     the start, or in a Jacobian, stops the run and is reported by row. No row is dropped, and no
     value is made up for one.
8. **The propeller's factors, without touching production.**
   - **The gap:** ct and cp are inside `aerodynamics::forces`, which the legacy shares.
   - **Proposal:** the overlay corrects the split's result in test code. The thrust gains
     (A6 − 1) times itself, in the force and in the value the slipstream reads. The RPM's rate
     loses (A7 − 1) times the propeller's torque, over the inertia. The propeller's torque comes
     back from the result's own terms: with no wheel or crash point touching, its rolling moment
     is minus the engine's torque. The factors act after the coefficients' clamps. At 1, both
     corrections are exactly zero, which F2 checks bit for bit.
   - A8 and A9 are fields of the aircraft definition, replaced on the tool's own copy.
9. **The tables' factors act at the tables' own angles.** A1, A2 and A4 scale the nodes'
   values, and the evaluator interpolates between them as it does now. No node is added. The
   peaks that set the ranges are the unscaled polar's.
10. **Weight and conditions.** The rows fly `poh_aircraft()` at 2,550 lb with full fuel, at the
    row's pressure altitude and temperature through `msl_for_pressure_altitude`, as the
    acceptance harness does. F3 alone flies run 42's conditions.
11. **Speed fairings.** The policy asks this note to say whether the trainer's drag includes them.
    - **It doesn't say either way:** the 0.19 m² body drag area is an estimate, with no part
      named for the wheels.
    - The rows do include them (page iv). So the fitted drag is that of an airplane with
      fairings.
    - **Proposal:** no correction to any row. The parameter file records that the drag is fitted
      to rows flown with fairings.

**Questions for the review:**
1. **The full-throttle speed solved directly (1), with trims carried past 1e-5 (2):** agreed?
2. **The static RPM from the propeller and engine alone (3):** agreed?
3. **All five 2,700 RPM rows as speeds (4):** agreed? It follows acceptance.md, not the
   acceptance harness's code for the one POH row.
4. **A failed row rejects the step or stops the run (6, 7):** agreed?
5. **Speed fairings: no correction (11):** agreed?

## Antigravity's review of "Before code" (21 December, bus `23924758`)

**Approved: all 11 items, the five questions as proposed.** So F5 and F6 can run once the rows are
coded and their two checks pass (the level speed within 0.01 kt of the bisection, the static RPM
within 2 RPM of the run-up).

Two notes for the code, both on the propeller's torque (items 3 and 8):
- **No contact in the static solve.** The torque is read from the rolling moment, which a wheel or a
  crash point would add to. The solve must put the ground well below the airplane, or assert that
  nothing touches.
- **The friction term and the unit:** inverting the RPM's rate needs the 2 tanh(rpm / 80) friction and
  the 30/π from rad/s to RPM. A test compares the torque recovered with the formula's own
  cq ρ n² D⁵, and checks a step with A7 away from 1.

## The code, and predictions for its gates (21 December, before F4 to F7 run)

The tool is `674836a4` on `claude/wizardly-heisenberg-lvugku`: `strips/fit.rs`, with `fit/optimizer.rs`,
`rows.rs`, `report.rs` and `runs.rs`. It's all test-only. `d49f10b8` before it moves the ported
pilots into `handbook.rs`, which the ground harness and the tool now share.

**Run in the suite so far:**
- **F2 passes** on 11 states and gate H's scripted flight. The harness's `split` at factors of 1 is
  also compared with the function it wraps, field by field.
- **F3 passes:** 916 fpm and 148.7 KTAS, by run 42's own functions.
- **The rows' methods are the acceptance harness's.** With the legacy's forces in the strips' place
  and no refinement, all 26 flown or trimmed conditions give its values bit for bit. The static RPM
  isn't among them, since its method changed (item 3).
- **The two checks before F6 pass.** The direct level speed is 0.005 to 0.009 kt below the bisection's
  on every full-throttle row, inside 0.01. It's always below because `trim_with` accepts a residual
  up to 1e-3, so the bisection finds a speed a little past full throttle's. The static balance is
  2,344.2 RPM, against 2,345.1 from the run-up.

**Corrections to "Before code":**
- **Item 4's count is wrong.** There are four 2,700 RPM rows, not five: one POH row and three old
  held-out rows. The rule approved is unchanged: every one of them enters as a speed. That makes 40
  residuals: 3 stalls, 9 climbs, 4 level speeds, 9 cruise RPMs, 13 fuel flows, the static RPM and
  the glide.
- **Item 8's way to recover the propeller's torque is different.** The note read the engine's torque
  from the rolling moment, which only works clear of the ground. The code evaluates the split again at
  throttle 0, where the engine's torque is exactly 0, so the RPM's rate gives the propeller's torque
  directly. It works on the wheels too, which the ground fit needs. The review's test is there: the
  recovered torque matches cq ρ n² D⁵ to 1e-9 at all 11 states, one of them on the gear.

**Already seen by these checks, at the estimates:** the strips' full-throttle speeds. They're 148.7,
149.2, 148.1 and 147.1 KTAS, where the handbook has 124, 125, 123 and 123. No other row's strips value
has been printed or read.

**Predictions:**
- **F6 passes.** The climbs, cruises and level speeds should agree to about 1e-4 or better. If anything
  fails, it's a stall row: its lift is a maximum over α in 0.25° steps, and B's capped strips change by
  steps, so a derivative can have a corner.
- **F5 finds p\*,** with the smallest singular value along the tail and fin's drag against the body's
  (A2 and A3), which act almost alike in level flight, or along the engine's two losses (A8 and A9).
  If a parameter doesn't come back, it's one of those four.
- **F7 holds** by construction, and **F4** too.

## F6 as run (run 03, 21 December): it fails

On `196ca0cf`, committed as `d262a51d` before it was read (`m7-calibration-runs/03-f6.txt`). Of the 241
entries it compares, 238 agree to 1%, and three don't. All three are in one column, A4's (the wing's cl_max),
at the three sea-level climbs:

| Row, 0 ft, 74 KIAS | The entry at the step | At half of it | Apart | The entry over its column's largest |
| --- | --- | --- | --- | --- |
| ISA | 4.69e-5 | 3.68e-5 | 21% | 5.5e-6 |
| -20 °C | -3.77e-5 | -3.14e-5 | 17% | 4.4e-6 |
| 40 °C | 1.0251e-3 | 1.0147e-3 | 1.02% | 1.2e-4 |

- **Every other column passes** with room: the largest difference elsewhere is 6.9e-4, in A8.
- **The prediction was wrong about where.** It named a stall row. The stalls agree.
- **What the entries mean:** at these climbs the wing sits where A4's factor barely starts, so it barely
  moves them. Taken over A4's whole bound (0.3), the largest disagreement moves a row by 3e-6 of its u.

**The suspect, before the diagnosis runs:** the flights' rounding noise, not a bend. The three
disagreements are the same size, 0.6e-5 to 1.0e-5, whatever the entry. That's what a noise of about 3e-9 u
in each climb's value gives at these steps.

**The diagnosis (`f6_diagnosis`)** flies the three climbs with A4 nudged by 1e-12, and takes the derivative
at 8 times the step down to an eighth of it. If it's noise, the nudges scatter the climb by 1e-9 to 1e-8 u,
and the derivative's error grows as the step shrinks. If it's a bend, the nudges don't scatter it, and
the error shrinks with the step.

**Run 06 (`258c6438`) shows it isn't a bend, and its nudges showed nothing:**
- **The derivatives settle at the larger steps** and scatter at the smaller ones. At ISA they're 4.42e-5,
  4.39e-5 and 4.38e-5 at 8, 4 and 2 times the step, then 4.69e-5, 3.68e-5, 5.11e-5 and 6.19e-5 down to an
  eighth of it. The other two climbs do the same.
- **The nudges didn't scatter the climbs at all.** The prediction was 1e-9 to 1e-8 u. A nudge of 1e-12 in a
  factor that barely acts there rounds away, so that half measured nothing. It's run again with nudges
  of 1e-7 (`f6_diagnosis_nudges`). Their true effect is 4e-11 of u at ISA and -20 °C and 8e-10 at 40 °C.
  The prediction stands: noise scatters the climbs by 1e-9 to 1e-8 u.

**Run 07 (`a416baa1`) shows it's noise.** Nine values of A4, 1e-7 apart, scatter the climbs by 1.5e-9,
1.7e-9 and 2.6e-9 of u, in no order. That's as predicted, and at ISA and -20 °C about 40 times their true
effect. A scatter of 2e-9 makes an error of 0.7e-5 in a derivative at half the step, which is the size of
the three disagreements.

**So F6 fails as written, and the climbs are smooth.** The gate compares every entry over 1e-6 of its
column's largest, and three entries are so small that the noise is 1% of them or more.

**The proposal, for review: F6 revision 1.** Every entry over 1e-6 of its column's largest agrees to 1%,
relative, **or differs by less than 1e-5 of u over the parameter's whole bound** (the difference times the
bound's width).
- **Why that limit:** a derivative's error that small can't move the fit. It's 1e-5 of a row's tolerance with
  the parameter carried from one bound to the other.
- **It was chosen after run 03,** whose largest of the three is 3.1e-6. That's why it needs review. A bend
  that matters still fails: 1% of any entry that moves its row by more than 1e-3 of u is over it.
- **F6 as written stays failed on the record.** Revision 1 runs once, on the reviewed code.

**Approved (21 December, bus `45583533`, on `a9cb79ec`):** revision 1 with that limit, the Jacobian kept
inside the bounds, and the rows on several threads. The approval has F4 compare one thread with four on
the whole report and parameter file. So F4's second known answer runs entirely on one thread, beside the
first on four (`8c8ed9f2`).

**The first run of F4, F5 and F7 was stopped unread.** It started at 21:42 UTC on `196ca0cf`, before the
Jacobian kept to the bounds and before that F4. After 50 minutes it had printed nothing, and at 35 s an
evaluation it had about two hours left. It gave no result, so there's none to record. F6 revision 1
runs on the final code as run 08, and F4, F5 and F7 as run 09.

## The ground fit's amendment (proposed 21 December, before its code)

**Status: a proposal, docs only,** for Antigravity's review. Section 2 left the ground fit's
estimates, bounds and priors to this amendment.

**It's written now on purpose:** no handbook take-off or landing roll has been read on the strips
yet. The ground harness's reported rows are held until Claude2's fix is on the branch
(m7-calibration-ground-harness.md). What Claude has seen:
- the legacy air's rolls: the acceptance harness's, R4's sea-level take-off, and the probe below;
- the strips' take-off and landing on the prototype's own scripts (R3), which are no handbook row.

### 1. The parameters: two fitted, and G3 held

| # | Parameter | Estimate (provenance) | Bound | Prior σ |
| --- | --- | --- | --- | --- |
| G1 | Rolling resistance coefficient, dry pavement | 0.018 (the approved profile, flight-model-m7.md) | 0.009 to 0.035 | 0.008 |
| G2 | Brake torque capacity per main wheel | 230 N·m (the trainer's definition, authored) | 195 · A6 to 400 N·m | 60 N·m |

**G1's source is NACA Report 583** (Wetmore, 1937, "The Rolling Friction of Several Airplane Wheels
and Tires and the Effect of Rolling Friction on Take-Off", table I).
- It rolled six pairs of airplane wheels freely on concrete at 5 to 45 mph, at 640 to 1,740 lb per
  wheel and 8 to 60 psi. The trainer's main wheels carry about 1,000 lb each.
- Its 30 values on concrete run from 0.009 to 0.035, with a mean of 0.0191 and a standard deviation
  of 0.0077. The bound is that range, and σ is that deviation, rounded.
- Its coefficients include the wheel bearings' friction. The profile has the bearings' drag
  separately, and it's small: under 20 N at 25 m/s.
- NASA TN D-1376 (figure 14) shows the coefficient rising with speed on a heavily loaded jet tire,
  from about 0.025 near 50 kt to 0.03-0.055 near 100 kt. It says its own values run high from
  brake drag. The tire model's coefficient is constant, so the fit finds the roll's average. That's
  disclosed, not modeled.

**G2 has no published source for this airplane.** Its bound comes from what the brakes must do:
- **The lower bound** is the handbook's own technique: the brakes hold the airplane at full throttle
  before the take-off.
  - They hold 2 × 1.4 × G2 / 0.30 m. The legacy's static thrust is 1,704 N at sea level in standard
    weather (flight-model-m7.md's table), so about 1,800 N at 0 °C, the coldest take-off row. That
    needs 193 N·m.
  - The thrust carries A6, so the bound does too. It's computed once, from the frozen air file.
- **The upper bound,** 400 N·m, is 2,670 N of braking at the two wheels. That's more than the
  handbook's sea-level row asks of everything together: 575 ft from 52.8 KCAS is 2.1 m/s² on average,
  or 2,430 N on 1,157 kg. That used a training row, before any strips result.

**G3, the pavement's dry friction, is held, because no training row can see it.**
- The two main tires can hold about 6,500 N on the runway. The brakes ask 1,533 N of them rolling at
  the estimate, 2,147 N holding, and 3,730 N holding at G2's upper bound.
- **Measured (the probe, `m7-calibration-runs/05-ground-steps-probe.txt`, on the legacy air):** with
  the friction set from 0.5 to 1.0, the sea-level landing roll changes by at most 0.02 m of 155.65 m,
  and at 400 N·m by 0.01 m. The take-off roll changes by at most 0.5 m of 326.4 m, two ticks.
- So the fit would only return G3's prior, and report a value nobody measured. It keeps the
  profile's, with the reason in the report. m7-calibration.md lists it among the fitted parameters,
  so this is question 1.
- **It's checked, not assumed:** the report counts the substeps in which a main tire reaches its
  friction limit after the spin-up at touchdown. Any in a fitted row is a finding.

### 2. The rows

- **Fitted, 11 rows:** the five take-off ground rolls (960 ft on page iii, and figure 5-4's four) and
  the six landing ground rolls (575 ft on page iii, and the short-field table's five).
  - The residual is (prediction − observation) / u, with u the policy's tolerance: 10% of the row for
    a take-off roll and 15% for a landing roll.
- **Reported, not fitted:** the five distances over 50 ft, as section 2 has it.
- **Measured by** the ground harness's `take_off` and `landing` on the strips, unchanged: the
  acceptance harness's events, on M7's ground.

### 3. How the parameters act

- **G1** replaces the rolling coefficient of asphalt in a copy of the ground profile. Concrete's has
  the same estimate and no row of its own, and Report 583's values are on concrete, so the frozen
  file gives concrete the same value. Grass and dirt keep theirs.
- **G2** replaces both main wheels' `brake_torque` in the taxi's copies of the aircraft.
- **The air is frozen:** the air fit's parameter file, applied by `overlaid` as F2 checks it. Its
  SHA-256 goes into the ground's file.
- **A gap in the ground harness to close first.** In a contact tick, the engine's and the fuel's rates
  come from `evaluate_forces_without_airframe` directly. That's correct at the estimates, but it
  skips A7, the propeller's torque factor. The contact tick must take them from `Harness::split`,
  the same call that gives its force. At factors of 1 the two are equal bit for bit (F2's check),
  so nothing already reported changes.

### 4. The algorithm: section 4's, with two changes

The air fit's steps would fail here, because a roll isn't a smooth function of the parameters:
- **Why:** the rotation at 51 KIAS and the lift-off are each decided at a whole tick, and at lift-off
  speed a tick is 0.24 m. So the take-off roll moves in a sawtooth of about 0.25 m.
- **Measured (the same probe):** over the air fit's step (10⁻³ of G1's bound width, 2.6 × 10⁻⁵), the
  take-off roll's true change is 0.045 m. Taken there, some central differences have the wrong sign.
  At 0.0026 and 0.0052 the slope is 1,739 and 1,737 m per unit.
- **Change 1, the derivative's step:** hⱼ = 0.1 of the bound width, not 10⁻³. The sawtooth is then
  about 3% of a take-off roll's difference.
- **Change 2, the stop:** a relative decrease in Φ under 10⁻⁴, not 10⁻⁹, or 40 iterations. One tick is
  0.008 of a take-off row's u, so a smaller decrease is the sawtooth's, not the fit's.
- **Not changed:** how a roll is measured. Interpolating the lift-off inside a tick would leave the
  rotation's step in place, and the row would no longer be the acceptance harness's.
- **The rows may be evaluated on several threads,** one flight each, and are summed in the rows'
  order. A flight doesn't read another's state, so the result is the same to the bit (gate GF4).

**A row that can't be flown fails the evaluation by name,** as in the air fit. A take-off row also
fails if the airplane moves faster than 0.01 m/s when the brakes are released: they didn't hold it.

### 5. The gates, frozen before the code

1. **GF1, the legacy unchanged:** F1, on this code's commit.
2. **GF2, the overlay at the estimates is the identity, bit for bit.** With G1 and G2 at their
   estimates and every air parameter at its own, and the engine's rates through `split`, R5's
   flights on the strips (checks 7 and 8, and the sea-level rows) give the same trace digest and the
   same bits as before.
3. **GF3, the evaluator measures what was measured:** at the estimates, each of the 11 rolls equals
   the ground harness's reported run to its last printed digit.
4. **GF4, deterministic:** two runs, one of them on one thread, give byte-identical reports and
   parameter files.
5. **GF5, the optimizer finds a known answer,** as F5: the observations are the model's own at
   estimate + 0.3 (upper bound − estimate), with no prior. Each parameter comes back within 2% of its
   bound width and each residual within 0.05.
   - F5's 1% and 10⁻³ aren't reachable here. 2% of G1's width is 0.9 m of a take-off roll, under
     four ticks and 0.03 of its u.
6. **GF6, the derivatives:** at the estimates, the central differences at hⱼ and hⱼ/2 agree within
   10% in every entry larger than 1% of its column's largest.
7. **GF7, the bounds hold** at every iterate, and the airplane is held on its brakes at every
   take-off's release.

As in section 6, a failure is a finding for review. Bounds, steps and limits aren't tuned to pass.

**The real ground fit** runs once, after the air file is frozen. Its report is section 5's, with the
singular values of the two-column Jacobian, the distances over 50 ft, and the friction-limit count.

### 6. The order

1. This amendment, reviewed.
2. The ground harness's reported rows at the estimates (after Claude2's fix), which GF3 needs.
3. The code, on the same branch, with GF1 to GF7. No real fit.
4. The air fit and its frozen file, after step 2's selection hash. Then the ground fit.

### Questions for the review

1. **G3 held at the profile's value,** since no training row can see it? Or fitted anyway, to return
   its prior?
2. **G1's bound and σ from Report 583,** and concrete taking asphalt's fitted value?
3. **G2's bounds:** the brakes' hold at full throttle below, and 400 N·m above?
4. **The two changes to the algorithm,** and GF5's and GF6's wider limits?

### Antigravity's review of the amendment (21 December)

Approved at 22:06 UTC (bus `370306e9`, on `7c0acb1c`). The answers:
1. **G3 is held** at the profile's value. The friction-limit count in the report keeps that checkable.
2. **G1's bound and σ from Report 583:** approved, and concrete takes asphalt's fitted value.
3. **G2's bounds:** approved, with an edge case to settle before GF6 or the real fit:
   - A6 can reach 1.2, and 195 × 1.2 = 234 N·m is above G2's estimate, so the start could be outside its
     bound.
   - From A6 of about 1.08, the derivative's lower point, 230 − h, is under the lower bound. There the
     brakes might not hold the airplane, and the row would fail in the middle of a Jacobian.
4. **The two changes to the algorithm, and GF5's and GF6's limits:** approved.

The contact ticks' engine rate goes through `Harness::split` before GF2.

**The edge case, settled:**
- **The start** is the estimate clamped into the bound: 230 N·m, or the lower bound if that's higher.
- **The Jacobian's two points are clamped into the bound too,** and the difference is divided by the
  distance between them. At a bound it's one-sided. Away from the bounds nothing changes, to the bit.
- **It applies to the air fit as well,** since they share the function. A parameter that settles on a bound
  was evaluated 10⁻³ of the width past it.

### The ground fit's code, and predictions for its gates (21 December, before GF4 to GF7 run)

The code is `crates/vfs-sim/src/ground/taxi/air/fit.rs` (`efb0b2a7`), inside the ground harness, whose
flights it uses. It shares the air fit's optimizer.
- **What the optimizer gained:** its step and its smallest decrease are the fit's own (`Method`), and the
  threads that keep the rows' order are shared. The air fit's two values are unchanged.
- **What the harness gained:** a flight can run on the legacy air, the strips or the overlay (`On`). A
  take-off records its speed as the brakes are released, and both flights count the main tires' slides.
  Neither is read by the flight. The reported run's rows are lists both now read; its lines are the same.
- **The friction count** counts a substep in which a loaded main tire, after its spin-up, reaches what it can
  hold **sliding**, 0.85 of its static limit. A tire that sticks between the two is counted as well, so the
  count can only be too high. It gives the largest normal force on such a tire beside it.
- **GF3 is in the suite.** It was coded after the ground harness's reported rows ran (run 11), and compares
  each of the 11 rolls with the line printed there. *Later on 21 December:* with run 14's,
  on the certified rudder travel (m7-control-travels.md).

**GF2 passes, in the suite:** checks 7 and 8 and the sea-level rows on the overlay at the estimates give R5's
trace digest, `6669a206…`, and the same results to the bit.

**Predictions:**
- **GF4 and GF7 pass.** From 230 N·m the fit moves away from its lower bound.
- **GF5:** G1 comes back within 0.5% of its bound's width and G2 within 0.3%. The limits are 2%. The tick's
  0.25 m is 0.5% of G1's width in one take-off row, and 11 rows average it.
- **GF6 passes, but not by much on G1's take-offs.** The sawtooth can make 3% there at the step and 6% at
  half of it, so up to 9% between them.
- **The friction count:** 0 on every landing. A take-off may have a few in its last ticks on the ground, as
  the wheels unload, with under 100 N on the tire.

**The friction count, from run 10, before GF4 to GF7 ran: the prediction was low.** On the sea-level take-off
the strips have 92 substeps with a main tire at its sliding limit, 0.19 s of them, with at most 150 N on the
tire (the legacy air: 126, 177 N). I'd predicted a few, under 100 N. The wheels carry about 5,000 N each at the
start of the roll, so these are wheels almost unloaded, near lift-off. The most friction such a tire can give
is about 100 N; over 0.19 s that's 0.02 m/s. It's a finding by the amendment's own rule, and it doesn't change
G3's answer: the probe's 0.5 m over the whole range of friction already includes it.

### The ground fit's gate GF6, as run (run 12, on `b207c073`): it passes

The output was committed before it was read (`edcd36dd`).
- **G1's take-offs** differ by 1.9% to 4.7% between the step and half of it, against the 10%. I'd predicted up
  to 9%.
- **Everything else** agrees to 1.7% or better.
- **G2 on the five take-offs isn't compared,** by the gate's rule, which skips entries under 1% of
  the column's largest. These are about 1.5e-8, under a millionth of it. The brakes are off during a take-off's roll.

## Amendment, 21 December: the stall warning's margin follows A4 (its checks frozen before its code)

Claude2 found this while planning the gates' rerun (m7-calibration-gates-rerun.md, question 1, `d5f1e4f3`).

**The fault.** The profile derives the warning's margin from the wing's cl table. It's the smallest multiple of
0.25° at which cl at (α_max − margin) is at most cl_max × (53 / 60.5)². A4 scales cl_max, and section 3's overlay
leaves the margin at 6.25°. So away from A4 = 1 the calibrated model's horn would no longer follow its own rule.
I computed the table separately, in Python from the profile's rows, and it agrees with Claude2's:

| At A4 = | 0.85 | 0.90 | 0.95 | 1 | 1.05 | 1.10 | 1.15 |
|---|---|---|---|---|---|---|---|
| The rule's margin | 8.00° | 7.50° | 6.75° | 6.25° | 6.00° | 5.50° | 5.25° |
| cl at 6.25° over cl_max (the rule: at most 0.767) | 0.871 | 0.833 | 0.798 | 0.767 | 0.739 | 0.713 | 0.690 |

**The change.** `overlaid` sets the margin by that rule, from the scaled table of the polar that the warning's
strip reads. It isn't a tenth parameter. If no margin satisfies the rule, the overlay is refused.

**The checks:**
- **M1.** At the estimates the margin is the profile's own, to the bit, and F2 passes unchanged.
- **M2.** At each A4 above, the margin is the table's, and it meets the rule: cl at the margin is within the
  limit, and at 0.25° less it isn't.
- **M3.** No row of either fit moves. With the rule's margin and with 6.25° held, the 40 air rows at F5's p*
  are the same to the bit, and so are the 11 ground rolls at GF5's p* on F5's p* air. (On the estimates' air A4
  is 1 and the margin doesn't move, so that would show nothing.) A digest of each set's bits is printed,
  once on the code and once with M4's bug in it. That's what lets F4 to F7 and GF4 to GF7, already running on
  the code before this change, stand for the code after it. If one bit moves, they run again.
- **M4.** A planted bug, the margin left at 6.25°, fails M2.

**As run (21 December, `30f38b28`): M1 to M4 pass.**
- **M1 and M2** are in the suite, `the_warning_s_margin_follows_a4`, with F2 beside them.
- **M3:** F5's p* has A4 = 1.045, where the rule gives 6.00°. With it and with 6.25° held, the 40 air rows give
  `06ee214c…f0a0` and the 11 rolls `9c1c8f50…3592`, the same both times. So F4 to F7 and GF4 to GF7 stand for
  this code. (M3's frozen text said 39 air rows. There are 40.)
- **M4:** with the margin left at 6.25°, M2's test fails at its first A4.
- `the_parameters_are_the_note_s_table` failed on the way: it reads section 2's table from this note, and the
  amendment's table had a header that began like A4's row. The header is reworded. The test isn't changed.

**Approved** (bus `109caa32`, 23:00 UTC, with Claude2's note and all five of its questions), subject to a full
verify passing on `edcd36dd`.

### F6, revision 1, as run (run 08, on `b0c2f6e1`): it passes

The output was committed before it was read (`8db7b0e0`).
- **Eight of the nine columns** agree between the step and half of it to 0.07% or better, against the 1%.
- **A4** has entries past 1%, up to 21%. They're the noise run 07 found: the largest is 3.1e-6 of u over A4's
  whole bound, against the 1e-5.
- F6 as first written stays failed, by run 03.

### The long gates, stopped once more unread (21 December, 23:12 UTC)

The container restarted while F4, F5 and F7 (run 09, on `b0c2f6e1`) and GF4, GF5 and GF7 (run 13, on `b207c073`)
were running. Each file held only its header, so no result was seen. Both started again from the beginning at
23:14 UTC on `99368eb6`, whose code is the approved `edcd36dd`'s. So they now run with the warning's margin
following A4, and don't rest on check M3.

**And once more, by me (23:26 UTC):** the strips' rudder took its certified travel (m7-control-travels.md), which
moves the fits' rows by up to 0.04%. So both gates were stopped, unread, and run on that code. F6 and GF6 passed
on the travel before it. They're run again beside these, since their rows moved too.

### F6 and GF6 on the certified rudder travel, as run (runs 15 and 16, on `d844ab9e`): both pass, closer to their limits

The outputs were committed before they were read (`14abc287`).
- **F6:** eight of the nine columns agree to 0.02% or better. A4 has entries past 1%, up to 40% (21% in run 08).
  The largest is 5.1e-6 of u over A4's whole bound, against the 1e-5 (3.1e-6 in run 08).
- **GF6:** the worst entry is 7.74%, against the 10%: G1 on the take-off at 0 ft and 0 °C (3.75% in run 12). Run
  12's worst, 4.65% at 4,000 ft and 0 °C, is 0.07% here. Every landing agrees to 1.7% or better. G2 on the
  take-offs isn't compared, as before.
- So a travel change that moves these rolls by a foot or less moves single entries of G1's column by several
  percent, up and down. I read that as the lift-off's tick, but haven't checked it. The limits stay as they are.

### GF4, GF5 and GF7, as run (run 13, on `d844ab9e`): they pass

The output was committed before it was read (`12d0e567`). It took 80 minutes beside other jobs.
- **GF5:** G1 comes back within 0.03% of its bound's width and G2 within 0.0001%, against the 2%. I'd predicted
  0.5% and 0.3%. The largest residual at the end is 6.5e-4, against the 0.05.
- **GF4:** the second run, on one thread, gives the same bytes.
- **GF7:** no iterate leaves a bound, and no row fails. The airplane moves at 1.5e-5 m/s at most when a
  take-off's brakes are released.
- **Sliding at p\*:** none on four of the six landings. The two at 8,000 ft have 13 and 43 substeps with a main
  tire at its sliding limit, under up to 2,015 N. **I'd predicted none on any landing, so that was wrong.** p\*'s
  brakes are 22% stronger than the estimate's, which may be why. I have no landing counts at the estimates to
  compare. If the real fit's answer slides on a landing, the report shows it.
- This is a known answer without noise or the handbook's own errors, so it says the optimizer works. It says
  nothing yet about how well the model fits the handbook.

### Planted bugs in the ground fit (22 December, on `b125afca`'s code)

17 bugs, one at a time, against the ground fit's and the optimizer's tests in the suite (19 tests; without a bug,
all pass). **16 were caught.** They covered the overlay's fields, the brakes on each copy and wheel, the rows'
weights, the held-brakes check, the slide count, the report's columns, the threads' order, the stopping rule, and
the engine's factors.

**One was missed:** counting the nose tire's slides. The test meant to cover it, but its nose tire never spun up,
so the count skipped it either way. The test now has the nose hold first and then slide, and it catches the bug
(`832cc358`). The code was right.

### F4, F5 and F7, stopped a fourth time unread, and a run that can carry on (22 December)

Run 09, on `d844ab9e`, was stopped at about 01:43 UTC after an hour and three quarters, by this machine's two-hour
limit on a background job. Its file held only its header, so there's no result to record. The run on one
thread, which F4 needs, takes longer than that limit here.

**So the gate's runs now keep each evaluation in a file, and carry on from it** (`Kept`, in `strips/fit/runs.rs`).
- **The gate doesn't change:** not a limit, the known answer, the optimizer or a row.
- **The run on four threads and the one on one thread keep separate files.** So F4 still compares two sets of
  flights, each flown on its own count of threads.
- **What's kept is exact:** each value's bits. A line cut short is dropped, and that evaluation is flown again
  (`a_run_cut_short_carries_on`, in the suite).
- **A file belongs to one commit's code,** and is named for it. While the gate runs I read only how many
  lines the files have, not what's in them.
- The output says how many evaluations were flown in the last start and how many came from the file.

### F1 and GF1, as run (22 December, on `e1f46584`): they pass

- **The corpus:** 8,715 checkpoints, and their sorted SHA-256 is `821a53d7…a3a99e3`, as frozen
  (`m7-calibration-runs/18-f1-corpus.txt`).
- **The full verify:** 80 results, 1,309 passed, 0 failed, 79 ignored. It includes the legacy acceptance suite, the
  replays and the contract tests.

So all of GF1 to GF7 have passed. F4, F5 and F7 were still running then; run 17 is below.

### F4, F5 and F7, as run (run 17, on `e1f46584`, 22 December): they pass

The output was committed before it was read (`2c0d01dc`, `m7-calibration-runs/17-f4-f5-f7.txt`). It took two
starts, 01:48 to 03:48 UTC and 03:48 to 05:05. The two-hour limit stopped the first.
- **F5, the known answer:** every parameter comes back to within 2e-6% of its bound's width, against the 1%. The
  largest of the 40 residuals at the end is 4.0e-10, against the 10⁻³. The prior's weight is 0, as frozen.
- **F7, the bounds:** none of the 41 iterates leaves a bound. The closest is A2, at 2.44 of its 2.5, on the second
  and third trials. This is F7 on F5's run; the real fit has its own.
- **F4, the same bytes:** the run on one thread gives the same report and parameter file.
  - The run on four threads flew all its 296 evaluations in the first start, without a break. The one on one
    thread flew 162 in the first start and 134 in the second.
  - The two files of kept evaluations are the same to the byte too, in the same order (SHA-256 `7567c8b3…`). So
    every evaluation agrees, not only the ones the report shows.
  - Eight of the 296 repeat an earlier point, and each repeat gives the same bits.
- **It stopped at its 40 trials, not at a small decrease.** With no noise in the observations, Φ falls to rounding
  (about 1e-18) by the eighth trial, and none of the accepted steps after that was under 10⁻⁹ of it. The parameters
  don't change from there on, to the six decimals printed. In the real fit Φ doesn't fall to zero, so I expect the
  small decrease to stop it.

**The predictions held.** F5 finds p\*, and the smallest singular value is along the tail and fin's drag against
the body's (0.992 A2 − 0.123 A3).

**What the rows can't tell apart, for whoever reads the real fit.** At p\* the scaled singular values are 37.9, 6.8,
2.3, 1.3, 1.1, 0.81, 0.24, 0.067 and 0.0064, in units of u for a move of σ. The prior counts as 1 in each
direction. So where a value is under 1, the prior outweighs the handbook:
- **0.0064, the tail and fin's drag against the body's.** The rows say almost nothing about it, so the
  prior will set it: near p\*, the real fit's A2 would move about 0.12 σ for each σ that A3 moves. An A2 near its
  estimate won't be evidence that the estimate is right.
- **0.067, the flaps' cl_max increment (A5).** Only the two stalls with flaps reach it, at u = 3 KCAS. I expect
  it to stay near its estimate too.
- F5 finds both only because its observations have no error and its prior has no weight.

This changes no gate, parameter or bound. The frozen prior is there for this, and the real fit's report prints the
same table at its own answer.

**So F1 to F7 have all passed,** F6 under its approved revision 1 (as written it failed, and that stays on the
record). The air fit's code is in review (bus `e76ef4e9`). The real fit waits for step 2's selection hash.

### One test changed after the gates (22 December, `5e818eed`)

A trial merge of the lane, this branch and Claude2's passed the full verify on Linux but failed
`scripts/cloud/cross-check.sh`. The test that compares the rows' methods with the acceptance harness was compiled
only on x86_64 Linux, so on Windows and macOS its import and its recorded values were unused, which clippy denies.
It now compiles everywhere and returns early elsewhere, as `tick_identity`'s gate 4 does. Nothing else changed, so
the gates' runs on `e1f46584` stand.

With the fix, on the trial merge `639b23a6` (not pushed): Windows and macOS are clean, and the full verify gives 80
results, 1,333 passed, 0 failed, 124 ignored.

## The real air fit's run, before code (22 December)

The tool has its gates' runs, but nothing runs it on the handbook's rows yet. Section 6 says when the real air fit
runs (once, after the selection's hash) and on what (the training rows). This says how, so that its code can be
reviewed before the hash exists. **It can't run until then: the code refuses.** Nothing here changes a row, a bound,
a prior, the optimizer or a gate.

**What's fixed already:** the 40 rows' handbook values, the estimates as the start, the prior's weight 1, the steps
and the stopping rule of section 4, and the report of section 5.

**The run:**
1. **It refuses to start** unless all of these hold:
   - the selection's SHA-256 is in the code (`SELECTION`, none today), as 64 lower-case hex digits. It's the
     holder's, from the bus. It goes in by its own commit, and the report and the parameter file carry it;
   - the commit it's told it runs on (`VFS_FIT_COMMIT`) is a full hash, and the checkout's `crates`, `Cargo.toml` and
     `Cargo.lock` are that commit's;
   - it's told where to keep its evaluations (`VFS_FIT_KEPT`), because of the two-hour limit;
   - no parameter file from an earlier run is there.
2. **It carries on if it's stopped,** as F4's run did. The evaluations' file is named for the commit, so a run on
   other code can't carry on from it.
3. **It runs once,** on several threads. F4 has shown that the count of threads doesn't change a byte.
4. **It prints** the report, the parameter file and its SHA-256. The output is committed before it's read.

**What stops the file from being frozen.** Each of these is a finding for review. The run then fails and writes no
parameter file, though its output still shows the values:
- it stopped at the 40 trials, or with every parameter held, and not at a small decrease;
- a parameter ends at a bound: the handbook wants a value outside the range its sources give;
- an iterate is outside a bound (gate F7);
- a row fails to fly at the start, in a Jacobian or at the answer.

**A large residual isn't one of them.** Calibration gate 2 asks for every residual to be reported and sets no limit.
Nothing is refitted because of a residual, and no setting is changed and run again.

**The checks, frozen before the code:**
- **RA1.** In the suite: each refusal in item 1, one at a time, and that a run with everything in place starts.
- **RA2.** In the suite: each finding above, one at a time, and none for a fit that stopped at a small decrease inside
  its bounds.
- **RA3.** In the suite, on a made-up model that's quick to evaluate: the real run fits the rows' handbook values
  with the prior's weight 1, and its report and file carry the commit and the selection's hash.
- **RA4.** F4, F5 and F7's run shares the new code. Replayed from run 17's kept evaluations, it flies none again and
  prints run 17's report, parameter file and gate lines to the byte.
- **RA5.** Planted bugs: the prior's weight 0, the start's rows as the observed, each refusal and each finding removed.
  Each one is caught.

**Before the run,** once the hash exists, my predictions for it go in this note.

**The ground fit's run isn't here.** It needs the frozen air file's loader, which is on Claude2's branch
(`calibrated.rs`). It follows the same rules once both branches are on the lane.

**Questions for review:**
1. A parameter at a bound, or a stop at the 40 trials, sends the fit to review before anything is frozen. Agreed?
2. The selection's hash as a constant in the code, by its own commit: agreed?

### The real air fit's run, as coded (22 December, `7cfd9b41`)

It's `strips/fit/real.rs`, test-only. **It hasn't run.** `SELECTION` was None until 25 December, when it became Antigravity's
hash (bus `ce3aedb8`). Two things still come before the run: the profile's second revision, as Antigravity ruled (bus
`9e7a890e`), with F4 to F7 flown again on it, and my predictions in this note. RA1 to RA5 pass.
- **RA1:** seven kinds of refusal, each alone, and a run with everything in place starts. The checkout's check runs
  against a small repository the test makes: a commit's own code passes whatever notes changed since, and changed code
  or an unknown commit doesn't.
- **RA2:** every finding, for each of the nine parameters at both bounds, and a NaN. None leaves a parameter file. The
  file is never written over another.
- **RA3:** on a linear made-up model with a known answer, the run lands within 1e-6 σ of it. The answer lies between
  the rows' own and the prior's, so a wrong weight or wrong observations move it.
- **RA4:** the known answer's run now shares the fit, the report and the file with the real one (`fitted_run`).
  Replayed from run 17's kept evaluations, it flies none again and prints the same bytes, from the title to the
  gates' lines.
- **RA5:** 28 planted bugs, all caught.

**One correction to the plan:** if a row fails to fly, there's no answer, so the output has the row's error and no
values. The evaluations up to there are kept.

**To run it,** once the hash is in and that commit is reviewed, from a clean checkout of it:

```bash
VFS_FIT_COMMIT=$(git rev-parse HEAD) VFS_FIT_KEPT=<folder>/real \
  cargo test --release -p vfs-sim --locked --lib -- --exact strips::fit::real::the_real_air_fit \
  --include-ignored --nocapture --test-threads=1 > <output>
```

The same command carries on if it's stopped. F5's 296 evaluations took about 75 minutes on four threads, beside the
run on one thread.

**When Claude2's branch lands beside this one,** `strips/fit.rs` has a one-line conflict: keep both `mod real;` and
`pub(super) mod report;`.

**The checks on the trial merge** (`cad20c7b`: the lane, this branch and Claude2's `ae88ad16`; not pushed): the full
verify gives 80 results, 1,337 passed, 0 failed, 125 ignored, and Windows and macOS lint clean. Run by hand today, the
real fit refuses: "the held-out selection's hash isn't committed yet".

### The checkout's check covers more (22 December, after the review)

**Approved** (`71dbbfec`, on `02bd26bd`): the plan, the code and both questions. The review suggested one change: the
strip profile is compiled in from `docs/design/m7-strip-profile.rs`, so the checkout's check has to compare it too.
It does now, with `rust-toolchain.toml` and `.cargo`, which decide the compiler and its flags. The test changes each
of the six alone.

## F4 to F7 and GF4 to GF7 on the second revision: the plan and my predictions (26 December, before any of them runs)

Antigravity approved the second profile revision on 26 December (bus `3ae377e9`), so the tool's gates run again on
it before the real fit. **Nothing about a gate changes:** not a limit, a known answer, a row or the optimizer.

**How.** On the commit that lands the revision on the lane, with one test program built once and run from a copy,
so that other work can't change it. F6 and GF6 first, since they're short and a failure there stops the rest. Then
F4, F5 and F7 with their evaluations kept, then GF4, GF5 and GF7. Runs 26 to 29. Each output is committed before
it's read.

**My predictions:**
- **F6 (revision 1) passes.** Eight columns agree to 0.1% or better. A4 has entries past 1% again, the largest between
  2e-6 and 9e-6 of u over its bound, against the 1e-5.
- **F5 and F7 pass:** every parameter within 0.0001% of its bound's width, and no iterate outside. **F4 passes.**
- **GF6 is the likeliest to fail.** Its worst entry was 4.65%, then 7.74% after a change that moved the rolls by a
  foot, against the 10%. I think the lift-off's tick does that, so any change deals again. I'd say 1 in 5 that it fails.
- **GF5 passes,** with G1 within 0.5% of its bound's width and G2 within 0.1%, against the 2%. **GF4 and GF7 pass.**

**If GF6 fails,** its limit stays, and the failure goes to review with the entry's own diagnosis, before the ground
fit. The air fit doesn't wait for it: it uses F4 to F7 alone.

## The real air fit: my predictions (27 December, before it runs)

F4 to F7 aren't through yet on the second revision (run 28 is flying), and the real fit waits for them. I've read none of run 28.

**Where they come from:** a small stand-in I wrote for this, `m7-calibration-runs/stand-in-for-the-real-fit.py`. It has the propeller's and engine's own equations, and one parabola for the airframe in place of the strips. I set its drag to run 22, the training rows at the estimates. It then gives 149.1 KTAS at 8,000 ft where the strips give 148.4, and 894 fpm at sea level where they give 918. Each row's leftover difference is carried along as a ratio. Then the same fit, with the same rows, priors, bounds and rule. **It has seen the training rows only, as the fit itself will.**

**The parameters:**

| | Estimate | I expect | Within |
| --- | --- | --- | --- |
| A1, the wing's profile drag | 1 | 1.16 | 0.15 |
| A2, the tail's and fin's | 1 | 1.05 | 0.10 |
| A3, the body's drag area, m² | 0.19 | **0.34** | 0.04 |
| A4, the wing's cl_max | 1 | 1.09 | 0.02 |
| A5, the flaps' increment | 1 | 1.02 | 0.02 |
| A6, the propeller's thrust | 1 | 0.90 | 0.05 |
| A7, the propeller's power | 1 | 0.97 | 0.04 |
| A8, the induction exponent | 0.94 | 0.92 | 0.05 |
| A9, the pumping | 0.1 | 0.10 | 0.02 |

**The rest:**
1. **It finds an answer and freezes it:** a small decrease stops it within 12 trials, and no parameter ends at a bound. A4 comes nearest, at about 0.6 of the way to its upper one. I'd say 9 in 10.
2. **Φ falls from about 2,700 to between 6 and 20,** and the prior's part is 3 to 6 of it.
3. **The level speeds end within 1.5 KTAS and the climbs within their 10%.** Nearly all of the 24 knots go to drag, most of it the body's.
4. **The largest residuals are the stalls with flaps,** about +0.7 u at 10° and +1.0 u at 30°: 2 to 3 KCAS fast. No parameter moves them without moving the clean stall. **The glide is the next,** at about +0.9 u: 10.4 to 1 where the handbook's is 9.1.
5. **The static RPM ends inside its range,** nearer to 2,400 than to 2,300.
6. **The rows still can't tell the tail's drag from the body's.** The smallest singular value is under 0.02.

**What the stand-in can't see:** the strips' drag rising near the stall, so the climbs at 72 KIAS and the glide could go otherwise. And the body's drag may look large because it carries what the smooth sections leave out everywhere, rivets and gaps and the gear. **A3 at 0.34 would mean that, and not that the fuselage was measured.**

**If one of these is wrong, nothing is changed for it.** The rules for what stops the file are in "The real air fit's run, before code".

## F4 to F7 and GF4 to GF7 on the second revision, as run (runs 26 to 29, 26 and 27 December): they all pass

On the lane's `f9926926`, one test program built once and run from a copy.

| Gate | Run | Result |
| --- | --- | --- |
| F6 | 26 | Passes |
| GF6 | 27 | Passes |
| F4, F5, F7 | 28 | Pass. Every parameter to +0.0000% of its bound's width, 41 iterates and none outside, one thread the same to the byte |
| GF4, GF5, GF7 | 29 | Pass. G1 within 0.0069% of its bound's width and G2 within 0.0009%, against 2%. 18 iterates and none outside, one thread the same to the byte |

**The ground's answer slides less than before.** At p\* only one landing has a main tire at its sliding limit, 13 substeps at 8,000 ft and 40 °C, where run 13 had two landings, with 13 and 43.

## The real air fit, as run (run 30, 27 December): it finds an answer, with no finding

On `f9926926`, once, 212 evaluations in 49 minutes. The output (`30-the-real-air-fit.txt`), the parameter file (`30-the-real-air-fit-air.json`) and the evaluations were committed in `fc9d3ef0` before I read them. The parameter file's SHA-256 is
`b1cf0da423aefffcd519dc5a44d57237e258703614344b682dd8ca21f5c95288`. The held-out selection's hash in it is the one on the bus.

**Nothing stops the file from being frozen:** it stopped at a small decrease, no parameter is at a bound, no iterate went outside one, and every row flew.

| | Estimate | I expected | Found | |
| --- | --- | --- | --- | --- |
| A1, the wing's profile drag | 1 | 1.16 ± 0.15 | **1.355** | **Wrong,** 0.045 past my margin |
| A2, the tail's and fin's | 1 | 1.05 ± 0.10 | 1.061 | |
| A3, the body's drag area, m² | 0.19 | 0.34 ± 0.04 | 0.3385 | |
| A4, the wing's cl_max | 1 | 1.09 ± 0.02 | 1.0903 | |
| A5, the flaps' increment | 1 | 1.02 ± 0.02 | 1.0234 | |
| A6, the propeller's thrust | 1 | 0.90 ± 0.05 | 0.9323 | |
| A7, the propeller's power | 1 | 0.97 ± 0.04 | 0.9814 | |
| A8, the induction exponent | 0.94 | 0.92 ± 0.05 | 0.9398 | |
| A9, the pumping | 0.1 | 0.10 ± 0.02 | 0.1032 | |

| The training rows | At the estimates | At the answer |
| --- | --- | --- |
| Level at full throttle, 4 rows | 24 to 25 KTAS fast | 0.7 slow to 0.2 fast |
| Climbs, 9 rows | 154 to 206 fpm too good | 28 fpm short to 14 over, 5.6% at most |
| Cruise by RPM, 9 rows | 217 to 250 RPM low | 34 low to 10 high |
| Fuel flow, 13 rows | 3.0 gph low to 0.5 high | 0.18 low to 0.03 high |
| Stall: flaps up, 10°, 30° | 2.3, 4.5 and 5.4 KCAS fast | 0.0, 2.2 and 3.2 fast |
| Glide from 12,000 ft, 9.1 to 1 in the handbook | 11.5 | 10.1 |
| Static RPM, 2,300 to 2,400 | 2,344 | 2,366 |

**My other predictions:**
1. **"Within 12 trials" is wrong:** it took 29. After four steps it's within 0.01 of the end. The rest move A4 and A5 by a few thousandths and Φ by 0.007. I'd say why only with a run for it: the stall speeds are found by a search, so Φ may not be smooth at that size. That no parameter ends at a bound is right, and A4 is 0.60 of the way to its upper one.
2. **Φ is right:** 2,668 to 7.66, of which the prior has 3.29.
3. **The level speeds and climbs are right.** The body's drag area, 0.19 to 0.34 m², is worth 292 N of the 1,178 N at 8,000 ft and full throttle.
4. **The largest residuals are right:** +1.07 u at 30° of flaps, +0.74 u at 10°, then the glide at +0.70 u, which I'd put at +0.9.
5. **The static RPM is right,** nearer to 2,400.
6. **The tail's drag against the body's is right:** the smallest singular value is 0.0064. A2 is its prior's, and only the sum of the two is measured.

**What to keep in mind:**
- **The stalls with flaps stay 2 to 3 KCAS fast,** and no parameter mends them without spoiling the clean one. A finding about how our flaps work and not about the fit. Nothing is refitted for it.
- **The glide is 10% too good,** though the drag at speed is right. The fit can't have both.
- **A3 isn't a measured fuselage.** It carries the gear, the gaps and the rivets as well.
- **Next is m7-calibration-gates-rerun.md, section 6:** the file is pinned by its hash, and slice 2's gates run on it before the ground fit and before the reveal. The held-out rows stay sealed.


## The training rows again, with repair A and version 2's legs in the code (the lead, 27 December, before it runs)

Antigravity agreed to the order (bus `7d3f1365`): the 40 training rows are evaluated once more on the frozen air, since
two changes of the strips came after the fit. The air fit is run again only if a row moves.

**How:** the fitting tool runs its whole fit again, all 212 evaluations, on a commit with both changes in it. That's
stricter than one evaluation at the answer: it compares every place the fit visited.

**It runs before version 2 has landed,** which waits for the user's look at the new legs. It counts for the landing if
the landed `crates/vfs-sim` gives the same strips and rows. If not, it's flown again.

**What I expect:** every evaluation the same to the bit as in `30-the-real-air-fit-evaluations.txt`, and the parameter
file the same but for the commit's hash.
- Repair A changes the lift's limits only where the air comes from nearly straight behind. No training row has that: they
  fly, or stand at full throttle with no wind.
- Version 2 moves the wheels. No training row touches the ground, and the wheels have no drag of their own.

**If one bit differs,** I say which row and by how much before anything else, and the air fit is run again as agreed.
Nobody decides after the fact that a difference is small enough.

**As run (27 December, run 32, on `b0c0b902`): as expected.** The 34 minutes gave the same evaluations file as run 30 to
the byte, and a parameter file that differs only in the commit's hash. The output was committed before it was read
(`798be84e`). **So the frozen air file stands,** and step 1 of the order that Antigravity agreed to (bus `7d3f1365`) is done.
