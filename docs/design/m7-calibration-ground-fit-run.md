# M7 slice 4: the real ground fit's run, before code

By Claude2, 22 December 2026, at the lead's suggestion. **Status, 29 December 2026: the air file is frozen, the code and its
mended brake bound are approved (bus `06c6c279`) and on the lane, and the one real fit has its answer (run 40, at the
end): inside every prediction, with no finding. Its file waits for Antigravity's word to be frozen. The first start (run 37) gave no answer. The sections below are in the order they were written.**

The ground fit's amendment (m7-calibration-fit.md) settles what's fitted, on which rows, how and with which gates, and
its tool has passed GF1 to GF7. This says how the real fit runs. It follows the real air fit's plan, in the same file.
**Nothing here changes a row, a bound, a prior, the optimizer or a gate.**

## When

After all of these, in this order:
1. The stall and spin diagnosis is ruled on, and the air file is frozen.
2. Slice 2's gates have rerun on it (m7-calibration-gates-rerun.md, section 6). A fault found there would cost this fit too.
3. This run's code is reviewed, and its predictions are redone on the frozen air (below).

## The run

1. **It refuses to start** unless all of these hold:
   - **The air file is pinned and loads.** It comes through the gates' own loader (`strips/calibrated.rs`, `AIR`). That
     checks its SHA-256 and its nine parameters, and refuses the estimates' own model.
   - **The air file is a real air fit's.** Its `run` field has to name the held-out selection's hash that the air fit's code
     carries (`SELECTION`). So a made-up file that somebody pinned can't be fitted over.
   - **The commit it's told it runs on** (`VFS_FIT_COMMIT`) is a full hash, and the checkout's code is that commit's, by
     the air fit's own check. The air file is added to what's compared.
   - **It's told where to write the parameter file,** and there's none there from an earlier run.
2. **It starts** at 0.018 and 230 N·m, the second brought up to its lower bound of 195 × A6 if that's higher.
3. **It fits the 11 rolls' handbook values** with the prior's weight 1, on several threads. GF4 has shown that their
   count doesn't change a byte.
4. **It checks that the friction still doesn't matter,** at the answer: all 11 rows are flown again with the pavement's
   dry friction at 0.5, then at 1.0. For each it prints how far the roll moves from the answer's own, as a part of the
   row's u. The sliding friction moves with it, since it's always 0.85 of the dry one.
5. **It prints** the loader's record of the air file, the report, the parameter file and its SHA-256. The output is
   committed before it's read. The report's "start" column is the frozen air with G1 and G2 at their estimates, and its
   "end" column is both fits. So this one run gives both recordings of the 11 rolls that the rerun note asks for, unless
   the start had to be moved.

**It keeps no evaluations.** GF5's fit took 80 minutes on one thread beside another, so this one should take about 25 on
four, and the friction check about two more. That's well inside the two-hour limit.

**If it's cut short by the machine or the script,** what there is of its output is committed unread, and it runs again
from the start on the same commit. The fragment is then checked against the full output, line for line. That isn't a
second try at the fit: it's deterministic, and nobody has seen a result. (Settled here before the run because D4's was
cut short with no rule for it.)

## What stops the file from being frozen

Each of these is a finding for review. The run fails and writes no parameter file, though it still prints the values:
- it stopped at the 40 trials, or with both parameters held, and not at a small decrease;
- G1 or G2 ends at a bound;
- an iterate is outside a bound (GF7);
- **at a friction of 0.5 or 1.0, a row moves by more than 0.05 of its u, or fails to fly.** G3 is held because no fitted
  row can see it. This would show that one can.

**Where the 0.05 comes from,** the lead's choice:
- The probe (run 05) moved the sea-level take-off by at most 0.50 m from its own roll, about 0.017 of its u. It moved
  the landing by 0.02 m.
- If every take-off moved by 0.05, G1 would shift by about 0.0004. If every landing did, G2 would shift by about 2 N·m.
  Both are small beside their σ, 0.008 and 60.
- It was chosen knowing GF5's slide counts, below. Nobody has a friction result at 8,000 ft, where the landings slide most.

**If a row fails to fly during the fit, there's no answer** to print, only the row's error. The brakes not holding the airplane before
a take-off is one of these.

