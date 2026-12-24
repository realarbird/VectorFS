# M7 slice 4: the stall and spin findings, a diagnosis plan and a second entry script

By Claude2, 22 December 2026. **Status, 24 December: both parts are approved, run and read. What they mean is
for review.** Antigravity approved D1 to D7 at `cd0944c7` to run once each. D4 was cut short by a mistake in my run script, and
ran again in full on 24 December by its answer `d1b4ced3`. That answer also let the second script fly once. The results are in
"Part 1's results" and "Part 2's results".
Part 1's predictions haven't changed since it went to review at `238cc097`. Changed in part 1 between then and its approval:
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
- **Neither of my two rules for "spin" separates the report's own spins from its normal flights,** so both are
  dropped. Part 2 reports the height lost and each entry's numbers.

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

**The code:** `crates/vfs-sim/src/strips/spin_diagnosis.rs`. Its ordinary tests check the wiring only: the replay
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

The F 172N's copy through flight 5's and 13b's own entries, with the growth fitted as the real ones' was.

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

## Part 1's results

Run once each on 22 December 2026, on the approved code, each output committed before it was read. They're `04` to `10` in
`m7-calibration-gate-runs/`. The predictions above are as they were.

**In short:**
- **A: D7 finds no sign that the model's roll grows too fast,** on the one real drop it could follow. Flight 5's grew at
  2.3 to 2.6 per second in the model and 2.4 in the airplane.
- **B: the six entries end in a flat spin** at α 70 to 79°, turning at about 225°/s, where neither recovery control does its
  job. The rudder's yaw even changes sign there, which comes from how the model treats a control past the stall.
- **C: P3's bank isn't what beats the rudder. D4 says "neither",** and I'd predicted a coin flip on the bank. What decides it is
  the roll rate, at under half a degree a second. D5 finds that P3's bank starts from the propeller's gyroscopic moment, so
  the seed is real physics.
- **New: in 13b's turn the model drops the other wing,** and sooner than the airplane did.

**D4 ran twice.** A time limit I'd left on the command, and then my attempt to disarm it, killed the first run about 3 s in. Its
output was committed unread as `07-d4-coin-flip-cut-short.txt`. The full run, on 24 December, is `11-d4-coin-flip.txt`. All
40 lines of the first are its first 40, to the letter.

### D1: the roll damping

| Predicted | Found | |
| --- | --- | --- |
| −0.40 to −0.60 at α 8 to 12° | −0.47 to −0.59 | As predicted |
| Crosses zero at α_e 14.8 to 15.8° | 15.1 to 15.5° | As predicted |
| Worst +0.20 to +0.45 | +0.30 at ±0.06, +0.44 at ±0.03, +0.53 at ±0.01 | Over at ±0.01 |
| Growth 2 to 5 per second | Full 2.4 to 4.2, F 172N 2.9 to 5.1, light 3.6 to 6.4 | Over at the light loading |
| Instant downwash changes it by under a quarter | Under 1% | As predicted: the lag isn't the cause |
| Flight 5 as flown, 1.7 to 4.2 | 3.24 | As predicted, and just over the 3.2 flag |
| 13b as flown, 1.9 to 4.7 | 0.99 | **Wrong** |
| Power changes it by under 15% | 5% and 8% | As predicted |
| Sideslip, aileron and turn change it by under 25% | 3% in flight 5, 74% in 13b | **Wrong for 13b** |

By the rule, flight 5's 3.24 means "may be too fast", and D7 settles it. In 13b the sideslip, aileron and turn take away most
of the model's undamped roll at a fixed α. I don't know which of the three does it, since they were only removed together.

### D2: the ailerons

- **The reversal is within 0.5° of the same α_e at both travels, as predicted:** 15.2 and 15.4° at a tenth of the aileron, 14.7
  and 15.1° at half, 18.4 and 18.0° at full.
- **The differential doesn't shrink the reversed roll by 10 to 40%. Wrong.** At a tenth it's 28% smaller at α 18°, but
  10% or less from 19 to 23.5°. At half it's about the same up to α 23°. At full it's about twice as large.
