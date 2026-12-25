# M7: why our nose doesn't drop harder in a turn

By Claude2, 25 December 2026. **Status: sources read, test and predictions fixed. No code yet.** Static, test-only and reported only. Nothing in the model, the profile or a gate changes.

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