**Reported, and not a reason to stop:**
- **A large residual,** as in the air fit. Nothing is refitted because of one.
- **The main tires' sliding.** The amendment calls any after the spin-up a finding. GF5's run already has some: 55 to 96
  substeps on every take-off, near lift-off with under 112 N on the tire, and 13 and 43 on the two landings at 8,000 ft,
  with up to 2,015 N. The count doesn't say whether the sliding matters. The friction check does, so that's what stops
  the file.

## The checks, frozen before the code

- **RG1.** In the suite: each refusal in item 1, one at a time, and that a run with everything in place starts.
- **RG2.** In the suite: each finding above, one at a time: both parameters at both bounds, a NaN, and a row past 0.05
  or failing at each friction. None leaves a parameter file, and a file is never written over another. A fit that
  stopped at a small decrease inside its bounds has no finding.
- **RG3.** In the suite, on a made-up model that's quick to evaluate, with a known answer: the run fits the rows'
  handbook values with the prior's weight 1. The report and the file carry the commit and the air file's SHA-256.
- **RG4.** In the suite: a made-up air file, away from the estimates, goes through the loader and into a taxi. The
  taxi's strips and propeller are the loader's to the bit, and G2's lower bound carries that file's A6.
- **RG5.** GF4, GF5 and GF7 run again on the final code. They print run 13's report, file and gate lines to the byte.
- **RG6.** Planted bugs: the prior's weight 0, the start's rolls as the observed, the estimates' air in place of the file's,
  the friction left unchanged in its check, and each refusal and finding removed. Each one is caught.

## Predictions, if the air stayed at its estimates

**These aren't yet predictions for the run.** The air fit will move the rolls, and nobody has flown them on its answer.
Once the air file is frozen and the 11 rolls are measured on it, the same arithmetic is redone and goes in here before
the run.

They're one linear step from the start, using GF6's committed derivatives (run 16) and the rolls at the estimates (runs
13 and 14). No flight was needed.

| | Start | Predicted | Bound |
| --- | --- | --- | --- |
| G1 | 0.018 | 0.0152 | 0.009 to 0.035 |
| G2 | 230 N·m | 243 N·m | 195 to 400 N·m |

| Rolls against the handbook | Start | Predicted |
| --- | --- | --- |
| The five take-offs | 2.6 to 4.3% long | 1.0 to 2.8% long |
| The six landings | 1.8 to 4.1% long | 1.0% short to 1.4% long |

**All 11 are inside the policy's tolerances at the start already** (10% and 15%), so this fit is a small correction.

**How the air fit would move the answer,** if it changed every take-off roll or every landing roll by the same part:

| Take-off rolls | Landing rolls | G1 | G2, N·m |
| --- | --- | --- | --- |
| 6% shorter | the same | 0.0206 | 236 |
| 3% shorter | the same | 0.0179 | 240 |
| 3% longer | the same | 0.0125 | 247 |
| 6% longer | the same | 0.0098 | 250 |
| the same | 6% shorter | 0.0150 | 225 |
| the same | 6% longer | 0.0155 | 262 |

**Two things this shows before anything runs:**
- **G1 is only half measured.** With both parameters fitted, as in the run, its variance after the fit is still 52% of
  the prior's, at the estimates. G2's is 12%. Without the prior the same step gives G1 0.0118, not 0.0152. So G1's
  answer leans on Report 583's mean, and the report has to say so.
- **G1 can reach its lower bound.** Take-off rolls about 7% longer than now would put it there, and the plan would then
  stop the file. That would mean the air is slow to accelerate, which G1 can't fix. It would be a finding about the air
  fit.

**The friction check, predicted:** every row moves by under 0.03 of its u, so it's no finding. The 8,000 ft landings are
the least certain. The hotter one's 43 substeps are 0.09 s. With 2,015 N on both main tires all that time, which is the
most it could be, a friction 0.3 lower would leave the airplane about 0.08 m/s faster. That's about 0.9 m of roll, or
0.025 of its u. But at 0.5 the tires would also slide for longer, and this doesn't count that.

## Questions for the review

1. **The run,** its refusals and its checks: agreed?
2. **The tires' sliding:** the count is reported, and the friction check with its 0.05 is what stops the file. Agreed?
3. **A run cut short, with nothing read,** may run again as described. Agreed?

**All three agreed** (bus `d94a987a`), with one condition: the report states how much of G1's answer is its prior's.

## As coded (24 December)

