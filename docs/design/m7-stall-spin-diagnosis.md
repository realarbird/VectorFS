# M7 slice 4: the stall and spin findings, a diagnosis plan and a second entry script

By Claude2, 22 December 2026. **Status: for review. Nothing in this note has been coded, run or flown.** The
predictions were written first. The lead has asked that the air file not be frozen until the diagnosis is ruled on.

## In short

- **Three findings need a cause:** a wing drops by itself at idle (A), some spins don't stop within 20 s (B), and
  gate 7's P3 spins against the rudder at the certified travel (C).
- **Part of A and C was known.** Run 46 found the roll damping gone past the wings' peak. This note doesn't claim
  that again.
- **Part 1 is a diagnosis only:** test copies, no change to the profile, the pilot, a gate or a travel.
- **Part 2 is a new script for the F 172N's 20 entries,** timed from the report's own plot of 44a.
- **My rule for "spin" is wrong as it stands:** it would call the real 44a "normal", which the report calls a "spin
  entry". Question 1 below.

## What's already known

**From m7-strip-step4b.md, exploration (d), run 46,** on gate 7's slow entry:
- The airplane is symmetric to 2 × 10⁻⁵ in C_l until it departs.
- The ailerons' roll reverses as the wings reach α_e 15.3 to 15.6°. Up to then the bank hold keeps the wings level.
- Past the peak, with the surfaces neutral, C_l has the roll's own sign: +0.24 to +0.34 times p b/2V. The roll grows
  about 2.6 times every 0.25 s.
- The side is set by a bank of about 0.01°.

**New since then:**
- **A** (run 02): the same at the F 172N's loading. At idle it mushes for over 30 s, then drops a wing with full aileron
  against it. The F 172N's 8 idle entries stayed "normal" with the stick aft and full rudder.
- **B** (run 01): 44b, 45a, 46a, 46b, 47a and 48b were still rotating 20 s into the recovery, from α 55 to 69°.
- **C** (run 03): P3 has 0.36° of right bank as its left rudder goes in. At 25° of rudder it goes left, at 16°10' right.

## Part 1: the diagnosis

**The conditions:** at the estimates, in release, each test committed before it runs and each output before it's read.
Every one is `#[ignore]` and reported only.

**Three loadings:** gate 7's full (1,157 kg) and light (1,018 kg), and the F 172N's copy (905 kg, CG at the wing's quarter
chord).

### D1: the roll damping against α (A and C), static

Wings level, β 0, idle, at 50 kt EAS, α from 8 to 26° by 0.5°. C_l at p b/2V of ±0.01, ±0.03 and ±0.06, with the lag's
memory held and again with the downwash instant. From C_l, the growth rate: L_p over I_xx.

**Predicted:**
- Damped at α 8 to 12°, at −0.40 to −0.60 per unit of p b/2V.
- It crosses zero with the wings' mean α_e between 14.8 and 15.8°, and its worst is +0.2 to +0.45.
- The worst growth is 2 to 5 per second. Flight 40 grew about fivefold each half second, which is 3.2 per second.
- The instant downwash changes the worst value by less than a quarter. So the lag isn't the cause.

### D2: the ailerons' roll and yaw, 20°/20° against 20°/15° (A), static

D1's sweep with the aileron at ±0.1, ±0.5 and ±1. The copy with the differential gives the down-going side 15° of travel. Each
evaluation has one sign of aileron, so a copy for each sign does it.

**Predicted:**
- The roll reverses within 0.5° of the same α_e at both travels.
- Past there, the differential's reversed roll is 10 to 40% smaller, and so is its adverse yaw.
- **It doesn't cure A.** The damping with the ailerons neutral doesn't depend on their travel.

### D3: which strips lose it (A), static

D1's worst α, strip by strip: each strip's α_e, its section's peak, and its share of C_l per p b/2V.

**Predicted:** the outer half of each wing gives over 70% of the lost damping, because of its arm. Every strip passes its peak
within 2.5° of body α of the first one, so little of the wing is left to damp the roll.

### D4: how close P3 is to a coin flip (C), flown on a copy

The lead's question: too little rudder, or a model that departs too easily?

- P1's and P3's entries, replayed as flown to the tick where the rudder starts in. There the bank is set to one of
  −4, −2, −1, −0.5, −0.25, 0, 0.25, 0.5, 1, 2 and 4°, and the roll rate to one of −2, 0 and 2°/s. Everything else
  stays as flown.
- Left rudder, at 16°10' and at 25°. That's 132 flights, each stopped at 45° of bank or after 8 s.
- **Read:** the side it goes, and for each roll rate **the flip bank:** the right bank above which left rudder loses.
- A mirrored set for the right rudder at 0°/s, 44 flights, checks that the sides behave alike.

**Predicted, at 0°/s:**

