# M7 slice 4: rerunning slice 2's gates on the calibrated parameters (proposed 21 December)

**Status: approved** (bus `109caa32`, then `33b8b6c9` for the version at `81ae6019`, with question 4's 20
entries, reported only). The wiring is coded: section 4 says how it was built. The 20 entries' set-up and rule
are in section 7, written before any was flown. This note is Claude2's.
m7-calibration.md's gate 3 reruns the slices' own gates on the calibrated parameters, "their
thresholds unchanged". This note says how that's done for slice 2, and freezes it before any
calibrated result exists. It also proposes gate 5's stall and spin assessment (section 7).

Slice 1's and slice 3's gates aren't covered. Neither is slice 2's gate 1 (the legacy), which is
calibration gate 1, or its gate 8 (the cost), which is calibration gate 6.

## In short

- **The gates in section 2's first table rerun** on the calibrated model, every threshold unchanged.
  Together they take about 15 minutes.
- **The rest don't rerun.** They check the source data, the legacy, code paths that read no
  calibrated value, or a solver that's no longer used. Section 2 gives each one's reason.
- **One digest changes its meaning,** gate W item 1's. Section 3 says to what.
- **Gate 7's pilot doesn't change.** A failure on the calibrated model is a finding.
- **They run as soon as the air file is frozen,** before the ground fit and before the reveal.
- **One decision is needed before the freeze:** whether the stall warning's margin follows the
  calibrated cl_max (question 1).

## 1. What the calibration changes