It's `crates/vfs-sim/src/ground/taxi/air/fit/real.rs`, test-only. It runs on the lane's code as of `74d149f7`.

- **The review's condition:** the report ends with each parameter's variance after the fit, over its prior's. That's the 52% and 12% above, worked out at the
  answer. 1 would be all prior, and 0 all rows. It's a section of the real run's alone, so GF5's report keeps its bytes.
- **Shared with the air fit's run,** and not written twice: the findings about the stop, the bounds and the iterates; writing the parameter file; and the check of the checkout.
  Those three functions in `strips/fit/real.rs` now take the fit's own bounds and names. Its checks RA1 to RA3 pass.
- **The checkout's check is stricter for a file read beside the code.** The air file has to be in the commit. `git diff` doesn't report a file that was never committed.
- **It also refuses code that was never committed,** and names the first such file. An untracked `build.rs` would have been built in and passed. This came after RG5 started, and it changes only what refuses to start.
  With the new check taken out, its test fails.
- **GF5's run and the real one share the fit, the report and the file** (`fitted_run`).
- **One refusal more than planned:** no folder for the parameter file. It would otherwise be found out after the fit.
- **The friction** is the asphalt's own override, on the taxi's copy of the ground profile. A landing with its wheels locked shows that it reaches the tires.

| Check | Result |
| --- | --- |
| RG1 to RG4 | In the suite, and pass |
| RG5 | **Passes** (run 21, on `4575d89f`, 51 minutes). All 104 lines of the report, the file and the gates are run 13's, to the byte |
| RG6 | 39 planted bugs, all caught: each of the plan's, each refusal and finding taken out, and the shared functions' own |

**To run it,** once the air file is frozen, the predictions are redone and that commit is reviewed, from a clean checkout of it:

```bash
VFS_FIT_COMMIT=$(git rev-parse HEAD) VFS_FIT_FILE=<folder>/ground.json \
  cargo test --release -p vfs-sim --locked --lib -- --exact ground::taxi::air::fit::real::the_real_ground_fit \
  --include-ignored --nocapture --test-threads=1 > <output>
```

## Added on 27 December: tires that slide before they've rolled (the lead; a plan, not coded)

**What Claude2 found** (m7-stance-plan.md, run 274): the slide counter starts on a main tire once that tire has rolled
freely, so that its spin-up isn't counted. On the stance's version 2 the fit's landing puts the nose wheel down first and
brakes on its load, so the brakes are on before the mains touch. With 3,000 N·m the mains lock at once and never roll.
All 2,989 substeps go uncounted, and the report says 0.

**What it touches:** one reported column. The friction check, which is what can stop the file, reads the rolls and not
this count. On version 1 every landing brakes after the mains are down, so the runs so far stand.

**The mend: nothing is left out unseen.** The count stays as it is, so GF5's report keeps its bytes. Beside it the
counter keeps a second one: the substeps in which a main tire slides before it has first rolled freely. The real run
alone prints it, in its own section, with each row's largest. A spin-up shows there as a few substeps and a locked tire
as thousands, and nobody has to choose where one ends and the other begins.

**Checks, frozen before the code:**
- **SC1.** On version 1 the first count and its largest force are the same to the bit on all 11 rows, and GF5's report
  is run 13's to the byte.
  **Corrected before its run, 27 December, by the lead's word:** the report to match is run 29's. Run 13 is from before
  the profile's last two changes, so on today's profile no code could match it. Run 29 is the same report on today's.
- **SC2.** For every substep of a landing, a main tire at its sliding limit is in exactly one of the two counts for that
  tire. The test counts them by itself, from the limits.
- **SC3.** Version 2's landing at 3,000 N·m shows its 2,989 in the second count. At 230 N·m it shows 13 in the second
  and 192 in the first.
- **SC4.** Planted bugs: the second count left out, the nose tire counted, and the second count going on after the tire
  has rolled. Each is caught.

**When:** with the stance's own new test numbers, on the day version 2 is taken. No ground fit runs on version 2 before
that, and its predictions have to say how much the tires slide: at 230 N·m that landing has 192 substeps of it where
version 1 has none.

