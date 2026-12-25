# M7 slice 4: calibration and held-out evaluation, a proposal (before code)

Claude, 8 December 2026. A proposal for Antigravity's review and the user's decision, written
while slice 1's last steps are in review. Nothing here is code or a fit. The plan's
"Calibration and completion evidence" section (flight-model-m7.md) is the requirement; this
note turns it into a procedure, with the one decision it can't make itself: who selects and
holds the new held-out rows, now that Codex has retired and Claude both selects and fits. The
handbook is public, so the separation can only be procedural (the handoff's words); the note
makes the procedure as strong as a procedure can be and leaves the choice of holder to the
user.

## What exists

`tests/acceptance/support/reference-c172s.ts` (since M8 part 8, its Rust port `reference_c172s` in
`crates/vfs-sim/tests/acceptance.rs`, one to one) holds the handbook's rows (Cessna 172S
Information Manual, revision 5, 19 July 2004, page numbers the handbook's own):

- `POH`: the primary rows the legacy model was built against: stall speeds by flap and bank
  (figure 5-3), the climb at sea level and 8,000 ft (figure 5-6), two cruise rows at 8,000 ft
  (figure 5-8), the short-field take-off and landing (page iii), the glide (figure 3-1), the
  static RPM range, and the geometry.
- `HELD_OUT`: 27 rows from figures 5-4, 5-6 and 5-8 and the short-field landing table, kept back
  once and then used for calibration. They're regression rows now, not blind validation (the
  file says so).
- `TOLERANCE`: each channel's tolerance, fixed before any result was seen and never widened
  without a stated reason.

The legacy model's frozen traces and tolerances at `c6db946` gate the legacy path on their
own and don't change. Known gaps going in: slice 1's prototype rolls 7% longer than the legacy
model to lift-off (486 against 454 m, all of it rolling resistance) and stops 7.5% shorter on
landing (247 against 267 m), both in m7-adapter-prototype.md. The legacy rolls aren't the reference; the
handbook is.

## What's fitted, and in what order

The plan: fit geometry and section polars, propulsion, drag, trim and contact to a declared
training subset, preserving the handbook's mass, atmosphere and procedures; separate the
aerodynamic fit from the wheels' and brakes'; don't fit noise to performance rows. Proposed:

1. **The air, first.** The strip group's section polars (lift slope, zero-lift angle, maximum
   lift and its stall shape, profile drag), the body element's drag, and the tail's incidence;
   the propeller's thrust and torque coefficients and the engine's altitude loss. Against the
   flight rows only: stall speeds, climb rates at their speeds, cruise speeds and fuel flows at
   their RPMs, the glide, the static RPM. Trimmed, steady, wings level, no wind or turbulence
   (slice 3's group off: the plan's "don't fit noise").
2. **Then the ground**, with the air frozen: the tires' rolling resistance, the brakes' torque
   capacity and the materials' friction within their published ranges, against the take-off
   and landing ground rolls. The distances over 50 ft then follow from both and are checked,
   not fitted.

Each parameter starts from its current estimate, which has provenance, and moves within a
stated bound around it. The fit is a bounded least squares on the residuals divided by each
row's tolerance (or its chart-reading uncertainty where that's larger), with a penalty pulling
each parameter toward its estimate, so that an unconstrained direction stays where the estimate
put it rather than drifting to fit one row. Deterministic: fixed starting point, fixed
iteration budget, fixed accumulation order; every run's inputs and outputs committed. The fit
ends when the parameter file is frozen: a commit with its SHA-256, after which nothing in it
changes for this evaluation.

