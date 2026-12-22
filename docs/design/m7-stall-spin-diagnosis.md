# M7 slice 4: the stall and spin findings, a diagnosis plan and a second entry script

By Claude2, 22 December 2026. **Status: for review. None of D1 to D7 has been run, and part 2 hasn't been flown.**
Part 1's predictions haven't changed since it went to review at `238cc097`. Changed in part 1 since then:
- D4's fourth line, and which loading and roll rate decide it.
- The choices the code had to make, listed under part 1's loadings.
- 44a's bank before its rudder, corrected from "2 to 5°" to "1 to 4°".
- The two real wing drops, flights 5 and 13b, D1 at their conditions, and D7, which flies them, with their own
  predictions, at the lead's request.

Part 2 was revised after the lead's reading. The lead has asked that the air file not be frozen until the diagnosis is
ruled on.

## In short

- **Three findings need a cause:** a wing drops by itself at idle (A), some spins don't stop within 20 s (B), and
  gate 7's P3 spins against the rudder at the certified travel (C).
- **Part of A and C was known.** Run 46 found the roll damping gone past the wings' peak. This note doesn't claim
  that again.
- **Part 1 is a diagnosis only:** test copies, no change to the profile, the pilot, a gate or a travel.
- **Part 2 is a new script for the F 172N's 20 entries,** timed from the report's own plot of 44a.
- **Neither of my two rules for "spin" separates the report's own spins from its normal flights,** so part 2 reports
  three measures side by side and no headline count.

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

**The real airplane drops a wing too,** with power on. The lead pointed this out from two of the report's plots, neither
with any rudder held. I read both from the vector curves. "Roll rate" is the bank's change over the quarter second before:

| Flight 5, wings level, t, s | 8.50 | 8.75 | 9.00 | 9.25 | 9.50 | 9.75 | 10.00 | 10.75 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Bank | −11° | −13° | −15° | −20° | −28° | −37° | −47° | −62° |
| Roll rate, °/s | 0 | −6 | −9 | −21 | −33 | −32 | −40 | |

| Flight 13b, a 45° turn, t, s | 36.50 | 36.75 | 37.00 | 37.25 | 37.50 | 37.75 | 38.00 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Bank | 46° | 45° | 44° | 40° | 33° | 24° | 11° |
| Roll rate, °/s | 0 | −4 | −8 | −16 | −28 | −34 | −50 |

- **How fast the roll grew:** the rate λ of the best fit of bank = b0 + A e^(λt) to the curve every 0.05 s. The ranges are
  5 to 95% with the plot's own steps, 1.5° in flight 5 and 1° in 13b, added as noise:

  | | Fitted over | Bank moves | λ, per second | Range |
  | --- | --- | --- | --- | --- |
  | Flight 5 | 8.0 to 9.5 s | 18.6° | 2.4 | 2.1 to 2.7 |
  | | 8.0 to 9.25 s | 10.3° | 2.6 | 1.8 to 3.4 |
  | Flight 13b | 36.0 to 37.75 s | 22.5° | 2.2 | 2.1 to 2.4 |
  | | 36.0 to 37.5 s | 14.0° | 2.9 | 2.7 to 3.3 |

- **It slows as the roll gets bigger,** so a shorter window gives more. A comparison has to use the same span of bank and
  time. Other starts, from 7.0 to 8.5 s and 35.5 to 36.5 s, give 2.3 and 2.0 to 2.3 over the whole curves. Flight 5 from 8.5 to
  9.25 s gives 2.0 to 4.3, which pins nothing down.
- **The lead's own fits agree:** 2.39 and 2.66 for flight 5, and 2.21 and 3.01 for 13b, against my 2.36, 2.60, 2.24 and 2.94.
  (The lead's first fits for 13b were lower, because the reader had dropped some of the plot's curved segments.)
- **The model's was faster:** 2.6 times each quarter second in run 46, 3.8 per second. That was at idle, at gate 7's
  loading, from a far smaller roll rate, and with the bank hold's aileron at work, so it isn't a like-for-like comparison.
- **Both had help, so free growth was slower than these.** In flight 5 the stick was still coming back. In 13b about 6° of
  left aileron was in, and it rolled left. Both had 9 to 12° of sideslip from the right by the vane, which also rolls
  an airplane left.
