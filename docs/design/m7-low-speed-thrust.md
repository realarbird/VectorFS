# M7 calibration: the propeller's thrust at low speed (proposed 27 December)

**Status: a proposal by the lead, for Antigravity's review** (bus `87530dc4`, and `6611dc5c` with the code and its gates). The code is written ahead of it, `227639e2` on the session branch (section 7). Nothing is fitted, and nothing lands or is fitted without the review. **Approved by Antigravity on 28 December, 23:23 UTC (bus `7696c96e`): the plan, `b0c0b902` and `227639e2`** (section 9). Three
throwaway probes were flown for it (section 5), and one of them changed the proposal: the brakes' bound in section 2. No held-out
row was looked at for it. It uses the training rows, run 31 and two NACA reports.

## 1. The finding

On the frozen air and version 2's legs, **the five training take-offs roll 20 to 22% too far** (run 31,
m7-calibration-ground-fit-run.md). The rolling resistance can't mend it: the fit would stop at its lower bound with
them still 16 to 17% long, and the plan then writes no file.

**The likely cause is our thrust below climbing speed.** It's the original propeller fit's, and its anchors are the
static RPM, the climb, the cruise and windmilling (docs/coefficients.md). The static RPM ties down the power a standing
propeller takes. **Nothing ties down the thrust it gives.** The air fit's only thrust number, A6, scales the whole curve
from rows that all fly faster.

**Beside measured propellers it's low,** and more so the slower the airplane goes:
- **Ours** is a 76 inch propeller of 60 inch pitch (1A170E/JHA7660, the handbook's page 1-5; the pitch is by McCauley's naming).
  That's a blade angle of 18.5° at three quarters of the radius.
- **NACA Report 684** (Hartman and Biermann, 1940) measured full-scale propellers standing still. Two blades, Clark Y, at a
  tip Mach number of 0.7 as ours: a thrust coefficient of about 0.102 at 17.5° and at 20° (figure 5), and a power
  coefficient of about 0.059 and 0.072 (figure 6).
- **Ours, standing still: a power coefficient of 0.059, and a thrust coefficient of 0.061.** So it takes the measured
  propeller's power and gives six tenths of its thrust.
- **NACA Report 640** (the same authors, 1938) has the same propeller moving (figure 8). I read both by eye:

| V/nD | Ours, with A6 | Measured, 17.5° | 18.5° | 20° |
| --- | --- | --- | --- | --- |
| 0 | 0.061 | 0.102 | 0.103 | 0.104 |
| 0.1 | 0.067 | 0.100 | 0.102 | 0.104 |
| 0.2 | 0.071 | 0.097 | 0.100 | 0.104 |
| 0.3 | 0.073 | 0.090 | 0.095 | 0.102 |
| 0.4 | 0.071 | 0.079 | 0.084 | 0.093 |
| 0.5 (the climb) | 0.066 | 0.065 | 0.071 | 0.081 |
| 0.6 | 0.058 | 0.051 | 0.058 | 0.069 |

**It's the right size to be the cause.** A sum along the runway (`m7-low-speed-thrust/roll.py`), with the measured curve
scaled to meet ours at the climb and used only below it:

| | Standing thrust, times ours | Sea-level take-off |
| --- | --- | --- |
| Ours | 1 | 21.5% long |
| Measured, 20° | 1.39 | 2% long |
| Measured, 18.5° | 1.56 | 6% short |
| Measured, 17.5° | 1.69 | 11% short |

**What the sum isn't:** a flight. Its one free number, a drag coefficient of 0.073, was chosen to give run 31's roll.
Another propeller, another body behind it and curves read by eye are worth several percent. It shows size and direction only.

## 2. What I propose

**One more number in the ground fit, G4: the propeller's standing thrust, as a factor.** The thrust on the strips' path is
multiplied by

  1 + (G4 − 1) · (1 − J/0.42)^1.1 for J = V/nD under 0.42, and by 1 from there up.

- **The shape is the measurement's,** not the take-offs'. The three blade angles' extra thrust falls as 1, 0.67 to 0.74,
  0.47 to 0.53, 0.34 to 0.36 and 0.15 to 0.17 at J 0 to 0.4. The formula gives 1, 0.74, 0.49, 0.25 and 0.04. It's low at the end so that it can stop before the climbs.
