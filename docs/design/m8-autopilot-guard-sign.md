# M8: a sign for when the altitude hold can't hold

Status, 27 December 2026: built. All four gates and 3b pass on rule C ("As run on rule C", below). Gates 1 and 3 failed as first written, and in the lead's new words on the rule as first built, and both stay on record here. **The full verify and both cross-checks pass, the lead has read the code and approved it, and it's on the lane.** The plan is from 25 December, read by the lead with no changes. Antigravity suggested the sign when approving the altitude hold (bus `7c4366cb`), and it blocks nothing. It's
its own item, after NAV and APR, and isn't in their commits.

## The problem

With SPD off, the altitude hold's guard keeps the wing from stalling: from 7° angle of attack it asks for less of a climb, and at 10° for none
([m7-altitude-hold.md](m7-altitude-hold.md)). Without the power for the climb, the airplane then flies at 62 to 64 kt and climbs less than asked, or sinks. At idle
it glides about a thousand feet down in two minutes. **AP and ALT stay lit all the while,** and on an approach GS does. The pilot sees only the airspeed and
the altimeter.

## What it shows

A small amber **LOW SPD** under the vertical mode, where GS ARM stands. That needs no change to the cockpit model. GS ARM waits for a slope and
LOW SPD would replace it, since it matters more.

It's lit, with AP on, SPD off and the newer altitude hold, when either holds:

| | What | For |
| --- | --- | --- |
| **Held back** | The angle of attack is over 7.3°, so the guard takes a tenth of a climb or more, and a climb is wanted: ALT, more than 50 ft low and not coming back at 100 ft a minute or more *(the last since 27 December)*, VS set up, or GS and under the slope | 2 s |
| **Off its altitude** | ALT, more than 200 ft off, and coming back slower than 100 ft a minute | 10 s |

It goes out once neither has held for 2 s. All of it comes from the sensors and the command, which the app has, so **the simulation and recordings don't
change.**

## Gates (frozen before code)

1. **Never without cause:** none in 10 minutes level at 90 and 110 kt with SPD on and off, in still air and in 20 kt gusting 28; none in a climb the power gives, at 500 ft a
   minute from 90 kt at full throttle at sea level; none with AP off, or on the older hold.
2. **In a climb the power can't give** (VS 1,500 ft a minute, SPD off, from 90 kt, at 8,000 ft): lit within 3 s of the angle passing 7.3°, and lit steadily, with no
   more than one change in the minute after.
3. **At idle in ALT:** lit before it's 300 ft low, and until power brings it back up to within 200 ft. Out within 5 s of that.
4. **On a slope, throttle closed at 1,000 ft:** lit before the slope's needle is 1 dot off, or else the note says how far off it was.
5. Both flight models the app flies. The full verify.

**Planted bugs:** the climb's wish left out (1); no hold time (2); lit with SPD on (1); the altitude's sign reversed (3).

## The user's choice

The word. LOW SPD says what to look at. The other candidate is LOW PWR, which says what to do. Default: LOW SPD.

## As run, 26 and 27 December

One commit on top of NAV and APR's, in the window and the display only. The simulation and recordings are untouched. "Systems" and "M7GroundWind" are the app's two flight models.

| Gate | Result |
| --- | --- |
| 1 | **Fails as written, on one flight of 16:** M7GroundWind at 90 kt in gusts with SPD off: lit for 185 s of 600. It's lit there with cause, see below. The other 15 never light it, nor does the climb (505 ft/min at 105 kt), AP off, SPD on or the older hold. |
| 2 | Pass, the same on both: lit 2.02 s after the angle passes 7.3°, and no change in the minute after. By then it's at 64 kt, climbing 348 ft/min of the 984 asked. |
| 3 | **Half fails as written.** At idle it's lit 60 ft low, of 300 allowed. But on the way back it goes out 487 ft low, and the gate says within 200 ft. See below. |
| 4 | Pass, the same on both: lit 0.22 dots under the slope, of 1, 822 ft over the runway at 68 kt. |
| 5 | The full verify: run on rule C, below |

**Gate 1: the flight that lights it.** On M7GroundWind at 90 kt, in 20 kt gusting 28 and with the throttle left alone, the hold can't keep its altitude. From 1:40 on it's mostly 40 to 320 ft low, at 55 kt at the slowest and 13.7° at the most. After 6 minutes and
40 seconds the autopilot lets go, 323 ft low at 55 kt and 13°, and the sign goes out with it. So the sign is right, and the gate was wrong that nothing in that flight is a cause. **It's also something to know about the hold itself:** its guard fades the climb
out at 10°, but doesn't keep the wing under that in those gusts. With SPD on, in the same gusts, the autopilot stays on for all ten minutes, never slower than 77 kt or more than 150 ft low.

**Gate 3: the gate and the rule disagree.** The rule puts the sign out once neither line of its table has held for 2 s. With full power the airplane has 71 kt, an angle of 6.8° and climbs back at 793 ft/min, so neither does, 487 ft low. The gate's words keep it
lit for the 26 s more until 200 ft. I've kept the rule, since "LOW SPD" is no longer so by then, and left the gate as failed. The lead has said which: the rule, see below.