The air fit's nine parameters (m7-calibration-fit.md, section 2) reach the gates in two ways:
- **Through the strip definition: A1 to A5** (profile drag, body drag, cl_max, the flaps' increment).
  Every gate that evaluates the profile sees them.
- **Through the harness: A6 to A9** (thrust, torque, the engine's losses). Only the gates that fly,
  trim or take a thrust from the propeller see them.

The solver's iteration reads each section's cl. It takes cd only as an output, checked to be finite
(`solve.rs`). So within one evaluation
at a given flow, only A4 and A5 can change whether a solve converges. A1 to A3 can't.

**The ground fit's G1 and G2 touch none of slice 2's gates:** they're all airborne, or a single
evaluation with no wheel force in it.

## 2. Which gates rerun

**The rule:** a gate reruns if it evaluates something calibrated and its claim is about the model
that will fly. Nothing is left out for its cost.

### These rerun

| Gate | What it requires, unchanged | Parameters that reach it |
| --- | --- | --- |
| 3, symmetry | each coefficient mirrors to 1e-11, 93 cases at 3 strip counts | A1-A5 |
| 4, convergence | attached: 16 strips within 2.5% of G of 32's, and no farther than 12's plus 0.2% | A1-A5 |
| 5, items 1 to 6 | the lags' exact response, rest, commit, resume, one way, `Lagged` at the targets | A1-A5; item 2 also A6 |
| 6, trim and envelope | 50 gated trims inside the bounds, residual at most 1e-3, every solve settled | all nine |
| 7 revision 1 | G1 to G6 on 23 gated flights; P5 to P8 reported | all nine |
| B1, B2 | no failure, second solution or memory; the check passes in every solve | A4, A5 |
| B4 | the fin's floor, (a) to (d) | A1-A5 |
| E, on the profile | items 1 to 7 | A1-A5 |
| F1 to F3 of the flaps | CL_max, the warning's speed and ΔCL order as flaps must | A1-A5 |
| Fade F2, F3(a), F3(b), F4 | continuous at the edges, free air past the fade, all settle, landings unchanged | A1-A5 |
| H, items 2 to 6 and 8 | one step, fail closed, resume, settled start, determinism | all nine |
| V, item 1 | `checked_definition` accepts it | A1-A5 |
| W, items 1, 4, 5, 6 | zero thrust, symmetry, finiteness and determinism with thrust | A1-A5; item 5 also A6 |
| U1 | the solves converge at rest with the propeller turning, residual at most 1e-12 | A4-A6 |

The flaps' F1 to F3 and the fade's gates weren't in the lead's list. They're slice 2's too, and the rule
takes them.

**Formulation D** runs beside B in gates 3, 4, 5, E and W, as today, and gates there as today. It isn't
what flies, so a failure of D alone goes to review as that.

### These don't, and why

| Gate | Why not |
| --- | --- |
| 2, the lifting line against theory | its own planar wings and thin airfoil: it reads no profile |
| 4 on the data (`gate4.rs`), and D2 | they check the frozen profile against the charts it was read from. The profile doesn't change. The calibrated tables leave the charts on purpose, and `fit.rs`'s tests check where |
| 5 item 7, H7 | refusals, by length, value or weather |
| B3 | it protected results made under frozen B, when B replaced it. There's no such result on the new tables |
| B6, U3 | they force the failing path at states picked for it at the estimates. Elsewhere on the tables the same state may just settle, and that wouldn't be a fault |
| B7, U5 | cost: calibration gate 6 measures the calibrated model |
| 7 as frozen, and its shakedowns | revision 1 replaced it. Run 41's failure stands. The shakedowns fly the legacy, which doesn't change |
| H1, H9, H10 | the legacy's own identities |
| V, the refusals | each breaks the profile on purpose |
| W2, W3 | momentum theory and the share's geometry |
| Fade F1, and every mutation | geometry only; and the mutations show a gate can fail, which stays shown |
| U2, U4, U6, U7 | they compared the evaluator before and after R4's fix, or test one function |

All of these keep running at the estimates, wherever they run today.

## 3. Digests and recorded numbers

- **Gate W item 1** compares its digest with step 2's, `51b8b93f…` since the rudder's
  certified travel (it was `0e62fcb6…`), computed at the estimates. On the
  calibrated model it becomes:
  - every Δu is exactly 0.0 at thrust 0 and at −500 N, as now;
  - the two thrusts give the same digest, which is recorded as the calibrated model's pin;
  - the comparison with step 2 stays where it is, at the estimates. That's what catches a change to
    the code.
- **The profile's pin** (`78781f37…` since the travel) doesn't move, since the profile doesn't.
- **A new digest: the calibrated definition's.** SHA-256 over the strip definition, the aircraft
  definition and the propeller's two factors, as JSON. Every calibrated run prints it with the
  parameter file's own SHA-256, so all the runs can be seen to be of one model.
- **Nothing else in the rerun gates pins a number from the estimates.** Their other bitwise checks
  compare two evaluations of the same model.
- **Every other measured number is re-recorded beside the old one.** The old column is a run at the
  estimates on the same commit, not the 13 to 21 December files. Some of those are older than the
  code: B1 to B4 and the fade's gates were last recorded on 14 December, before the flaps' tables
  changed. (I ran B1, B3, B4 and the fade's four gates on today's profile while timing them. They pass.
  Those outputs aren't committed and don't count as gate runs.)
- **The ground harness's 11 rolls (its run 14, run 11 before the rudder's travel) are re-recorded too,** at the
  lead's request. They were measured at the estimates, where the strips are 1.8 to 4.3% long of the handbook, and the air fit will
  move them.
  - They're recorded on the frozen air with G1 and G2 still at their estimates, then again on both
    frozen files. So the table shows what each fit did.
  - Both are the lead's runs, with the ground fit's own. They aren't in section 6's list, and the
    policy's tolerances judge the last one, in the calibration's gate 2.
- **Gate 4 sorts its cases by the tables,** attached or past stall, and gates only the attached ones.
  At the estimates that's 87 and 6 for B. The rerun lists every case that changes side, so a gate that
  got easier shows.

## 4. How a gate gets the calibrated model

**One body, two tests.** Each rerun gate's body moves into a function that takes the harness. The
existing test calls it with `Harness::trainer()`, and a new test calls it with the calibrated one. The
harness already holds everything a gate needs: the aircraft, the strip definition and the propeller's
factors.
- An environment variable was the other choice. It could switch the whole suite's model without a
  trace, so it's rejected.

**The calibrated harness** is one function: read the frozen file, check its SHA-256 against the one
pinned in the code, and pass its nine values to `strips::fit::overlaid`. Until a file is frozen the
pin is empty, and the calibrated tests fail saying so. The JSON reader is already set to give back the
same bits it was written from (`float_roundtrip`).

**Three places would go wrong if only the harness were swapped.** Each is found in today's code:
1. **U1 would miss A6.** `explore_r4::input` takes its thrust from `evaluate_forces_without_airframe`,
   not from `Harness::split`. It has to use `split`.
2. **Gate 5 item 2 and gate W item 5 take the legacy's static thrust.** Theirs becomes the calibrated
   one: the same state (2,700 RPM, full throttle, at rest, sea level) through `split`. At the estimates
   it's the same number to the bit.
3. **Gate 7's opening check trims the legacy on the harness's aircraft,** whose engine losses would be
   the calibrated ones. The legacy keeps `trainer()`, here and wherever a rerun gate compares with it
   (gate 6, gate E item 3).

**It needs a tree with both halves:** the fitting tool, and gate 7 revision 1 as approved
(`ebbbb117`, whose skid settle keeps the trim's power). The lead's branch has both since `de33280b`.

**Who edits what:** `fit.rs`, `fit/` and `flight.rs` are the lead's. The gates' bodies and the new
module are Claude2's. `gate_h.rs` has been edited by both, so that one is agreed first.

### The wiring's own checks, before the air file is frozen

1. **C1, nothing changes at the estimates.** Every existing test of the gates above prints the same
   output before the change and after it, apart from times and costs.
2. **C2, the file's path is the identity at the estimates.** A file holding the nine estimates gives a
   harness equal to `Harness::trainer()`: both definitions as JSON, and the factors, to the bit.
3. **C3, a calibrated test can't fly the estimates.** It fails if the file's SHA-256 isn't the pinned
   one, or if the model's digest is the estimates'. Pointing it at C2's file must fail.
4. **C4, the parameters reach every gate.** With one made-up file, each parameter 0.3 of the way from
   its estimate to its upper bound (F5's point), each rerun gate's printed numbers differ from the
   estimates'. Gates that print only a pass print a digest of their outputs as well. The check reports
   "differs" or "doesn't" and never a verdict, so it can't hint at which parameters would pass.

### As built (21 December)

`strips/calibrated.rs` holds the loader, the six runs and the checks. `cargo test --release -p vfs-sim --lib
strips::calibrated::run_1 -- --ignored --nocapture --test-threads=1` is run 1 on the calibrated model, and so
on to `run_6`. `AIR` is the pinned file: none yet, so they fail saying that.

- **C1 passes on the refactor alone:** both sides are built on `ead8ac4b`, so the rudder's new travel is in
  neither. Every line of these gates' tests is the same, gate 7 revision 1's 6,851 included, but for the
  timings (B7, U5 and gate E item 5's seconds). B7, the cost gate, isn't one of the reruns. It failed once in
  the "before", at 1.113 against 1.10 at the median in free air, and passed in the "after", at 1.074. Both ran
  beside other jobs. With nothing else running, on `b339b984`, it passed three times of three: 1.077, 1.063 and
  1.072.
- **C2 and C3 pass,** in the suite.
- **The outputs** of C1 (what differs) and C4 are in `docs/design/m7-calibration-gate-wiring/`.
- **The digest's recorder changes no bit.** It's compiled for tests alone, and copies numbers already computed. C1
  shows it too: the "after" has it, the "before" doesn't, and U2's and gate W item 1's digests of the exact
  outputs are the same.
- **C4 is stricter than proposed.** Every gate's numbers are read by a digest of what the evaluator returned
  while it ran (`strips/tap.rs`), not from its printed lines. A second made-up file moves A6 to A9 alone,
  because with all nine moved a gate that missed A6 would still differ through A1 to A5.
  - All 33 calibrated tests are as expected. A1 to A9 reach all but the next bullet's, an exception C4 itself
    found. A6 to A9 alone reach the ten that fly, trim or take a thrust, and no others; that list was written
    before the run.
- **One gate can't change, as C4 showed: gate 5 item 1.** It reads the wing's circulation at α 4°, flaps up
  and no thrust, where none of the nine parameters acts. It still reruns, and a test shows it does read the
  model it's given. Its calibrated pass says nothing new.
- **B1 and B2 share one run of B1,** as today, so they're one calibrated test. B2 is still reported if B1
  fails.
- **Gate V's item 1** gives the ground trainer the calibrated engine losses, since that's the aircraft it
  checks the definition with.

## 5. Gate 7's pilot stays fixed

T_s 8 s, T_e 3 s, T_r 1 s, every gain, threshold and start speed stay as run 48 flew them.
- **They were set on the legacy alone,** by rules that read only the legacy, and the legacy doesn't
  change. So the rules would give the same constants again.
- **The start speeds are the handbook's** stall speeds times 1.3, not the model's.
- **Changing them after a calibrated flight would be tuning the pilot to the model,** which revision 1
  rules out.

If the calibrated model fails an item, that's the result. As in run 48, the skid settle's last second
(|q| and |r|) is reported, so a reader can see if a W flight broke out of a skid that hadn't settled.

## 6. The runs

**When:** once the air file is frozen, before the ground fit starts, and before the reveal.
- The ground fit flies on the frozen air. A fault found here would otherwise cost that fit too.
- The held-out rows are still sealed then, so a finding doesn't spend them.

**How:** each run once, in release, committed before it's read, with its command, commit, host, start
and end. They go in a new folder, `docs/design/m7-calibration-gate-runs/`, numbered from 01, so they
can't collide with the fit's numbers. The run at the estimates comes first, then the calibrated one, on
the same commit.

| Run | Gates | Time, release |
| --- | --- | --- |
| 1 | 3; 4; 5; E items 1 to 4, 6 and 7; the flaps' F1 to F3; H; V1; W; U1 | about 10 s |
| 2 | B1 and B2, B4 | about 17 s |
| 3 | the fade's F2, F3(a), F3(b), F4 | about 80 s |
| 4 | E item 5, 1,168,128 evaluations each of B and D | about 12 min |
| 5 | 6 | under 1 s |
| 6 | 7 revision 1, 27 flights | about 61 s |

Runs 1 to 3 are timed on this commit on Claude2's cloud VM. The others are from runs 31, 34 and 48.

**In the suite afterward:** if run 1 passes, its calibrated tests join the suite, for about 10 s. The rest
stay by hand: `#[ignore]`, like their originals. Until then all the calibrated tests are ignored, since
there's no file.

**If a gate fails:**
- The run stands, and the other runs still go ahead, so the review sees everything at once.
- No threshold, pilot constant, case or parameter is changed in response.
- It goes to review. If the answer is a refit, that's a reviewed change to the fit, with a new file, a
  new hash, and all of these gates again.
- The reveal waits until every gate has passed or its failure has been ruled on.

**Where the margins are smallest today,** so a reader knows what to look at first:
- **Gate 4:** Cm at α 0°, flaps 30°, h/b 0.1 is at 1.91% of G, against 2.5%. A5 acts directly on it.
- **Gate 7's G4:** 17.95° and 19.33°, against at least 10°.
- **Gate 6** has room. The most throttle a gated trim asks of the strips is about 0.59. The legacy, whose
  drag is nearer the handbook's, needs 0.80.

### Gate 7 revision 1 at the estimates on the certified rudder: P3 fails (run 03, 22 December)

Flown early at the lead's request, because the travel's code is in review. Once, in release, at `e2d89eab`, committed
in `37627544` before it was read. It doesn't replace the runs above.

**It fails G5 and G6 on P3,** the light airplane's left spin. The other 69 items pass. Run 48, at 25°, passed all 71.

| | Run 48, 25° | Run 03, 16°10' |
| --- | --- | --- |
| W1, W2: the bank's departure (at least 10°) | 17.95°, 19.33° | 19.09°, 20.90° |
| P1, P2, P4: turns to the stop (at most 1) | 0.271, 0.256, 0.245 | 0.214, 0.212, 0.173 |
| P1, P2, P4: greatest EAS (under 163.0 kt) | 140.6, 134.8, 140.8 | 150.0, 142.2, 146.7 |
| **P3: turns the rudder's way (one)** | 1.001 | **−3.700, at the 15 s cap** |
| **P3: greatest EAS (under 163.0 kt)** | 142.3 | **166.2** |

- **P3 rolls right against full left rudder,** and turns that way until the 15 s cap. It loses 819 m, and n_z reaches
  5.4. P7, reported only, is the same flight, since both reach the cap.
- **Up to 18.5 s the two runs print the same,** with 0.36° of right bank and 0.6°/s of right roll as the rudder starts in.
  - At 25° the rudder turns that over by 19.5 s: 10.6°/s to the left.
  - At 16°10' it's 16.6°/s to the right by then. The rudder reverses the roll for about 1 s, to 7°/s left at 20.5 s,
    but never levels the wings. From 21.5 s it rolls right again, for good.
- **It's the kind of failure run 41 had on P1 and P4** (m7-strip-step4b.md): the drop's own way beats the rudder. Revision 1
  put the rudder in before the break to cure it. That was enough at 25° and isn't, for P3, at the certified travel.
- **P1, the full airplane's left spin, passes, but the same thing starts:** it banks 1.6° right by 16.5 s before the
  rudder takes it left.
- **Run 46 found why a small bank grows here:** past the wings' peak the roll damping is gone and the ailerons' roll
  reverses. Section 7's finding A looks like the same thing. That it's the cause in this flight isn't tested.

**Nothing changes in answer to it:** not the travel, the pilot, a threshold or the model. It goes to review.

### The six runs on the fitted air: what's pinned, and the lead's predictions (27 December, before any of them runs)

**The file:** `docs/design/m7-calibration-runs/30-the-real-air-fit-air.json`, SHA-256
`b1cf0da423aefffcd519dc5a44d57237e258703614344b682dd8ca21f5c95288`. The real air fit (run 30) wrote it with no finding. Pinning it is one line in
`strips/calibrated.rs`, test-only. **It goes to Antigravity with these runs' results, and until it's approved the file is a candidate.** If the pin or the profile
changes in that review, these runs are void and are flown again.

**How:** as section 6 has it. Both sides on one commit, from one test program built once and run from a copy, the estimates' run first. Numbers 16 to 21 are the estimates' and
22 to 27 the fitted air's, in run 1 to 6's order. Then the first script's 20 entries, 28 and 29, reported only. All of them are committed before any is read.

**What's known already, at the estimates on the second revision** (runs 206 to 220, Claude2's): gate 7 fails G6 on P1, P3 and P4. Everything else passes. (Corrected after the runs: this said "approved as it stands", and it isn't. Antigravity approved G6's failure on the first revision, on P3 and P4 (bus `4bcce13a`), and approved the second one told only that P3 doesn't stop (`2eb8da5e`, `3ae377e9`). P1 was measured after that, and it's first told in this section's request.)

**My predictions:**
1. **Runs 22 to 26 pass, every gate of them.** The likeliest to fail is gate 4: the flaps' increment acts on a pitching moment that has little room. I'd say 1 in 8.
2. **Gate 6 asks for more throttle:** the most in a gated trim goes from about 0.59 to between 0.74 and 0.84, as the legacy's 0.80.
3. **Gate 7's stalls come later and slower:** S1's stall speed goes from 54.5 kt to between 51.7 and 52.7, by the cl_max alone. The horn still leads each one by 5 to 10 kt or a little over.
   G1 to G4 pass.
4. **G6 fails again, on P3 and P4.** Nothing the fit moves gives the nose more yaw. P1 I can't call; I'd say it fails, 3 in 5. **P2 has the least room** (0.979 turns of 1), and 2 in 5 that it fails too.
5. **The dives after the spins are slower** by 2 to 8 kt, 159 kt at the estimates, for the drag.
6. **The first script stays within 3 of its 8 of 20.**

**If a gate fails that passed at the estimates,** it goes to review as section 6 says, and nothing is changed for it. **The held-out rows stay sealed either way.**

### The six runs on the fitted air, as run (runs 16 to 29, 27 December): everything passes but gate 7's G6, which gets worse

On `dc5d0738` (the lane's code with the pin and a test helper), one test program built once and run from a copy. All fourteen were committed in `26251ea2` before any was read.

| Run | At the estimates | On the fitted air |
| --- | --- | --- |
| 1, 2, 3, 4, 5 | 16 to 20: pass | 22 to 26: **pass, every gate** |
| 6, gate 7 | 21: G1 to G5 pass. G6 fails on P1, P3 and P4 | 27: G1 to G5 pass. **G6 fails on all four** |
| The first script's 20 entries, reported | 28: 8 of 20 end as the F 172N's | 29: 6 of 20 |

| Gate 7 | At the estimates | On the fitted air |
| --- | --- | --- |
| S1's stall speed, and the horn before it | 54.5 kt, 10.1 kt ahead | 52.2 kt, 8.6 kt ahead |
| W1 and W2, the bank's departure (at least 10°) | 15.5°, 18.3° | 19.1°, 21.2° |
| α and turn rate as the recovery begins, P1 to P4 | 31 to 42°, 139 to 149°/s | 34 to 45°, 152 to 163°/s |
| **Turns to stop** (at most 1): P1, P2 | 1.84, 0.98 | **2.69, 1.34** |
| P3, P4 | Never | Never |
| The fastest dive after P1 and P2 | 159.3, 158.9 kt | 151.9, 143.2 kt |

**My predictions:**
1. **Runs 22 to 26 pass: right.** Gate 4's worst is 1.68% of the 2.5%, no case changes side, and what I'd worried about hardly moved.
2. **Gate 6's throttle: right.** The most is 0.807, where the legacy has 0.802.
3. **The stalls: right.** 52.2 kt for S1, in my 51.7 to 52.7. The horn leads by 5.0 to 10.9 kt.
4. **G6: right on P1, P3 and P4,** and P2 fails too, which I'd given 2 in 5.
5. **The dives: half right.** P1's is 7.4 kt slower, in my 2 to 8. P2's is 15.7 kt slower.
6. **The first script: right,** 6 where I'd said 5 to 11.

**What it says:**
- **The fit has done what it's for.** The strips now need the legacy's throttle and stall at the handbook's speed, flaps up, and no gate of the solver minds.
- **The spins were there before the fit.** Three of the four fail at the estimates, and the fourth passed by 0.02 of a turn. With 9% more lift in the wing they turn 12 to 14°/s faster and hold on longer.
- **To the left they go on.** All 10 left entries of the first script spin on both airs. At the estimates 8 of them never come level again, and on the fitted air all 10. Every right one does.

**What's asked of the review** (section 6: a failure is ruled on before the reveal): the file as it is, with G6 recorded as failed. None of the nine parameters gives the nose yaw, so no refit would mend it, and a refit for it would be tuning the drag to a spin.
**The held-out rows stay sealed.** The one evaluation needs the ground fit too, for its take-offs and landings, and that waits for version 2's legs. If the profile changes before then in anything a training row reads, the air fit is run again.

### The six runs again on both files (the lead, 29 December, 03:44 UTC: written before the ground fit has an answer)

**Why:** the ground fit also fits G4, the propeller's extra thrust when it stands or moves slowly (m7-low-speed-thrust.md). It acts only under an advance ratio of 0.42, which means slow and at high power. That note's section 3 asks for these flights again once the fit is frozen.

**What flies:** all of runs 1 to 6 and the first script's 20 entries, on the frozen air with the ground file's G4. That's some 20 minutes, so there's no need to pick. Each output is then compared line by line with runs 22 to 27 and 29, and what moves is listed.
- *G1 and G2 don't come into it.* They're the tires' and the brakes', and none of these flights has wheels on the ground. The 11 rolls on both files are the ground fit's own output.
- *The autopilots' flights wait for step 7b.* They fly the app's engine, so they need the airplane built with both files. HH2 to HH6 are already on 7b's list, and the go-around goes with them.

**When and how:** once Antigravity has said that the ground file is frozen, **and before the reveal,** as in section 6, so that a finding here doesn't spend the held-out rows. One commit, one test program, each run once, and all committed before any is read.

**My predictions,** for a G4 of 1.37 to 1.49:
1. **No verdict changes.** Runs 1 to 5 pass, and gate 7 passes G1 to G5 and fails G6 on P1 to P4.
2. **Gate 7's four spins don't move by a digit** from the entry to the stop, since the throttle is closed all the way. The stalls' recoveries at full throttle do: they lose a little less height.
3. **Gate 6's slowest trims need less throttle,** by 0.03 at most, and only under some 60 kt.
4. **The first script moves most.** Its entries at 3/4 and full power begin in a slow climb, right where G4 acts. They climb steeper, and the count stays within 3 of 6 of 20. Its idle entries don't move.

**If a gate fails that passed on the frozen air,** it goes to review and nothing is refitted for it.

**The fit's G4 is 1.4419** (run 40, 29 December), inside the range these predictions are for, so they stand as written. The code is `4131517a`, and the file is pinned for review in `ce2f6398`, both on `claude/wizardly-heisenberg-lvugku`. Nothing has flown on it.

## 7. The stall and spin assessment (calibration gate 5)

The plan asks for "stall and spin entry and recovery in both directions with a declared mass, CG and
control sequence, evaluated by Claude against reference behavior".

**The flights are gate 7 revision 1's 27,** read a second time from run 6. No other flights are added.
The control sequences are declared already: m7-strip-step4b.md section 4, with revision 1's sections 1
to 3. All are power off.

**The mass and CG, declared:**

| Loading | Mass | CG aft of the wing's quarter chord | % MAC |
| --- | --- | --- | --- |
| Full, 144 kg of fuel | 1,157 kg (2,551 lb) | 0.135 m | 34% |
| Light, 5 kg | 1,018 kg (2,244 lb) | 0.121 m | 33% |

**Neither is inside the 172S's utility category,** the one its handbook allows spins in. This is new:
step 4b said the limits weren't in the repo.
- EASA's data sheet for the 172S (IM.A.051, issue 11, items 13 and 14) limits the utility category to
  2,200 lb (998 kg), and its CG to 37.5 to 40.5 in aft of the datum at that weight. By the sheet's MAC,
  that's 20 to 25% MAC.
- The light loading is 20 kg over, which is small. The CG is 8 to 9% MAC behind the aft limit, which
  isn't. Both loadings are inside the normal category's 26 to 36% at 2,550 lb.
- **The trainer can't be loaded into those limits.** Its dry mass sits at the datum whatever the payload
  (`mass_properties`), so only a changed aircraft would move the CG. m7-calibration.md leaves the
  weight-and-balance fit out of slice 4.
- So a spin comparison with the handbook is of a farther-aft CG than the handbook's. That generally
  makes a recovery harder, not easier. The assessment says so beside every spin number.

**The control travels, disclosed beside every stall and spin number too** (Antigravity, bus `33b8b6c9`;
m7-control-travels.md has the source):
- **The ailerons have no differential:** ours go 20° each way, the 172S's 20° up and 15° down. The real
  wing's down-going aileron moves less, which lowers its adverse yaw and the angle of attack it adds at that
  tip. This is the gap that bears most on a stall.
- **The elevator** goes 25° each way, the 172S's 28° up and 23° down. So ours holds the stall with a little
  less.
- **The rudder** goes the certified 16°10' since `1448f83a`. Run 48's numbers, "today" below, are at 25°.

**What each is compared with, fixed now.** "Today" is run 48, at the estimates.

| # | Read from | Reference | Agrees if | Today |
| --- | --- | --- | --- | --- |
| 1 | S1-S3, V_stall | Figure 5-3: 53, 50, 48 KCAS | within the policy's ±3 kt | 54.0, 53.0, 51.9 kt |
| 2 | S1-S3, the warning's lead | the handbook's horn, 5 to 10 kt above the stall (page 4-30) | inside it | 9.1, 8.5, 7.5 kt |
| 3 | S, B, W: height lost | an instrumented F 172N: over 300 ft only with a spiral, a spin tendency or a failed requirement (EASA.2008/03, section 8.6.3) | under 300 ft (91 m) | 35 to 85 m |
| 4 | P1-P4: height lost, to level flight | the 172S handbook, as the NTSB quotes it (CEN17FA111): allow at least 1,000 ft for a one-turn spin and recovery | 500 to 2,000 ft | 1,090 to 1,260 ft |
| 5 | P1-P4: turns to stop | the same: "prompt recoveries within a quarter turn"; the rule's limit is one turn (G6) | at most half a turn | 0.23 to 0.27 |
| 6 | P5-P8: turns to stop, EAS, n_z | the same: past two or three turns the spin tends to become a spiral, particularly to the right | reported, with no bound | 0.26 to 0.44; 163.5 kt and 3.88 at most |
| 7 | P1-P8: the wings' mean α | the inner wing is the more deeply stalled | inner above outer in each | yes, by 16 to 23° |
| 8 | W1-W4: the wing that drops | the rudder's side | all four | W1 and W2 gated; W3 and W4 read from the run |
| 9 | P1-P8: does full rudder at idle start a spin? | the F 172N at idle, full rudder, stick aft: 8 of 8 stayed "normal" (annex 13.9, type C) | "can't tell" from these flights; see below | the strips spin in 8 of 8 |
| 10 | W1, W2: how far the wing drops | the F 172N's skidded stalls at idle: at most 5° to 10° of bank (type G) | reported, with no bound | 17.9° and 19.3° |

- **Items 4 and 5's bounds are mine,** half to twice the handbook's allowance and twice its quarter turn.
  The handbook gives figures for a pilot to plan by, not measurements.
- **Item 1 isn't independent.** Those three rows are in the training set. It checks that a flown stall
  agrees with the fitted static one.
- **Item 3's test differs from ours.** Its airplane was at about 905 kg with the CG at the utility
  category's aft limit, and the conclusion covers power-on entries too. The report doesn't say where its
  height loss is measured from. Ours runs from the break to the lowest point.
  - At idle alone, by type: 250 to 300 ft wings level (A), 100 to 200 ft in 45° turns (B), 150 to 200 ft
    skidded (G). Ours: 114 to 160 ft, 249 to 277 ft at 45°, and 126 to 136 ft.
- **NASA's measured spins that turned up are of a low-wing T-tail airplane,** so they aren't used. EASA's
  report says NASA did fly a modified 172 (its C-172X), but gives no spin rates for it.

**Items 9 and 10 are new (21 December, after the first two versions of this note).** The lead asked for exact
quotes, and going back for them I read the report's annex 13.9, whose results tables are pictures and so
weren't in the text I'd searched. They're the closest thing found to our spin flights, and they don't agree
with them:
- **At idle the real airplane never tended to spin.** That's 60 idle entries in types A to D and F to H, none
  losing over 300 ft. (Type E's table wasn't read.) With power on, full rudder did start spins: at 75% and
  above, most type C entries are marked "spin entry".
- **Eight of those are our spin entry's nearest match** (40a to 43b): idle, 1 kt/s, stick aft, full rudder for
  up to 7 s. All eight are "normal", losing 150 to 250 ft.
- **They aren't the same test,** so they can't settle it:

  | | F 172N, type C at idle | Our P1 to P8 |
  | --- | --- | --- |
  | Mass | about 905 kg | 1,018 and 1,157 kg |
  | CG | about 1.03 m aft of its datum. That's 25% MAC on the 172S's MAC | 33 and 34% MAC |
  | Ailerons | against the rudder, "attempting to maintain heading": 3 to 5°, and 0 to 10° in 41a. Three of the eight record "both" directions | neutral |
  | Rudder | "full". Type D's table records 15 to 18° | 25° |

  The CG and rudder differences both make our airplane likelier to spin. How much each matters isn't known.
- **The same airplane does spin from idle, flown its manual's way** (found after the approval): the F 172N's
  flight manual gives idle, ailerons **neutral**, a complete stall, then full rudder and full aft elevator (page
  4.26). That's how P1 to P8 are flown. The trials held the ailerons against the rudder. So the 8 "normal"
  entries don't show that ours are wrong to spin.
- **No gate changes.** G4 (at least 10° of bank) and G5 (a spin that keeps going) are frozen and approved. They
  ask for a wing drop and a spin at idle that this airplane, as loaded for those trials, didn't show.
- **So the assessment can't say the spin entry is realistic from gate 7's flights alone.** The 20 entries
  below are the flights that could.
- **One measured spin entry to set beside ours,** power on (type C, 44a, page 130): α reaches about 35° and the
  pull-out 2.6 g, read off the plot. Ours: α 28 to 36° at most, and 2.7 to 3.0 g in P1 to P4.

### The F 172N's 20 entries: the set-up and the rule, before any is flown

Entries 40a to 49b of the report's type C (page 141), flown on the strips and **reported only**. Nothing is
tuned to them, no gate reads them, and this set-up and rule don't change after the first flight. They wait for
the rudder's new travel. They fly twice, at the estimates and then on the calibrated model.

**What the F 172N did,** left (a) then right (b):

| Entry | Power | Flaps | Ailerons against the rudder | Recorded as |
| --- | --- | --- | --- | --- |
| 40 | idle | 0° | 5°, 5° | normal, normal |
| 41 | idle | 10° | 0 to 10°, 5° | normal, normal |
| 42 | idle | 20° | 5°, 4° | normal, normal |
| 43 | idle | 40° | 5°, 3° | normal, normal |
| 44 | 75% | 0° | 10°, 20° | spin entry, spin entry |
| 45 | 75% | 10° | 10°, 10° | spin entry, spiral dive |
| 46 | 75% | 20° | 10°, 10° | spin entry, spiral dive |
| 47 | 75% | 40° | 10°, 5° | spiral dive, spin entry |
| 48 | 100% | 0° | 5°, 10° | spin entry, spin entry |
| 49 | 100% | 0° | **neutral** | spin entry, spin entry |

**The aircraft,** a copy of the model's:
- **Mass 905 kg:** the trainer's 762 kg empty, 71 kg of payload and 72 kg of fuel, half its tanks. The
  report doesn't give the fuel, so the split is mine.
- **CG at the wing's quarter chord.** The trainer's dry mass sits at the datum whatever the payload, so the
  airframe moves aft instead: every x in the strip definition (the panels, the body's drag point, the
  propeller's hub) by one distance. The shapes and the loads on them don't change.
  - The report's 1.03 m is 25% MAC only if the F 172N's datum and MAC are the 172S's.
- **The inertia is the trainer's own,** an estimate that doesn't fall with the payload. So it's too large for
  905 kg by an amount I can't give, which slows an entry's start.
- **Rudder:** the profile's own travel, full. **Flaps 40° fly at 30°,** the trainer's most.

**The power, in the F 172N's horsepower:** its flight manual gives 160 HP (119 kW) at 2,700 rpm; the trainer has
180. The copy's engine is scaled to 119 kW at its rated speed.
- **100% is full throttle.** A fixed-pitch propeller holds the engine below 2,700 rpm at these speeds, so it
  delivers less than 160 HP, as the real one does: 140 at 2,329 rpm at the start, at the estimates.
- **75% is 120 HP (89.5 kW) at the shaft** at the start of the flight, and the throttle then stays there. If
  full throttle can't give it, the entry flies at full throttle and says so.
- **What the report's 75% means isn't certain.** 44a is a 75% entry in the table (page 141), and its plot is
  titled "Power lever: 45 %" (page 130). So it isn't the lever's position. I read it as rated power, as the
  certification rule's stall tests do.

**The flight** (`strips/spin_entries.rs`):
1. Trimmed at gate 7's start speed for the flaps, wings level: at idle as gate 7's stalls are, and with power
   on in the steady climb that the set power gives. Then gate 7's settle.
2. Gate 7's entry: its elevator ramp, its bank and β holds. The rate the speed falls at is printed, against the
   trials' 1 kt/s.
3. **At the elevator's stop,** full rudder over 1 s, and the ailerons to the entry's own recorded angle against
   it (5° for 41a), held there. The trial's pilot moved them to hold the heading, which a fixed angle doesn't
   copy.
4. **Held for 7 s** from the rudder's start, or until the heading has changed 360°. The trials' power-on
   entries were stopped sooner, after 1 to 6 s.
5. Then idle, and revision 1's recovery.

**The rule,** read over the last 1 s of the hold, from gate 7's own definitions:
- **"spin":** the warning on throughout, so the wing is stalled (G5), and the turn rate about the vertical in the
  rudder's direction at 24°/s or more throughout. That's G5's slowest spin, one turn in 15 s.
- **"spiral":** not a spin, the warning off at some tick, and the bank past 45° toward the rudder.
- **"normal":** anything else.
- **The 24°/s and the 45° are mine.** The report doesn't define its three words. It was a pilot's judgment, made
  as the airplane departed. So each entry also prints its turn rate, bank, heading change, both wings' mean α,
  and the height lost, and a reader can apply another rule.
- A harness error or a stop never reached is recorded as that, and counts as none of the three.

**What's reported:** the 20 words beside the trials', the count that match at each power, and one question for
review: does the model separate idle from power as the airplane did? At idle alone, a model that never spins
would agree with 8 of 8; with power on, one that always spins would agree with 9 of 12.

### The 20 entries at the estimates: flown, and they don't answer the question (22 December)

Run 01, then run 02, which replays the same flights up to the stop with their history.

**By the rule:** at idle 0 of 8 match the F 172N, at 75% 5 of 8, at 100% 3 of 4. The rule called 19 of the 20
"spin", and 49b "normal". Those counts stand, but **they aren't evidence about the rudder:**
- **Every flight had departed before the rudder went in.** At the elevator's stop they were already turning at 49 to
  181°/s, at 83 to 108 kt. 49b is "normal" only because it was turning the other way, at up to 144°/s. The
  hold's 360° counted that turn too.
- **The rule for "spin" is wrong too, and it's mine.** The real 44a's heading changes only about 10° in its last second
  before the recovery, so 24°/s would call it "normal", where the report says "spin entry"
  (m7-stall-spin-diagnosis.md, part 2).
- **The set-up put the rudder in too late, and it's mine.** The ramp takes 42 to 67 s from the warning to the stop. In
  44a's plot the F 172N's rudder starts in at about 10 s, with the elevator still moving, and is held full from
  about 13 s to 17 s.

**What the runs do show, about stalls without rudder:**

| Entries | Warning starts | Bank passes 15° | Elevator then | The stop |
| --- | --- | --- | --- | --- |
| 40 to 43, idle | 18.0 to 22.5 s, 52 to 54 kt | 55.0 to 66.5 s, 49 to 51 kt | 0.79 to 0.86 | 65 to 80 s |
| 44 to 47, 75% | 12.5 to 14.0 s, 47 to 48 kt | 27.0 to 28.5 s, 40 kt | 0.22 to 0.40 | 67.5 to 81 s |
| 48 and 49, 100% | 13.5 s, 47 kt | 27.5 s, 39 kt | 0.40 | 68 s |

- **At idle it mushes steadily for over 30 s, then drops a wing by itself,** with the aileron at full against it
  within a second. Bank passes 60° 1.5 to 2.5 s after it passes 15°. The F 172N's idle entries reached the stop
  and stayed "normal" even with full rudder. This is a finding for review. The missing aileron differential may
  be part of it; that isn't tested.
- **Six power-on entries didn't stop rotating within 20 s of the recovery** (44b, 45a, 46a, 46b, 47a, 48b), idle with
  the rudder against the turn and the elevator at −0.2. Their α was 55 to 69° as the
  recovery began. All six went in from a rotation already under way, so this isn't a normal spin's recovery, but it's a finding too.

**What isn't done:** the set-up and the rule haven't been changed, and nothing has been flown again. A second script,
timed from 44a's plot, is proposed in m7-stall-spin-diagnosis.md, with a plan to diagnose the findings. The calibrated model's 20 flights
wait for that answer.

**How it's written up:** for each item, "agrees", "disagrees" or "can't tell", with the number. A
"disagrees" is a finding for review before M7 can finish, and nothing is tuned to answer it. It covers
the known oddities too: the left and right spins' difference, and the weak roll damping past the stall.
The user's own mouse-flown stalls and spins are the other half of gate 5, and this doesn't replace them.

## 8. What was known when this was written

- **No calibrated parameter exists,** and no gate has run on any value but the estimates.
- **The stall warning's margin was computed over A4's range,** for question 1. It reads only the
  wing's cl table, and uses the overlay's code at `a9cb79ec` in a throwaway test.
- Sections 1 to 7 were written and sent before I read the lead's runs 10 and 11 (R4 again, and the ground
  rows, both at the estimates). I've read their write-up since. It added the bullet on the 11 rolls in
  section 3 and changed nothing else.

## Questions for the review

1. **The stall warning's margin: should it follow A4?** The profile derives it from cl_max: the smallest
   multiple of 0.25° that puts the onset at the 1 g speed 60.5/53 of the stall's. A4 scales cl_max, but
   the overlay holds the margin at 6.25°.

   | A4 | The rule's margin | The onset's section lift over cl_max, held at 6.25° (the rule: at most 0.767) |
   | --- | --- | --- |
   | 0.85 | 8.00° | 0.871 |
   | 0.95 | 6.75° | 0.798 |
   | 1 | 6.25° | 0.767 |
   | 1.05 | 6.00° | 0.739 |
   | 1.10 | 5.50° | 0.713 |
   | 1.15 | 5.25° | 0.690 |

   - **It matters to the gates.** Held, at A4 1.10 the horn's lead over the stall grows by about
     2 kt, by the section alone. That would put S1's 9.1 kt past the handbook's 10. It also moves
     G2, G5's "warning held" and G6's "stays stopped".
   - **Proposed: recompute it by the same rule,** in the overlay. It's a derived value, not a tenth
     parameter. No training row reads the warning, so the fit doesn't change. At A4 = 1 it's today's
     margin to the bit, so F2 still holds. `gate_4_the_warning_margin_is_the_rules` then runs on the
     calibrated definition too.
   - The other choice is to hold it and report the rule's value. Either way it's decided before the air
     file is frozen.
   - **Coded by the lead at `30f38b28`,** as proposed, and in review with this note (m7-calibration-fit.md's
     last amendment).
2. **The gates in section 2 that don't rerun:** agreed, B3 and B6 in particular?
3. **The runs before the ground fit** (section 6), not after both fits as m7-calibration.md's order has
   it: agreed?
4. **The assessment on gate 7's own flights,** with the CG outside the utility limits and disclosed:
   agreed? **And should EASA's eight idle type C entries be flown too?** I now propose it:
   - on a copy of the calibrated aircraft at 905 kg, its CG at the wing's quarter chord, its rudder
     stopped at 18°, and the ailerons 5° against the rudder;
   - at idle, 1 kt/s, flaps 0, 10, 20 and 30 (the trainer has no 40), left and right, full rudder and stick
     aft for 7 s;
   - reported, never gated, and nothing is tuned to them. The comparison is whether each enters a spin.
   - **Answered: yes,** with the 12 power-on entries as well (the lead's addition; approved, bus `33b8b6c9`), on
     the certified rudder travel. Section 7 has the set-up, which replaces this list's.
5. **Items 3 to 5's bounds** in section 7: agreed?

**The 172S handbook's own pages, read 25 December** (172SPHAUS-05; m7-calibration-candidates.md has the copy).
Nothing above changes for them:
- **The utility limits** (pages 2-8 and 2-9) are EASA's: 2,200 lb, and 37.5 to 40.5 in at that weight. The normal
  category's are 41.0 to 47.3 in at 2,550 lb.
- **Item 4** (page 4-41): "At least 1000 feet of altitude loss should be allowed for a 1-turn spin and recovery, while
  a 6-turn spin and recovery may require somewhat more than twice that amount."
- **Item 5** (page 4-41): "Up to 2 turns ... prompt recoveries (within 1/4 turn)". So the quarter turn is for spins of
  up to two turns.
- **Item 6** (page 4-41): past two to three turns the spin "will tend to change into a spiral, particularly to the right".
- **Item 2** (page 4-40): the horn sounds 5 to 10 kt above the stall in all configurations.
- **The recovery** (pages 3-31 and 4-42): after full opposite rudder, the wheel goes "briskly forward far enough to
  break the stall", and both are held until the rotation stops. "Full down elevator may be required at aft center of
  gravity loadings". Our gate's pilot holds the stick at −0.2. m7-strip-profile-revision.md says what more stick does.

## Sources, with the pages and wording

Read on 21 December. The page numbers are the documents' own.

**[EASA type certificate data sheet IM.A.051](https://www.easa.europa.eu/es/downloads/7423/en),** Textron Model
172, issue 11, 17 November 2025, the 172S's section:
- Page 19, item 12, Utility Category: "Maximum Takeoff and Landing 997.903 kg (2,200 lbs.)". Its ramp mass on
  the same page, "1001.53 kg (2,107 lbs.)", doesn't agree with itself, so it isn't used.
- Page 20, item 13, Utility Category: "Aft Limits 1.0287 m (40.5 in.) aft of datum at 997.903 kg (2,200 lbs.)
  or less", and "Forward Limits Linear variation from 0.9525 m (37.5 in.) aft of datum at 997.903 kg (2,200
  lbs.) to 0.889 m (35.0 in.)".
- Page 20, item 13, Normal Category: aft "1.20142 m (47.3 in.) aft of datum at 1156.66 kg (2,550 lbs.) or
  less", forward "from 1.0414 m (41.0 in.) aft of datum at 1156.66 kg (2,550 lbs.)".
- Page 20, item 14, which gives the MAC: "1.49352 m (58.8 in.); Leading edge of MAC 13.3579 (25.9 in.) aft of
  datum". I used the inches; the metric leading edge is misprinted. The % MAC figures are my arithmetic from
  these: (40.5 − 25.9) / 58.8 = 24.8%.

**[EASA.2008/03, "Safety Aspects of Light Aircraft Spin Resistance Concept"](https://www.easa.europa.eu/sites/default/files/dfu/EASA_REP_RESEA_2008_3.pdf),**
final report:
- Page 69, table 5: "CG flown: approx. 1.03m", "T/W flown: approx. 905kg", utility CG range "0.89-1.03m".
- Page 73, section 8.6.3: "any height loss of more than 300 ft is linked to a detected 'tendency to spin',
  'spiral dive' and, in case of manoeuvre type H, to non-compliance with the interim requirement". It adds
  that the conclusions "must be drawn carefully and shall be seen as tendencies".
- Page 59, type C: "reduce speed until stick aft, 7s full rudder, ailerons deflected opposite 'attempting to
  maintain heading'".
- Annex 13.9, read from the page images: A page 137, B pages 138 to 140, C pages 141 and 142, D page 143, F
  page 145, G page 146, H pages 147 and 148.
- Annex 13.8, page 130: the time history of entry 44a.

- Page 141: the 20 entries' power, flaps, ailerons and recorded states. Page 130's title: "Power lever:45 %".

**[The F 172N's flight manual](https://cockpitseeker.com/wp-content/uploads/goodies/ac/C172/POH_C172N_fr.pdf),**
Reims/Cessna, in French, first edition August 1976, revision 4, from a third party's copy:
- Page 2.3: "Puissance et régime : 119 kW - 2700 t/mn (160 HP)".
- Page 4.26: "Il faut compter au moins 1000 ft (305 m) de perte d'altitude à la récupération après un tour de
  vrille et au moins le double pour 6 tours". That's the 172S's own allowance, item 4's.
- Page 4.26, figure 4-7, its spin entry: idle, ailerons neutral, a complete stall, then full rudder and full
  aft elevator. The airplane is approved for spins in the utility category, flaps up (page 4.25). So it can be
  spun from idle, although the trials' 8 entries didn't.

**[NTSB CEN17FA111](https://data.ntsb.gov/carol-repgen/api/Aviation/ReportMain/GenerateNewestReport/94777/pdf),** a
Cessna 172S. Page 9 of 10, its paraphrase of the handbook:
- "intentional spin maneuvers are approved when the airplane is operated within the specified limits of
  utility category."
- "at least 1,000 ft of altitude loss should be allowed for a one-turn spin and recovery, while a six-turn spin
  and recovery may require more than twice that amount."
- "Proper application of recovery controls will yield prompt recoveries within a quarter turn. During extended
  spins of two to three turns or more, the spin will tend to change into a nose-down spiral, particularly to
  the right."

**Already in the repo:** Figure 5-3's stall speeds and the horn's 5 to 10 kt (page 4-30), from
m7-strip-profile.md; 14 CFR 23.221, 2016 text, as quoted in m7-strip-step4b.md.