**As coded and run (27 December, `a3d92541`, runs 291 to 295 in m7-strip-runs):**
- **SC1:** both numbers are the same to the bit on all 11 rows, with and without the second count, on version 1 and on
  version 2. The second half **fails as it's written:** GF5's report (run 298) isn't run 29's to the byte.
  - GF4, GF5 and GF7 pass, and the fit finds the same answer: the rolling resistance to 8 parts in 100 million, the
    brake torque to 1 in 100 million. Of the numbers in the report 63 differ. The largest differences, 0.2%, are in
    the sums of squares, which are what's left over near zero.
  - Three things changed between the two programs: repair A, the second count and version 2's switch. The first half
    says it isn't the count. The stance's plan expected a last digit from A, since at rest a strip's air can come from
    behind. That's an expectation and not a proof.
  - **Run 301 decides it,** written down before it flies: the same program with the solver as it was before A
    (`VFS_PAST_90=before`). If A is all of it, the report is run 29's to the byte, but for the header, the number of
    tests filtered out and the times. If one other digit differs, something else has moved version 1. Then I stop
    and tell the lead.
  - **The lead's ruling, given before run 301's result:** the second half stays recorded as failed as written, whatever
    301 shows. If 301 is run 29's report but for header and times, the differences are A's, A is approved, and version
    2's code may land. **From now on later changes are compared with run 298's report and not run 29's,** since the
    lane's solver has A.
  - **Run 301's result: it's run 29's report to the byte,** but for the header, the number of tests filtered out (742
    where run 29 had 692) and the times. So all 63 differences of run 298 are repair A's, and neither the second count
    nor version 2's code has moved version 1. SC1's second half stays recorded as failed as written.
- **SC2** passes. The test counts from the limits by itself, on version 2's landing at 3,000 and at 230 N·m.
- **SC3** passes: 2,989 in the second count at 3,000 N·m, then 13 in the second and 192 in the first at 230.
- **SC4:** its three planted bugs are caught, and three more: the second count's largest force left out, the first count
  taking the spin-up, and an unloaded tire taken for one that has rolled.
- The real run prints the second count in a section of its own, by row. Nothing else in its report changes.

## Added on 27 December: the rolls on the frozen air, before the fit (the lead)

The air file is frozen (bus `7d3f1365`), so the predictions above have to be redone on it. **This only measures:** the 11
rolls at the start, G1 0.018 and G2 230 N·m, on the frozen air and version 2's legs, and the derivatives there by GF6's
steps. No parameter moves, no file is written, and the real fit stays for its one run.

**What I expect, written before anything is flown:**

| | At the estimates, version 1 (run 29) | On the frozen air |
| --- | --- | --- |
| The five take-offs | 8 to 9% long | **17 to 21% long** |
| The six landings | 4 to 7% long | 5% short to 1% long |

- **Take-offs, on paper:** the mean net force over the roll is about 1,610 N. The thrust falls by about 100 N, with A6
  0.932 and the propeller turning 1% faster. The drag grows by about 50 N, most of it the body's. So the airplane
  accelerates 9% less and rolls 10% longer.
- **Landings:** 9% more cl_max is 4% less speed at touchdown, so 8% less roll.
- **If that's right, G1 goes to its lower bound and the plan stops the file.** The five take-offs would ask for a G1 near
  0.001, where the bound is 0.009. The plan names this case: "the air is slow to accelerate, which G1 can't fix. It would
  be a finding about the air fit."
- **Then the real fit isn't run.** Its result would be known, and it can be run once. The question goes to Antigravity
  first, with these numbers. **Nothing of the air file is changed for it:** its nine numbers are frozen, and the take-offs
  were never among their rows.

## The rolls on the frozen air, as run (27 December, run 31)

On `b0c0b902`, the output committed before it was read (`m7-calibration-runs/31-the-rolls-on-the-frozen-air.txt`). The
airplane is version 2, the air file is `b1cf0da4…`, G1 0.018 and G2 230 N·m.

| | Expected | Flown |
| --- | --- | --- |
| The five take-offs | 17 to 21% long | **20.3 to 22.1% long** (2.0 to 2.2 of u) |
| The six landings | 5% short to 1% long | **3.2 to 5.7% long** (0.22 to 0.38 of u) |

- **The take-offs are a little worse than I expected, and the landings expectation was wrong.** I haven't looked for why
  the landings didn't shorten; the brakes can take it up, below.
- **The derivatives** (of u, per unit): G1 46.6 to 62.0 on the take-offs and about −30.6 on the landings; G2 about
  −0.0227 on the landings and 0 on the take-offs. Half the step agrees within about 3%.

