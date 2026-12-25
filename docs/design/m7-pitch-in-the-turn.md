# M7: why our nose doesn't drop harder in a turn

By Claude2, 25 December 2026. **Status: the first test is run once and read, unreviewed. Its trial rule isn't proposed, and six of its ten predictions failed as written. The second test's rule fits the tail, and is offered for review for the tail alone.**
**Flown on all of gate 7's flights (runs 153 to 156): P3 stops, slowly, and P7 gets worse. It isn't a cure, and G6 stays failed. The fin comes next.**
Static, test-only and reported only. Nothing in the model, the profile or a gate changes.

Not turning, our airplane pitches nose down about as hard as NASA's rotary balance model (CR-3097). Turning, theirs pitches down far harder and ours hardly changes. m7-wing-in-the-turn.md found this and left it
as "the next thing to look at". m7-idle-spins.md then looked at the pitch only up to α 25° and not turning. It matters because a harder nose-down moment steepens a spin and helps end it, and P3 never ends (G6).

**The idea:** a strip feels only the wind across its span and drops the wind along it. In a turn the tail is swung sideways, so much of its wind is along its span. That rule is right for a wing that's flying. I don't think it's right for a stalled one.

## What the tunnel says

C_m about the quarter chord, from figure A3 (the whole airplane) and A63 (the horizontal tail off), at the same α and Ω b/2V. Each is the mean of the two directions, read by eye once. The tail's share is the difference.

| α | Ω b/2V | Whole: not turning, turning | Tail off: not turning, turning | **The tail's share** | It grows by | The rest grows by |
| --- | --- | --- | --- | --- | --- | --- |
| 30° | 0.85 | −0.50, −0.875 | −0.112, −0.36 | −0.39, −0.515 | ×1.33 | −0.25 |
| 40° | 0.85 | −0.64, −1.095 | −0.139, −0.365 | −0.50, −0.73 | ×1.46 | −0.23 |
| 50° | 0.85 | −0.81, −1.27 | −0.194, −0.465 | −0.62, −0.805 | ×1.31 | −0.27 |
| 55° | 0.85 | −0.875, −1.335 | −0.226, −0.478 | −0.65, −0.857 | ×1.32 | −0.25 |
| 60° | 0.85 | −0.945, −1.43 | −0.263, −0.515 | −0.68, −0.915 | ×1.34 | −0.25 |
| 70° | 0.75 | −1.07, −1.43 | −0.334, −0.55 | −0.74, −0.88 | ×1.20 | −0.22 |
| 80° | 0.75 | −1.19, −1.514 | −0.387, −0.574 | −0.80, −0.94 | ×1.17 | −0.19 |
| 90° | 0.75 | −1.25, −1.64 | −0.437, −0.68 | −0.81, −0.96 | ×1.18 | −0.24 |

- **From α 70° the tail-off chart stops at 0.75,** so both are read there. At 60° its counterclockwise side also stops at 0.75, and I carried it on by eye.
- **The reading error.** One mean is good to about 0.01. The tail's share is two of them, so about 0.015. Its growth is four, so about 0.02 in C_m and ±0.04 in the ratio. The two directions themselves differ by up to 0.045 at 0.85, which is the tunnel's or the
  model's own asymmetry.
- **So the growth has two halves of about the same size:** the tail's, −0.13 to −0.23, and the rest's, −0.19 to −0.27. Ours grows by −0.12 to −0.14 in all from 40 to 60° (run 68, step 2, the twist and the new drag in).
- **The rest's extra force acts far back.** Tail off, C_N grows by 0.54 to 0.74 (figure A64), and C_m by 0.33 to 0.44 of that. So the extra acts about 0.6 to 0.7 of the chord behind the leading edge.

**The whole wind at the tail fits its growth from 50 to 60°.** The tail is about 0.8 of a half span behind the CG, so the turn swings it sideways at 0.8 × 0.85 × sin α of the airspeed. Squared and added, the whole wind's pressure is 1.27, 1.31 and 1.35 times
the airspeed's at 50, 55 and 60°, where the tail grows by 1.31, 1.32 and 1.34. It's too little at 30 and 40° (1.12 and 1.19), and too much from 70° (1.32 to 1.36). I worked this out before looking for a source, and it's why I looked for one.

## How much of it could be scale

The tunnel's Reynolds number is 119,000 on the wing's chord, and about 75,000 on the tail's.
- **The wing:** very little. Run 68's step 3 gave our wing the tunnel's own low-speed data. Its C_m then grew by −0.131, −0.102 and −0.081 at 40, 50 and 60°, against −0.126, −0.137 and −0.114 before. That's nothing at 40°, and the wrong way from 50°.
- **The tail:** nobody has measured it. At 30° its section may still be recovering from its stall, and scale could matter. From about 40° it's a stalled plate, and SERI's report on the 4412 finds little effect of Reynolds number past the stall. **I take scale as small for the
  tail from 40°, and unknown at 30°.**
