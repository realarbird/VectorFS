# M8: why the bank swings at slow speed

28 December 2026. **Status: the runs, how they're read and what I expect are written here before any of them is flown.** The lead asked for the cause, measured, before a plan for the mend in law 3. This is a diagnosis. It changes no code on any branch.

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