- **The report's tables don't show it.** Flight 5 is marked "n" for roll past 30°, but its plot reaches 62°. So "normal"
  for the 8 idle entries doesn't prove that they held their wings up. What they do show is 150 to 250 ft lost.
- **No idle stall is plotted.** 69a is the only plot at idle, and type E is flown at 1.1 V_S1, above the stall.
- **The vane's α isn't the wing's.** With the wings level it reads 8 to 16° more than the pitch less the climb angle in
  the same plots. The report gives the sensor's error as 1° (page 68), and I found no correction for the airflow around
  the wing. So no α from these flights is used to set a run.

**So A's question is narrower than I had it.** Not "does the model drop a wing", since the real one does with power. It's:
1. Does the model do it at idle, where the real one lost only 150 to 250 ft?
2. Does its roll grow too fast?

## Part 1: the diagnosis

**The conditions:** at the estimates, in release, each test committed before it runs and each output before it's read.
Every one is `#[ignore]` and reported only.

**Three loadings:** gate 7's full (1,157 kg) and light (1,018 kg), and the F 172N's copy (905 kg, CG at the wing's
quarter chord).

**Coded, not run:** D1 to D7, in `crates/vfs-sim/src/strips/spin_diagnosis.rs`. Its ordinary tests check the wiring only: the replay
of P1 to P4 against run 03's history, one of D6's flights against run 01's text, the copies' travels, and the static reads
at α 4°, below the sweeps. **What part 1 left open, fixed in the code before the first run:**
- **D1 to D3:** the elevator, aileron and rudder at 0, the propeller windmilling, and the held memory the settled one at
  that α with no roll. D1's worst α is the one at ±0.01 with the memory held. D3's lost damping is each strip's change
  from α 8°.
- **D4:** the airplane and its velocity are banked together, so α, β, the airspeed, q and r stay as flown and the path
  tilts. Both travels start from the same state, flown at 16°10'. A flight that never passes 45° isn't a loss.

### D1: the roll damping against α (A and C), static

Wings level, β 0, idle, at 50 kt EAS, α from 8 to 26° by 0.5°. C_l at p b/2V of ±0.01, ±0.03 and ±0.06, with the lag's
memory held and again with the downwash instant. From C_l, the growth rate: L_p over I_xx.

**Predicted:**
- Damped at α 8 to 12°, at −0.40 to −0.60 per unit of p b/2V.
- It crosses zero with the wings' mean α_e between 14.8 and 15.8°, and its worst is +0.2 to +0.45.
- The worst growth is 2 to 5 per second. Flight 40 grew about fivefold each half second, which is 3.2 per second.
- The instant downwash changes the worst value by less than a quarter. So the lag isn't the cause.

**D1 again at the two real drops' conditions,** on the F 172N's copy, over the same α, since the flights' own isn't known:

| | Flight 5, at 8.75 s | Flight 13b, at 36.5 s |
| --- | --- | --- |
| Speed, IAS taken as EAS | 45 kt | 51 kt |
| Height | 4,900 ft | 5,100 ft |
| Power lever, taken as the throttle | 47% | 60% |
| Sideslip from the right | 9° | 12° |
| Aileron | 0 | 6° left |
| Turn | none | 15°/s to the right, at 46° of bank and 26° of pitch |

Each is swept as flown, then at idle, then with no sideslip, aileron or turn.

**Predicted, for the worst growth as flown, at p b/2V of ±0.03 with the memory held:**
- **Flight 5: 1.7 to 4.2 per second. 13b: 1.9 to 4.7.** They're D1's 2 to 5, scaled by density and speed.
- Power changes it by less than 15%, and the sideslip, aileron and turn together by less than 25%.

**How it's read, fixed now:**
- **Over 3.2 per second in either: the model's roll may grow too fast,** and D7 settles it. This is the model's worst at an α
  held still. The real flights' is an average while α moved through the stall, so a right model would be above it here.
  3.2 is above every whole-curve fit. It isn't above the top of the shorter windows' ranges, 3.3 and 3.4.
- **Under that in both:** no sign of it from D1. It isn't shown to be right either.
- The speed is a weak point: the real airspeed error near the stall isn't in the report, and the growth goes as the speed.