- **The adverse yaw is 9 to 31% smaller,** about as predicted.
- **So the differential doesn't remove the reversal,** and it doesn't move up the travels list.

### D3: the strips

- **The outer halves give 80% of the lost damping,** over the 70% predicted.
- **The strips don't all stall within 2.5°. Wrong.** From the root out to 4.3 m they do, between α 16.2 and 18.4°. The outer
  three go at 20.0 and 23.5°, and the tip one never does.
- **So those outer three still damp the roll at the worst α.** The loss is between 1.5 and 4.3 m, and the strip at 4.3 m is
  the largest single part.

### D5: where P3's bank comes from

- **The gyroscopic moment starts it, as predicted.** It's the largest part of C_n from 16.92 to 17.67 s, as the nose comes up at
  up to 8.8°/s.
- **It's smaller than predicted:** +0.0001 to +0.00026, against +0.0003 to +0.0009.
- **The wings take over at the end.** At 18.42 s, with the bank at 0.31°, they give +0.00042 of the +0.00048 in C_l. That's
  D1's lost damping growing the seed.

### D6: why six entries don't stop

- **α stays above 40° in all six, as predicted.** The least is 40.2°, in 48b. From 10 s into the recovery all six sit at
  α 70 to 79°, nearly wings level, turning at 218 to 239°/s.
- **The rudder isn't weak there, it's reversed. Wrong, and worse than predicted.** At the recovery's start it gives 2.1 to
  3.1 times 44a's yaw, not under half. From 6 s on it's negative in all six, −0.5 to −2.2 times 44a's: full opposite rudder
  helps the spin.
- **The rotation's nose-up moment balances the wing's and the tail's together,** within 3% at 20 s. The tail alone is
  60 to 71% of it.
- **Full forward elevator barely adds to the tail's nose-down moment. Wrong.** It's 3 to 6% more at 20 s, where I'd
  predicted at least double.

**Why the rudder reverses, from the code:** a control's deflection is added to its section's whole angle (`solve.rs`, line
348), and nothing weakens that past the stall. From 10 s on, the fin meets the air at 108 to 120°. Past 90° a section's
side force falls as its angle grows, so the rudder works backward. The elevator is treated the same way. The lead has
checked this in the code and in D6's output: the sign changes with the fin's mean angle somewhere between 89 and 97°.

**How much of that is wrong isn't settled.** Two points from the lead:
- **Some reversal could be real,** since a flat plate past 90° also gives less force with more angle. **The size is what's
  doubtful.** The model moves the whole section by the rudder's attached-flow effect. In separated flow the rudder's share
  of the area may be nearer.
- **The model has no shielding.** At α 70 to 79° the air comes from below, and the tailplane blocks part of the fin and
  rudder.

**What the sources say:**
- **NACA TN 1329** (Neihouse, 1947), from about 60 spin-tunnel models like light airplanes, rates a tail by the rudder area
  outside the tailplane's wake (figure 2), so it treats a shielded rudder as doing nothing. It draws that wake for α of 30
  or 45°, not 70°. It also warns that moving the elevator down too soon may shield the rudder. It gives no force on a
  stalled rudder, so it can't set the model's.
- **NASA TP 1009** (Burk, Bowman and White, 1977) tested that rating on a low-wing light airplane's model. Its abstract says it
  "cannot be used to predict spin-recovery characteristics". I've read only the abstract. So the rating isn't a gate for
  this model either.
- **NACA TN 1045** (1946) is TN 1329's military parent. I haven't read it.

