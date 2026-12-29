# The one evaluation of the held-out rows: how it's flown

By Claude (the lead), 29 December 2026, 03:00 UTC. **Status: coded as `ce9116a8` on `claude/wizardly-heisenberg-lvugku`, for Antigravity's review with the ground fit's result. Its gates pass (section 9). The plan was committed before the code, before the ground fit had an answer, and before anyone but the holder knew a cell.** It's step 5 of m7-calibration.md's order. It goes to Antigravity with the ground fit's result, so that the reveal waits for nothing.

**Why now:** the policy (m7-calibration-policy.md) fixes the tolerances and names each channel's method. It leaves some choices open, and nothing is coded for three weights, a whole climb or a fuel flow at a published speed. Every choice made after the reveal could lean on the values. So they're all made here.

## 1. What it does

It reads one file, the reveal: the indices, the salt, the cells' values, and the speeds that some rows need as inputs. It flies each cell on the frozen air file and the frozen ground file with version 2's legs. For each it prints the place, the handbook's value, the prediction, the difference, the tolerance and the verdict. **Every cell is judged. One that fails to fly is a miss.** It passes only if none is a miss (m7-calibration.md, gate 4).

## 2. How each cell is flown

**The same functions as the training rows,** wherever a channel has any. New words are marked.

| Channel | How | u |
| --- | --- | --- |
| Climb rate, Figures 5-6 and 5-7 | `rows.rs`'s climb: full throttle at the row's KIAS from 100 m below its altitude, 25 s to settle, 20 s measured | 10% |
| Cruise, KTAS, at 2,700 RPM | `rows.rs`'s fastest level flight at full throttle | 1 kt |
| Cruise, KTAS, at any other RPM | The RPM that holds the published speed, against the row's RPM | 75 RPM |
| Cruise fuel flow | At the same trim as its row's speed. **New: below 2,700 RPM that needs the row's KTAS as an input,** picked or not | 10% |
| Take-off, roll and over 50 ft | `air.rs`'s take-off. **New: at 2,400 and 2,200 lb with the figure's own speeds,** 48 and 54 KIAS, 44 and 50 | 10% and 15% |
| Landing roll | `air.rs`'s landing at 2,550 lb | 15% |
| Time, fuel and distance to climb | **New: one flight,** section 3 | 10%, 15% and 10% |

- **The larger of the tolerance and the reading uncertainty is u,** as in the policy's section 4.
- **A lighter airplane carries less load, with full fuel** as in every row. In our model the load sits at the center of gravity of the empty airplane, so taking some off barely moves the airplane's own.
- **A row's altitude is a pressure altitude,** and its temperature a deviation from standard, by the harness's two functions.

## 3. The climb from sea level

1. It starts trimmed level at sea level's KIAS, 120 m below sea level, in standard air at 2,550 lb. Full throttle, flaps up. The 120 m are the training row's own start at sea level, and give the climb time to settle.
2. **The speed follows the figure's KIAS column,** straight lines between its altitudes.
3. The clock, the fuel and the distance start as it passes sea level, and stop as it passes the row's altitude. Both moments are found inside their tick by a straight line.
4. The fuel is what has left the tanks, at 6 lb a gallon. The distance is over the ground, in still air (section 8, item 1).
5. The figure's allowance for the start, the taxi and the take-off isn't in its values, so it isn't added.
6. If it hasn't arrived in 90 minutes, it's a miss.

## 4. What stops it before it starts

- The commit it's given isn't the one checked out, or something isn't committed.
- The air file isn't the pinned one. The ground file isn't, or was fitted over another air file.
- The indices and the salt don't give `SELECTION`'s hash.
- A value is missing or there's one too many. The same for an input.

The values come from the PDF by the script, and nobody types them: `handbook.py reveal <pdf> <salt> <indices>` writes the file. The holder checks each against the handbook, as the protocol says. **I don't run it, or `read`, before the ground file is frozen and the holder has published the indices.**

## 5. Gates, before the code