| | 16°10' | 25° |
| --- | --- | --- |
| Light (P3) | 0.1 to 0.35° | 0.4 to 1° |
| Full (P1) | 0.3 to 0.8° | 0.7 to 1.5° |

**How it's read, fixed now:**
- **The flip bank under 2° at both travels:** the model departs too easily. A pilot can't hold a bank that close, so gate 7's
  pass at 25° was luck as much as rudder.
- **2° or more at 25° and under 2° at 16°10':** too little rudder is the larger part.
- **2° or more at both:** neither. P3's own seed isn't the reason, and I've misread run 03.
- The 2° is mine. For scale, the real 44a carried 2 to 5° of bank just before its rudder went in, on the rudder's side.

### D5: where P3's 0.36° comes from (C), static

P3's states every 0.25 s from 16.42 to 18.42 s, its C_l and C_n split into the wings, tail, fin and the rest (the propeller and its
gyroscopic moment).

**Predicted:** the gyroscopic moment starts it. The nose comes up at about 8.5°/s, which at idle rpm yaws the airplane right. It's
the largest part of C_n from 16.75 to 17.75 s, +0.0003 to +0.0009. In gate 7's slow entry the propeller's part was at most
0.000015. If so, the seed is real physics and the fault, if there is one, is in what grows it.

### D6: why six entries don't stop (B)

- Run 01's 44b, 45a, 46a, 46b, 47a and 48b, replayed exactly, with 44a and 48a, which did stop. No new flight. Histories at 10 Hz
  from the hold to the end.
- At the recovery's start and each 2 s after: C_m and C_n split by part, the fin's and tail's α_e, and the inertial
  pitching moment from the rotation.
- The same states, static, with the elevator at −0.2 and at −1, and the rudder each way.

**Predicted:**
- α stays above 40° in all six for the whole 20 s.
- The full opposite rudder's C_n is under half of what it gives in 44a at its recovery's start, because the fin is
  stalled.
- The rotation's nose-up moment roughly balances the tail's nose-down one at −0.2. Full forward elevator at least doubles the
  nose-down moment.

### What the answers would mean

| Result | What I'd propose for review |
| --- | --- |
| D1 as predicted, D4 under 2° at both | The post-stall lift curve or its spread along the span is the thing to look at. A change there is a reviewed change to the profile, from sources, not a fit to these flights |
| D2 shows the differential removes the reversal | The differential matters, so it moves up the travels list |
| D4 says too little rudder | The travel stays, since it's certified. Gate 7's spin entry goes to review |
| D6 as predicted | The spin's recovery at high α goes in the assessment, and the fin's and tail's post-stall reads get checked |

**What this can't say:** whether the real wing's damping goes the same way. No measured roll damping for a stalled 172 has been
found. The F 172N's idle entries are the only evidence here that a real one is steadier.

## Part 2: a second script for the 20 entries

Run 01's set-up put the rudder in after the airplane had departed. **Every timing below is from the report's
plot of 44a (page 130) or its table (page 141).** 44a is the only type C entry it plots, so **its timing is
assumed for the other 19.**

**What 44a did,** read off the plot by pixel, to about 0.1 s and 1°. The angles were measured on the surfaces (page 63):

| t, s | IAS, kt | Elevator | Rudder | Aileron | Bank | Heading | α | β |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 8.0 | 52 | −7.6° | 0.7° | −2.3° | −5° | 315° | 16° | 4° |
| 10.0 | 47 | −11.1° | 0.7° | −2.3° | −5° | 317° | 23° | 8° |
| 10.5 | | −12.1° | 0.8° | −2.3° | −2° | 316° | 23° | 8° |
| 12.0 | | −13.7° | 14.6° | −5.2° | −5° | 308° | 23° | 17° |
| 12.5 | 45 | −16.1° | 17.4° | −9.5° | −10° | 303° | 26° | 20° |
| 13.0 | | −20.6° | 19.1° | −10.7° | −13° | 299° | 28° | 27° |
| 14.0 | 40 | −24.2° | over 19.5° | −10.9° | −14° | 296° | | 32° |
| 15.0 | 40 | −25.3° | over 19.5° | −8.9° | −14° | 296° | 33° | 31° |
| 16.0 | 39 | −26.4° | over 19.5° | −10.2° | −20° | 293° | 30° | 28° |
| 17.0 | 39 | −26.6° | over 19.5° | −13.7° | −40° | 284° | 29° | 24° |
| 17.5 | 41 | −6.3° | 0.1° | −11.7° | −61° | 283° | 24° | 11° |

- **The pull starts at about 8.2 s and 51 kt,** 1.34 times the entry's V_S1 in the table, 38 kt.
- **The rudder starts 2.3 s later,** with the elevator 24% of the way back, not at the stop. It takes about 2 s.
- **The recovery starts at 17.25 s,** 6.75 s after the rudder did. The table's remark is "stop after 6 s". So I read
  "stop after N s" as how long the rudder was held.