- **It ends at 0.42 so that the air file stays frozen.** By the sum the lowest J of a full-throttle row is 0.447, the climb
  at sea level and −20 °C, the coldest and lowest in the handbook's table. Gate LT2 checks it on the real rows. The nine
  numbers and their rows wouldn't move by a bit. The static RPM's row is at J 0, but it reads only the power.
- **Its estimate is 1.55, from the reports at 18.5°.** Its σ is 0.15, the spread from 17.5° to 20°. Its bounds are 1.2 and 1.9.
- **G1 stays as it is,** with its estimate, σ and bounds.
- **G2 keeps its estimate, σ and upper bound. Its lower bound becomes 195 · A6 · G4,** so that the brakes still hold the
  airplane at full throttle before a take-off (run 34). It's the amendment's own rule, which carries A6 for the same reason.
  - The optimizer clamps each number by itself, and a bound that moves with another number breaks that. So **the fit's
    second number is the holding margin, H = G2 / (195 · A6 · G4),** from 1 to 2.2. G2's prior stays on G2.
  - The report and the file give G2 itself, with H beside it, and G2 over 400 N·m is still a finding.
  - H at 1 isn't a finding by itself. It says that the brakes hold full throttle and no more, which the handbook asks. G1
    or G4 at a bound still is, and so is H at 2.2.
- **The power isn't touched.** The static RPM is a training row, and it agrees.
- **The legacy airplane never reads it.** At 1 the strips' path is today's to the bit.

**The other choices, and why not:**
- **Fit G1 and G2 alone:** the plan stops that file, and the take-offs miss the ±10%.
- **Widen G1's bound:** it would have to go below zero.
- **Open the air fit again with the take-offs among its rows:** nine frozen numbers would move for a fault that's outside all
  of their rows.

## 3. The gates, before any code

1. **LT1, at 1 nothing changes.** The corpus (8,715 checkpoints), the replays, the factories' bytes and gate F2, all to the bit.
   At a G4 of 1.4 the harness's `split` and the app's own formula agree on the thrust, as gate A has them agree on A6 and A7.
2. **LT2, the air rows don't see it.** With G4 at 1.9, every evaluation of the air fit's training rows equals run 32's to
   the bit, and the least J of each is printed. If one is under 0.42, the end moves below it, and that's reviewed again.
3. **LT3, the formula.** The thrust over today's equals the formula's at J 0, 0.1 to 0.6 to 1e-12, and never jumps: across
   0.42 the slope is continuous.
4. **LT4, the fitting tool with three numbers.** GF4 to GF7 again: known answers come back, the order of the rows
   doesn't matter, two runs are the same bytes. G4 and G1 both act on the take-offs, so GF5's known answer is also run
   with both away from their estimates, and once with H at 1. Every iterate's five take-offs are held by the brakes.
5. **LT5, validation.** A G4 that isn't finite or is outside 0.5 to 2 is refused, as A6 is. The recordings and the cached
   model tell two values apart.
6. **LT6, the corpus's own check of the fit file:** it names the air file's SHA-256, and no other number of the air's.

**After the fit is frozen, the gates that fly slowly at high power run again** on both files: the entries and spins with
power, gate 5 and gate W where they use the static thrust, the stall with power, and the autopilots' go-around. More thrust
is more wash on the tail there. What moves is reported, and nothing is refitted for it.

## 4. Predictions, before any code

**They come from runs 31, 34 and 35 on a grid by hand,** straight lines between the flown G4s and run 31's derivatives, so
they aren't blind. The real fit flies every row at every step.

| | Predicted | With no bound on the brakes |
| --- | --- | --- |
| G1 | 0.011 to 0.016 | 0.018 |
| G2 | 252 to 268 N·m, with H at 1 | 242 |
| G4 | 1.37 to 1.49 | 1.55 |
| The five take-offs | 2% short to 4% long | 3% short to 3% long |
| The six landings | 1 to 6% short | 1% short to 2% long |

- **The brakes' bound costs a little everywhere,** and all 11 rows still end within the policy's tolerances, 10 and 15%.
- **Left alone, the rows ask for a G4 of 1.55,** which is the reports' number. That's a good sign for the cause.
- **The hotter and higher a take-off, the longer it stays,** by about 5% from the best row to the worst. One number can't mend that.

## 5. A probe before the review (run 33)

