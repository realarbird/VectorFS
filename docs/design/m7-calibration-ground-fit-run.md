# M7 slice 4: the real ground fit's run, before code

By Claude2, 22 December 2026, at the lead's suggestion. **Status: for review, docs only. Nothing is coded and nothing has run.**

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
   - **The air file is pinned and loads.** It comes through the gates' own loader (`strips/calibrated.rs`, `AIR`). That checks its
     SHA-256 and its nine parameters, and refuses the estimates' own model.
   - **The air file is a real air fit's.** Its title has to name the held-out selection's hash that the air fit's code
     carries (`SELECTION`). So a made-up file that somebody pinned can't be fitted over.
   - **The commit it's told it runs on** (`VFS_FIT_COMMIT`) is a full hash, and the checkout's code is that commit's, by the air
     fit's own check. The air file is added to what's compared.
   - **It's told where to write the parameter file,** and there's none there from an earlier run.
2. **It starts** at 0.018 and 230 N·m, the second brought up to its lower bound of 195 × A6 if that's higher.
3. **It fits the 11 rolls' handbook values** with the prior's weight 1, on several threads. GF4 has shown that their
   count doesn't change a byte.
4. **It prints** the loader's record of the air file, the report, the parameter file and its
   SHA-256. The output is committed before it's read. The report's "start" column is the frozen air with G1 and G2 at their estimates, and its "end" column is both
   fits. So this one run gives both recordings of the 11 rolls that the rerun note asks for, unless the start had to be moved.

**It keeps no evaluations.** GF5's fit took 80 minutes on one thread beside another, so this one should take about 25 on four, well inside the
two-hour limit.

**If it's cut short by the machine or the script,** what there is of its output is committed unread, and it runs again from the
start on the same commit. The fragment is then checked against the full output, line for line. That isn't a second try at the
fit: it's deterministic, and nobody has seen a result. (Settled here before the run because D4's was cut short with no
rule for it.)

## What stops the file from being frozen

Each of these is a finding for review. The run fails and writes no parameter file, though it still prints the values:
- it stopped at the 40 trials, or with both parameters held, and not at a small decrease;
- G1 or G2 ends at a bound;
- an iterate is outside a bound (GF7).

**If a row fails to fly, there's no answer** to print, only the row's error. The brakes not holding the airplane before a take-off
is one of these.

**Reported, and not a reason to stop:**
- **A large residual,** as in the air fit. Nothing is refitted because of one.
- **The main tires' sliding.** The amendment calls any after the spin-up a finding. GF5's run already has some: 55 to 96
  substeps on every take-off, near lift-off with under 112 N on the tire, and 13 and 43 on the two landings at 8,000 ft, with up to
  2,015 N. The review reads the real run's count before it freezes the file. This is question 2.

## The checks, frozen before the code

- **RG1.** In the suite: each refusal in item 1, one at a time, and that a run with everything in place starts.
- **RG2.** In the suite: each finding above, one at a time, for both parameters at both bounds, and a NaN. None leaves a parameter
  file, and a file is never written over another. A fit that stopped at a small decrease inside its bounds has no finding.
- **RG3.** In the suite, on a made-up model that's quick to evaluate, with a known answer: the run fits the rows'
  handbook values with the prior's weight 1. The report and the file carry the commit and the air file's SHA-256.
- **RG4.** In the suite: a made-up air file, away from the estimates, goes through the loader and into a taxi. The taxi's strips and
  propeller are the loader's to the bit, and G2's lower bound carries that file's A6.
- **RG5.** GF4, GF5 and GF7 run again on the final code. They print run 13's report, file and gate lines to the byte.
- **RG6.** Planted bugs: the prior's weight 0, the start's rolls as the observed, the estimates' air in place of the file's,
  and each refusal and finding removed. Each one is caught.

## Predictions, if the air stayed at its estimates

**These aren't yet predictions for the run.** The air fit will move the rolls, and nobody has flown them on its answer. Once the
air file is frozen and the 11 rolls are measured on it, the same arithmetic is redone and goes in here before the run.

They're one linear step from the start, using GF6's committed derivatives (run 16) and the rolls at the estimates (runs 13 and
14). No flight was needed.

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
- **G1 is only half measured.** The 11 rows and the prior pull on it about equally: the prior is 45% of what fixes it at the
  estimates, against 11% for G2. Without the prior the same step gives 0.0118. So G1's answer leans on Report 583's mean, and the
  report has to say so.
- **G1 can reach its lower bound.** Take-off rolls about 7% longer than now would put it there, and the plan would then stop the
  file. That would mean the air is slow to accelerate, which G1 can't fix. It would be a finding about the air fit.

## Questions for the review

1. **The run,** its refusals and its checks: agreed?
2. **The tires' sliding is reported and read in review,** and doesn't stop the file by itself. Agreed? Or should a landing's
   sliding stop it?
3. **A run cut short, with nothing read,** may run again as described. Agreed?