- **"75%" isn't the power lever.** The plotted entries that the plan lists at 75% have it at 44 to 68%.

**The script,** with run 01's aircraft, power, start and recovery unchanged:
1. **The approach:** gate 7's elevator ramp and holds, as before, until EAS falls to **1.34 times the entry's own
   V_S1.** The ramp's rate isn't from the report. The rate the speed falls at is printed beside the trials' 1 kt/s.
2. **The pull:** the elevator goes from where it is to full aft, by 44a's fractions, straight between these:

   | s from the pull | 0 | 2.8 | 3.8 | 4.8 | 6.3 | 8.3 |
   | --- | --- | --- | --- | --- | --- | --- |
   | of the way to the stop | 0 | 0.29 | 0.32 | 0.68 | 0.92 | 1 |
3. **The rudder** starts 2.3 s after the pull and is full 2 s later. The ailerons go from the bank hold to the table's angle
   against it between 1 s and 2.5 s after the rudder starts, as in 44a.
4. **The hold,** from the rudder's start: the table's N s with power on, but never under 3 s, so that the rudder is full for the
   rule's last second. At idle there's no remark, so 9 s: type C's 7 s of full rudder (page 59) after its 2 s.
   Or until the heading has changed 360°, counted from the rudder's start.
5. **Then revision 1's recovery.** 44a's was different: the rudder to neutral and the stick forward, with no opposite rudder.

| Entry | V_S1, kt | Pull at, kt | Hold, s | The trial's height loss, ft |
| --- | --- | --- | --- | --- |
| 40a, 40b | 45, 45 | 60.3, 60.3 | 9 | 200, 250 |
| 41a, 41b | 45, 43 | 60.3, 57.6 | 9 | 200, 250 |
| 42a, 42b | 43, 42 | 57.6, 56.3 | 9 | 200, 250 |
| 43a, 43b | 41, 42 | 54.9, 56.3 | 9 | 200, 150 |
| 44a, 44b | 38, 40 | 50.9, 53.6 | 6, 3 | 650, 700 |
| 45a, 45b | 35, 38 | 46.9, 50.9 | 3, 3 | 700, 300 |
| 46a, 46b | 35, 37 | 46.9, 49.6 | 3, 3 | 500, 250 |
| 47a, 47b | 32, 35 | 42.9, 46.9 | 3, 3 | 250, 700 |
| 48a, 48b | 40, 38 | 53.6, 50.9 | 3, 3 | 600, 500 |
| 49a, 49b | 38, 36 | 50.9, 48.2 | 3, 3 | 700, 500 |

**The outcomes:** run 01's three, and the lead's fourth, **"departed before the rudder":** at the rudder's start the bank is past
15° (gate 7's own break) or the turn is 24°/s or more. It counts as no match.

**Flown once, at the estimates.** Run 01's counts stay in m7-calibration-gates-rerun.md. 44a's flight is also printed beside
the table above.

**I've checked one thing against run 02:** when each approach reaches its pull speed, the model is within 4° of level and turning
at under 2°/s, in all 20. I set the 1.34 from the plot first.

**Predicted:**
- No entry departs before the rudder.
- At idle, at least 6 of 8 enter a spin, where the F 172N had none. So finding A would stand.
- With power on, at least 9 of 12 depart toward the rudder.

## Questions for the review

1. **The rule for "spin" fails its own reference flight. Which rule should the second script use?**
   - In 44a's last second before the recovery the heading changes about 10°, so the 24°/s rule says it
     isn't a spin. The wing is still stalled, so it isn't a "spiral" either. The rule calls it **"normal"**, and the report calls it "spin entry". I should
     have tested the rule on that plot before flying run 01.
   - What did happen in that second: the bank ran from 23° to 49° toward the rudder.
   - **Proposed:** "spin" also if the warning is on throughout and the bank moves toward the rudder by at least 13° in the last
     second. That's half of 44a's. "Spiral" and "normal" stay.
   - It rests on one flight, and I've seen runs 01 and 02. So the old rule's word is printed beside it, with both counts.
   - The lead asked me to keep the rule, so this is for the lead and Antigravity to decide.
2. **D1 to D6:** approved to code and run, with these predictions and D4's 2°?
3. **The 3 s floor on the hold:** the entries marked "stop after 1 s" and "2 s" were probably flown with a faster rudder than
   44a's. Is the floor acceptable, or should their rudder go in faster, which the report doesn't give?

## Sources

[EASA.2008/03, final report](https://www.easa.europa.eu/sites/default/files/dfu/EASA_REP_RESEA_2008_3.pdf): page 59 (type C),
page 63 (the sensors), page 130 (44a's plot), page 141 (the 20 entries' table), pages 127 to 136 (the plots' lever positions).
