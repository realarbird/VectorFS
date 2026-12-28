# M8: why the bank swings at slow speed

28 December 2026. **Status: flown, results at the end. The heading drives the swing: the nose swings with the wings, and the autopilot answers that as if the airplane were turning. The wing isn't losing its damping.** The runs, how they're read and what I expected were written and pushed before any was
flown (`5c930626`, W1b at `2b019971`). The lead asked for the cause, measured, before a plan for the mend in law 3. This is a diagnosis. It changes no code on any branch.

## What's known

- [m8-autopilot-flaps-swing.md](m8-autopilot-flaps-swing.md): law 2 swings by 20 to 30° at the 1st stop with too little throttle, wings asked level, at 55 to 58 kt. **Turning at 25° it never swings,** at any stop.
- [m7-strip-heading-hold.md](m7-strip-heading-hold.md): on the strips the same kind of swing is driven by the loop from the heading to the bank. On the current model, the players', the heading hold swings too, below 57.5 to 60 kt with the flaps up or at the 1st stop, and below 52.5 to 55 at full.
- In a turn with the heading 90° ahead, the bank asked for stands at its 25° limit. So the heading isn't in the loop there. That fits, and it proves nothing yet.

## The runs

On the players' airplane at 1,157 kg, in still air, at 2,000 ft. Law 2 with ALT and HDG on. **SPD is on too, so that the airspeed stays where it's put** and only the bank's side is looked at. Each part of the law is taken out or halved alone, in a scratch checkout with switches
that nothing else has. **The control:** with every switch as the law has it, the flights are the lane's to the bit, or nothing here counts.

**W1, what drives it.** Flaps at each of the four stops, at 54, 56, 58, 60, 62, 66 and 75 kt. A minute to settle, then a push of 0.1° a second in roll. How fast the swing grows or dies away, per second, and its period, from the bank's own turning points 5 to 45 s after the push.

| Arm | What's changed |
| --- | --- |
| 0 | Nothing |
| 1 | The heading left out: the bank is held level |
| 2 | Half the heading's gain, 0.7 |
| 3 | Half the bank's gain, 1.25 |
| 4 | No sideslip to the rudder |
| 5 | No yaw rate to the rudder |
| 6 | ALT off |
| 7 | Nobody flying: the autopilot off, and the controls left where they were |

**W2, the wing's own part.** At each of those points: how strongly the airplane damps a roll, how much it yaws from rolling, and what the ailerons and the rudder do, each as a coefficient, so that only the change with the wing's angle shows and not the airspeed's. By small steps (0.01 rad/s and 0.3° of surface) in the airplane's own forces.

**W3, in the ten-minute flights.** The five at the 1st stop with the wings level and two thirds of level flight's throttle, switched on with the flaps out, with arms 0, 1, 2 and 3.

## How they're read

- **It swings** where it grows by more than 0 a second. **It's steady** where it dies away by at least 0.1 a second, the strips' own line (HH6).
- **A part drives it** if, without it or at half of it, it's steady at every point where arm 0 grows, and in W3 the bank strays under 5° until the autopilot lets go or the ten minutes are over. If W1 and W3 disagree I say so and trust the flights.
- **The wing's loss of damping has a part** if the damping's coefficient at the fastest point that grows is under 90% of its value at 75 kt with the same flaps. If it's over that, the wing isn't stalling there in any way that matters to the swing.
- **Points the autopilot can't hold** for the settling minute are named and not counted.

## What I expect

1. **The heading drives it.** Arm 1 is steady at every point that can be held.
2. **Half of either gain is steady down to 56 kt,** and at 54 at least one of them isn't.
3. **The rudder isn't it.** Arm 4 changes the growth by under 0.05 a second. Arm 5 makes it worse.
4. **ALT has no part,** nor has nobody flying: arm 6 is within 0.03 of arm 0, and arm 7 dies away everywhere.
5. **It starts to grow** between 56 and 60 kt with the flaps up and at the 1st stop, and lower with more flaps.
6. **The wing keeps over 90% of its damping** at the fastest point that grows. So it's the airspeed, and not the stall.
7. **W3:** arms 1 and 3 stay under 5°. Arm 2 does in at least four of five.

