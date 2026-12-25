# M7: the strips' profile revision, as it will be coded

The lead, 24 December 2026. **Status: frozen before any code. Part A is approved (bus `a0bad8c9`). Part B is asked for, and isn't approved.**

One revision of the trainer's strip profile, before the air file is frozen, so that slice 2's gates rerun once. The reasons and sources are in
m7-strip-profile-changes.md, m7-wing-twist.md and, for part B, m7-control-factors.md (Claude2's). This note says exactly what changes, which checks are restated, what
runs, and what I expect.

## Part A: the four approved changes

1. **The wing's drag past the stall.** From 20.5° to 26° the NACA 2412's force along the chord runs linearly from the table's own to −0.02. From 26° the drag is Viterna-Corrigan's, started there.
2. **The pull deep in the stall.** From 26° to 90° the force along the chord is linear between (26°, −0.02), (45°, −0.025), (60°, −0.05), (72.5°, −0.08) and (90°, −0.08). It returns linearly to the
   flat plate's own by 110°. The force square to the chord stands, as change 1 leaves it.
3. **The wing's twist.** 1.5° of incidence from the root to the panels' break at 2.75 m, then linear to −1.5° at the tip. It was 2.0° throughout.
4. **The stabilizer.** −3.5°, root to tip. It was −1.5°.

**In the table,** changes 1 and 2 alter `cl` and `cd` in the 2412's rows after 20.499168° and before 110°, and nothing else. The nodes stay where they are, and `cm` stands in every row. The new
numbers come from `docs/design/m7-strip-runs/88-revision-table.py`; gate 4 works them out again in Rust.

**One difference from what was flown.** The test copies that had the pull put the section on new nodes every half degree from 6.5° to 110°. That dropped the measured peak: `cl_max` was 1.546 at 16.0°
instead of 1.556 at 15.8°. So runs 74, 76, 78 and 79 flew a wing that stalls about 0.7% early. The profile keeps the measured nodes. The spins are therefore flown again on it, below.

**Provenance:**
- The 2412's entry gains the new range, its two sources (SERI/STR-217-2559 and NACA TN 3361) and the word Estimated for it.
- Three new entries: `strips.incidence.wing-root`, Estimated, "second hand"; `strips.incidence.wing-twist` and `strips.incidence.tail`, Published, from the 1969 to 1976 service manual, saying it isn't the 172S's.

## Part B: the controls' measured effect (asked for)

The elevator, rudder and ailerons use thin-airfoil theory unreduced. m7-control-factors.md finds the tail's own section measured with plain flaps, and asks for a second reader.

**I read both charts again before opening Claude2's reads.** I'd been told the three factors at full travel (0.72, 0.85, 0.81) and nothing else, so it's not fully blind. My reads are
`m7-control-factors-second-read.json`.

| The effect over theory's | 5° | 10° | 15° | 20° | 25° | At 16°10' |
| --- | --- | --- | --- | --- | --- | --- |
| Elevator (0.38c, tail at 9°), Claude2 | 0.873 | 0.890 | 0.901 | 0.876 | 0.720 | |
| The lead | 0.862 | 0.890 | 0.905 | 0.876 | 0.720 | |
| Rudder and ailerons (0.30c, tail at 0°), Claude2 | 0.868 | 0.886 | 0.857 | 0.813 | | 0.847 |
| The lead | 0.842 | 0.896 | 0.863 | 0.808 | | 0.850 |

**The numbers can't go in as Claude2 wrote them.** Check C8 wants every factor table to pass through 1 at 0°. With 0.86 at 5° next to it, the control would lose a quarter of its bite between 0 and 5° and
get it back past 5°, right where it trims.

**The proposal uses step 1's own method** (m7-strip-step1.md, "The large-deflection factor, normalized"):
- **The small-deflection effect, k:** the least-squares slope over 5° and 10°. It's 0.887 and 0.885 for the elevator, 0.882 and 0.885 for the others. **k = 0.885 for all three,** in `angle_per_command_rad`:
  k τ times the deflection, where it's τ times the deflection now.
- **The factor** is what's left, over k, rounded to 0.01 and never over 1:

| | 0 to 10° | 15° | 20° | Full travel | The effect at full travel |
| --- | --- | --- | --- | --- | --- |
| Elevator | 1 | 1 | 0.99 | 0.81 at 25° | 13.1° of tail angle, was 18.3° |
| Rudder | 1 | 0.97 | | 0.96 at 16°10' | 8.8°, was 10.4° |
| Ailerons | 1 | 0.97 | 0.92 at 20° | | 10.1°, was 12.4° |

- **Amended on 24 December, before part B's code or any run: the elevator has a fifth point, 0.89 at 22.5°.** Claude2 found
  the reason. The model draws the factor as a straight line between points and multiplies it by the deflection. From 0.99 at
  20° to 0.81 at 25°, the elevator's effect peaks at 23.75° and falls 0.28% by 25°, so a trim there could have two answers.
  The charts rise all the way. With 0.89 at 22.5° the effect itself is close to a straight line, and the largest fall left is
  0.003%. **That point is interpolated, not read.** The rudder's and the ailerons' effects rise all the way without one.
- **Step 1 left k out on purpose,** "kept on file for slice 4's control-power calibration, but not applied". Slice 4 has no such calibration: none of its nine parameters moves a control. So if it isn't applied here, it never is.
- **The flaps keep theirs.** Report 661's own k is 0.873, for a plain flap. The 172's flaps are slotted, which work better, and I have no source for how much. They're approved as they are.
- **The section's moment from a control** stays theory's times the factor, without k. Nobody has read those charts.
- **Both entries stay Estimated:** the chords are 0.38, 0.28 and 0.26 against the charts' 0.30 and 0.40, and the ailerons' wing is cambered.

**It was chosen on the tails' measurements.** I haven't flown these numbers. Claude2 flew two elevators from another report before finding these, and says so.

## What's restated in the gates

| Check | Now | After |
| --- | --- | --- |
| Gate 4, the joins | The 2412 is Viterna-Corrigan's from each α_s to ±90°, with `cl` 0 there | The same on the negative side, and at 20.5° itself. **New:** every row after 20.5° and before 110° equals part A's rule, worked out in the test, to 1e-12. At +90°, `cl` is 0.08 and `cd` 2.01, and the center of pressure is still at 0.50 |
| Gate 4, everything else in the table | Checked where measured | **New:** the 2412's other rows, and the whole 0009, are the old table's to the bit, by a digest taken from `74d149f7` |
| Gate 4, incidences | Not checked | **New:** the panels' six incidences are part A's |
| Gate 4, provenance | One entry per polar and control | The three new keys as well |
| Gate 4, the controls (part B) | `angle_per_command` is τ × the travel; the other controls' factors are 1 | k τ × the travel for the elevator, rudder and ailerons, the flaps' and trim's unchanged; the factors are part B's table |
| The profile's pin | `78781f37…` | A new one |
| Gate W item 1's pin | `51b8b93f…` | Computed on step 2's code, `07d11e08`, with the new profile copied in, as the last two times. That tree with today's profile must still give `51b8b93f…` |

- **No tolerance changes.** The fixtures (`fixture.rs`) aren't the profile, and stay.
- **A by-hand mutation of each new check** must be caught: one drag 0.001 off at 45°; one row of the 0009 changed; the twist on the inner panel; the stabilizer at −1.5°; k left out.

## What runs, once each, on the revision

Test-only, at the estimates, in release, each output committed before it's read.

1. **The standing gates** in the suite: 2 to 5, E (all but item 5), F1 to F3 of the flaps, H, V, W, U and S.
2. **By hand:** gate E item 5, B1 and B2, B4, the fade's F2, F3(a), F3(b) and F4, gate 6, and gate 7 revision 1.
3. **Reported, not gated:** the 40 air rows before and after; the 11 ground rolls before and after; run 01's 20 spin entries, with the time out of the stall as run 72 has it; and the second entry script once, if Antigravity
   allows it (Claude2's question).
4. **The fitting tool's gates** (F4 to F7, GF4 to GF7) run again after the review, before the real fits.

**A gate that fails is a finding for the review.** The profile's numbers don't move for it.

### Predictions, before the code

For parts A and B together, unless said.

1. **The standing gates pass,** with only the two pins moved. If another test fails, it's one that expects a particular trim or refusal from today's profile, not a gate's tolerance.
2. **Gate 4's sorting:** of its 93 cases, at most 3 change sides between attached and past the stall.
3. **Gate 6 passes.** The elevator in the slowest gated trims rises, to at most 0.75 of its travel, from about 0.5 now.
4. **E item 5, B1, B2, B4 and the fade's gates pass.** The wing's `cl` is steeper just past 26° than it was, so B1's worst residual could grow. It stays under its bound.
5. **Gate 7 revision 1 fails, on G5.** It already fails one flight with the certified rudder: P3 spins against it (run 03). With the weaker elevator I expect at least one of P1 to P4 not to spin at all, or to turn the wrong way. G1, G2, G3 and G6
   pass. G4, the wing drop, passes on W1 and W2, with less bank than the 17.9 and 19.3° of run 48.
6. **The 40 rows:** the largest move is 0.25 to 0.40 u, on a level speed. The three stalls move by 0.15 to 0.25 u, all faster. Part B alone moves no row by 0.05 u.
7. **The 11 rolls:** each take-off changes by under 3%.
8. **The 20 spin entries:** 0 to 1 never leave the stall, 0 to 2 don't stop, 3 to 6 of the eight at idle spin (7 with part A alone, on the resampled section), and 9 to 12 end as the F 172N's did.

| What the spins do | What follows |
| --- | --- |
| Prediction 8 holds | The revision stands on its sources, and the spins agree with it |
| 3 or more never leave the stall, or don't stop | The change that causes it is found by leaving each out, and reported. The sources still decide |
| Fewer idle entries spin than 3 | Better than I expect. Checked against the entries with power, which must not be lost for it |

**Added on 25 December for the second entry script,** which the rulings below let fly once here. Written before any run on the
revision. At the estimates it lost over 300 ft in all 20, where the F 172N did in 9.

9. **Before the rudder:** at most 1 entry departs.
10. **At idle:** 4 to 7 of the 8 lose over 300 ft. The weaker elevator helps, but the roll-off with full rudder has another cause.
11. **With power:** at least 9 of the 12 lose over 300 ft.
12. **The recoveries:** at most 2 don't stop in 20 s.
13. **44a still rolls where the airplane skids:** 2.5 s after the rudder starts, over 40° of bank and under 10° of sideslip.

## The rulings

Antigravity, 25 December (bus `197c35b9`), on the six questions of `00cc4e2d`:

1. **Part B goes in,** with the elevator's 0.89 at 22.5°.
2. **The flaps stay** at step 1's normalized factor, since the 172's are slotted.
3. **Gate 7's G5 stays frozen.** A failure is reported as a finding and moves no number. What replaces it, if anything, is decided from the handbook's own
   words on entering a spin, and not from our result.
4. **D4's "neither" stands,** with the roll rate as the rudder goes in reported beside it.
5. **The second entry script flies once more, on the revision,** predictions first. With part B in, it needs no run of its own with a sourced elevator.
6. **44a's skid is the next diagnosis,** static first, on the revision's model.

## As coded: part A

Part A is coded alone, so that a no to part B drops only part B. The pins moved the way the note says: `07d11e08` with today's
profile still gives `51b8b93f…`, and with part A it gives `c053377b…`.

**Every mutation is caught by its own new check, not only by the profile's pin:** 0.001 of drag, one row of the 0009 (its lift,
then its drag), one of the 2412's negative rows, the twist left out, the twist on the inner panel, the stabilizer at −1.5°
and the root at 2°. The table has no row at 45°, so the drag was changed at 44°.

**Prediction 1 was wrong.** I said only the two pins would move. In the first full run of the simulator's suite 421 tests passed
and 8 failed. No gate's rule or tolerance was among the reasons:

| Failed | Why | What's done |
| --- | --- | --- |
| GF3, F3, `the_replay_is_run_03_s`, `a_watched_entry_is_run_01_s` (now `…_run_125_s` and `…_run_13_s`) | Each holds the model to a recorded run, and the runs are the old profile's | They're moved to the revision's own runs when those exist. **Until then they fail on this branch** |
| `d7_s_entries_follow_the_plot` | Its entries fly 10% over run 03's stall speed, 54.0 kt, and one now stalls before its release | The same, with the revision's stall speed |
| `the_proposed_changes_are_the_note_s` | It built the proposed changes on top of the old profile | The copies are removed, 166 lines that were never reviewed. Runs 19 and 20 used them, and the spin runs of 23 December used patches on top. `0e8cf379` still has them |
| U3 | It needs a tail solve that cycles at rest. Those began at 5.5° of pitch, and with the stabilizer 2° lower they begin at 14.1° | The test's pitch is 15°, was 6° |
| S10's autopilot | The wings were 8° down at the disconnect, against the test's 5° for "wings level" | The test starts at 55 kt, was 80. Below |

### A finding: the heading hold swings the wings at low speed

**S10 failed because the autopilot itself rocks the airplane.** With the flaps up, a small roll disturbance and the autopilot
holding the heading and the altitude (`m7-strip-runs/89-heading-hold.txt`), the largest bank in each 5 s:

| Trimmed at, flaps up | Before the revision | With part A |
| --- | --- | --- |
| 75 kt | dies away | dies away |
| 70 kt | grows slowly, 0.34 to 0.47° in a minute | steady at 0.34° |
| 65 kt | grows to 2.1° and stays there | grows to 2.0° and stays there |
| 60 kt | grows past 15° in a minute | grows past 18° in a minute |

- **The revision didn't cause it,** and it isn't a gate's failure. With 30° of flap at 60 kt it dies away on both.
- **The autopilot was tuned on the current model.** Its roll gains don't change with speed, and the strips roll less crisply near
  the stall. The current model's roll dies away from 65 kt, in a rougher test: it wasn't trimmed, so it slowed down as it went.
- **Nobody flies the strips yet,** so no player meets it. It belongs with step 7, before the strips are switched on: the roll
  gains need a look at 60 to 75 kt with the flaps up.
- **The test** now starts at 55 kt with the flaps down and the autopilot on from the first tick. The wings stay within 1.8° to
  the stall with either part of the revision, and the autopilot goes off at a warning of 0.85, as before. Its assertions aren't changed.

**25 December: Claude2 found the cause** (m7-strip-heading-hold.md, `6f746968` on its branch), and corrects this section twice:
- The table's last column is part A alone. With part B in, 60 kt ends at 3.7° of bank after a minute and not past 18°, and 70 kt slowly dies away.
- I wrote that the autopilot held the heading alone. The probe holds the altitude too, which makes little difference.

**The cause is the heading loop:** it turns each degree the nose swings into 1.4° of bank, and that feeds the airplane's own
yaw-and-roll swing. The current model does the same below about 59 kt; the strips move that up to about 69. The proposal, half
the bank's gain and only with the strips, is step 7's. Its three questions come with this note's review.

**Part A already misses prediction 7:** the first take-off roll goes from 998 to 1,044 ft, 4.6% longer, where I said under 3%. All
11 are in the reported run.

## As coded: part B

**It's coded before its ruling, in a commit of its own,** so that a no takes nothing else with it. No long gate and no spin has
run on it. The step 2 pin with it is `0f0a8530…`, and that tree still gives part A's with part A.

**Every mutation is caught by its own new check:** k left out, k on the flaps too, the 22.5° point left out, 0.82 at 25°, and the
table given to one sign only. Gate 4 now also checks that no control's effect falls as it deflects, to 0.005%.

**One more test had to be restated, and my list above missed it.** Check C8's test took the rudder's table for (0, 1) and 1 at each
end, and damaged that. It now sets that table itself, checks it's accepted, and damages it the same nine ways. The refusals it
expects are unchanged.

## G6's two failures: a diagnosis, planned before it's flown

Gate 7 revision 1 ran once on the revision (`m7-strip-runs/125-revision-gate-7-r1.txt`). G6 fails twice, both at light fuel: P3 is
still spinning when the 20 s cap ends its recovery, at α 44° and 190°/s, and P4 takes 1.44 turns to stop, where the gate allows one. The gate stands as
failed. **This looks for the cause and changes nothing.** It's reported only, flown once.

**Two suspects:**
- **The gate's pilot.** It recovers with the stick held at −0.2, a fifth of the way forward, on every spin. That number was frozen in m7-strip-step4b.md with no
  source, when the model's elevator was up to 1.4 times stronger than the charts say.
- **One of the revision's own changes.**

**What's flown:** gate 7's P1 to P4, by its own script, in ten ways:

| | The stick in the recovery | The profile |
| --- | --- | --- |
| 1 to 4 | −0.2, −0.4, −0.6, −1.0 | the revision's |
| 5 to 9 | −0.2 | the revision's with one change left out: the 2412's rows, the twist and root incidence, the stabilizer, the elevator's effect, the rudder's |
| 10 | −0.2 | today's, before the revision |

The first must repeat run 125's four flights, and the last run 03's, or the diagnosis is void.

**Predicted:**
1. **More stick cures it.** At −0.4 P4 stops within a turn and P3 stops at all. At −0.6 or further all four pass G6's turn limit.
2. **The dive gets faster with more stick,** and at −1.0 at least one flight passes 163 kt.
3. **Leaving out the 2412's rows** also cures both: with less drag past the stall, the old wing left the stall by itself.
4. **Leaving out the elevator's effect** makes P3 stop. So does leaving out the stabilizer. The twist and the rudder change neither result.

| If | Then |
| --- | --- |
| More stick cures it | The failure is the pilot's fixed −0.2. What the pilot should do is to be decided from the handbook's spin recovery, which the user has been asked to photograph, and not from this run |
| It doesn't, at −1.0 | The model can't recover from a spin the real airplane is certified to recover from. That's the model's fault, and the review decides which change is suspect |

### The diagnosis, as flown

`m7-strip-runs/128-g6-diagnosis.txt`, with its code in `127-g6-diagnosis.patch`. **It's valid:** the first way repeats run 125's P1 to P4 and the last repeats run
03's. Turns to stop, "never" within 20 s; G6 allows 1.0:

| | P1 | P2 | P3 | P4 |
| --- | --- | --- | --- | --- |
| The revision, stick −0.2 | 0.59 | 0.46 | **never** | **1.44** |
| Stick −0.4 | **never** | **never** | **never** | **never** |
| Stick −0.6 | **2.38** | **2.25** | **never** | **2.81** |
| Stick −1.0 | **never** | **never** | **never** | **2.38** |
| Without the 2412's rows | 0.13 | 0.13 | 0.08 | 0.08 |
| Without the twist and root incidence | 0.77 | 0.60 | 0.13, after a spin against its rudder | **3.05** |
| Without the stabilizer | 0.65, then 234 kt | hardly spins | hardly spins | hardly spins |
| Without the elevator's effect | 0.50 | 0.49 | **1.19** | 0.83 |
| Without the rudder's effect | 0.58 | 0.47 | **never** | **1.30** |
| Before the revision | 0.21 | 0.21 | 0.09, after a spin against its rudder | 0.17 |

**Prediction 1 was wrong, and it was the one that mattered. The pilot isn't the cause.**
- **P3 stays in at any stick.** From −0.2 to full forward its α goes from 44.4 to 45.8°, and its turn from 190 to 195°/s. That's a steady spin which the elevator can't change.
- **More stick makes the other three worse.** They leave the stall at once, some with α below −10°, and then the recovery's own rudder turns them in the dive. That part is the script's.

**The handbook's recovery, read 25 December** (pages 3-31 and 4-42): full opposite rudder, then the wheel "briskly forward far enough to break
the stall", with full down elevator if the CG is aft. Flown that way (stick −1.0), P1 to P3 never stop. So the handbook doesn't excuse the model.

**So by the table above it's the model's fault.** 2 held in part: only −1.0 passes 163 kt for the stick's reason, but −0.4 does too, in the rudder's dives. 3 was right. 4 was
half right: without the elevator's effect P3 stops, in 1.19 turns, and the rudder changes nothing. Without the stabilizer the spins hardly start, so that says nothing about stopping one.

**What it points at, not yet shown:**
1. **The elevator past the tail's stall.** The model moves the section's angle by the elevator's effect. Past the stall the lift is nearly flat against angle, so there the elevator does almost nothing. Neither chart in part B
   goes that deep.
2. **The skid.** P3 spins with 30° of sideslip, and nothing on our body resists one but its drag, along the airflow. 44a's question, why the model rolls where the airplane skids, is about the same missing side force.

Leaving out the 2412's rows cures G6, and that's no reason to: they're from measurements, and nobody has flown the F 172N's entries on the rest of the revision without them.

## As run

On `f3dd8fdb`, the revision's code (`682fc8c1`) plus one reported test, each run once and committed before it was read. Runs 120 to 126 are in `m7-strip-runs`, 22 to 24 in
`m7-calibration-runs`, and 13 to 15 in `m7-calibration-gate-runs`.

| | Result |
| --- | --- |
| Gate E, item 5 (run 120) | **Passes.** 1,168,128 evaluations a formulation, 0 failures |
| B1 and B2 (121) | **Pass.** 634,629 evaluations, 0 failures, 0 second solutions, every check passed |
| B4 (122) and the fade's F2, F3(a), F3(b), F4 with their mutations (123) | **Pass** |
| Gate 6 (124) | **Passes,** all 50 gated trims |
| **Gate 7 revision 1 (125)** | **Fails, on G6 for P3 and P4.** G1 to G5 pass, and G5 for the first time on all four |

**Step 6's by-hand gates were missing from my list above,** and Claude2 found that one of them fails on the revision. I've since run all seven on `0d054bd1`, and T3 on the
lane's code (`dd1c41ac`) as well:

| | The lane | The revision |
| --- | --- | --- |
| T1 and T2, the taxi and the circuit; T5; T7; T8, both | Not rerun | **Pass** |
| **T3, the circuit resumed at 10 m** | Passes | **Fails** |

- **What T3 is for still holds.** The resumed flight is the whole one to the bit, its recording survives a round trip, and both its replays match. These come first in the test, and they pass.
- **What fails is one of the two flights T3 then makes with a wrong memory on purpose,** to show that a lost memory is noticed. With the memory at zero it ends elsewhere, as it should. With the memory
  at its targets it pauses 3,008 ticks after the resume, braking on the landing roll (about 37 kt, by the whole flight's route): `GroundSolveFailed`, substep 2, a residual of 1.105e-6 m/s where the limit is 1e-6.
- **It's the wheels' contact solver, not the strips' solve.** That flight differs from the one that passes only in the wake it was given 25 s before, so another landing could pause the same way.
- Claude2 also finds this solver pausing an airplane that's parked on its brakes, in 3 to 15 kt from near the beam, with the strips and without them (its runs 117 and 118). Whether the two have
  one cause isn't known.
- **Nothing is changed for it:** not the solver, its limit, or the test.

**Beside the F 172N's 20 entries** (runs 13 and 14):

| | Before | The revision |
| --- | --- | --- |
| End as the F 172N's did | 8 of 20 | **13 of 20** |
| At idle | 0 of 8 | **5 of 8** |
| At 75%, at 100% | 5 of 8, 3 of 4 | 5 of 8, 3 of 4 |
| Don't stop within 20 s | 6 | **0** |

- One entry, 46a, takes 14.3 s to leave the stall. It's the nearest of the 20 to P3's case.
- Run 14 counts 43a as never leaving it. Its recovery took 1.0 s in all, with 13 ft lost, so there was no full second to count.

**The second entry script** (run 15): all 20 recover, where 44a didn't. **All eight idle entries still lose over 300 ft,** 665 to 1,611, where the F 172N lost 150 to 250. So finding A
isn't cured: with full rudder and full aft stick at idle, the model still rolls off where the airplane didn't. 44a is at 55° of bank and 5° of sideslip 2.5 s after its rudder starts; the airplane was at 12
and 27.

**The rows and the rolls:** the three stalls are 0.5 to 0.6 kt faster, the level speeds 0.2 to 0.3 kt slower and the climbs 2 to 4 fpm lower. The take-off rolls are 4.8 to 5.2% longer and the landing rolls
2.3 to 3.0%, so all 11 are now 4 to 9% over the handbook's. The ground fit has to take that up.

### The predictions, scored

| | Predicted | Found | |
| --- | --- | --- | --- |
| 1 | The standing gates pass, only the pins move | They pass, but eight tests failed (above) | **Wrong** |
| 2 | Gate 4: at most 3 of its 93 cases change sides | All 6 that were past the stall under B are now attached | **Wrong** |
| 3 | Gate 6 passes; the slowest trims need more elevator, up to 0.75 | It passes. They need less, 0.05 for 0.10 at 65 kt, since the stabilizer took over. The most is 0.45, forward | Half |
| 4 | E, B1, B2, B4 and the fade pass | They do | Right |
| 5 | Gate 7 fails on G5; G6 passes; the wing drops are under 17.9 and 19.3° | G5 passes, G6 fails, and the drops are 21.6 and 23.7° | **Wrong** |
| 6 | The largest row moves 0.25 to 0.40 u, a level speed; the stalls 0.15 to 0.25 u, faster | 0.33 u, a level speed; 0.17 to 0.21 u, faster. Part B alone wasn't run | Right |
| 7 | Each take-off changes by under 3% | 4.8 to 5.2% | **Wrong** |
| 8 | 0 or 1 never leave the stall, 0 to 2 don't stop, 3 to 6 idle entries spin, 9 to 12 end as the F 172N's | 1 (43a, see above), 0, 3, 13 | Right, but for one match more |
| 9 | Second script: at most 1 departs before its rudder | 2, 45a and 47a | **Wrong** |
| 10 | 4 to 7 of 8 idle entries lose over 300 ft | 8 | **Wrong** |
| 11 | At least 9 of 12 with power do | 12 | Right |
| 12 | At most 2 don't stop | 0 | Right |
| 13 | 44a still rolls where the airplane skids | It does | Right |

## What the review is asked

1. **Does the revision land, with G6's failure recorded as a finding?** I recommend yes. Its numbers come from their sources and not from any flight, every other gate of the strips' passes but for
   T3's last flight (above), and the F 172N's 20 entries agree better. It stays test-only. **T3 would stay failing, as it is,** until the contact solver has been diagnosed.
2. **The strips aren't switched on for players until G6 passes.** I recommend making that a condition of step 7's last part. Before the revision the gate failed as well, on P3 alone. I'd add the contact
   solver's pauses to that condition.
3. **The next diagnosis is 44a's, already ruled.** I'd add P3's steady spin to its fixed states, with the tail's elevator past its stall and the body's missing side force as the two suspects. Is that right?
4. **The air fit needn't wait for that.** Its 40 rows are flown straight and unstalled, but for the three stalls, where the tail isn't stalled and there's no sideslip. A side force on the body or an elevator past the tail's stall
   should change none of them, and running the rows before and after would show it. Agreed?
