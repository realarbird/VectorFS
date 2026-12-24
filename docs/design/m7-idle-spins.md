# M7: why the model spins at idle

By Claude2, 24 December 2026. **Status: the first test is run and read. So is the second. Unreviewed.** With NACA's measured elevator, none of the eight idle entries spins, as
the F 172N's didn't. Five of the nine spins it did have with power are lost too, so by the table set before the run this isn't proposed as the spins' fix. Test-only. Nothing in the model, the profile or a gate changes.

With the lead's four changes every test spin stops (m7-wing-twist.md), but **the spins still start too easily:** seven of the eight entries at idle spin, and the F 172N
never did. The lead calls that the largest disagreement left, and nothing proposed touches it. This note takes it on. It also takes the pitch gap that
m7-wing-in-the-turn.md left open ("nobody has looked for its cause yet"). The fuselage is the lead's, and isn't touched here.

## The idea

A 172 at idle with the stick all the way back mushes, or drops its nose. If the model can be held deeper in the stall than the real airplane, its wing sits where roll
feeds itself (D1, m7-stall-spin-diagnosis.md), and full rudder makes a spin. So the question is **how deep the elevator can hold it.**

[NASA CR-3097](https://ntrs.nasa.gov/citations/19790021974) measured that on a model of the 172's shape, with no propeller and the center of gravity at the quarter chord, as our copy of
the F 172N has it. C_m, not turning, read by eye once to about 0.01:

| α | As built (figure A3) | No tailplane (A63) | So the tail gives |
| --- | --- | --- | --- |
| 8° | −0.07 | −0.06 | −0.01 |
| 14° | −0.20 | −0.06 | −0.14 |
| 16° | −0.36 | −0.075 | −0.285 |
| 18° | −0.475 | −0.08 | −0.395 |
| 25° | −0.50 | −0.095 | −0.405 |

- **The nose drops when the wing stalls, and the tail does all of it.** From 14 to 18° the tail adds −0.255, where its own slope before that would give −0.09.
- **The likely reason:** a stalled wing turns the air down less, so the tail meets it at a higher angle and lifts more.

**Our wing can't do that.** A stalled strip's circulation is held at its peak's (`solve.rs`, the caps; m7-strip-b.md). That keeps the solve sound, and it's approved. But the downwash
at the tail is worked out from the same circulation, so it stays at its peak too.

## The test

The strips at the tunnel's angles, near the stall, against its charts. Three versions of the model: as it is, with the lead's four changes, and with the tunnel's own wing, scale and stabilizer
(m7-wing-in-the-turn.md's step 3, which is a check on the method and not a proposal). Each is run twice: with the wake as solved, and with **the wake carrying the lift its stalled strips really
have.** That's a strip's circulation times its section's lift over its peak, for the tail and the fin only. The solve and the wing never see it. It's 1 at the peak, so nothing jumps.

It prints C_m, the tail's share, the downwash, C_m with the elevator 23° down, and the angle at which full up elevator (25°) stops holding the nose up. Then C_l turning, at Ω b/2V 0.11 to
0.47.

- **The tunnel never tried the elevator up.** If 25° up gives what 23° down gave, scaled, it balances the tunnel's airplane at **about 16 to 17°.** That's an estimate and not a measurement.
- **Below α 30° the tunnel's model turned with its center of gravity 99 cm off the axis.** The report says "sideslip 0" at every rate, and doesn't say how. So C_l is printed both with no
  sideslip and with what a fixed attitude would give, and C_Y beside it to help tell which.
- **The tunnel's Reynolds number is 119,000.** Its wing stalls at 14 to 16°, at a lift of about 1.0.

The code is `m7-strip-runs/80-near-the-stall.patch`, on no branch. It goes on `ee733ded` merged with `54fb289a`, plus patches 61, 69, 72, 75 and 77.

### Predictions, before the run

**Seen already:** a check of the switch failed at α 24° on the model as it is, and printed this. The downwash fell from 5.7 to 4.1°, C_m went from −0.86 to −0.83, and the tail's part from −0.65 to
−0.61. So the tail has stalled by then too, and pushes harder than the tunnel's. Nothing else has been seen.

1. **The four changes, as solved:** from 14 to 18° the tail's C_m changes by −0.09 to −0.16, where the tunnel's changes by −0.255.
2. **With the carried wake:** at 18° the downwash falls by 5 to 20%, and the tail gives 0.01 to 0.05 more nose-down.
3. **Full up elevator holds the four changes to 18 to 24°,** deeper than the tunnel's 16 to 17°. The carried wake takes off 0.5 to 2°.
4. **C_l, the four changes, at Ω b/2V 0.11 and α 16 to 18°:** +0.02 to +0.05, against the tunnel's +0.009 to +0.015. The tunnel's own wing brings it within 0.015 of the tunnel's from 12° up.

| Result | What follows |
| --- | --- |
| 2 and 3 hold | The carried wake goes to the 20 spin entries, with predictions first |
| The four changes balance at 17° or under | The elevator isn't why it spins at idle. The idea is wrong |
| 4 fails with the tunnel's own wing | The strips' roll near the stall is wrong whatever the section, a finding against the method |

## What the first test found

Run once: `m7-strip-runs/81-near-the-stall.txt`.

| | Prediction | Result | |
| --- | --- | --- | --- |
| 1 | The tail's C_m changes by −0.09 to −0.16 from 14 to 18° | −0.147 | Right |
| 2 | Carried wake at 18°: the downwash falls 5 to 20%, the tail gives 0.01 to 0.05 more nose-down | 15%, 0.044 | Right |
| 3 | Full up elevator holds 18 to 24°; the carried wake takes off 0.5 to 2° | 22.5°, 1.75° | Right |
| 4 | C_l of the four changes at Ω b/2V 0.11, 16 to 18°: +0.02 to +0.05 | −0.022 at 16°, +0.009 at 18° | **Wrong.** The wing feeds the roll less than I said, and matches the tunnel's at 18° |
| 4 | The tunnel's own wing within 0.015 of the tunnel's from 12° up | Within 0.011, but 0.017 out at 16° | **Missed, by 0.002 at one angle** |

- **Up to 18° the roll isn't the fault.** With the four changes, C_l at the slowest turn is the tunnel's or resists more. At 20° it does feed the turn, +0.021 against +0.005. So where the
  elevator holds the wing matters.
- **The elevator holds the model far too deep,** 22.5° against the estimated 16 to 17°. The carried wake gives back about a third of that.
- **Not predicted: the elevator itself is about twice too strong.** At 8° the tunnel's C_m moves by −0.35 with the elevator 23° down. Ours moves by −0.59 as it is, and −0.75 with the four
  changes, where the tail no longer stalls first.

## The elevator's missing table

The profile gives every deflection a "large-deflection factor", and **all of them are 1**, because the source it was meant to come from was never read (m7-strip-profile.rs, `factor_tables`).
So 25° of elevator does the whole of thin-airfoil theory's work: 0.732 × 25 = **18.3° of tail angle.**

[NACA Report 688](https://ntrs.nasa.gov/citations/19930091765) (Silverstein and Katzoff, 1940) collects 17 whole tailplanes, tested alone. Its figure 26 puts the small-deflection factor at about 0.6 for an
elevator of 35 to 40% of the area with a little balance, against theory's 0.73 or so. Larger deflections do worse still. Read by eye once, at a tail angle of 9°, about where the tail sits at the stall:

| Elevator, up | Tail surface 1 (figure 1; full scale, R 1.96 million, elevator 35%) | Tail surface 2 (figure 2; R 0.61 million, 34%) | Ours |
| --- | --- | --- | --- |
| 10° | worth 5.3° | 6.2° | 7.3° |
| 20° | 10.0° | 12.4° | 14.6° |
| 25° | **11.4°** | **13.5°** | **18.3°** |

- **"Worth"** is the change in C_N over the tail's own slope with angle (0.057 and 0.068 a degree).
- **The factor is that over 0.732 times the deflection:** 0.72, 0.68 and 0.62 for tail 1; 0.84, 0.84 and 0.74 for tail 2. Tail 1 is the nearer to ours in Reynolds number. Tail 2 is the
  strongest elevator of those I read, so it's the mild case.
- **The same factor is used up and down.** The sections are symmetrical, so that's the mirror image: elevator down with the tail at −9°. It's less sure for elevator down at a positive angle.
- **At a tail angle of 0° tail 1 does less,** about 9° for 25°. One factor for every tail angle is what the definition can hold.
- **The 172's own elevator isn't in the report.** Its full travel up is 28°, where the profile stops at 25° (m7-control-travels.md). By tail 1 those 3° are worth about half a degree.

## The second test

The four changes, then each of these on top: the carried wake; tail 1's elevator; tail 2's; and tail 1's with the carried wake. First against the tunnel as before, and in the 40 handbook
rows. Then in the F 172N's 20 spin entries, all five flown. The four changes alone are the control, and should repeat `79-stabilizer-spins.txt` exactly. The code is
`m7-strip-runs/82-measured-elevator.patch`, on top of patch 80.

### Predictions, before the run

Only the ordinary tests have been run on this code: they check the tables, and print nothing.

1. **Full up elevator balances** at 17 to 18.5° with tail 1's elevator, and 19 to 20.5° with tail 2's. The carried wake takes off another 0.5 to 1.5°.
2. **Elevator 23° down at 8°** moves C_m by −0.45 to −0.55 with tail 1's. That's still more than the tunnel's −0.35.
3. **The 40 rows** move by less than 0.1 u, since they're flown at small deflections. If a stall row moves more, full up elevator is what limits it.
4. **The eight idle entries, of which seven spin now:** 5 to 7 still spin with the carried wake, 2 to 5 with tail 1's elevator, 4 to 7 with tail 2's, 1 to 4 with tail 1's and the wake.
5. **The twelve with power:** at least 9 still spin in every version. The slipstream helps the tail there, and the F 172N spun in 9 of them.
6. **Every spin still stops,** in every version.

| Result | What follows |
| --- | --- |
| Tail 1's elevator leaves 3 idle spins or fewer, and the F 172N's own power spins still happen | The measured table is proposed to the lead, with the carried wake kept or dropped on what it adds |
| It leaves 6 or 7 | The table is still better sourced than 1s, but isn't why the model spins at idle |
| It loses the power spins the F 172N had, or a spin stops stopping | That's reported beside whatever it gains, and it isn't proposed for the spins |

## What the second test found

Run once each: `m7-strip-runs/83-near-the-stall-elevator.txt`, `84-rows-elevator.txt` and `85a` to `85e`. The control repeats `79-stabilizer-spins.txt` line for line.

| On top of the four changes | Full up elevator holds | Idle entries that spin (F 172N: 0 of 8) | The F 172N's 9 spins with power, kept | Its 3 spirals called spins | As the F 172N's, of 20 | Don't stop |
| --- | --- | --- | --- | --- | --- | --- |
| Nothing (the control) | 22.5° | 7 | 9 | 3 | 10 | 0 |
| The carried wake | 20.75° | 7 | 8 | 3 | 9 | **1** (47a) |
| **Tail 1's elevator** | **16.75°** | **0** | **4** | 2 | **12** | 0 |
| Tail 2's elevator | 18.25° | 5 | 8 | 3 | 11 | 0 |
| Tail 1's and the carried wake | 16.75° | 6, but see below | 3 | 1 | 5 | 0 |

| | Prediction | Result | |
| --- | --- | --- | --- |
| 1 | Balance at 17 to 18.5° (tail 1), 19 to 20.5° (tail 2); the wake takes off 0.5 to 1.5° | 16.75°, 18.25°; 0 and 0.5° | **Wrong,** all lower than I said. The first is inside the 16 to 17° estimated for the tunnel |
| 2 | 23° down at 8° moves C_m by −0.45 to −0.55 | −0.49 | Right |
| 3 | The 40 rows move by less than 0.1 u | 0.012 u at most | Right |
| 4 | Idle spins: 5 to 7, 2 to 5, 4 to 7, 1 to 4 | 7, 0, 5, 6 | **Two of four wrong** |
| 5 | At least 9 of the 12 with power still spin | 11, 6, 11, 4 | **Wrong** with tail 1's elevator |
| 6 | Every spin stops | 47a doesn't, with the carried wake | **Wrong** |

### How near the line they are

The rule calls a turn of 24°/s with the warning on a spin. So after reading the results I printed each entry's state (patch 86; `87a`, `87c`, `87e`). **This was chosen after the result, and predicted
nothing.**

- **The model was departing before the rudder.** At idle with the four changes, all eight entries reach the stick's stop already rolling and turning, at 53 to 152°/s and 76 to 87 kt. The pull alone does it. With tail 1's
  elevator all eight reach it with the wings level, not turning, at 49 to 50 kt. This is finding A, "a wing drops by itself at idle" (m7-stall-spin-diagnosis.md), and **the elevator's strength explains it.**
- **The idle entries then mush, as a 172 does.** After 7 s of full rudder α is 13 to 15°. Three of the eight still turn at 20 to 21°/s, near the rule's 24. They're turns and not spins, but the label has little room.
- **That's all the last row's six "spins" are:** 25 to 29°/s, at α 12.5 to 14°, and out of it in no time.
- **With power most entries still break before the rudder,** in all three versions printed. The pull starts near 50 kt, and most reach the stop at 63 to 94 kt, some banked by up to 122°. Some are later upside down. So those
  twelve depend on which way the airplane happened to fall, and neither the 4 nor the 9 says much about spins.
- **These flights aren't the record's.** My handoff of 22 December says not to fly the 20 entries again without review. That's about the estimates' recorded run (m7-calibration-gates-rerun.md, section 7),
  which stands. These fly the same script on changed test models, reported only, as the lead's runs 71 to 79 did.

## Corrected later on 24 December: tail 1's elevator is probably too weak

I went looking for better sources before anything was chosen (m7-control-factors.md). **Two more NACA reports, on the tail's own section, put full up elevator at about 13.2° of tail angle,** not tail 1's
11.4°. So ours is about 1.4 times too strong, not 1.6.

- **That's nearer tail 2's elevator, 13.5°, and tail 2's left 5 of the 8 idle entries spinning.** So "none of the eight spins" belongs to the weakest elevator I found, and not to the likeliest one.
- **What still holds:** the factors of 1 are wrong, and a weaker elevator helps at idle. But it probably doesn't cure the idle spins alone. The new numbers haven't been flown.
- **I also compared both tails with our own elevator's theory (0.732), not with their own.** Against their own, tail 1 keeps 0.64 and tail 2 keeps 0.77. What was flown is as the table says.

## What follows

By the table: tail 1's elevator loses power spins that the F 172N had, so **it isn't proposed as the spins' fix.** What stands without that:

1. **For the lead and Antigravity: the elevator's factors need a source, and Report 688 is one.** 1 everywhere is a placeholder. It gives the elevator 1.6 times the effect of a full-scale tail at full travel, and twice the
   tunnel's. The change barely moves the handbook rows, so the calibration won't find it. It belongs before the air file is frozen. **Which tail to use is a choice to make on the tails, not on the spins.**
   Tail 1 is the nearer in Reynolds number. A second reading of both figures should come first; these are one reading, by eye.
2. **The rudder's and ailerons' factors are 1 for the same reason.** Nobody has checked them against a source. The rudder's matters for stopping a spin.
3. **The carried wake is dropped.** It matches the tunnel's nose-drop better, but it doesn't stop an idle spin, and it keeps one spin from stopping.
4. **The power entries wait for the second script** (`29a6e8d4`, in review), which starts the rudder with the elevator 23% of the way back, before anything has departed. It should be flown with and without tail 1's
   elevator, predictions first. Until then nothing here says whether the measured elevator is wrong with power. *Later on 24 December:* it's approved,
   and has flown once at the estimates as they are (m7-stall-spin-diagnosis.md, "Part 2's results"). The measured elevator hasn't flown on it. That's asked there.