### D2: the ailerons' roll and yaw, 20°/20° against 20°/15° (A), static

D1's sweep with the aileron at ±0.1, ±0.5 and ±1. The copy with the differential gives the down-going side 15° of
travel. Each evaluation has one sign of aileron, so a copy for each sign does it.

**Predicted:**
- The roll reverses within 0.5° of the same α_e at both travels.
- Past there, the differential's reversed roll is 10 to 40% smaller, and so is its adverse yaw.
- **It doesn't cure A.** The damping with the ailerons neutral doesn't depend on their travel.

### D3: which strips lose it (A), static

D1's worst α, strip by strip: each strip's α_e, its section's peak, and its share of C_l per p b/2V.

**Predicted:** the outer half of each wing gives over 70% of the lost damping, because of its arm. Every strip passes
its peak within 2.5° of body α of the first one, so little of the wing is left to damp the roll.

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

**How it's read, fixed now.** Finding C is P3's, so the light loading at 0°/s decides. The full loading, the other roll
rates and the right rudder are reported beside it. The flip bank is under 2° if left rudder loses at 2° or at any smaller
bank.
- **The flip bank under 2° at both travels:** the model departs too easily. A pilot can't hold a bank that close, so
  gate 7's pass at 25° was luck as much as rudder.
- **2° or more at 25° and under 2° at 16°10':** too little rudder is the larger part.
- **2° or more at 16°10' and under 2° at 25°:** the harness is at fault, since more rudder can't hold less bank.
  Nothing is read from D4 until that's found.
- **2° or more at both:** neither. P3's own seed isn't the reason, and I've misread run 03.
- The 2° is mine. For scale, the real 44a carried 1 to 4° of bank just before its rudder went in, on the rudder's side.

### D5: where P3's 0.36° comes from (C), static

P3's states every 0.25 s from 16.42 to 18.42 s, its C_l and C_n split into the wings, tail, fin and the rest (the
propeller and its gyroscopic moment).

**Predicted:** the gyroscopic moment starts it. The nose comes up at about 8.5°/s, which at idle rpm yaws the airplane
right. It's the largest part of C_n from 16.75 to 17.75 s, +0.0003 to +0.0009. In gate 7's slow entry the propeller's
part was at most 0.000015. If so, the seed is real physics and the fault, if there is one, is in what grows it.

### D6: why six entries don't stop (B)

- Run 01's 44b, 45a, 46a, 46b, 47a and 48b, replayed exactly, with 44a and 48a, which did stop. No new flight.
  Histories at 10 Hz from the hold to the end.
- At the recovery's start and each 2 s after: C_m and C_n split by part, the fin's and tail's α_e, and the inertial
  pitching moment from the rotation.
- The same states, static, with the elevator at −0.2 and at −1, and the rudder each way.

**Predicted:**
- α stays above 40° in all six for the whole 20 s.
- The full opposite rudder's C_n is under half of what it gives in 44a at its recovery's start, because the fin is
  stalled.
- The rotation's nose-up moment roughly balances the tail's nose-down one at −0.2. Full forward elevator at least
  doubles the nose-down moment.

### D7: the two real drops, flown (A)

The F 172N's copy through flight 5's and 13b's own entries, with the growth fitted as the real ones' was. Coded, not run.

**Up to the release** (8.0 s and 36.0 s, where the real fits start), holds keep the model near the plot, from a trim at
the plotted power after 8 s of settling:
- **The speed, as a fraction of the stall speed.** The plot's IAS over the real drop's 42 and 50 kt, times the model's own
  static stall speed. That's the least speed whose greatest lift carries 0.95 and 1.3 times the weight, as plotted, at the
  plotted power. Without this, the model would reach its stall at another point of the entry, and the real airspeed
  error isn't known.
- The bank and the sideslip, as plotted.

**From the release** the holds let go. The elevator and aileron move from where the holds had them by as many degrees as
the plotted surfaces move. The rudder stays, since the plotted one does. If the wing hasn't dropped when the real stick goes
forward, the inputs stay as they are for 3 s more.

**Assumed, since the plots don't give it:**
- The power lever is the throttle, and the vane's sideslip is right. No α is used.
- The surfaces' changes count, not their positions, since the two airplanes trim differently.
- The air is still.