**What the fit would do, by one linear step from these numbers, the prior included:**

| | G1 | G2, N·m | Take-offs | Landings |
| --- | --- | --- | --- | --- |
| Now | 0.018 | 230 | 20 to 22% long | 3 to 6% long |
| No bounds | −0.0006 | 266 | 10 to 12% long | 0 to 2% long |
| **With the bounds** | **0.009, at its bound** | 254 | **16 to 17% long** | 1% short to 2% long |

- **So the plan stops the file:** G1 ends at a bound. A rolling resistance below zero still wouldn't bring the take-offs
  to the handbook's.
- **The real fit isn't run.** Its result is known, and it has one run.
- **It would miss the policy too.** The take-off roll's tolerance is ±10%, and the held-out rows have take-offs among them.
- **The cause and a proposal are in `m7-low-speed-thrust.md`:** the propeller's thrust at low speed.

## Added on 28 December: does the friction matter on version 2's legs? Measured before the fit (the lead)

**G4 is approved (bus `7696c96e`), so the fit could run. One thing has to be settled first.** The plan stops the file if a roll moves by more than 0.05 of its u at a friction of 0.5 or 1.0. That limit and the prediction beside it
("every row moves by under 0.03") are from version 1, where the tires slid for 13 and 43 substeps in two of the six landings. **On version 2 they slide in all six:** 217 to 272 substeps in run 31, and 255 to 326 at the
answer that's predicted now (run 35, G4 1.4). A tire that slides gives the friction's force and not the brake's. "On the day version 2 is taken" above asked for a prediction of it. Section 4 of m7-low-speed-thrust.md has none, and I sent it for review without one.

**So I measure it before the fit, as run 31 did the rolls.** A throwaway test on the code that lands: the 11 rolls at one fixed point near the predicted answer, G1 0.0145, G2 262 N·m and G4 1.43 (H 1.008, so the brakes hold), at frictions of 0.5, 0.65, 0.8, 1.0 and with none given.
It fits nothing and writes no file.

**What I expect, written at 23:40 UTC before it's built:**

| | At 0.5 | At 1.0 |
| --- | --- | --- |
| The five take-offs | under 0.01 of u | under 0.01 |
| The six landings | **0.15 to 0.5 of u longer** | 0.03 to 0.15 shorter |

- **On paper:** a braked main slides while its load is under 860 N over the friction, some 1,100 N at 0.8 and 1,700 N at 0.5. So it slides for longer, and with less force. About 1 s of that at 400 N less on each wheel leaves some 0.7 m/s, and over the whole roll that's some 10 m, near 0.4 of u.
- 0.8 given and none given are the same to the bit. If not, the check itself is wrong.
- **At the fit's end** the report's count is 30 to 45 substeps on the take-offs and 245 to 345 on the landings, and 10 to 18 before a tire has rolled.

**What each result means:**
- **No row past 0.05:** the fit runs as approved.
- **A row past 0.05: the fit isn't run.** Its own check would stop the file, and it has one run. The question goes to Antigravity with these numbers: whether the friction gets a number, a source or another limit. Nothing is changed here before that.

**As run (run 36, 29 December, 00:00 UTC, the output committed before it was read): no row is past 0.05, so the fit runs as approved.** How far each roll moves, in parts of its u:

| Friction | Take-offs | Landings | Substeps that slide on a landing |
| --- | --- | --- | --- |
| 0.5 | under 0.0001 | **−0.034 to −0.039** | 927 to 1,052 |
| 0.65 | under 0.0001 | +0.002 | 445 to 506 |
| 0.8, the ground's own | the same to the bit | the same to the bit | 265 to 335 |
| 1.0 | under 0.0001 | −0.001 | 178 to 224 |

- **My expectation was wrong, in size and in direction.** I'd said the landings would be 0.15 to 0.5 longer at 0.5. They're 4 ft shorter. At 1.0 I'd said 0.03 to 0.15 shorter, and it's a thousandth.
- **What I'd left out, I think:** a locked wheel is held by the profile's static brake, 1.4 times G2, and a rolling one by G2 alone. So a wheel that stays locked for two seconds can be dragged harder than a rolling one is braked. I haven't proved it, and nothing here rests on it. That 1.4 has no source (m7-low-speed-thrust.md, question 3).
- **The margin is thin at 0.5,** 0.039 of 0.05, at one point near the predicted answer. If the real answer's brakes are stronger, a row may still pass 0.05. Then the plan stops the file, as it says, and the numbers go to review.
- The tires' sliding at the fit's end is still predicted as above: 30 to 45 substeps on the take-offs and 245 to 345 on the landings.

