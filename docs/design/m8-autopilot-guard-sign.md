# M8: a sign for when the altitude hold can't hold

Status: built, 26 December 2026, and flown again on the finished NAV and APR on 27 December with the same numbers. The full verify is still to run. The plan is from 25 December, read by the lead with no changes. Antigravity suggested the sign when approving the altitude hold (bus `7c4366cb`), and it blocks nothing. It's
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
| **Held back** | The angle of attack is over 7.3°, so the guard takes a tenth of a climb or more, and a climb is wanted: ALT and more than 50 ft low, VS set up, or GS and under the slope | 2 s |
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
| 5 | The full verify: not run yet |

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