**The fit:** over the same two spans as the real curve: the first 1.5 s in which the bank goes 18.6° to the left, and the
first 1.25 s in which it goes 10.3°. For 13b, 22.5° in 1.75 s and 14.0° in 1.5 s.

**Each entry is flown five times:** as plotted, with the release 0.5 s sooner and later, and 3% slower and faster.

**How it's read, fixed now:**
- **Too fast, for one flight:** λ over the top of the real range in both spans: 2.7 and 3.4 for flight 5, 2.4 and 3.3 for 13b.
- **Not too fast:** over it in neither, or no wing dropped by the end of the 3 s.
- **Left out:** more than 3 kt, 5° of bank or 5° of sideslip from the plot at the release, or it drops the right wing. The real
  ones had their sideslip's and aileron's help to the left, so a right drop isn't the same thing.
- **An entry has an answer** only if at least three of its five flights compare and all of those agree. Otherwise it's
  left out, and I say so.
- **The model's roll grows too fast** if that's the answer in every entry that has one. If the two entries disagree, or
  neither has an answer, the question stays open.

**Predicted:**
- Flight 5: 2.2 to 3.8 per second over the longer span, and no single answer.
- 13b: 2.0 to 3.6 over the longer span, and too fast.
- At least one entry's flights are partly left out, since these inputs were for another airplane.

**What was flown to build it:** the holds' gains were set on the same entries at 1.1 times a stall speed scaled from run
03's S1. The first tuning flights stopped only when the warning came on, so flight 5's ran up to 1.4 s past its release.
The check that's kept stops at the release or the warning, whichever is first. No drop has been flown.

### What the answers would mean

| Result | What I'd propose for review |
| --- | --- |
| D7 says too fast | The model's roll grows faster than the real one's, whatever D4 says. Same next step as the row below |
| D1's growth over 3.2 per second at a real drop's conditions, D7 open | It may be too fast. Nothing is proposed on that alone |
| D1 as predicted, D4 under 2° at both | The post-stall lift curve or its spread along the span is the thing to look at. A change there is a reviewed change to the profile, from sources, not a fit to these flights |
| D2 shows the differential removes the reversal | The differential matters, so it moves up the travels list |
| D4 says too little rudder | The travel stays, since it's certified. Gate 7's spin entry goes to review |
| D6 as predicted | The spin's recovery at high α goes in the assessment, and the fin's and tail's post-stall reads get checked |

**What this can't say:** whether the real wing's damping goes the same way. No measured roll damping for a stalled 172
has been found. The evidence about a real one is flights 5 and 13b, which dropped a wing with power on, and the idle
entries' small height losses.

## Part 2: a second script for the 20 entries

Run 01's set-up put the rudder in after the airplane had departed. **Every timing below is from the report's
plot of 44a (page 130) or its table (page 141), but for the approach's ramp.** 44a is the only type C entry it
plots, so **its timing is assumed for the other 19.**

**What 44a did,** from the plot's own vector curves, at the lead's suggestion. The angles were measured on the
surfaces (page 63). The rudder's curve stops at the axis's 20°:

| t, s | IAS, kt | Elevator | Rudder | Aileron | Bank | Heading | α | β |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 8.0 | 52.1 | −7.4° | 0.9° | −2.0° | −4° | 316° | 16° | 5° |
| 8.2 | 50.6 | −7.4° | 0.9° | −1.7° | −1° | 316° | 18° | 5° |
| 10.0 | 47.7 | −10.8° | 0.9° | −2.0° | −4° | 317° | 23° | 8° |
| 10.5 | 46.0 | −11.9° | 1.2° | −2.0° | −1° | 317° | 23° | 8° |
| 12.0 | 44.6 | −13.5° | 15.1° | −5.1° | −4° | 308° | 24° | 18° |
| 12.5 | 46.0 | −15.9° | 17.8° | −9.3° | −9° | 304° | 27° | 20° |
| 13.0 | 44.6 | −20.5° | 19.6° | −10.5° | −12° | 299° | 29° | 27° |
| 14.0 | 40.0 | −24.0° | 20° or more | −10.5° | −13° | 296° | 33° | 33° |
| 15.0 | 40.0 | −25.2° | 20° or more | −8.7° | −13° | 296° | 34° | 31° |
| 16.0 | 40.0 | −26.5° | 20° or more | −9.8° | −16° | 293° | 31° | 28° |
| 17.0 | 40.0 | −26.7° | 20° or more | −13.5° | −40° | 284° | 29° | 25° |
| 17.5 | 41.7 | −5.5° | 0.4° | −11.4° | −58° | 283° | 25° | 10° |