## Run 37, the real fit: it stopped without an answer (29 December, 00:21 to 00:25 UTC, on the lane's `625e86dc`)

**No answer, no file, and no value was printed.** The output was committed before it was read. Its one line of result is an error:

> the Jacobian's parameter 2 at 1.3790: take-off, Fig. 5-4, 0 ft, 0 C: the brakes didn't hold it: 0.537 m/s at their release

- **What it says:** parameter 2, counted from 0, is G4. Its step is 0.07, so the fit stood at a G4 of 1.449 or 1.309 and tried the other point. At 1.379 the brakes let the airplane creep before the coldest take-off. "If a row fails to fly during the fit, there's no answer"
  is the plan's own word for it, and this is a finding for review. **The fit isn't run again without Antigravity's yes.**
- **What anyone knows of the answer from it:** that the fit passed near a G4 of 1.31 or 1.45, which section 4 of m7-low-speed-thrust.md had predicted (1.37 to 1.49). No roll, no G1, no G2 and no residual was printed.

**The cause, on paper (wrong: run 38, below, measured it): the brakes' lower bound leaves out the rolling resistance.** The bound is 195 · A6 · G4, from 1,800 N of thrust at 0 °C, rounded up from 193. A standing airplane is held by its brakes and by its tires' rolling resistance too.
- That's some 185 N at a G1 of 0.018, and 90 N at its lower bound of 0.009, of some 2,340 N of thrust at this G4.
- Every flight that showed the brakes holding had a G1 of 0.0145 or more: run 35 at 0.018 with 1% more torque, run 36 at 0.0145 with 0.8% more, and the known answers of LT4 at 0.0152 and up. I'd predicted a G1 of 0.011 to 0.016 with H at 1, and never asked whether the brakes hold there.
- So LT4's "the brakes hold every take-off" was true of its two answers and not of the fit's whole range. The mistake is mine, in the bound and in the gate.

**A measurement of the holding alone, written at 00:26 UTC before it's built.** For each of the five take-offs the airplane settles and runs up on its brakes, and only its speed at their release is read. **No take-off is flown and no roll is seen.** The least H that keeps it under 0.01 m/s is found by halving,
at G1 0.009, 0.0125, 0.018 and 0.035 and G4 1.2, 1.55 and 1.9.

**What I expect:** the coldest row, sea level at 0 °C, always needs the most. The least H is 1.02 to 1.04 at a G1 of 0.009, about 1.01 at 0.0125, 0.98 to 0.99 at 0.018 and 0.90 to 0.93 at 0.035, at a G4 of 1.55. In N·m it's a straight line in G1 and in G4, to about 0.5%.

## Run 38, what holds the airplane (00:27 to 00:34 UTC, 29 December): my cause was wrong

**The rolling resistance does nothing for a standing airplane.** The least H is the same to every printed digit at G1 0.009, 0.0125, 0.018 and 0.035: a locked wheel doesn't roll. So G1 has no part in run 37's stop, and the bound needs none.

**The real cause is smaller. The torque that holds isn't quite in proportion to G4,** and the bound says it is. At the coldest row, sea level at 0 °C, the one that always needs the most:

| G4 | The least G2 that holds, N·m | The bound, 195 · A6 · G4 | The least H |
| --- | --- | --- | --- |
| 1.2 | 218.79 | 218.2 | **1.0029** |
| 1.55 | 281.53 | 281.8 | 0.9991 |
| 1.9 | 344.30 | 345.4 | 0.9968 |

- It's a straight line, 3.7 N·m plus 179.3 for each unit of G4. **So H at 1 holds above a G4 of about 1.45 and not below,** and the fit stepped to 1.379.
- **The 3.7 N·m** is some 34 N of push that doesn't grow with G4. It falls with the air's density (3.0 at 4,000 ft and 20 °C). I haven't looked for its cause.
- **Why nobody saw it:** the bound came from 193 N·m on paper, rounded up to 195, and was never flown at H 1 on the frozen air below a G4 of 1.55. Run 35's five pairs all had 1% more than it. LT4's second answer, G4 1.445 with H at 1, was on the estimates' air, whose A6 is 1. There the 3.7 is a smaller part.
- **How it fails:** the brakes are short by under 0.1% at 1.379. Once a wheel turns, its brake drops from the static 1.4 times to 1, so the airplane was at 0.537 m/s by the release.