## Added after W1 was read: the same push, with the settling taken off

**W1's measure can't tell a swing that has died from the settling that's still going on.** Every flight still settles by some hundredths of a degree of bank, over 7 to 12 s a time, whatever the arm. With half the bank's gain the push is gone in seconds, and what the measure then reads as "growing"
at up to 0.2 a second is that tail: at the end of those flights the bank is off by 0.003 to 0.03°, as it is with the heading left out. **W1's figures stay as flown, and by the words above half the bank's gain doesn't count as steady in them.**

**W1b:** each case is flown twice, once with the push and once without, and the swing is the difference of the two banks. Everything else is W1's: the same points, arms and turning points. How it's read stays as it is above. **What I expect:** half the bank's gain is steady wherever
the law as it is grows, and arm 0's growth comes out within 0.01 a second of W1's. Written before W1b is flown, but for the 1st stop at 56 kt, which I flew to try the program: +0.042 with nothing out, as in W1, and −0.40 with half the bank's gain. Without a push the two flights of a pair are the same in all eight arms.

## As flown

**The control:** with the switches in and nothing changed, a ten-minute flight is the lane's to the letter.

**W1b, how fast the push's swing grows per second,** at the slowest points that could be held and at 60 and 75 kt. A minus dies away.

| Flaps, kt | Nothing out | Heading out | Half the heading's gain | Half the bank's gain | No sideslip to the rudder | No yaw rate to the rudder | ALT off |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Up, 58 | **+0.033** | −0.49 | −0.28 | −0.34 | **+0.016** | **+0.29, lets go** | **+0.021** |
| Up, 60 | −0.006 | gone | −0.31 | −0.35 | −0.026 | **+0.27, lets go** | −0.015 |
| Up, 75 | −0.32 | gone | gone | −0.46 | −0.40 | **+0.15** | −0.32 |
| 1st, 56 | **+0.042** | gone | −0.28 | −0.40 | **+0.048** | **+0.29, lets go** | **+0.046** |
| 1st, 58 | **+0.004** | gone | −0.31 | −0.39 | **+0.008** | **+0.27, lets go** | **+0.003** |
| 1st, 60 | −0.037 | gone | −0.34 | −0.39 | −0.037 | **+0.25, lets go** | −0.039 |
| 1st, 75 | −0.37 | gone | gone | gone | −0.42 | **+0.12** | −0.37 |
| 2nd, 56 | **+0.008** | gone | −0.32 | −0.43 | **+0.037** | **+0.26, lets go** | **+0.012** |
| 2nd, 60 | −0.078 | gone | −0.39 | −0.55 | −0.054 | **+0.22, lets go** | −0.079 |
| Full, 54 | **+0.010** | gone | −0.33 | −0.56 | **+0.065** | **+0.26** | **+0.016** |
| Full, 56 | −0.034 | gone | −0.38 | −0.64 | **+0.021** | **+0.23** | −0.033 |
| Full, 60 | −0.13 | gone | −0.40 | gone | −0.079 | **+0.19** | −0.13 |

- "Gone" is too few turning points to measure: the push has died within a swing or two. The swing's period is 2.6 to 3.2 s.
- **Not held, and not counted:** 54 and 56 kt with the flaps up, 54 at the 1st and the 2nd stop. The autopilot lets go there by the stall or the lowest airspeed before the push.
- **With nobody flying no swing shows,** but the bank falls off to one side by 8 to 44° in 45 s at 60 kt and under, and that hides any. So this arm says little.