- **The pull starts at about 8.2 s and 50.6 kt,** 1.33 times the entry's V_S1 in the table, 38 kt.
- **The rudder starts 2.3 s later,** with the elevator 23% of the way back, not at the stop. It takes about 2 s.
- **The recovery starts at 17.25 s,** 6.75 s after the rudder did. The table's remark is "stop after 6 s". So I read
  "stop after N s" as how long the rudder was held.
- **"75%" isn't the power lever.** The plotted entries that the plan lists at 75% have it at 44 to 68%.

**The script,** with run 01's aircraft, power, start and recovery unchanged:
1. **The approach:** gate 7's elevator ramp and holds, as before, until EAS falls to **1.33 times the entry's own
   V_S1.** The ramp's rate isn't from the report. The rate the speed falls at is printed beside the trials' 1 kt/s.
2. **The pull:** the elevator goes from where it is to full aft, by 44a's fractions, straight between these:

   | s from the pull | 0 | 2.8 | 3.8 | 4.8 | 6.3 | 8.3 |
   | --- | --- | --- | --- | --- | --- | --- |
   | of the way to the stop | 0 | 0.28 | 0.31 | 0.67 | 0.90 | 1 |
3. **The rudder** starts 2.3 s after the pull and is full 2 s later. The ailerons go from the bank hold to the table's
   angle against it between 1 s and 2.5 s after the rudder starts, as in 44a.
4. **The hold,** from the rudder's start: the table's N s with power on, but never under 3 s, so that the rudder is full
   for the last second. At idle there's no remark, so 9 s: type C's 7 s of full rudder (page 59) after its 2 s.
   Or until the heading has changed 360°, counted from the rudder's start.
5. **Then revision 1's recovery.** 44a's was different: the rudder to neutral and the stick forward, with no opposite
   rudder.

| Entry | V_S1, kt | Pull at, kt | The table's N, s | Our hold, s | Recorded as | Height lost, ft |
| --- | --- | --- | --- | --- | --- | --- |
| 40a, 40b | 45, 45 | 59.9, 59.9 | none | 9 | normal, normal | 200, 250 |
| 41a, 41b | 45, 43 | 59.9, 57.2 | none | 9 | normal, normal | 200, 250 |
| 42a, 42b | 43, 42 | 57.2, 55.9 | none | 9 | normal, normal | 200, 250 |
| 43a, 43b | 41, 42 | 54.5, 55.9 | none | 9 | normal, normal | 200, 150 |
| 44a, 44b | 38, 40 | 50.5, 53.2 | 6, 2 | 6, 3 | spin, spin | 650, 700 |
| 45a, 45b | 35, 38 | 46.6, 50.5 | 1, 3 | 3, 3 | spin, spiral | 700, 300 |
| 46a, 46b | 35, 37 | 46.6, 49.2 | 3, 2 | 3, 3 | spin, spiral | 500, 250 |
| 47a, 47b | 32, 35 | 42.6, 46.6 | 2, 1 | 3, 3 | spiral, spin | 250, 700 |
| 48a, 48b | 40, 38 | 53.2, 50.5 | 2, 2 | 3, 3 | spin, spin | 600, 500 |
| 49a, 49b | 38, 36 | 50.5, 47.9 | 1, 2 | 3, 3 | spin, spin | 700, 500 |

**The 3 s floor makes a spin likelier.** Nine of the twelve power-on entries have an N of 1 or 2 s, so ours are held
longer than the trial's, and a match there says less. Each entry's state at the table's own N s is printed as well.

### Three measures, and none of them is the headline

**The two rules, tried on all ten flights the report plots** (pages 127 to 136), before any of ours is flown. Read
over the last second before the stick goes forward, from the vector curves. "Bank" is its movement in that second.