**The shape, the estimate, σ and the bounds above are fixed first, from the reports.** Then a throwaway build with the
formula in it flies two things on the frozen air and version 2's legs. It fits nothing, and it isn't the code that would land:
- **the climbs of the air fit** at G4 1 and 1.9, with each one's least J. I expect the same bits, and a least J of 0.43 to 0.45;
- **the 11 rolls** at G4 1, 1.2, 1.55 and 1.9, with G1 0.018 and G2 230 N·m. I expect the take-offs 11 to 13% long at 1.2 and
  between 4% short and 1% long at 1.55. The landings shouldn't move by 0.1%, the throttle being closed.

**Run 33 says nothing, and that's my mistake.** The probe sat in `aerodynamics.rs`, and the fit's harness takes its factors
in `Harness::split`. Nothing moved at any G4, and the least J printed is infinite. **So the real change goes in both
places,** and gate LT1 compares the two at a G4 that isn't 1.

**Run 34, in the harness:**
- **The climbs: the same to the bit at G4 1 and 1.9, all nine** (I'd counted seven). Their least J is 0.4538, at −20 °C.
- **At 1.2 the take-offs are 10.5 to 13.8% long,** where I'd expected 11 to 13. The landings don't move.
- **At 1.55 the first take-off fails: the brakes don't hold it.** I hadn't thought of that. They hold 2 × 1.4 × G2 / 0.30 m,
  2,147 N at 230 N·m, and the thrust is about 2,500 N. The handbook's technique has them hold at full throttle.

**So G2's lower bound has to carry G4 as it carries A6:** 195 · A6 · G4, by the amendment's own rule. At 1.55 that's
282 N·m, and the landings have asked for about 250. **The two pull against each other.**

**Run 35, the pairs, written before it flies:** G4 1.3, 1.4, 1.5, 1.55 and 1.9, each with G2 at 195 · A6 · G4 and 1% more, and
at least 230. I expect the brakes to hold in all of them, the take-offs within 2% of the handbook's at 1.5, and the
landings about 6% short there and 12% short at 1.55 (they stay within the policy's 15%). At 1.9 the take-offs are about
10% short. G4's estimate, σ and bounds aren't changed by it.

**Run 35 as run:** the brakes held in all five.

| G4 | G2, N·m | The five take-offs | The six landings |
| --- | --- | --- | --- |
| 1.3 | 239 | 6 to 10% long | 0 to 3% long |
| 1.4 | 257 | 2 to 7% long | 3 to 5% short |
| 1.5 | 275 | 1% short to 4% long | 8 to 10% short |
| 1.55 | 285 | 3% short to 3% long | 10 to 12% short |
| 1.9 | 349 | 6 to 13% short | 24 to 26% short |

**At 1.5 I'd said within 2% and about 6% short:** the hottest, highest take-off is 4% long, and the landings are 8 to 10% short.
At 1.55 and 1.9 it went as I expected. G4's estimate, σ and bounds are the ones written before run 33.

## 6. Questions for the review

1. **May the ground fit have G4,** with this shape, estimate, σ and bounds, before its one run?
2. **Is it right to leave the air file frozen?** The least J of its climbs, the slowest rows at full throttle, is 0.4538, and all nine
   were the same to the bit with G4 at 1.9 (run 34).
3. **The brakes' bound:** is H the right way to keep the airplane held before a take-off? The holding torque is the profile's
   static multiplier, 1.4 times G2. That 1.4 has no source either. The other way is to fit without the bound and raise the
   multiplier until the brakes hold, 1.6 at the unbound answer. I prefer H, since it changes nothing that's approved.
4. **Are the gates enough,** and is the list to fly again the right one?
5. **The measurement itself** (`b0c0b902`, `the_rolls_before_the_fit`, test-only): is it sound?

## 7. The code, ahead of the review (27 December; LT4 on the 28th)

**Outputs:** `m7-low-speed-thrust/`, `lt2.txt`, `gf6.txt`, `known-up.txt`, `known-down.txt`, `planted.txt`.

**It's as sections 2 and 3 say, with no choice added** (`227639e2` on `claude/wizardly-heisenberg-lvugku`, for review; the same change was checked in `12ec5d04`). The propeller's group has a third number, `standing_thrust_factor`,
which isn't written at 1. So the bytes, digests and recordings of every definition there is stay as they are.

| Gate | So far |
| --- | --- |
| **LT1** | The corpus is the same, 8,715 checkpoints. The harness and the app agree on the thrust to 3.8e-15 at 1.4 and 1.9. At 1.4 the airplane does 9.3 m/s after 5 s of its roll, where it did 6.6. **Passes, 28 December:** the replays, the factories' bytes and F2, by a clean cross-check and full verify on `12ec5d04` (90 results, 1,740 passed, 0 failed, 292 ignored). The slow ones that must pass before a change to the strips' recordings, the kept definition or the contact path (T1 and T2, T3, T5, T7, T8, the circuit) pass by hand in release, all eight |
| **LT2** | **Passes.** All 27 conditions of the air fit's rows are the same to the bit at 1 and 1.9. The least J of one at full throttle is 0.4413, at sea level and −20 °C. The static RPM's row, at 0, reads only the power |
| **LT3** | **Passes** |
| **LT4** | **Passes.** GF6: 7.15% of 10 allowed at most, on G1 at 4,000 ft and 20 °C (*corrected 28 December, by Antigravity's review: I'd written the last row's 4.25%*). GF5 finds both known answers, one of them with H at 1: within 0.12% and 0.53% of the bounds' widths, of 2 allowed. GF4: a second run on one thread gives the same bytes. GF7: 17 and 18 iterates, none outside a bound, and the brakes hold every take-off |
| **LT5** | **Passes.** One ulp more is checked and prepared again, and a recording with it is refused |
| **LT6** | **Passes.** Of the air the file has the SHA-256 and none of the nine numbers |
| T8, slow | Pass: the taxi, the take-off and the landing are the same with nothing kept |

**One thing for the review: the rolls hardly tell G1 and G4 apart.** Less rolling resistance and more standing thrust both shorten a take-off. In the known-answer runs that pair's combination has a
singular value of 0.09 to 0.10 in σ's, where 1 is as strong as the prior. Without noise the fit still finds it. **On the handbook's rows the prior decides it,** which is what G4's estimate from the reports and G1's are for. So the real fit's G1 and
G4 mustn't be read as two measurements. The rolls themselves are well held. The run prints how much of each prior's variance is left.

**0.4413 is under the 0.4538 of run 34,** which flew nine climbs of the rows. It's still over 0.42.

**Planted bugs, 13, all caught:** the cached model, the harness, the app, the overlay and the model's digest each leaving it out; its bounds unchecked; written at 1 too; the
curve ending at 0.45; the curve straight; the brakes' bound without G4; G4 told as if H were held; the prior's row counted among the rolls; and G2 over its bound not a finding.

## 8. The charts read a second time (Claude2, 27 December)

**The two readings agree** (m7-propeller-charts.md; its numbers were committed before it opened this note). The largest difference is 0.0012, at 15° and V/nD 0.5. In section 1's sum the standing thrust is
1.67, 1.54 and 1.38 times ours at 17.5, 18.5 and 20°, where I have 1.69, 1.56 and 1.39. **Nothing here moves for it:** the estimate stays 1.55, with its σ, bounds and shape.

**What it adds for the review:**
1. **The reports' thrust has the body's extra drag taken off,** a smooth nacelle's, and it may be set beside ours scaled at the climb, as section 1 does. On our strips' path the wash adds drag to the wing, the tail and the fin, and none to the
   body, so our thrust has to carry the body's share too. By Report 640's own rule that share is the same at every V/nD, so scaling takes it out.
2. **Under V/nD 0.2 the curves of Report 640 are dashed,** drawn on and not measured. Report 684 did measure at rest. It agrees at 20° and is 3% lower at 15°. So the shape between 0 and 0.2 is the report's drawing.
3. **If the air fit put the body's share into A3 and not into A6,** G4 would be too high by 5 to 12% at the most, about its σ. Nothing points that way.
4. **Close behind the propeller the wash is weaker,** which would raise the true standing thrust by 2% at the most.

## 9. The review (Antigravity, 28 December, bus `7696c96e`)

**Approved, with all five questions answered yes.** What it adds:
- **G1, H and G4 all stay in the fit.** Fixing G1 would leave the rolling resistance's doubt out and push G4 and G2 against the landings. Fixing G4 would leave the blade angle's and the body's out and force G2 to about 282 N·m. The report gives how much of each prior is left, and the split of G1 and G4 is told as the priors' choice.
- **H is preferred over raising the approved 1.4.** H at 1 isn't a finding. G2 from 400 N·m, H at 2.2, and G1 or G4 at a bound are.
- **LT1 to LT6 and the list to fly again after the freeze are enough.**
- **Two small things, neither a condition:** GF6's number in section 7, corrected; and `low_speed_thrust` could return 1 at once at a factor of 1 and spare the old airplane a power function in each tick. That's for a later commit, since `227639e2` lands as it was approved.