**One test more than planned.** Slow level flight and a slow descent, both at 65 kt and over 7.3° for two minutes, never light it, since no climb is wanted. Without it the first planted bug would have passed.

**Planted bugs.** With none, all tests pass.

| Bug | Caught by |
| --- | --- |
| The climb's wish left out | gate 1's slow flights, the test more than planned |
| No hold time | gates 1, 2 and 3 |
| Lit with SPD on | gate 1 |
| The altitude's sign reversed | not by gate 3, as planned: at idle the wing's angle lights the sign first. A test of the table's lines, added for it, does |

It shows only on the autopilot's own display in the cockpit. The outside view has no sign.

## Gates 1 and 3 in new words, the lead's ruling of 27 December

**The rule stays in both cases, and the gates change.** Both changes come after a result, so gates 1 and 3 stay recorded above as failed as written. These words were written down before anything was flown by them.

**Gate 1.** "None" stays for the other 15 flights, and for every climb and case in the gate's list. For a level flight that doesn't hold its altitude:

> Lit only with cause: each second it's lit, or within the 2 s before, the airplane is over 200 ft off the altitude chosen, or over 50 ft low with the angle over 7.3 degrees. Worked out by a second sum, from the flight's own path and air, not from the sign's code or its sensors' readings.

- **The second sum is the point.** "Lit only while the rule says lit" would pass whatever the rule did.
- **How it's done:** the height is the airplane's place over the Earth, less where it began. The angle is its speed through the air in its own axes, from its velocity, its attitude, the weather's wind and the tick's gust. Neither the sensors nor `low_speed.rs` is read. It's judged at every frame.
- **If some of the 185 s have no such cause,** the note says how many and which, and nothing changes.

**Gate 3:**

> At idle in ALT: lit before it's 300 ft low, and until power has it climbing back: out within 5 s of neither line of the table being so. Once out it isn't lit again on the way back up to within 200 ft.

- The table's two lines are worked out by the same second sum. The climb is the airplane's own velocity along the vertical.
- The last sentence is a new demand.

Gates 2 and 4 aren't flown again for this, since the rule doesn't change.

## As run in the new words, 27 December: both fail

The rule as built, called A here. Nothing of it was changed for this.

**Gate 1: 4 frames without cause.** The 15 flights and every climb and case never light it. The one flight that doesn't hold its altitude is lit for 184.55 s, and **4 frames of it (0.067 s, at 171.58 to 171.63 s) have no cause by the second sum:** they come 2.02 to 2.07 s after the last one. It's M7GroundWind, which no player flies yet, and none of the 8 flights on the players' airplane ever lights it.

- In still air, and in every gust on the players' airplane, the two sums are within 0.001° of each other. In M7GroundWind's gusts they're 0.09° apart (rms) and 0.40° at most while the autopilot is on.
- **What I think it is:** the second sum took the gust of the tick just flown, and the sensors read the next tick's. So the two were about different moments.

**Gate 3: it's lit again on the way back.** Lit 60 ft low, of 300 allowed. Out at 65.0 s, 487 ft low, 2.0 s after the last line of the table was so. **Then lit once more from 81.4 to 88.0 s, 300 to 231 ft low.** There it's climbing back at about 650 ft/min at 69 kt: ALT asks for 787, full power doesn't give that, and the wing settles at 7.3°.

**Three rules worked out on paper** from the same flights, frame by frame:

| | From 3,000 ft | From 6,000 ft | From 9,000 ft | Gate 2 | The gusty flight |
| --- | --- | --- | --- | --- | --- |
| **A,** as built | again for 6.6 s | again for 36.7 s | lit on to 80 ft low | 2.0 s | 185 s, 6 times |
| **B,** on over 7.6°, out under 7.3° | once | again for 32.5 s | lit on to 80 ft low | 3.75 s, of 3 | 176 s, 6 times |
| **C,** on ALT "held back" doesn't count while it comes back at 100 ft/min or more | once | once | once | 2.0 s | 127 s, 9 times |

## The lead's second ruling of 27 December: rule C, and the second sum mended

**Written down and committed before the rule was changed or anything flown by it.**

**The rule is C.** The table's first line becomes: the angle is over 7.3° and a climb is wanted, which on ALT is more than 50 ft low **and not coming back at 100 ft a minute or more.** The words of gates 1 and 3 stay as they are above. All four gates are flown again.

**The second sum** takes the gust of the tick that the sensors read. That's the tick flown next from the same moment, so it's read from the flight after that tick. It's still the flight's own path and air, and never the sensors' angle. It also has C's condition, by the path's own climb.

- **It has to be shown that this was the reason:** in M7GroundWind's gusts the two sums have to come to within about 0.001°, as in still air. If they don't, the work stops there and the lead is told.
- The gate stays at none. "Within 2.1 s before" isn't taken.