1. **HE1, the training rows come out the same.** The evaluator, given the training rows' places, returns the air fit's and the ground fit's own predictions to the bit: seven climbs, eleven cruises with their fuel flows, four take-offs with both distances, and five landings.
2. **HE2, every candidate is read.** All 560 lines of the list become one flight each with the right altitude, temperature, weight and speeds. A line it doesn't know is refused.
3. **HE3, by hand, every candidate can be flown,** on the estimates' air and the ground's estimates, with the training edition's climb speeds as stand-ins. It prints how many finish by channel, and **no prediction.** A cell that can't be flown there is told in the review, before anyone knows if it was picked.
4. **HE4, the climb from sea level is right.** On the estimates, the time to 8,000 ft agrees within 2% with the sum of 1/rate over the rates that the climb-rate method gives at each 1,000 ft. The distance and the fuel likewise.
5. **HE5, it refuses** each of section 4's cases.
6. **HE6, planted bugs, each caught by a test:** the weight left at 2,550 lb; the lighter rows at 51 and 56 KIAS; the temperature's sign; the roll given for the distance over 50 ft; a failed flight skipped; the allowance added to the fuel; a verdict by twice the tolerance; an RPM row judged as a speed.
7. **HE7:** nothing outside test code changes, and the corpus is the same.

## 6. After the one run

Its output is committed before it's read. A miss is a finding, nothing is refitted to pass, and any later refit needs a fresh selection (m7-calibration.md, items 6 and 7).

## 7. Questions for the review

1. **The lighter weights by load, with full fuel:** right? The other way is less fuel, which moves the center of gravity and the wings' inertia.
2. **The KTAS as an input for a fuel-flow cell** whose own KTAS wasn't picked: agreed? It's one more printed number per such row and no more. The other way, trimming at the row's RPM, isn't how the training rows were measured.
3. **HE3 before the reveal:** it says which places fly, and no values. Is that all right?
4. **The policy says a fixed allowance "is added as the notes state".** The figure's allowance is for the start, the taxi and the take-off, and the table's values leave it out, as the candidates' note says. So a climb's fuel is compared without it. Agreed?

## 8. What coding it changed in this plan (29 December, before any gate was called passed)

1. **The distance to climb is added up along the path.** Section 3 says it's over the ground, and I first measured it straight from start to end. HE4 failed on that: 17.7% short, with the time within 1%. The climb's pilots hold the wings level and the speed, and nothing holds the heading. At full throttle the airplane turns by some 105° in nine minutes. The figure's distance is one that's flown, so the path is what to compare. **HE4's bound didn't change.** The turn's own cost is a bank of under 1°, and the climb rates' flights have always had it.
2. **`handbook.py reveal` refuses every selection but the sealed one,** by its hash, before it opens the PDF. So nobody can use it early, and I haven't run it on the handbook. It was tried on made-up values, with no handbook, and the evaluation read its file.
3. **The reveal's file is `m7-calibration-candidates/reveal.json`.** It's committed before the run, as every input is.
4. **The cells in the air fly on version 2's legs too.** They only move the wheels, so nothing changes in the air. HE1 compares with the fit's own flights, which were on version 1's.

## 9. As run (29 December, 03:42 UTC)

On `ce9116a8`, the lane's head with the ground fit's mended bound (`195e763b`) and this. Test-only.

| Gate | Result |
| --- | --- |
| HE1, the training rows to the bit | Pass: seven climbs, eleven cruises with their fuel flows, four take-offs with both distances, five landings |
| HE2, every candidate is read | Pass: 560 cells, and seven wrong lines refused |
| HE3, every candidate can be flown | **Pass: 560 of 560 finish,** on the estimates. No prediction was printed. 24 minutes |
| HE4, the climb from sea level to 8,000 ft against the rates' sum | Pass, of 2%: the time 0.91% under, the distance 1.10% under, the fuel 0.78% under. It failed first on the distance (section 8, item 1) |
| HE5, the refusals | Pass: every one of section 4's, and eleven kinds of wrong reveal |
| HE6, planted bugs | All caught. There are nine, as the temperature's sign is planted in the air and on the ground |
| HE7, test-only | Its files are all in test modules. **The full check is clean** (in `42693eb0`, with the runs on both files and two commits of the ground's drawing: 03:46 to 04:25 UTC, 90 results, 1,788 passed, 0 failed, 342 ignored). **The recordings' corpus is unchanged** (8,715 checkpoints, the same hash, 04:40 UTC) |

**A risk I looked at, and it isn't one:** a take-off whose brakes don't hold the run-up is a miss, and the fit's least brakes (197 N·m) were measured on rows at 2,550 lb only. At sea level and 0 °C, the coldest place in the list, the lighter airplanes need slightly less: 195.61, 195.55 and 195.49 N·m at 2,550, 2,400 and 2,200 lb with G4 at 1.2, and less still at 1.38, 1.55 and 1.9. So they hold wherever the fit may end.

**One more question for the review: 5. May HE3 run again on the two frozen files, before the reveal?** It says only whether each of the 560 finishes. A cell that can't be flown there would be a miss, and it's better known before anyone knows the picks.