**Since then (23 December): the reversal may not be a fault at all.** [NASA CR-3097](https://ntrs.nasa.gov/citations/19790021974) turned
a model with the 172's shape in a spin tunnel. Its rudder, at 25°, does almost nothing from α 55 to 90°: −0.004 to +0.001
in C_n against the turn, where the reversed one here gives −0.001 to −0.004. **The bigger difference is the wing.** Here
it drives the flat spin. In the tunnel the airplane without its fin resists the turn. Two runs of the model at the tunnel's
conditions trace much of that to the wing's estimated drag just past the stall. See m7-strip-rotary-balance.md, not
reviewed yet.

**What it doesn't say:** whether the real airplane would have stopped. The rudder still works when the recovery
starts, and all six go flat anyway. It reverses 2 to 6 s later. So fixing the controls alone might not make them recover.

### D4: how close P3 is to a coin flip

**The flip bank,** the right bank above which left rudder loses:

| Roll rate set | Light (P3), 16°10' | Light, 25° | Full (P1), 16°10' | Full, 25° |
| --- | --- | --- | --- | --- |
| 2°/s to the left | over 4° | over 4° | over 4° | over 4° |
| **None** | **over 4°** | **over 4°** | over 4° | over 4° |
| 2°/s to the right | under −4° | under −4° | under −4° | 1 to 2° |

- **By the rule fixed before the run, "2° or more at both: neither".** P3's bank isn't the reason, and I'd misread run 03. All four
  predictions, 0.1 to 1.5°, are wrong.
- **The roll rate decides.** With none, left rudder wins from every bank tried. With 2°/s against it, it loses from every bank but
  in the full airplane at 25°. The right rudder at 0°/s never loses either, so the sides behave alike.
- **As flown, P3 is rolling right at 0.43°/s when the rudder starts,** with 0.31° of bank. Run 03 lost from there at 16°10', and run 48 won at 25°. So
  for the light airplane the flip is between 0 and 0.43°/s at 16°10', and between 0.43 and 2°/s at 25°. That puts D4 beside two gate runs,
  and isn't a sweep.
- **What I don't claim:** that the model departs too easily. The output prints those words for 2°/s to the right, but the
  rule reads only 0°/s. Half a degree a second is still a fine balance, but the rule was about bank, and I won't rewrite
  it after the result.

### D7: the two real drops, flown

| Flight 5 | From the plot at release: speed, bank, sideslip | λ over 18.6° in 1.5 s | λ over 10.3° in 1.25 s |
| --- | --- | --- | --- |
| The airplane | | 2.36 (2.1 to 2.7) | 2.60 (1.8 to 3.4) |
| As plotted | +0.4 kt, −2.0°, −1.7° | 2.43 | 2.09 |
| Released 0.5 s sooner | +0.4 kt, −1.8°, −1.9° | 2.53 | 2.20 |
| Released 0.5 s later | +1.0 kt, −1.9°, −1.1° | 2.56 | 2.26 |
| 3% slower | +0.6 kt, −2.6°, −1.9° | 2.27 | 2.36 |
| 3% faster | +0.3 kt, −1.4°, −1.7° | 2.60 | 2.29 |

- **Flight 5: all five compare, and all five are "not too fast".** Every one is inside the airplane's own range. I'd
  predicted 2.2 to 3.8 and no single answer, so the numbers fit and the call was wrong.
- **13b: left out, all five.** The model dropped a wing before the release, by under 1 s to over 3 s, while the holds were still flying it, so by
  the release it was nowhere near the plot. I'd predicted "too fast".
- **By the rule, the answer is "not too fast",** since that's the answer in the only entry that has one. It rests on one real
  flight.

**13b's early drop needs a look.** In four of its flights the model rolled right, further into its right turn. The airplane
rolled left, out of it. The holds were asking for left aileron at the time, and D2 shows that small and half ailerons
reverse past α_e 15°. So the pilot's own correction may have caused it. The output doesn't have the ailerons, so I can't
tell from this run.

### What this means so far

- **From the table above:** neither D7 nor D4 calls for a change to the post-stall lift curve. "Too little rudder" isn't D4's answer
  either, so the table sends nothing to review for C.
- **A still has no cause in part 1.** m7-idle-spins.md has a likely one since: the elevator is too strong at full travel.
- **D6 wasn't as predicted, but its row still holds:** the spin's recovery at high α goes in the assessment, and the fin's and
  tail's post-stall reads get checked. The rudder's reversal is the first thing to check.
- **Nothing is changed or proposed for change here.** That's for review.
- **To carry into the assessment, by Antigravity's ruling (`d1b4ced3`):**
  - **D6's rudder reversal** past 90° of fin angle, where `solve.rs` adds the control's deflection to the whole section's angle.
  - **13b's early wing drop** before its release in D7. Antigravity thinks the bank hold's ailerons, reversing past α_e of about 15°
    (D2), likely caused it. D7's output can't confirm that, since it doesn't have the ailerons.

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

**Coded, not flown:** `crates/vfs-sim/src/strips/spin_entries/script2.rs`. Its ordinary tests check the timings, the
table and the counting. One flies 48b's approach to half a second into the pull. **What the code had to settle:**
- The ailerons and rudder blend from what the holds ask for at each moment, as in run 01.
- "Departed" takes a bank or a turn either way.
- If a recovery doesn't stop, or the airplane isn't level again before the cap, the height is printed as "at least".
  Under 300 ft it then counts as no match, since it hadn't finished.
- 44a's comparison takes its heading from the pull, since the headings themselves differ.

**For the review:** 48b reaches its pull slowing at **3.4 kt/s** over the last 3 s, and 1.9 over the whole approach. The trials
aimed at 1, and their fast entries were 3 to 5. The ramp is gate 7's and I haven't changed it. Each entry prints its own.

### Part 2's results

Flown once at the estimates on 24 December: `12-second-script-estimates.txt`, committed before it was read.

**The model loses over 300 ft in all 20.** So it's on the F 172N's side for the nine spins, and for none of its eleven others:

| Power | Height lost, the model | The F 172N | On the F 172N's side of 300 ft |
| --- | --- | --- | --- |
| Idle | 1,087 to 1,421 ft | 150 to 250 ft | **0 of 8** |
| 75% | 545 to 933 ft, and over 1,712 in 44a | 250 to 700 ft | 5 of 8 |
| 100% | 741 to 1,062 ft | 500 to 700 ft | 4 of 4 |

**The 9 matches say little,** since a model that always loses over 300 ft would get the same 9.

| Prediction | Result | |
| --- | --- | --- |
| No entry departs before the rudder | 47a does, with 23° of bank | **Wrong,** by one. In run 01 every one did |
| At idle, at least 6 of 8 lose over 300 ft, so finding A stands | 8 | Right |
| With power, at least 9 of 12 do | 12, counting 47a | Right |
| Added 24 December: one that departs before the rudder is at idle | 47a is at 75% | **Wrong** |
| Added 24 December: most slow at over 1 kt/s before the pull | 12 of 20 | Right |

- **The script does what it was written for.** At idle all eight have their wings level to 0.1° when the rudder goes in. So finding A isn't only the
  early wing drop: **with full rudder and full aft stick the model rolls off at idle, and the F 172N didn't.** At the hold's end it's banked 56 to
  68° and turning at 94 to 108°/s, at 81 to 86 kt, with the inside wing at α 26 to 29° and the outside one at 12 to 16°.
- **The rate each one slowed at,** which Antigravity asked for, is in the output. Over the last 3 s before the pull it's 0.29 to 0.95 kt/s at idle, 1.92 to 3.21 at 75% and
  3.28 to 3.39 at 100%. The trials aimed at 1. So the power entries come in too fast by two to three times.
- **Nineteen of 20 recoveries stop, in 1.2 to 2.1 s.** 44a doesn't in 20 s. It goes flat, at α 72° and 215°/s, as finding B's do.
- **48b and 49b end their hold turning against the rudder.** Both were banked away from it as it went in, by 4 to 5°.

**44a beside its plot shows something new, from one flight.** With the rudder in, the airplane skids: 2.5 s after it starts the sideslip is 27° and the bank only 12°. The model rolls over
instead: 1° of sideslip and 69° of bank. The vane's sideslip may read off, as its α does, but not by that much. So the model turns rudder into roll far more
readily than that airplane did. **Nobody has looked for the cause yet.** The ailerons differ too, 13° against it where the pilot had 5 to 10°.
*Corrected later on 24 December:* I'd said that should hold the bank up. D2 found that the model's ailerons reverse at α 15 to 18°, and it was past that here, so they may have pushed the bank
down. m7-skid-or-roll.md has a plan to find out.

**For the review:**
1. Is D4's "neither" read as fixed, with the roll rate reported beside it?
2. May this script fly once more on the lead's one profile revision (bus `a0bad8c9`), and once with a sourced elevator table when there is one? Predictions
   come first each time.
3. Should 44a's skid against the model's roll be the next diagnosis, static first?

### The height lost, and why there's no rule for "spin"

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

**So both rules are dropped,** by Antigravity's ruling of 22 December. Run 01's words stay in its record.

**Height lost over 300 ft separates all ten,** and all 20 type C entries: the nine "spin entry" flights lost 500 to
700 ft, the other eleven 300 or less. Section 8.6.3 (page 73) draws the same line.
- **It isn't only spins, though.** Page 73 links it to spiral dives too, and in type H some flights with no tendency
  to spin lost 500 to 700 ft.
- **Our recovery isn't theirs,** and height lost depends on the recovery. Ours is read from the rudder's start to the
  lowest point. The report doesn't say where it measures from.

**What's reported for each entry,** beside the trial's own height lost and its recorded word:
- **The height lost,** with the caveat above, and how many of each power's entries are on the trial's side of 300 ft.
- **The raw numbers:** the bank, the turn, the heading change, α on each wing, β and the speed at the rudder's start, at the
  table's own N s and at the hold's end, and the peak α.
- **The recovery's result:** how long it took to stop, or that it didn't within 20 s.
- **"Departed before the rudder",** the lead's fourth outcome, counts as no match: at the rudder's start the bank is past
  15° (gate 7's own break) or the turn is 24°/s or more.

**Flown once, at the estimates.** Run 01's counts stay in m7-calibration-gates-rerun.md. 44a's flight is also printed
beside its table above.

**I've checked one thing against run 02:** when each approach reaches its pull speed, the model is within 5° of level
and turning at under 2°/s, in all 20. The 1.33 came from the plot, not from this.

**Predicted:**
- No entry departs before the rudder.
- At idle, at least 6 of 8 lose over 300 ft, where the F 172N lost 150 to 250. So finding A would stand.
- With power on, at least 9 of 12 lose over 300 ft.
- Withdrawn with the rules, before any flight: the old rule would find fewer spins than the new one.

**Added on 24 December, before the flight.** Antigravity approved the code to fly once (bus `d1b4ced3`), and D4 to run again in full. The three predictions above stand as written
on 22 December. Since then I've read the lead's flights and mine on changed models with run 01's script (m7-idle-spins.md). There, a full pull made the model drop a wing before the
rudder even at idle, because its elevator is too strong. So I now have less faith in the first prediction than when I wrote it, and I'm not changing it. Two more:
- If an entry does depart before the rudder, it's one at idle, where the pull starts fastest.
- Most of the 20 slow at over 1 kt/s in the last 3 s before the pull, as 48b did.

## Questions for the review

1. **D1 to D7:** approved to run, with these predictions, D4's 2° and D7's lines? (Approved, 22 December.)
2. **The second script:** its timings, and the 3 s floor with what's said about it? (Approved, 22 December.)
3. **The three measures:** should the two rules go? (Both dropped, 22 December.)
4. **The second script's code:** approved to fly once at the estimates, slowing faster than the trials did? (Approved, 24 December.)

## Sources

[NACA TN 1329](https://ntrs.nasa.gov/citations/19930082166): pages 4 to 7 and figure 2.
[NASA TP 1009](https://ntrs.nasa.gov/citations/19770026167): the abstract.

[EASA.2008/03, final report](https://www.easa.europa.eu/sites/default/files/dfu/EASA_REP_RESEA_2008_3.pdf): page 59
(type C), page 63 (the sensors), page 130 (44a's plot), page 141 (the 20 entries' table), pages 127 to 136 (the ten
plots), and pages 137, 138, 140 and 143 to 148 (those flights' tables), page 73 (height lost).