- **The source below isn't at the tunnel's scale.** It's at 0.62 to 1.25 million, nearer to flight, so what it says about stalled plates isn't a small model's trouble.

## The source: stalled plates in a side wind

**[NACA TN 2445](https://ntrs.nasa.gov/citations/19930083063)** (Purser and Spearman, 1951) tested unswept wings yawed to 75°. Its figure 22 is a flat plate of aspect ratio 3, and our tail's is about 4. Lift over the **whole** wind's pressure, at α measured as a strip measures it, by eye once to about 0.01:

| α | Not yawed | Yawed 15° | 30° | 45° |
| --- | --- | --- | --- | --- |
| 8° | 0.49 | 0.46 | 0.39 | 0.28 |
| 16° | 0.75 | 0.69 | 0.69 | 0.57 |
| 20° | 0.78 | 0.74 | 0.79 | 0.69 |
| 28° | not run | 0.76 | 0.88 | 0.87 |
| **Dropping the wind along the span would multiply by** | 1 | 0.93 | 0.75 | 0.50 |

- **Flying, the plate follows our rule.** At 8° it's 0.94, 0.80 and 0.57 of the unyawed lift.
- **Stalled, it doesn't.** At 28° the lift at 45° of yaw is 1.14 times that at 15°, where our rule says 0.54. **It feels the whole wind.**
- **The NACA 0012 of the same shape does the same** (figure 21). At 45° of yaw it gives 0.48 at 16° and 0.60 at 20°, where the unyawed wing gives 0.80 and then, stalled, 0.60. At 60° of yaw it's still 0.63 at α 45°.

**What it doesn't cover:** yaw over 45° on a plate, a surface as short as our fin, one in another's wake, or a wing that turns.

## In P3 it's half of the wind

P3's last tick is at α 44.4°, 30.3° of sideslip, 67.8 kt, turning at −127.9, −78.1 and −116.9°/s about the body's axes. By hand, the tail has 26 m/s along its span and 26 m/s across it. **So our tail there feels half of the wind's pressure.** The fin does too: run 149 has its middle strip's
speed across its own span line at 0.71 of the whole.

## The test

**The trial rule, for this test only.** A strip past its stall gets its section's coefficients over the whole wind's pressure and not over the part across its span. It comes in linearly, from nothing at the angle of its greatest lift to all of it 5° past that. The solve never sees it, so circulation,
downwash and every angle stay as they are.
- **The 5° is a choice.** On the plate at 45° of yaw it takes about 7°, and on the 0012 about 4°. The test prints how many strips are in between.
- It can be put on the tail, the fin and the wing separately.

**A. The rotary balance,** on the profile as it is now, at the table's α and rates: our C_m by part, as it is and with the rule on each surface. The tail's share and the rest's, beside the tunnel's. And the fin's C_n beside the tunnel's (figure A1 less A67).
**B. P3's last state:** all the loads by part, as it is, with the rule on the tail, on the fin, on the wing, and on all three. The stick from −1 to 1.
**C. Level flight at 70 kt, trimmed:** the same loads. No strip is stalled there, so not one bit may change.

### Predictions, before the code

I've seen run 68's totals and runs 137, 148 and 149. I haven't seen our C_m by part in a turn.

1. **As it is, our tail's share grows by less than 5%** at every α from 40 to 60°.
2. **As it is, our rest grows by −0.07 to −0.15** there, against the tunnel's −0.23 to −0.27.
3. **With the rule our tail grows by 1.2 to 1.4** from 40 to 60°, within 0.10 of the tunnel's at 50, 55 and 60°. At 40° it falls short by more, and at 70 to 90° it's over by 0.1 to 0.2.
4. **That closes 35 to 65% of the gap** in the growth of the whole C_m at 50 to 60°.
5. **The wing doesn't move** on the balance, by more than 0.005 in C_m, since a turn gives it almost no wind along its span.
6. **The fin gets worse against the tunnel.** Ours already gives a C_n of −0.013 at 50° and 0.85, where the tunnel's gives −0.011. The rule makes it −0.016 to −0.026.
7. **P3's tail goes from −0.311 to between −0.53 and −0.65,** and the whole C_m from −0.35 to between −0.57 and −0.75.
8. **P3's fin goes from +0.032 of C_n to between +0.050 and +0.065,** against the turn.
9. **The stick's whole travel in P3** goes from 0.091 to between 0.12 and 0.19 of C_m. Level flight's is 0.676.
10. **C moves by nothing,** to the bit.

### What the answers would mean

| Result | What follows |
| --- | --- |
| 1, 3 and 10 hold, and P3's nose-down moment grows by 0.15 or more | The rule goes to the lead and Antigravity as a finding against how a stalled strip's wind is counted. **Its source is TN 2445 and not the rotary balance or a spin.** Flights with it need their own predictions first |
| 6 holds | The fin's part isn't proposed with the tail's until something explains it. The tunnel's fin stands in the tail's and body's wake, and ours doesn't, which would do it |
| 1 fails | Our tail already grows, and the idea is wrong |
| 3 fails low or high by more than 0.10 at 50 to 60° | The fit I worked out by hand was luck. The rule still has its source, but the balance doesn't support it |
| 2 holds | The rest's half stays open and is the next question. Nothing here explains it |

**Nothing is tuned to these charts.** The rule has one chosen number, the 5°, and it doesn't move after the run.

## As run

Run once at `aa4c8ef2`, its output committed unread (`m7-strip-runs/150-pitch-in-the-turn.txt`).

**In short:**
- **Dropping the wind along the span is wrong for a stalled strip,** by TN 2445. In P3 it halves the tail's nose-down moment and takes away two thirds of the stick.
- **The trial rule isn't the answer as it stands.** It fits the tunnel's tail up to about α 50 to 55°, goes too far past that, and is badly wrong on the fin.
- **About half of the pitch gap isn't the tail's** (43 to 53% from 40 to 60°). It's nearly all the wing's, and has no cause yet.

### A: the tail's share of C_m in the fastest turn

| α | As it is | With the rule | The tunnel's | Off by: as it is, with the rule | It grows by: as it is, with the rule, the tunnel's |
| --- | --- | --- | --- | --- | --- |
| 30° | −0.506 | −0.547 | −0.515 | −2%, +6% | ×1.08, 1.16, 1.33 |
| 40° | −0.553 | −0.674 | −0.730 | −24%, **−8%** | ×1.08, 1.32, 1.46 |
| 50° | −0.637 | −0.863 | −0.805 | −21%, **+7%** | ×1.06, 1.43, 1.31 |
| 55° | −0.686 | −0.969 | −0.857 | −20%, +13% | ×1.05, 1.49, 1.32 |
| 60° | −0.724 | −1.072 | −0.915 | −21%, +17% | ×1.04, 1.54, 1.34 |
| 70° | −0.799 | −1.162 | −0.880 | −9%, +32% | ×1.03, 1.50, 1.20 |
| 80° | −0.860 | −1.294 | −0.940 | −9%, +38% | ×1.03, 1.55, 1.17 |
| 90° | −0.895 | −1.361 | −0.960 | −7%, +42% | ×1.03, 1.56, 1.18 |

- **In the slower turn, 0.45, the rule is nearer from 40 to 60°:** 4 to 9% short, where as it is ours is 14 to 18% short.
- **Not turning, ours is right:** within 3% of the tunnel's from 40 to 60°.
- **TN 2445's plate was run to a strip's own α of 45°.** Past that the rule goes beyond its source, and that's where it goes too far.
- **The rest,** which is nearly all the wing, grows by −0.08 to −0.10 from 40 to 60°, where the tunnel's grows by −0.23 to −0.27. The rule doesn't touch it.

**The fin's C_n against the turn at 0.85:** as it is, −0.013 at α 50° and −0.017 at 60°, where the tunnel's is −0.011 and −0.012. With the rule it's −0.088 and −0.106. Our fin's span line leans back 29°, so near α 60° the wind from below runs along it. Almost nothing is left across it, and the
rule then multiplies that by a very large number. TN 2445 says nothing about yaw over 45° on a plate.

### B: P3's last state

| | As it is | The rule on the tail | On the fin | On all three |
| --- | --- | --- | --- | --- |
| C_m | −0.351 | **−0.651** | −0.327 | −0.646 |
| The tail's part | −0.311 | −0.611 | −0.311 | −0.611 |
| C_n, plus resists the turn | +0.015 | +0.015 | +0.053 | +0.053 |
| The stick from full aft to full forward: C_m | −0.214 to −0.397 | **−0.282 to −0.843** | not run | −0.277 to −0.838 |

- **The tail's wind there is at the edge of the source's range:** 42 to 51° of yaw by strip, where the plate was run to 45° and the 0012 to 75°. The balance's nearest points are α 40 to 50° at 0.45 (P3 turns at 0.52), where the rule is 8 to 9% short of the tunnel's.
- **So the nose-down moment in P3 is probably nearer twice ours than ours.** That's for the tail alone. It isn't shown that P3 would then stop: a static load can't say.
- **The stick gets three times its effect,** 0.280 per 1 of command against 0.091. In level flight it's 0.676.

### C

Level flight at 70 kt is the same to the bit.

### The predictions

| | | |
| --- | --- | --- |
| 1 | Our tail grows by less than 5% from 40 to 60° | **Failed, narrowly:** 8, 6, 5 and 4%. The tunnel's grows by 31 to 46% |
| 2 | Our rest grows by −0.07 to −0.15 | Held |
| 3 | With the rule ×1.2 to 1.4, within 0.10 of the tunnel's from 50 to 60° | **Failed:** over by 0.12, 0.17 and 0.20 |
| 4 | It closes 35 to 65% of the gap at 50 to 60° | **Failed:** 71 to 93%, but only because the tail goes too far and hides the rest's gap |
| 5 | The wing moves by under 0.005 | Held |
| 6 | The fin's C_n at 50° goes to between −0.016 and −0.026 | **Failed:** −0.088. Worse than I said, the same way |
| 7 | P3's tail to −0.53 to −0.65, the whole to −0.57 to −0.75 | Held |
| 8 | P3's fin to +0.050 to +0.065 | **Failed:** +0.070 |
| 9 | The stick's effect to 0.12 to 0.19 | **Failed:** 0.280 |
| 10 | Level flight doesn't move | Held |

### What follows, by the table

- **The first row doesn't apply,** since 1 and 3 failed. So the rule isn't proposed.
- **1's failure isn't the one the table meant.** It says "our tail already grows, and the idea is wrong". Ours grows by a fifth or less of the tunnel's. I wrote the line too tight, and I'm saying so and not moving it.
- **3's row applies:** the fit I worked out by hand was partly luck. The rule keeps its source up to 45°, and the balance doesn't support it past about 55°.
- **6's row applies:** nothing is proposed for the fin.
- **2's row applies:** the rest's half is the next question.

### What I'd do next

1. **A source for a stalled plate past 45°,** at yaw and α together. The rule needs a form that's right to 90°, and one that doesn't blow up when the wind runs along the span. Then a new test with its own predictions, on the fin as well.
2. **The rest's half:** why the turn adds only a third of the tunnel's nose-down moment to our wing. The test didn't print where our wing's extra force acts, so that comes first.
3. **No flight yet.** One with the rule on the tail alone would say whether P3 stops. I'd wait for 1, so that a flight doesn't choose the rule.

## The second test: a rule that stays finite, and the fin without the tailplane

### What the tunnel says about the fin by itself

I'd compared our fin with the tunnel's behind its tailplane. **Figure A61 has the tailplane off and the fin on,** so with the fin's own runs (A67, the fin off) it gives the fin with nothing in front of it. C_n against the turn, half the difference of the two directions, read by eye once:

| α | Ω b/2V | The fin with nothing in front (A61 less A67) | Behind the tailplane (A1 less A67) | The tailplane takes away | Ours, run 150 |
| --- | --- | --- | --- | --- | --- |
| 30° | 0.85 | −0.0285 | −0.0185 | 35% | −0.010 |
| 40° | 0.85 | −0.040 | −0.012 | 70% | −0.011 |
| 50° | 0.85 | −0.057 | −0.011 | 81% | −0.013 |
| 55° | 0.85 | −0.064 | −0.0125 | 80% | −0.015 |
| 60° | 0.75 | −0.0635 | | | |
| 70° | 0.75 | −0.0575 | | | |
| 80° | 0.75 | −0.054 | | | |
| 90° | 0.75 | −0.059 | | | |
| 40°, 50°, 60° | 0.45 | −0.0165, −0.0235, −0.034 | +0.0015, +0.006, +0.010 | all of it | −0.005 each |

- **Our fin looks right for two wrong reasons.** It drops most of the wind, and nothing shields it. The two nearly cancel at 0.85.
- **Each number is two readings,** good to about 0.003. At 0.75 the fin-off value is a straight line between 0.65 and 0.85. It takes the tailplane to give no yaw of its own; ours gives under 0.001.
- **So the tailplane's shielding is measured here,** by the same model in the same tunnel. It's a wake behind a stalled plate, so I'd expect little effect of scale. That isn't measured.

### The rule

The first rule kept the strip's own angle and used the whole wind's pressure, so it ran away when the wind lay along the span. **The second uses the whole wind's pressure and the wind's true angle to the surface.** If a is the speed across the span over the whole speed, that angle γ has
sin γ = a sin α. The strip's force is multiplied by C_N(γ) / (a² C_N(α)), with C_N its own section's. It comes in past the stall as before, over 5°.
- **It's finite everywhere.** As the wind turns along the span, γ and the force go to nothing.
- **It adds no number.**
- **It's weaker than TN 2445's plate,** not stronger: at α 28° it gives about 15% too little at 30 and 45° of yaw. The first rule was within 15% either way. So where there's a source, this one errs toward today's model.

### What it prints

Run 150's parts A, B and C again with this rule, the fin beside the tunnel's with and without its tailplane, and where the wing's extra force acts: its growth in C_m over its growth in C_N, beside the tunnel's tail off (0.36, 0.37, 0.39 and 0.41 at 40, 50, 55 and 60°).

### Predictions, before the code

I worked the tail's and the fin's out by hand from run 150, so these aren't blind.

1. **The tail grows by 1.15 to 1.25 at 40°, 1.20 to 1.30 at 50 and 55°, and 1.22 to 1.32 from 60 to 90°.** So it's within 0.15 of the tunnel's from 50 to 90°, and short by 0.2 to 0.3 at 40°.
2. **The fin at 0.85 gives −0.045 to −0.062 at 50 and 55°,** near the tunnel's with nothing in front, and four times what it gives behind the tailplane.
3. **The fin at 0.45 is too strong,** by up to twice the tunnel's −0.0235 at 50°.
4. **P3's tail goes to between −0.50 and −0.61,** and its fin's C_n to between +0.045 and +0.065.
5. **The stick's effect in P3 goes to between 0.18 and 0.28** per 1 of command.
6. **Our wing's extra force acts at 0.10 to 0.25** by that ratio, further forward than the tunnel's.
7. **Level flight is the same to the bit.**

### What the answers would mean

| Result | What follows |
| --- | --- |
| 1, 2 and 7 hold | The rule goes to the lead and Antigravity **for the tail, and for the fin only together with the tailplane's shielding.** The fin's part alone would make its yaw several times too strong. Flights then need their own predictions |
| 1 holds and 2 fails | The tail's part goes for review alone, and the fin stays as it is |
| 1 fails by more than 0.15 from 50 to 90° | Neither rule fits. I stop trying forms here, since a third would be fitting the balance. It waits for a source at those angles |
| 6 holds | Our wing's force stays near the quarter chord where the tunnel's moves back. What moves it is the next question |

**This is the last form I try against this balance.** Two is already enough for one of them to fit by luck.

## As run: the second test

Run once at `7c6e9365`, its output committed unread (`m7-strip-runs/151-pitch-in-the-turn-true-angle.txt`). Run 150 repeats exactly on the same code.

**The lead suggested this same rule,** in a message sent while I was fixing it here (`f88be5b4`) and read after the run. Neither of us is blind to the balance: both had seen run 150. **So a better fit to the balance's tail isn't evidence for this rule.** What stands for it is TN 2445 and that a
plate's force goes by the wind through it. The fin is the fairer check, and there it only half works.

### The tail

| α | Ω b/2V | As it is | With the rule | The tunnel's | Off by: as it is, with the rule | It grows by: with the rule, the tunnel's |
| --- | --- | --- | --- | --- | --- | --- |
| 30° | 0.85 | −0.506 | −0.535 | −0.515 | −2%, +4% | ×1.14, 1.33 |
| 40° | 0.85 | −0.553 | −0.627 | −0.730 | −24%, −14% | ×1.23, 1.46 |
| 50° | 0.85 | −0.637 | −0.761 | −0.805 | −21%, −5% | ×1.26, 1.31 |
| 55° | 0.85 | −0.686 | −0.833 | −0.857 | −20%, −3% | ×1.28, 1.32 |
| 60° | 0.85 | −0.724 | −0.900 | −0.915 | −21%, −2% | ×1.29, 1.34 |
| 70° | 0.75 | −0.799 | −0.972 | −0.880 | −9%, +10% | ×1.25, 1.20 |
| 80° | 0.75 | −0.860 | −1.055 | −0.940 | −9%, +12% | ×1.27, 1.17 |
| 90° | 0.75 | −0.895 | −1.104 | −0.960 | −7%, +15% | ×1.27, 1.18 |

- **From 40 to 60° it's nearer than today's everywhere.** From 70° it's as far over as today's is under.
- **Against TN 2445's plate at 45° of yaw,** worked by hand as force square to the plate: 0.63 at 16°, 0.72 at 20° and 0.84 at 28°, where the plate has 0.59, 0.73 and 0.99. So it's 15% low at the last. At 8° it would be too high, so a flying strip has to keep today's rule, as it does here.

### The fin

| α | 0.45: as it is, with the rule, the tunnel's with no tailplane | The fast turn: the same |
| --- | --- | --- |
| 40° | −0.005, −0.035, −0.0165 | −0.011, −0.037, −0.040 |
| 50° | −0.005, −0.052, −0.0235 | −0.013, −0.042, −0.057 |
| 60° | −0.005, −0.044, −0.034 | −0.014, −0.044, −0.0635 |
| 90° | −0.009, −0.018, −0.0325 | −0.025, −0.042, −0.059 |

- **Fast, it's much nearer:** 70 to 92% of the tunnel's from 40 to 90°, where today's is 21 to 43%.
- **Slow, it's about twice too strong at 40 to 55°.** The wind then lies nearly along the fin and meets it at a small angle, where the rule takes the section's flying lift. A surface as short as the fin wouldn't have that much.
- **Behind the tailplane it's at least twice too strong at 0.65 and 0.85, and mostly far more,** because nothing in the model shields it.

### P3

With the rule on the tail alone C_m goes from −0.351 to **−0.605,** and the stick's effect from 0.091 to **0.182** per 1 of command. The first rule gave −0.651 and 0.280. **So two forms of the rule agree on the nose-down moment, and not on the stick.**

### The wing

Its growth in C_m over its growth in C_N, ours for the wing alone and the tunnel's with the tail off (our fin and body add about 0.001 to C_m):

| | 40° | 50° | 55° | 60° | 70° | 80° | 90° |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Ours | 0.32 | 0.34 | 0.34 | 0.33 | 0.24 | 0.20 | 0.14 |
| The tunnel's | 0.36 | 0.37 | 0.39 | 0.41 | 0.40 | 0.33 | 0.39 |
| Our C_N grows by | 0.26 | 0.29 | 0.27 | 0.25 | 0.17 | 0.16 | 0.17 |
| The tunnel's | 0.63 | 0.74 | 0.65 | 0.62 | 0.54 | 0.57 | 0.62 |

**Up to 60° our extra force acts nearly where the tunnel's does. There's just far less of it.** That's the fault that m7-strip-rotary-balance.md already found: our stalled wing is a fifth to a third too strong when it isn't turning, and about right when it is, so it has less left to grow by.

### The predictions

| | | |
| --- | --- | --- |
| 1 | The tail's growth, at all seven angles, and its distance from the tunnel's | Held |
| 2 | The fin at 0.85: −0.045 to −0.062 at 50 and 55° | **Failed at 50°,** −0.042. Held at 55°, −0.045, by a hair |
| 3 | The fin at 0.45 is up to twice too strong at 50° | **Failed, narrowly:** 2.2 times |
| 4 | P3's tail and fin | Held: −0.565 and +0.049 |
| 5 | The stick 0.18 to 0.28 | Held, at the edge: 0.182 |
| 6 | The wing's ratio 0.10 to 0.25 | **Failed:** 0.32 to 0.34 up to 60° |
| 7 | Level flight | Held |

### What follows, by the table

**The second row applies: the tail's part goes for review alone, and the fin stays as it is.** No third form is tried against this balance.

**Offered for review, no code outside a test:**
1. **A tailplane strip past its stall takes the whole wind's pressure at the wind's true angle to it.** The source is TN 2445. The fade over 5° is a choice (its plate takes about 7° and its 0012 about 4°).
2. **Which wind: I'd take the oncoming one,** which has the wing's downwash in it and not the tail's own induced flow. TN 2445 measured over the free wind, as the lead pointed out. Run 152 prints both by strip. The induced flow raises the pressure's ratio by 3% at α 40°, 5% at 50°, 7% at 60° and 10% at 90° on
   average, and by up to a third at a tip. **The test above had it in,** so the rule as offered is a little weaker than what was run. It hasn't been run that way, and it's chosen on the source and not on the balance.
3. **The fin needs two things together,** this rule and the tailplane's shielding, and each alone makes it worse. CR-3097 now gives the shielding: 35% at α 30°, 70% at 40° and 80% at 50 to 55°, in the fast turn. Our rudder's effect in a spin depends on both.
4. **The solve isn't touched,** and no flight without a stalled tail strip moves by a bit. The handbook rows and every gate would have to be rerun to show it.

## The flights: planned and predicted before their code

The lead agreed to these on 25 December, with conditions that are all in here: test-only, reported only, on every spin entry of gate 7, and with the fin as a third arm. **Nothing here can pass or fail G6.** It stays failed as recorded until a reviewed change to the profile and a new run of the gate.

**The rule, exactly as offered.** A tail strip past its stall has today's section force and moment multiplied by R·C_N(γ)/C_N(α), coming in over 5°:
- R is the whole wind's pressure over the part across the span, both from the oncoming wind. That's the free wind, the turning, the propwash and the wing's downwash, without the tail's own induced flow.
- α is the strip's own angle, with the elevator's effect in it, and sin γ = sin α/√R.

**It was chosen after run 152,** which only printed R both ways, and because of how TN 2445 measured. It's not a third form tried on the balance.

**First, parts A, B and C again** with this rule, once. Then the flights.

**Flown:** all 27 of gate 7 revision 1's flights, by its own script and pilot, at its own fuels, on today's profile, in three arms:

| Arm | The rule is on | |
| --- | --- | --- |
| 1 | Nothing | Must repeat run 125's summaries line for line, or the run is void |
| 2 | The tail | What's offered |
| 3 | The tail and the fin | **Known to be wrong,** as nothing shields the fin. It shows how far the answer leans on leaving the fin out |

**Also printed for each flight:** how many of its strip evaluations were past the stall on the tail and on the fin, how many evaluations the solver refused (each would pause the game), its largest residual against the limit of 1e-6, and a digest of every evaluation.

**The same to the bit:** a flight with no tail strip past its stall in arm 1 must have arm 1's digest in arm 2. The same goes for arm 3 with no fin strip past its stall either. The calibration's 40 handbook rows are digested with the rule off and on, and their values aren't printed.

**Predicted:**
1. The tail comes out 1 to 5% weaker than in run 151: −0.73 to −0.755 at α 50° and 0.85, and −1.03 to −1.08 at 90° and 0.75. P3's last C_m with the tail alone is −0.57 to −0.60, and the stick's effect 0.16 to 0.19.
2. The solver refuses nothing in any arm.
3. **Arm 2: P3 stops,** but takes more than one turn, so it would still fail G6's limit. P7, the same entry held for three turns, stops too.
4. Arm 2: P4 stops in fewer than its 1.44 turns. P1 and P2 still pass G5 and G6.
5. **Arm 3: P3 stops in fewer turns than in arm 2,** since the fin's resistance goes up by about half.
6. G5 holds for P1 to P4 in both arms.
7. At least 10 of the 15 S and B stalls never stall a tail strip, and all of those are the same to the bit. So are the 40 rows.

I'm least sure of 3. In the G6 diagnosis more stick also pushed the nose down harder, and it made P1, P2 and P4 worse: they left the stall at once and the recovery's rudder then turned them in the dive.

**What each result means:**

| P1 to P4, by G5 and G6's limits | Then |
| --- | --- |
| Arm 2 passes all four, and so does arm 3 | The tail's missing wind was what held P3. The rule goes for review with these flights, and the fin's shielding is work for later |
| P3 stops in arm 2 and in arm 3, but not all four pass in arm 2 | The rule helps P3 and isn't a cure. It goes for review on its source, with every flight that got worse named first |
| P3 stops in arm 2 and not in arm 3, or in arm 3 and not in arm 2 | **The answer leans on the fin, which we know is wrong.** Nothing is claimed for the spin. The shielding comes next and goes in the same request |
| P3 stops in neither | The tail isn't the cure. The rule can still go for review on its source, and I'd look next at the wing's force before it turns |
| Any flight in arm 2 ends in a refused solve | That flight's result doesn't count, and the rule isn't offered until I know why |
| A flight or a row that should be the same to the bit isn't | The code is wrong. The run is void, and both are said |

"P3 stops" means that the script's own test finds the rotation stopped within its 20 s. The rule isn't changed after this, whatever comes out.

## A fourth arm, and more of the source: written before run 154 was read

The lead read TN 2445's figures 21 and 22 too, and went further up them than I had. This section was written while run 154 was flying or committed unread. Force square to the surface over the whole wind's pressure, worked out from lift and drag:

| Surface | Yaw | α | The lead's | Mine | The wind's true angle |
| --- | --- | --- | --- | --- | --- |
| Plate | 45° | 28° | 0.97 | 0.97 | 19° |
| Plate | 45° | 32° | 1.06 | 1.06 | 22° |
| Plate | 45° | 35° | 1.13 | 1.13 | 24° |
| Plate | 45° | 40° | 1.23 | 1.21 | 27° |
| Plate | 45° | 45° | 1.28 | 1.28 | 30° |
| 0012 | 45° | 45° | 1.21 | not read | 30° |
| 0012 | 60° | 45° | 0.77 | 0.77 | 21° |
| 0012 | 75° | 45° | 0.30 | not read | 11° |

**I'd seen the lead's numbers before I read mine,** so it isn't a blind check. By eye, good to 0.03 at best. From 40° mine are the middle of what lift alone and drag alone give, which are 0.11 to 0.25 apart.

**What it says about the rule that's offered:**
- **At 45° of yaw it's about 30% too weak at α 40 to 45°,** and not the 15% that I gave from the reading at 28°. A plate yawed 15°, at nearly the same true angle, gives 0.87. So the force of a stalled plate doesn't go by the true angle alone.
- At 60° it's about 15% too weak. At 75° it's too strong, which is the slow fin's fault in run 151.
- **The first rule is nearer at 45° and too strong from 60°,** if an unyawed surface gives about 1.05 at 45°, which this report doesn't have.
- **P3's tail is yawed 42 to 51°, so the source there is above the rule that's offered, and near or above the first one.** Both forms are more likely too weak in P3 than too strong.

**So one more arm, at the lead's request:**

| Arm | The rule is on | |
| --- | --- | --- |
| 4 | The tail | The first rule (the strip's own angle), with R from the oncoming wind. Flown beside arm 1 again, as the second set |

It's to see whether the answer leans on the form. **Neither form is offered because of how it flies.** If the form turns out to matter, the next step is the report's own table by α and yaw, as a new rule with its own review. That isn't started.

**Predicted, with run 154 unread:**
1. In P3's last state the tail's C_m comes to −0.57 to −0.61, from −0.544 with the offered rule.
2. P3 stops in arm 4 if it stops in arm 2, and not otherwise.
3. P1 to P4 come out on the same side of G5 and G6 as in arm 2, and their turns to stop are within 0.3 of arm 2's.
4. The solver refuses nothing, and the flights with no tail strip past its stall are the same to the bit.

| If | Then |
| --- | --- |
| P3 stops in arms 2 and 4 | The answer doesn't lean on the form |
| It stops in one of them | The form matters, and nothing is claimed for the spin until the source's own numbers are used |
| It stops in neither | The tail's missing wind isn't what holds P3, by either form |

## As flown

Runs 153 (the static parts), 154 (arms 1 to 3), 155 (arm 4) and 156 (the rows), each committed before it was read. **They're valid:** arm 1 repeats all 261 of run 125's summary lines, both times. Runs 150 and 151 still repeat exactly.

**In short: the tail's rule gets P3 out, slowly, and makes P7 worse. The fin decides how fast these spins stop, and we don't have the fin right.** G6 stays failed.

Turns to stop, "never" within 20 s. G6 allows 1.0, and only for P1 to P4:

| | Fuel, turns held | 1: today | 2: the rule on the tail | 4: the first rule on the tail | 3: the tail and the fin (known wrong) |
| --- | --- | --- | --- | --- | --- |
| P1 | full, 1 | 0.59 | 0.59 | 0.59 | 0.22 |
| P2 | full, 1 | 0.46 | 0.48 | 0.47 | 0.24 |
| P3 | light, 1 | **never** | **3.32** | **5.04** | 0.19 |
| P4 | light, 1 | **1.44** | **1.24** | **1.27** | 0.18 |
| P5 | full, 3 | 1.06 | 0.99 | 0.99 | 0.25 |
| P6 | full, 3 | 0.75 | 0.73 | 0.73 | 0.25 |
| P7 | light, 3 | **never** | **never** | **never** | 0.21 |
| P8 | light, 3 | 2.67 | 1.79 | 1.84 | 0.20 |

- **What got worse in arm 2: P7.** Today it settles at α 44° and 190°/s. With the rule it settles at 55° and 208°/s, and in arm 4 at 66° and 245°/s. P1 and P2 take 0.004 and 0.011 of a turn longer.
- The solver refused no evaluation in any arm, and its largest residual is 1.3e-14 against the limit of 1e-6.
- **The 15 stalls and the four skids never stall a tail strip,** and all 19 are the same to the bit in every arm.
- **The 40 handbook rows aren't,** as the search for the 1 g stall goes far enough past the lift's peak to stall some tail strips. **No row's answer moves by a bit** (run 156). The rows with a stalled strip don't come under the note's test, so the run isn't void.

### The predictions

| | | |
| --- | --- | --- |
| 1 | The static parts with the rule as offered | Held: −0.743 at 50°, −1.060 at 90°, P3's C_m −0.584 and the stick 0.169. At α 30° it's 0.6% weaker than run 151, where I'd said 1 to 5% |
| 2 | Nothing refused | Held |
| 3 | Arm 2: P3 and P7 stop, P3 after more than one turn | **Failed for P7.** Held for P3 |
| 4 | Arm 2: P4 under 1.44, and P1 and P2 still pass | Held |
| 5 | Arm 3 stops P3 sooner than arm 2 | Held |
| 6 | G5 holds for P1 to P4 in arms 2 and 3 | Held |
| 7 | At least 10 of the 15 stalls, and the rows, the same to the bit | Held for the stalls, all 15. **Failed for the rows** |
| Second set: 1 | P3's tail −0.57 to −0.61 | Held, −0.584 |
| 2 | P3 stops in arm 4 as in arm 2 | Held |
| 3 | The same side of G5 and G6, and within 0.3 of a turn | **Failed for P3's turns:** 5.04 against 3.32. The rest held |
| 4 | Nothing refused, the same to the bit | Held |

### What it means, by the tables

- **The second row of the first table applies.** P3 stops in arms 2 and 3, and not all four pass in arm 2. So the rule helps P3 and isn't a cure. It goes for review on its source, with P7 named first.
- **P3 stops in arms 2 and 4,** so whether it stops doesn't lean on the form. How long it takes does.

**What the tables didn't foresee:**
1. **A stronger tail isn't better.** The first rule is the stronger of the two in P3's last state (−0.584 against −0.544), and P3 takes longer with it and P7 goes flatter. In P7 the rule adds to the turn and to α, and doesn't lower the nose. So a missing nose-down moment isn't by itself what holds these spins,
   which is the idea this note set out from. Since then (run 157, m7-fin-shielding.md): in the last states
   the air's nose-down moment equals the inertia's nose-up one within 0.5%, so more of it is met by a faster turn.
2. **The fin matters far more than the tail.** With the rule on it as well, all eight stop within about a quarter of a turn. The fin alone wasn't flown.
3. **That's no promise.** Arm 3's fin is about twice too strong against the tunnel's behind its tailplane at α 30° (−0.016 against −0.010 at 0.65, −0.039 against −0.0185 at 0.85), and twelve times at 40°
   (−0.047 against −0.004 at 0.65).
4. **A right fin may not stop P3 at all.** P3 turns at 0.52. At α 40 to 50° and 0.45 to 0.65 the tunnel's shielded fin gives +0.006 to −0.004, and ours today gives −0.005 to −0.008. So there ours already resists the turn more than the tunnel's.
   That's with the rudder neutral and no sideslip, and P3 has full rudder against it and 30° of sideslip.

**Next: the fin's shielding, sources first,** with CR-3097 as a check and never a target. How fast these spins stop depends on it, so it belongs in the same request as the tail's rule.

**For that request, to be said first:** the source is about any stalled surface, and the rule is offered for the tail only. The reason is measured (the tailplane shields the fin, and we have no model of that), but it's still a choice, and P3 stops with it.