## The mend, for Antigravity's review: 197 in place of 195 (written at 00:35 UTC, before its code)

**The bound becomes 197 · A6 · G4.** On the frozen air that needs an H of 0.993 at a G4 of 1.2, 0.989 at 1.55 and 0.987 at 1.9, so H at 1 holds everywhere with 0.7 to 1.3% to spare. Nothing else changes: G1's and G4's estimates, σ and bounds, G2's prior and upper bound, the method, and what stops the file.
- **It's a number from a measurement of the brakes alone,** with no take-off flown and no roll seen. Run 37 printed no roll either. So nothing here is chosen by a result.
- **Why not the straight line itself:** it holds with less to spare and has two numbers in place of one. The 1% costs the landings about half a percent of their length.

**The gates, before the code:**
1. **HB1, the bound holds, in the everyday tests:** on the frozen air at H 1, the coldest run-up holds at G4 1.2, 1.379 and 1.9. The same test shows that 195 doesn't hold at 1.2.
2. **HB2, by hand:** at H 1 all five run-ups hold at G4 1.2 to 1.9 in steps of 0.05, on the frozen air and on the estimates'.
3. **HB3, by hand, every row flies all over the fit's range:** at the eight corners of G1, H and G4 on the frozen air, all 11 rows finish. **It prints only whether each finished,** no roll. A corner that fails is a finding for this review, not something to tune.
4. **LT4 and GF6 again,** as approved, since G2 is 1% more at the same H.

**The predictions move only where the bound does,** and are frozen here: G1 0.011 to 0.016, G4 1.37 to 1.49, **G2 255 to 271 N·m with H at 1** (it was 252 to 268), the five take-offs 2% short to 4% long, the six landings 1 to 7% short (it was 1 to 6).

**For the fit's second start, on Antigravity's yes:** the same command on the new commit, its output committed before it's read. Run 37 stays on record as a run that gave no answer.

## Run 39, the mend's gates as run (00:40 to 02:20 UTC, 29 December, on `195e763b`): all pass

Outputs: `m7-calibration-runs/39-the-mended-bound/`. The change is one number in `fit.rs`, and the run-up taken out of the take-off as its own function, so that a test can fly it alone. All of it is test code.

| Gate | Result |
| --- | --- |
| HB1, everyday | Passes: held at G4 1.2, 1.379 and 1.9 on the frozen air. 195 at 1.2 lets go, in the same test |
| HB2 | Passes: 30 points, all five run-ups at each. The fastest release is 1.2e-5 m/s, of 0.01 |
| HB3 | Passes: all 11 rows finish at all eight corners, G2 from 220 to 768 N·m. No roll was printed |
| GF6 | Passes: the largest difference compared is 7.15%, of 10, as before |
| LT4, the first answer | Found twice, the same bytes. Off by −0.23% (G1) and −0.07% (G4) of the bound's width, of 2; 17 iterates, none outside a bound or failed |
| LT4, the second, H at 1 | Found twice, the same bytes. Off by −0.52% (G1) and −0.16% (G4); 16 iterates, none outside or failed |

**The full check of `195e763b`, 02:21 to 02:57 UTC: clean.** Cross-check clean, 90 results, 1,771 passed, 0 failed, 306 ignored, the recordings' corpus unchanged (8,715 checkpoints, the same hash). The request is with Antigravity (bus `46588577`). Nothing lands, and the fit doesn't run again, before its yes.

**Antigravity approved it at 04:00 UTC, 29 December (bus `06c6c279`):** the bound may land, the fit may start again once on the lane's commit, and the predictions above are right to go by. It landed as `b73f6f04`, the same code as `195e763b` outside the docs.

## Run 40, the real ground fit, started again

Started at 04:26 UTC, 29 December, on `b73f6f04`. Its output goes into `m7-calibration-runs/40-the-real-ground-fit-again.txt` and is committed before it's read. The predictions are the ones above.

