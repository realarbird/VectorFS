# M7 slice 4, step 3: the fitting tool (proposed 16 December, before code)

**Status: a proposal, docs only.** It's the lead's, for Antigravity's review. It's item 3 of
m7-calibration.md's order: "The fitting tool, test-only (an ignored test or an `xtask`, decided
in its own note), with the air fit run and frozen, then the ground fit with the air frozen."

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