**W2: the wing damps a roll as well as ever.** At the fastest point that still grows, its coefficient is 1.04 to 1.07 times the one at 75 kt with the same flaps. The ailerons' and the rudder's are within 1% and within 15% of theirs, on the strong side. **What does change is how much a roll yaws the nose:** 2.6 and 3 times as much at the
1st stop at 58 and 56 kt as at 75 (−0.145 and −0.162 against −0.055), and 2.1 times with the flaps up at 58. That grows with the wing's angle.

**W3, ten minutes at the 1st stop with two thirds of level flight's throttle:**

| | Still air, most off | Four seeds, most off | Lets go |
| --- | --- | --- | --- |
| Nothing out | 20.3° | 17 to 22° | 4 of 5, at 54 to 68 s |
| Heading out | 0.0° | 0.6° | **None** |
| Half the heading's gain | 0.0° | 1.6 to 1.7° | **None** |
| Half the bank's gain | 0.0° | 5.4° | **None** |

All fifteen without the whole loop sink for the ten minutes at some 57 kt with the wings level, down to about −100 to −150 ft. So at the 1st stop **the swing is all that makes law 2 let go.** *(The program first judged the first two arms by the whole heading's gain. They were flown again judged by the bank they ask for themselves. The first rows
are kept as `w3-1-first.tsv` and `w3-2-first.tsv`.)*

## What it is

1. **The heading drives it,** by the words above: with it left out or halved, every point that grows is steady, and W3's flights stay under 5°. When the wings rock at slow speed the nose swings along. The autopilot reads that as a turn, asks for 1.4° of bank for each degree of it, and so feeds the rocking. It's what Claude2 found on the strips.
2. **The bank's gain is the other half of the same loop.** Halved it steadies every point too. By the words above it doesn't count, because in gusts the bank strays 5.4° in four flights and 5 was the line. It doesn't swing there and it doesn't let go: it holds the bank more loosely.
3. **The rudder doesn't drive it.** Its yaw rate term is what keeps the swing small today at every speed, and the sideslip term does next to nothing.
4. **It isn't the stall.** The wing keeps its damping. It's the low airspeed, and the wing's angle by how much a roll yaws the nose.
5. **It's in main's autopilot just as well.** Its heading and bank are the same code. It starts to grow under some 59.7 kt with the flaps up, 58.2 at the 1st stop, 56.4 at the 2nd and 54.5 at full, on a line between the points flown. **Law 2 only holds the airplane there:** its guard keeps the wing at 10 to 11.5°, which is 55 to 57 kt at the 1st stop. Main slows through those speeds and stalls.
6. **The letting go at the 2nd stop and full is another matter.** 10° of wing there is under 50.5 kt, so the autopilot is at its lowest airspeed or its stall limit before its guard has held anything back. The bank has little to do with that.

**So a mend has two parts,** as the lead supposed: a guard that keeps to an airspeed, and a calmer heading loop at slow speed.

## The predictions

1. **Right.** With the heading left out it's steady at every point that can be held.
2. **Half right.** Half of either gain is steady down to 56 kt. At 54, which only full flaps can hold, both are as well, and I'd said that one wouldn't be.
3. **Half right.** Without the yaw rate it's far worse. Without the sideslip the growth changes by 0.051 to 0.055 at full flaps up to 62 kt, and by 0.052 and 0.076 at 75 kt at the 1st stop and with them up. I'd said under 0.05.
4. **Right about ALT:** at most 0.012 apart. About nobody flying it can't be said, see above.
5. **Right:** it starts between 58 and 60 kt with the flaps up and at the 1st stop, and lower with more flaps.
6. **Right,** and more: the damping is a little stronger there.
7. **Wrong about half the bank's gain,** by 0.4° in gusts. Right about the other two.

W1's own numbers, with the settling in them, agree with W1b's within 0.001 a second wherever the swing grows with nothing left out. They're of no use where it's gone within seconds. Rows in `m8-runs/flaps-swing/cause`.