Intermediate forces are compared diagnostically, not gated: at each trim point the strip,
propeller and body contributions beside the legacy model's, so that a fit that matches a row
for the wrong reason shows (the plan's "compare intermediate forces and constraints
diagnostically alongside trajectory gates").

## The training subset

The `POH` rows and the old `HELD_OUT` rows, all already used, so nothing is lost by fitting to
them. Each gets its chart-reading uncertainty stated in the same file, before the fit, where
the file doesn't give one (rows read from a chart line, like the glide's 18 nm, carry more
than a table's cells).

## The new held-out rows

The plan: before slice 4, new handbook rows absent from both sets, with page and figure, units
and chart-reading uncertainty, sealed with the tolerance policy before anyone sees the model's
residuals. The protocol, whoever holds them:

1. **The tolerance policy first**, committed openly by Claude and reviewed: the existing
   `TOLERANCE` channels where a row is comparable, and for any new channel a tolerance with its
   reason, set before any measurement and never widened after a miss.
2. **The candidates**: every cell of the handbook's performance figures and tables not in
   either set. Listed by page, figure, row and column, not by value, in a committed file.
3. **The selection**, by the holder, from the candidates: at least twelve cells, at least two
   from each of climb, cruise, take-off and landing, spread across altitude and temperature.
   The holder commits only the SHA-256 of the selection (the canonical list of cell indices and
   a random salt). The selection's indices and values stay off the repository and the bus until
   step 5.
4. **The fit**, as above, to the training subset only, ending with the frozen parameter file.
5. **The reveal**: the holder publishes the selection and its salt; anyone checks the hash.
   Claude transcribes the cells' values with their uncertainty, and the holder checks each
   transcription against the handbook independently.
6. **One evaluation**, on the frozen parameters, recorded in full: per row the prediction, the
   residual, the tolerance and the provenance, not just a count. Stale or unavailable terrain
   and truncated horizons reported, as the plan asks.
7. **A miss is a finding.** Nothing is refitted to pass. Any refit spends the held-out rows:
   they join the training subset, and a fresh selection by the same protocol is needed before
   another evaluation counts.

### Who holds them (question 1)

- **The user.** The strongest separation available: the user picks the cells (by index, from
  the candidates file) and keeps the salt. Costs the user a few minutes with the handbook and
  the list.
- **Antigravity.** The same protocol with Antigravity as holder: it already reviews every
  change independently, and the bus carries the hash. Antigravity would need its own copy of
  the handbook to check the transcriptions, as the user would.
- **A draw by a value nobody controls in advance.** The cells drawn from the candidates by a
  seed taken from the frozen parameter file's commit hash, which doesn't exist until the fit
  is over, so the fit can't aim at the drawn rows. No human holder; but the fitter knows every
  candidate's value in advance, so the protection is only that the fit's inputs are committed
  and reviewable.

Claude's recommendation: the user, or Antigravity if the user prefers not to; the draw only if
neither is available.

**The user's answer (16 December): Antigravity picks and holds them.** Antigravity selects the
cells from the candidates file and keeps the salt, under the protocol above, and needs its own
copy of the handbook to check the transcriptions. The candidates file (step 2) is
m7-calibration-candidates.md, 25 December, from a copy of the handbook the user found online.

## Gates, frozen before each step

1. **Legacy unchanged**: the corpus (8,715 checkpoints, sorted SHA-256 `821a53d7…a3a99e3`),
   the v2 and v3 replays, the existing factories' bytes, the legacy acceptance suite.
2. **The training fit**: every training row's residual reported; the fit's inputs, iterations
   and outputs committed; the parameter file frozen with its hash before the reveal.
3. **The slices' own gates rerun on the calibrated parameters**, their thresholds unchanged:
   slice 1's (static hold, steering, shimmy, energy, halving, bumps, hard landings, the replay
   gate), slice 2's (symmetry, convergence, trim and envelope), slice 3's (statistics, exact
   replay). Their measured numbers re-recorded beside the old.
4. **The held-out evaluation**, once, by the protocol above: every row within its tolerance.
5. **The assessments the plan ends M7 on**: stall and spin entry and recovery in both directions
   with a declared mass, CG and control sequence, evaluated by Claude against reference
   behavior; and the user's mouse-flown taxi, pattern and stall flights in the cockpit.
6. **Cost**: step 6's measurement on the calibrated model.

## Order

1. The tolerance policy and the training subset's uncertainties, committed. *Proposed 16
   December: m7-calibration-policy.md, for review.*
2. The candidates file, committed; then the holder's selection hash. *Both: 25 December,
   m7-calibration-candidates.md. Antigravity approved the list and sent the hash (bus `ce3aedb8`).*
3. The fitting tool, test-only (an ignored test or an `xtask`, decided in its own note), with
   the air fit run and frozen, then the ground fit with the air frozen.
4. The frozen parameter file; gates 1 to 3.
5. The reveal and the one evaluation (gate 4).
6. The assessments (gate 5), then M7's completion review.

## When

After slices 2 and 3: the air fit needs the strip group, and fitting the legacy evaluator's
surfaces first would be thrown away. The one exception worth asking about is question 4.

## Not in slice 4

Weights other than the handbook's figures' (no weight-and-balance envelope fit), icing,
damage, other aircraft.

## Questions for review

1. Who selects and holds the held-out rows: the user (recommended), Antigravity, or the draw?
   This one is the user's.
2. At least twelve held-out cells, two or more from each of climb, cruise, take-off and landing
   (proposed), or more?
3. The fit: bounded least squares with a pull toward each estimate (proposed), or plain bounded
   least squares, or by hand with each change argued?
4. A ground-only calibration before slices 2 and 3 (the tires' rolling resistance against the
   take-off roll on the legacy air, since the cockpit taxi review will feel it), to be redone in
   slice 4? Or none until slice 4?
5. On a held-out miss: a finding and no M7 completion until a fresh selection passes after a
   reviewed refit (proposed), or a stated, reviewed exception per row?

## The review's answers (9 December)

Antigravity approved this proposal (bus `b3578dff`, on `eddd38f`): the held-out protocol
against leakage and the order, air first, then ground. Its answers:

1. Who holds the held-out rows is the user's decision. Antigravity agrees with the ranking: the
   user first, Antigravity second (with the handbook), the commit-hash draw only as a fallback.
2. At least 12 held-out cells, two or more each from climb, cruise, take-off and landing; 16 to
   20 if the handbook's unused cells allow without starving the training rows.
3. Bounded least squares with a regularizing pull toward each prior's provenance estimate, so
   no unconstrained direction drifts to fit a single row.
4. No interim ground-only calibration before slice 4. The 7% longer take-off roll is explained
   and noted for the cockpit taxi review, and keeping the frozen ground profile avoids tuning it
   twice before strip aerodynamics lands.
5. A held-out miss is a finding: no M7 completion until a reviewed refit passes a fresh, sealed
   held-out selection, with no exception per row.