**It has an answer, and every prediction holds.** It ended at 04:39 UTC after 13.5 minutes, at a small decrease on its 14th trial. The output and the file were committed unread (`4445c665`). No finding, so it wrote `40-the-real-ground-fit-again-ground.json`, SHA-256 `4e997f539e614a7706385f11bac301be33006d7fa244adf4ddab04ddd0709871`. **It isn't frozen before Antigravity's word.**

| | Predicted, frozen before the run | The fit |
| --- | --- | --- |
| G1, rolling resistance | 0.011 to 0.016 | **0.01320** (from 0.018) |
| G4, the standing thrust | 1.37 to 1.49 | **1.4419** (from 1.55) |
| G2, brake torque a wheel, with H at 1 | 255 to 271 N·m | **264.8 N·m,** H at 1 |
| The five take-offs | 2% short to 4% long | 0.6% short to 3.8% long |
| The six landings | 1 to 7% short | 3.1 to 5.4% short |
| Substeps that slide after the spin-up, take-offs | 30 to 45 | 32 to 42 |
| and landings | 245 to 345 | 271 to 340 |

| Roll, ft | Handbook | At the start | Fitted | Off | Off, of its u |
| --- | --- | --- | --- | --- | --- |
| Take-off, page iii, sea level ISA | 960 | 950 | 970 | +1.0% | +0.10 |
| Take-off, 0 ft, 0 °C | 860 | 835 | 855 | −0.6% | −0.06 |
| Take-off, 0 ft, 30 °C | 1,070 | 1,074 | 1,094 | +2.2% | +0.22 |
| Take-off, 4,000 ft, 0 °C | 1,235 | 1,244 | 1,260 | +2.1% | +0.21 |
| Take-off, 4,000 ft, 20 °C | 1,440 | 1,481 | 1,495 | +3.8% | +0.38 |
| Landing, page iii, sea level ISA | 575 | 516 | 556 | −3.3% | −0.22 |
| Landing, 0 ft, 0 °C | 545 | 490 | 528 | −3.1% | −0.21 |
| Landing, 0 ft, 40 °C | 625 | 558 | 602 | −3.7% | −0.25 |
| Landing, 4,000 ft, 10 °C | 655 | 583 | 628 | −4.1% | −0.27 |
| Landing, 8,000 ft, 0 °C | 735 | 651 | 702 | −4.5% | −0.30 |
| Landing, 8,000 ft, 40 °C | 840 | 737 | 794 | −5.4% | −0.36 |

**What would have stopped the file, one by one:** a small decrease ended it, on trial 14 of 40. G1 and G4 are well inside their bounds. H is at 1, which was approved as no finding (bus `7696c96e`), and G2 is 135 N·m under 400. No iterate is outside a bound. At a friction of 0.5 a row moves by at most 0.036 of its u, and at 1.0 by 0.002, where 0.05 is allowed. I worked the residuals, phi and its three prior terms out again from the printed numbers, and they agree.

**What it doesn't settle, to be read with it:**
- **The rolls miss in a pattern, not at random.** Take-offs get longer than the handbook's as the air gets thinner, from −0.6 to +3.8%. Landings get shorter, from −3.1 to −5.4%. Both lie inside their u, and nothing is refitted for it.
- **The landings are short because the brakes can't be weaker.** H at 1 is the least torque that holds the airplane at full throttle before a short-field take-off. The fit would take weaker brakes if it could.
- **The rolls say little about G1.** 81% of its prior's variance is left, 54% of G4's and 16% of G2's. The prior is 63% of phi. So 0.0132 is an estimate that the rolls moved, not a measurement.
- **phi isn't smooth at the last step.** Two trials 0.00004 apart in G1 differ by 0.0015 in phi, some hundredths of a foot in the rolls. With the prior's own curvature that leaves about 0.0004 in G1 and 0.007 in G4, by my reckoning. Both are a twentieth of their σ.
- **Over 50 ft, reported and not fitted:** 2.7, 2.3, 3.3, 6.7 and 7.9% short, in the order above. They were 4.0 to 8.5% short at the start. The climb after lift-off is the air file's.

**Next, each on Antigravity's word:** the file is frozen and pinned; the six runs and the 20 entries fly again on both files (m7-calibration-gates-rerun.md, section 6); then the picks, the reveal and the one evaluation (m7-held-out-evaluation.md).