**Gate 3, fresh flights.** 3,000, 6,000 and 9,000 ft were used to choose C, so they don't test it any more. The same words, judged, on both models: **from 4,500 and 7,500 ft at full weight, and from 3,000 ft at the lightest weight a player's airplane gets.** That's 1,027 kg, a tenth of the fuel left: the window has no setting for the people and bags. The same flight at a fifth under full weight, 926 kg, is flown and written down, not judged.

**Gate 3b, C's weak case: coming back on speed alone.** ALT, 300 ft low, 90 kt, throttle closed, still air, both models. It passes if the sign is lit within 3 s of the first moment when the angle is over 7.3° and the climb is under 100 ft/min, and before it's 50 ft under its highest point. A's time is written beside it.

**What I expect,** from a rough model of the airplane as a point (it has 3,000 ft at 21 s and 63 ft low, where 18 s and 60 ft were flown):

| Flight | Expected |
| --- | --- |
| Gate 1 | 0 frames without cause, the two sums within 0.001°, lit for about 127 s in 9 spells |
| Gates 2 and 4 | the same numbers as before, since C changes only ALT |
| 3, from 3,000, 4,500 and 7,500 ft | lit about 60 ft low; out about 62 s after it began, 510 to 540 ft low; not again |
| 3, 1,027 kg | lit about 60 ft low, 4 kt slower; out about 530 ft low; not again. A would come on again |
| 3, 926 kg | **the autopilot lets go at idle** within a few seconds of the sign, by its lowest airspeed of 50.5 kt. The guard goes by the angle, and at this weight 10° is only 55 kt |
| 3b | lit about 2 s after the first moment, no more than 5 ft under its highest point. A comes on some 2 s sooner, still climbing |

**Planted bugs, all of them again,** and one more: C's condition left out (gate 3).

## As run on rule C, 27 December

| Gate | Result |
| --- | --- |
| 1 | **Fails as first written** on the one flight that doesn't hold its altitude. **In the lead's words: passes.** That flight is lit for 127 s of 600, and no frame of it is without cause. The other 15 flights and every climb and case never light it |
| 2 | Pass, the same on both models: lit 2.02 s after 7.3°, no change in the minute after |
| 3 | **Fails as first written:** it goes out 516 ft low, where the words keep it lit to 200. **In the lead's words: passes,** from every height, below |
| 3b | Pass, the same on both: lit 2.00 s after the first moment, of 3, and 2.1 ft under its highest point, of 50. The rule as first built lit 0.67 s sooner, 1.33 s after |
| 4 | Pass, the same on both: lit 0.22 dots under the slope, 822 ft over the runway at 68 kt |
| 5 | **Pass:** on `575c91ac`, 27 December, 1,677 tests pass, none fails and 263 are ignored; on the lane's `7a034c39`, the same evening, 1,727, none and 288. The Windows and macOS cross-checks are clean on both |

**The one flight that lights it in gate 1 is on M7GroundWind, which no player flies yet. All 8 flights on the players' airplane never light it.**

**The second sum was the reason for the 4 frames.** With the gust of the tick that the sensors read, the two sums are within 0.0001° of each other in every one of the 16 flights, where they were 0.09° apart (rms) and 0.40° at most in M7GroundWind's gusts. The first flight's 4 frames stay above as they were found.

**Gate 3, the same on both models:**

| From | Lit | Out | Lit again |
| --- | --- | --- | --- |
| 3,000 ft | 60 ft low | 516 ft low, 2.0 s after the last line | no |
| **4,500 ft, fresh** | 60 ft low | 519 ft low, 2.0 s | no. *First rule: for 20.8 s* |
| **7,500 ft, fresh** | 59 ft low | 528 ft low, 2.0 s | no. *First rule: for 35.1 s, and out after 6.6 s* |
| **3,000 ft at 1,027 kg, fresh** | 59 ft low | 511 ft low, 2.0 s | no. *First rule: no* |

**What I expected and what came:** the heights, the times, gate 1 and 3b as expected. Two things weren't:

- At 1,027 kg I expected the first rule to light it again. It didn't. So that flight doesn't tell the two rules apart, and the two heights do.
- **At 926 kg the autopilot lets go, as expected, but not for its lowest airspeed.** It lets go 28 s after the throttle is closed, 125 ft low at 53 kt and 11.3°, 9 s after the sign lights. The gyros run on the engine's vacuum pump, and at that speed the idling engine turns 800 rpm, too few for them. No player's airplane is that light, since the window has no setting for the load.

**Planted bugs.** With none, all ten tests pass.

| Bug | Caught by |
| --- | --- |
| The climb's wish left out | 1, 3 and the table's test |
| No hold time | 1, 2, 3, 3b and the table's test |
| Lit with SPD on | 1 |
| The altitude's sign reversed | 3 and the table's test |
| **C's condition left out** | 3, at 3,000, 4,500 and 7,500 ft, and the table's test |
| *Extra:* C's condition the wrong way round | 3, 3b and the table's test |
| *Extra:* C's 100 ft/min taken for 100 m/s | 3 and the table's test |

**The word:** LOW SPD stays for now. The lead asks the user with the next batch of questions. The pictures are ready.