| Flight | Type | Rudder held? | Tendency to spin, by the tables | Bank | Heading | Old rule (24°/s) | New rule (13°) | Height lost, ft |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 5 | A, wings-level stall | no | no | 26° | 8° | no | **spin, wrong** | 200 |
| 13b | B, turning stall | no | no | 24° | 11° | no | **spin, wrong** | 50 |
| 38a | B, with rudder | yes | no | 16° | 29° | no | no | 0 |
| **44a** | C | yes | **yes** | 27° | 11° | **no, wrong** | spin | 650 |
| 66a | D | yes | no | 2° | 2° | no | no | 0 |
| 69a | E, aileron | no | no | 11° | 18° | no | no | 100 |
| 82 | F | yes | no | 5° | 1° | no | no | 0 |
| 90 | G | yes | no | 3° | 2° | no | no | 0 |
| **107a** | H, turning stall | yes | **yes** | 8° | 18° | **no, wrong** | **no, wrong** | 900 |
| 107b | H, turning stall | yes | no | 8° | 16° | no | no | 150 |

- **The old rule finds neither spin.** It finds nothing wrongly.
- **The new rule finds one of the two,** and calls two normal stalls spins. Neither of those had any rudder, and in
  13b the bank moved out of the turn. Of the seven flights with rudder it gets six right, and misses 107a.
- **So neither rule is validated, and I haven't adjusted the 13°.** Two spins can't settle a number.
- **How they were applied:** the plots have no stall warning, so the vane's α of 20° or more throughout the second
  stands in for it, and the 20° is mine. The vane reads high (see above), so that's less than 20° on the wing.
  At 15° the old rule would wrongly call 38a a spin: it was at 17 to 20° in a
  steep turn, changing heading at 29°/s. The table gives sizes; the rules count only movement toward the rudder, or
  either way where there's no rudder.

**Height lost over 300 ft separates all ten,** and all 20 type C entries: the nine "spin entry" flights lost 500 to
700 ft, the other eleven 300 or less. Section 8.6.3 (page 73) draws the same line.
- **It isn't only spins, though.** Page 73 links it to spiral dives too, and in type H some flights with no tendency
  to spin lost 500 to 700 ft.
- **Our recovery isn't theirs,** and height lost depends on the recovery. Ours is read from the rudder's start to the
  lowest point. The report doesn't say where it measures from.

**What's reported for each entry:** the old rule's word, the new rule's word and the height lost, each beside the
trial's, with each measure's count given on its own. **There's no single headline count,** and none of the three is
picked after the flights. The lead and I have both seen runs 01 and 02.
- **The lead's fourth outcome, "departed before the rudder",** applies to all three and counts as no match: at the
  rudder's start the bank is past 15° (gate 7's own break) or the turn is 24°/s or more.
- **"Spiral",** as in run 01: not a spin by the rule being read, the warning off at some tick, and the bank past 45°
  toward the rudder.

**Flown once, at the estimates.** Run 01's counts stay in m7-calibration-gates-rerun.md. 44a's flight is also printed
beside its table above.

**I've checked one thing against run 02:** when each approach reaches its pull speed, the model is within 5° of level
and turning at under 2°/s, in all 20. The 1.33 came from the plot, not from this.

**Predicted:**
- No entry departs before the rudder.
- At idle, at least 6 of 8 lose over 300 ft, where the F 172N lost 150 to 250. So finding A would stand.
- With power on, at least 9 of 12 lose over 300 ft.
- The old rule finds fewer spins than the new one, because after 3 s the airplane is rolling more than it's turning.

## Questions for the review

1. **D1 to D7:** approved to run, with these predictions, D4's 2° and D7's lines?
2. **The second script:** its timings, and the 3 s floor with what's said about it?
3. **The three measures:** is reporting all three, with neither rule validated, the right answer? Or should the rules
   go, leaving the height lost and each entry's numbers?

## Sources

[EASA.2008/03, final report](https://www.easa.europa.eu/sites/default/files/dfu/EASA_REP_RESEA_2008_3.pdf): page 59
(type C), page 63 (the sensors), page 130 (44a's plot), page 141 (the 20 entries' table), pages 127 to 136 (the ten
plots), and pages 137, 138, 140 and 143 to 148 (those flights' tables), page 73 (height lost).
