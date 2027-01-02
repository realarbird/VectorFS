# M8: law 3 keeps the wing from the stall with SPD off, and the wings calm

**Status, 2 January 2027: built and flown, and the lead has reviewed the code (`m8-autopilot-law-3-review.md` on the lane). SO2, SO3, SO5, SO6, SO7, SO10 and SO15 pass. SO8 fails as worded and the lead accepts it. SO4 fails in 4 of 80 flights, and the lead accepts that too. SO11 fails as worded in one flight, and the lead accepts it. SO9 fails as worded in 1 of 60 fresh flights, for its gyros' suction at 2,587 ft under the sea, and that's accepted too. SO1, SO12 and SO14 pass. SO13 is in SPD's note, and its gate 7(c) fails as worded in 10 of 45. Nothing of it has landed, and players stay on law 1.** By the lead's order (28 December, 02:58 and 03:46 UTC): the mend for what law 2 does with the flaps out goes into law 3, which nobody flies yet. It's flight-model code, so the plan and the code go to Antigravity together, with SPD's part of law 3
([m8-autopilot-slow-speed-hold.md](m8-autopilot-slow-speed-hold.md)). Until then the players fly law 1.

## What's wrong

Measured in [m8-autopilot-flaps-swing.md](m8-autopilot-flaps-swing.md) and [m8-autopilot-flaps-swing-cause.md](m8-autopilot-flaps-swing-cause.md), on law 2 with ALT on and SPD off, where the throttle gives less than level flight takes:

1. **The guard comes too late with the flaps out.** It keeps the wing to 10°, and that's 62 kt at full weight only with the flaps up. It's 56.5 kt at the 1st stop, 52.1 at the 2nd and 48.5 at full, and the autopilot lets go at 50.5 kt.
2. **The wings rock at slow speed,** by up to 30°, because the heading loop answers the nose's own swinging. That grows by itself under some 59.7 kt with the flaps up, 58.2 at the 1st stop, 56.4 at the 2nd and 54.5 at full.

Law 3 does nothing about either with SPD off: it's law 2 there.

## What it will do

**1. With SPD off law 3's guard keeps to the limit that it has with SPD on:** the angle the wing would have at 60 kt with the load of the moment, or 10° if that's less.

- **How:** law 2's own guard with that limit in place of the 10°. The climb asked for goes from all of it, 3° under the limit, to none of it there. The kept angle grows by no more than the room that's left, and comes back when the wing is past the limit.
- **If that isn't enough,** the ceiling that law 3 has for SPD with no power left works with SPD off as well: with the wing past the limit the pitch comes down until it's back. The throttle is the pilot's then, so law 3 has no power of its own to add. **Which of the two is settled by the trial below, and by nothing else.** The first is the smaller
  change, and with the flaps up it's flown already.

**2. While the guard is at work the heading's gain is halved,** from 1.4 to 0.7° of bank for each degree. It goes over 2 s each way, so that nothing jumps.

- **When it's at work:** with SPD on, while the ceiling holds the pitch down. With SPD off, while the wing is past the limit or within half a degree of it.
- **It takes the place of the bank's gain of 1.25,** which law 3's code has now for the time that the ceiling holds.
- **Why this one:** both steady the swing at every point flown. In light turbulence the bank strays 1.7° with half the heading's gain, and 5.4° with half the bank's. So it's the one that met the lines I'd set before (W1b and W3).
- **Everywhere else the gains are law 2's.** So the lead's condition for SPD stands: where the airspeed is 60 kt or more and the wing under 10°, it's law 2 to the bit.

**NAV and APR bank by the path over the ground and not by the heading,** so the nose's swinging doesn't get into that loop. That's what the code says. It's measured in the trial, before anything is built on it.

**3. The LOW SPD sign goes by the same limit.** With SPD off it lights by the wing's angle of 7.3°, where law 2's guard holds back a tenth of the climb. On law 3 that's 2.7° under the limit. When it goes on and out, and what it says, stay as they are.

## What a player notices

- **With too little throttle the airplane sinks at about 60 kt, or 62 with the flaps up, and LOW SPD lights.** On law 2 it rocks and lets go.
- **With the flaps out the autopilot won't fly slower than 60 kt any more,** as with SPD on. The lead has said yes to that for SPD.
- **It gives up a climb sooner with the flaps out.** At full flaps and full weight the climb begins to give way at about 68 kt.
- A small heading change under the guard takes about twice as long.

## The trial, before the code is final

It chooses between the two guards and nothing else. Each step is written down as it comes out.

- **T1:** W1b's measure at 1,027 kg with half the heading's gain, and at both weights with the course of a localizer in place of the heading. **It has to die away by at least 0.1 a second at every point that can be held.** If NAV doesn't, NAV's bank gets the same half, and that's told.
- **T2:** the first guard, on the 160 flights of the first set at 1,157 kg. If none lets go, none strays and none grows, it's the one. Else the second guard flies the same 160. If that fails too, it goes to the lead with the flights, and no number is tuned.

**These flights are then used up.** They count for the gates below, and the fresh ones are there because of that.

## Gates

**Frozen before any code and any flight on it.** On the players' airplane, both weights, 1,157 and 1,027 kg. "Light" is a turbulence of 1/3 on the seeds 172, 114650, 3123124719 and 3190065193. "Strays" and "grows" are those of `c703ad44`: over 5° from the bank asked for from the second minute on; and over the last 150 s more than 0.5° and
1.25 times the 150 s before.

| Gate | What | Passes if |
| --- | --- | --- |
| **SO1** | Laws 1 and 2 | Every frozen trace, old recording and test of theirs is as it was, to the bit |
| **SO2** | The 320 of the first set, the 240 of the fair set, and the 240 at one throttle for all | **None lets go, none strays, none grows.** The lead's line is that none lets go where main's doesn't. Mine is harder, as that's what the guard is for. If only mine fails, both are told |
| **SO3** | How slow it gets in SO2 | Never under 52 kt. Each stop's slowest is printed |
| **SO4** | With the flaps up it's no worse than law 2: the 80 of SO2 with the flaps up | At most 0.5° further off in bank than law 2 in the same flight, and at the end at most 100 ft lower at full weight. At 1,027 kg the floor of 60 kt is over law 2's 58.5, so there the height is told and not judged |
| **SO5** | With enough throttle it holds its altitude: SO2's flights at level's throttle in the fair set with the wings level, and all at full throttle | At the end within 50 ft of the altitude asked for |
| **SO6** | It still climbs with power in hand: 500 ft/min on VS at full throttle from 65 kt, each stop, both weights, still and light | The mean climb of the second minute is at least 90% of law 2's |
| **SO7** | Power back: level at two thirds of level's throttle for three minutes, then full, each stop, both weights, still and light | Back within 50 ft of the altitude within 5 minutes, at most 100 ft past it, and the heading's gain is the whole one again |
| **SO8** | A turn of 90° on the heading, at 60, 65, 75 and 90 kt with enough throttle, flaps up and full | From 65 kt on within 2° at most 1 s after law 2. At 60 at most 1.5 times as long. At most 1° past |
| **SO9** | **Sixty fresh flights with SPD off,** chosen by a hash and pushed before the final law flies: weights, heights, flaps, throttle from shut to 1.1 of level's, headings, winds, gusts up to light, level or turning or climbing | As SO2: none lets go, none strays, none grows. The guard has to have worked in at least 45, else more by the same rule |
| **SO10** | NAV and APR on law 3, SPD on and off | The standing gates that they pass on law 2 |
| **SO11** | The altitude hold's own gates (m7-altitude-hold.md) flown on law 3 | Each passes where it passes on law 2 today. Those that fail on law 2 are told beside it |
| **SO12** | The sign on law 3 | Its own gates 1 to 5 as they're worded, by the new limit. Lit before the airplane is 100 ft low in every flight of SO2 with two thirds of level's throttle, and dark in all of SO5's |
| **SO13** | **SPD's gates 1 to 8, all again,** and its sixty fresh flights, once, on the law as it's then | As they're worded there |
| **SO14** | The full verify and both cross-checks | Clean |
| **SO15** | **Added by the lead, 28 December, 04:32 UTC, before any code of the guard had flown a gate: the flaps moved while the guard is at work.** SPD on and off, both weights, still and light, at two thirds of level's throttle and at level's. Raised one stop at a time and from full to up at once; lowered one stop at a time from up to full | It doesn't let go, the bank doesn't stray, the airspeed never goes under 52 kt, and the pitch asked for never jumps by more than the law's own rate allows. If the airplane itself can't fly full to up at once at 1,157 kg with the throttle given, that's said with the numbers and goes to the lead |

**Planted bugs, each to be caught:** the limit kept at 10° with the flaps out; the kept angle not held back; the climb not faded; the heading's gain left whole; halved on law 2 too; halved with power in hand on SPD; it jumps and doesn't go over 2 s; left halved once the guard is done; left over after a switch-off; the sign by 7.3° on law 3.

### How they're flown

**Written on 28 December 2026 before any of SO4 to SO15 is flown.** The gates' words leave these open.

- **SO2 to SO5** are read from the same flights and with the same program as law 2's ([m8-autopilot-flaps-swing.md](m8-autopilot-flaps-swing.md)). It measures the bank against the heading's whole gain, on every law. So law 3 gets nothing for asking less bank.
- **SO6, SO7, SO8 and SO15 start as the fair set does:** the flaps out for a minute with SPD and ALT on, the autopilot off and on again, and a minute more. "Level's throttle" is the mean of that flight's last 20 s.
- **SO7:** "back" is the first time within 50 ft. The bank mustn't stray or grow here either. How far it's off in the last minute is printed.
- **SO8** is flown twice, with SPD on and with SPD off and a tenth of the throttle's travel over level's. In still air and light. "Within 2°" counts from when it stays there. Where law 2 lets go or never gets there, law 3 only has to stay on.
- **SO9:** the guard has worked if the heading's gain was less than whole at some time.
- **SO2 and SO9, a flight that lets go for its gyros' vacuum alone:** *ruled by the lead on 28 December, 17:21 UTC, before the final law flies them.* The words stay: one that lets go is one that lets go. For each such flight its rpm, vacuum and airspeed are told, and the steady rpm that the airplane has flown straight, wings level, at 60 kt with the same throttle, flaps, weight and height, by a flight of its own.
  **Under 850 rpm there** the airplane can't feed its gyros at the floor at all: the gate is recorded as failed as worded, and the lead accepts it. **At 850 or more** the law let the speed sag under its own floor, and it's a failure of the law.
- **SO15:** two minutes with the throttle at its share, then the flaps, a stop every 15 s or all at once, then three minutes. With SPD on it's asked for 60 kt, and the most throttle it has is that share of level's.
- **SO15's "jump":** in a tick of 1/120 s the pitch asked for may move by 2.6 times what the wing's distance from its limit moves, plus 1.2° for each m/s of airspeed, plus 0.03°. The first is the climb fading to none over 3° of room, where the most it asks is some 7.6° of pitch. The second is SPD's own term for a slow airspeed. The third is over anything that the kept angle and the smoothing do.

## What I expect

1. **T1 passes** for the heading at 1,027 kg, dying away by 0.25 a second or more. NAV dies away by itself, by 0.1 to 0.4.
2. **T2: the first guard is enough with the flaps up and at the 1st stop. At full flaps with the throttle shut it isn't,** since the speed falls from 65 to 50 kt in some 12 s there, and a climb that's given up doesn't push the nose down. So I expect the second guard.
3. **The slowest in SO2** is 53 to 55 kt, at full flaps with the throttle shut.
4. **SO5 is the one most at risk.** With SPD a ceiling that also worked with power in hand cost 50 to 76 ft in gusts. Here it's at work with the throttle set for level flight at 63 to 68 kt, where a gust may take the airplane under 60.
5. **SO7's 100 ft** will be used by half.

## The sixty fresh flights

**Chosen and pushed on 28 December 2026, before the law they judge is coded in its last form.** They're in `m8-runs/slow-with-spd-off/fresh.tsv`, and `fresh.py` takes every number from a hash: 1,000 to 1,157 kg, 3,000 to 9,000 ft, any flaps, let out with the autopilot on or before it's switched on, any heading and wind, gusts up to a turbulence of a third, a throttle from
shut to 1.1 of level flight's, 65 to 75 kt at the start, and level, turning at 25° of bank or climbing on VS. Ten minutes each, on new seeds. All sixty are judged. **No number of the law changes for them.** If one fails, that's the result.

## The trial, as flown

**T1, the heading at half its gain and NAV: they die away.** Rows in `m8-runs/flaps-swing/cause/t1-*.tsv`.

| How fast the push's swing grows a second | Slowest held | 58 kt | 60 kt | 62 kt |
| --- | --- | --- | --- | --- |
| 1,027 kg, the heading's whole gain: flaps up | **+0.023** (56) | −0.017 | −0.058 | −0.099 |
| 1st stop | −0.004 (56) | −0.046 | −0.090 | −0.13 |
| 2nd stop | **+0.004** (54) | −0.086 | −0.13 | −0.18 |
| Full | −0.038 (54) | −0.14 | −0.19 | −0.24 |
| 1,027 kg, half the heading's gain: flaps up | −0.28 (56) | −0.31 | −0.35 | −0.38 |
| 1st stop | −0.31 (56) | −0.35 | −0.38 | −0.40 |
| 2nd stop | −0.32 (54) | −0.39 | −0.42 | gone |
| Full | −0.37 (54) | −0.40 | −0.27 | gone |
| NAV with its whole gain, both weights, all stops | −0.73 to −0.91 | −0.64 to −0.79, or gone | gone | gone |

- **"Gone" is my reading, and T1's words have no number for it.** Where the swing is over within a few turns the fit has 1 to 6 of them left, and it reads anything from −0.12 to +0.12. That's so at 62 and 66 kt and up. So by the letter four of the points at 1,027 kg, all at 62 kt or faster, miss the line.
  **The lead records them as missing the line as worded, and accepts them.** What's left of the push after 35 s settles it: under 0.00005° at every point, with half the heading's gain and on NAV. Where the fit reads −0.10, at 62 kt with the whole gain, 0.0002° is left.
- **At 1,027 kg the swing grows with the whole gain only under some 57 kt with the flaps up, 56 at the 1st stop, 54 at the 2nd, and about 52.5 at full.** The last is drawn on from the slowest two points held. It's 2 to 2.5 kt slower than at full weight.
- **NAV keeps its gain.** It dies away more than twice as fast as I expected.

**T2, the first guard: 1 of 160 lets go, none strays and none grows.** Law 2 lets go in 71 of the same flights. The table is `m8-runs/slow-with-spd-off/t2-guard1.txt`, the rows are beside it.

| | Law 2 | Law 3 with the first guard |
| --- | --- | --- |
| Lets go | 71 | 1 |
| Most the bank is off | 21.7° | 2.8° |
| Slowest | 49.7 kt | 52.7 kt, full flaps with the throttle shut |

- **The one that lets go does it for its gyros, and not for its speed or its angle:** full flaps, throttle shut, turning, seed 114650, after 598 s, at 58.4 kt and 5.3°. The engine idles there at 819 rpm. Its pump then gives 8,466 Pa of vacuum, just under the 2.5 inHg that the gyros need, and the autopilot lets go without them.
  In the second guard's flight of the same case the vacuum gets down to 8,737 Pa and it stays on. So it's close with any guard.
- **So the first guard fails T2 as worded, and the second flies the same 160.** I asked whether the gyros count. The lead, 17:21 UTC: they do, since one flight on the second guard has already stayed on in the same case. If the second guard fails too, both tables go to the lead. If it passes T2 and fails SO5, that goes to the lead with both too.
- **My expectation was wrong:** I'd thought the first guard couldn't hold full flaps with the throttle shut.

**T2, the second guard, 28 December, 18:11 UTC: none of the 160 lets go, none strays and none grows. So it's the one.** `t2-guard2.txt` and `.tsv`, beside the first guard's.

| over the 160 flights | law 2 | first guard | second guard |
| --- | --- | --- | --- |
| let go | 71 | 1 | **0** |
| most bank off what's asked for | 21.7° | 2.8° | **2.7°** |
| slowest | 49.7 kt | 52.7 kt | **53.8 kt** |

- The slowest flight is at full flaps with the throttle shut, wings level, in both.
- **What the second guard costs:** with the throttle shut it's up to 151 ft lower after ten minutes than the first, by the average of five flights, as the nose goes down sooner. At two thirds and at level's throttle it's within 62 ft.
- 45 of the 160 rows are the same with both guards.

## As run on the final law, 28 December

The second guard, on top of the lane at `5481b25d`. The sets come in as they're flown.

**SO2 passes, 800 of 800: none lets go, none strays, none grows.** Law 2 lets go in 480 of the same 800. Rows in `m8-runs/slow-with-spd-off/so2-*.tsv`, judged by `gates.py`.

| Set | Weight | Flights | Law 3 lets go, strays, grows | Law 2 lets go |
| --- | --- | --- | --- | --- |
| First, the flaps put out with it on | 1,157 kg | 160 | 0, 0, 0 | 71 |
| | 1,027 kg | 160 | 0, 0, 0 | 76 |
| Fair, switched on with the flaps out | 1,157 kg | 120 | 0, 0, 0 | 57 |
| | 1,027 kg | 120 | 0, 0, 0 | 62 |
| One throttle for all laws | 1,157 kg | 60 and 60 | 0, 0, 0 | 56 and 56 |
| | 1,027 kg | 60 and 60 | 0, 0, 0 | 51 and 51 |

- **No flight is lost to the gyros' vacuum either,** so there's none to fly again for its rpm.
- The first set at 1,157 kg is the trial's 160 flown again on the final code. Its rows are the same.
- *In the two first sets each law has the throttle that it had flown level with itself, so law 2's count there isn't quite like for like. The other sets are the ones to compare by.*

**SO3 passes.** The slowest airspeed over all 800, kt, where 52 is the least allowed. All are with the throttle shut:

| | Flaps up | 1st stop | 2nd stop | Full |
| --- | --- | --- | --- | --- |
| 1,157 kg | 58.0 | 55.1 | 54.4 | 53.8 |
| 1,027 kg | 55.8 | 54.8 | 54.2 | **53.3** |

**SO4 fails as worded, in four of the 80 flights and by up to 0.14°, and the lead accepts it.** At full weight with the flaps up, two thirds of level's throttle and the wings level, the bank is further off than law 2's by 0.57 to 0.64° on all four gusty seeds, where 0.5 is allowed (`so4-digits.txt`).

- **It's what halving the heading's gain costs.** In light turbulence the bank is at most 2.25 to 2.33° off, and law 2's 1.65 to 1.69. It's the same from the second minute to the tenth, so nothing grows.
- At 1,027 kg the same flights are 0.28 to 0.32° over. In the other 72 it's no further off than law 2's, by the tables' tenths.
- **The height passes:** at full weight it ends at most 49 ft lower than law 2, of 100.
- *I could have seen it at 18:11 UTC on the 28th, as the rows are T2's. I'd only judged them by T2's own words.*
- **The lead accepts it as failed, 29 December, 02:29 UTC, and the law doesn't change:** the 0.5° was set by feel, nothing grows, and the halved gain is what keeps the other flights from growing. "Turning that back to win 0.14° would be the wrong trade." It isn't the last word: Antigravity reviews law 3, and SO4 stands beside SO8 and SO15's 52.1 kt in the first lines of the request.

**SO5 passes, 170 of 170.** With enough throttle it ends at most 16 ft off its altitude, where 50 is allowed: 16 at 1,157 kg and 10 at 1,027, both at level's throttle in gusts. At full throttle in the first sets it's 2.

**SO10 passes.** NAV and APR fly the same on law 3 as on law 2 with SPD on and off, down to the last digit printed (`so10.txt`): 320 localizers joined and kept, 80 approaches to 200 ft, and direct to a place 60 NM off.

- **With SPD off law 2 fails the approaches' airspeed line, and so does law 3.** Nothing holds the airspeed then, so it ends up to 37 kt off where 5 is asked for. The words hold law 3 to what law 2 passes. Course, slope and the height at 200 ft pass on both.
- *The same digits also mean that this gate says nothing about the guard.* These flights are at 90 kt and more, and it's never at work in them. ~~What the guard does on an approach at 65 kt is in SPD's gate 2a.~~ **That was wrong** (found on 29 December). Gate 2a's approaches are law 2's to the bit, so the guard isn't at work in them either, and where one parts from law 2 the test ends. So these were flown, after the law was final. In the first eight the guard is at work in two, for 2 and 3 s:

**Approaches with the guard at work, 29 December. No gate asks for them, so they're told and not judged** (`approach-through.txt`, `approach_through.rs`). Full flaps at 65 kt, from 5 NM out to 200 ft over the runway, on laws 2 and 3.

| | Law 2 | Law 3 |
| --- | --- | --- |
| **SPD on,** in light turbulence, the flaps going out as it begins: both weights, four seeds | All 8 to 200 ft, slowest 55.8 kt, at most 0.12 dots off the slope | The same, to every digit printed. The guard works in 2 of the 8, for 2 and 3 s |
| **SPD off** once it's on the slope, with 0, 0.1 and 0.2 of the throttle, in light turbulence after a minute in still air: both weights, one seed | **Lets go in all 6,** at 50 to 52 kt, some 1,200 ft up and 0.1 to 0.2 dots under the slope | **Stays on in all 6,** never under 56.2 kt, **but it sinks 5.6 to 6.5 dots under the slope.** It comes to 200 ft over the runway's height 2 to 3 NM short of it, and there it lets go as on any approach. *(That's with the slope always given. In the game the radio loses it before, see below)* |

- **So with SPD off and too little power an approach ends another way on law 3.** Law 2 gives the airplane back slow and high. Law 3 keeps it flying and gives up the slope for it, all the way down.
- **LOW SPD lights early on law 3 and stays lit,** in all six, by the sign's own code on the same six flights (`approach-sign.txt`; every digit of the rows above came out the same). On law 2 it lights in two of the six, at the moment it lets go and 2 s before.

| SPD off on the slope, law 3 | LOW SPD lights | Then it's at | Left to 200 ft |
| --- | --- | --- | --- |
| No throttle, 1,157 kg | 5.7 s after it joins the slope | 1,341 ft over the runway, 61.5 kt, 0.05 dots under the slope | 86 s |
| No throttle, 1,027 kg | 5.6 s | 1,342 ft, 61.0 kt, 0.05 dots | 85 s |
| 0.1, 1,157 kg | 5.8 s | 1,342 ft, 62.5 kt, 0.03 dots | 104 s |
| 0.1, 1,027 kg | 5.8 s | 1,343 ft, 62.2 kt, 0.03 dots | 105 s |
| 0.2, 1,157 kg | 6.0 s | 1,344 ft, 63.5 kt, 0.02 dots | 130 s |
| 0.2, 1,027 kg | 5.9 s | 1,345 ft, 63.4 kt, 0.01 dots | 135 s |

**In the game it ends another way again, as the radio loses the slope first** (`approach-game.txt`, flown on 29 December after the lead's ruling, with the game's own radios and APR). The flights above give the simulation the slope to the end. The game hears it only down to 0.45 of its angle, and there the needle has been at its stop for a while: the airplane is 4.6 dots under it. On law 2 nothing changes, since it lets go long before.

| SPD off on the slope, law 3, in the game | LOW SPD lights | The slope is lost, and APR with it | The autopilot lets go at 200 ft |
| --- | --- | --- | --- |
| No throttle, 1,157 kg | 1,341 ft over the runway | 68 s later, at 446 ft and 3.1 NM short | 15 s after that, 2.8 NM short |
| No throttle, 1,027 kg | 1,341 ft | 66 s, 451 ft, 3.1 NM | 15 s, 2.8 NM |
| 0.1, 1,157 kg | 1,342 ft | 87 s, 397 ft, 2.7 NM | 12 s, 2.5 NM |
| 0.1, 1,027 kg | 1,343 ft | 88 s, 395 ft, 2.7 NM | 13 s, 2.5 NM |
| 0.2, 1,157 kg | 1,344 ft | 116 s, 322 ft, 2.2 NM | 9 s, 2.1 NM |
| 0.2, 1,027 kg | 1,344 ft | 123 s, 305 ft, 2.1 NM | 8 s, 2.0 NM |

- **What the player sees then:** APR flashes for 5 s, as with any line that's lost. The autopilot holds the heading and goes on down at the 400 to 800 ft/min it had, on VS. **LOW SPD goes out 2 s after the slope is lost,** in all six: it's no longer held back from a climb, and the airspeed picks up to 65 to 70 kt. At 200 ft over the runway the autopilot lets go, as the approach was on its slope once.
- **Going on down on VS once the signal is lost isn't law 3's doing. Law 2 does the same.** The window takes the line away, whatever the law, and it keeps the climb or descent of the moment until 200 ft. It's the rule for the let-go of 26 December. Its gates were flown on law 2: with the throttle closed at 1,000 ft the signal is lost at 246 ft and the autopilot lets go at 200 ft, 2.8 s later. With NAV 1 tuned away at 600 ft it goes on down to 200 ft as well ([m8-autopilot-nav-approach.md](m8-autopilot-nav-approach.md), "The let-go").
- **So LOW SPD isn't lit to the end.** It's lit for the 66 to 123 s before APR goes, and it's out for the last 6 to 13 s before the autopilot lets go.
- **The words beside APR no longer say "on the course and the slope" down there.** The lead asked for that on 29 December, 04:47 UTC. With the slope's needle at its stop, 2.5 dots, they say "on the course, below the slope" or "above the slope", and once the slope is lost, "off". Only the words change. **The gate of NAV and APR that tries every frame rate (14) passes again on the changed `course.rs`, on 2 January 2027:** 84 rows, 1770 flights, none fails.

- **And on 2 January 2027, with the game's flights in front of the lead: the ruling stands, and so does the sign.** The player is warned in time, as LOW SPD is lit for 66 to 123 s before the signal goes. It goes out at 65 to 70 kt in a descent, where the airplane isn't slow, and lit there it would say something untrue.
- **The lead's ruling, 29 December, 04:33 UTC: law 3 stands as it is.** "With too little power it can't hold both the airspeed and the slope, and airspeed first is the plan's rule and the right one." It's a behavior and not a missed figure, so it goes to Antigravity as a question of its own, ahead of the accepted failures: is that right, or should APR let go? Its answer decides, and "let go" would be a change to the law with its own plan and gates.
- **The player is told what to do.** The pointer over APR in the overlay's Autopilot section says: "With SPD off, the power is yours. If LOW SPD lights on an approach, add power: the autopilot lowers the nose to keep flying speed and goes below the slope." It's there on law 3 only, since on law 2 it isn't true.
- **For later, on nobody's list:** a sign for being far under the slope with APR on. That's the panel's matter and not the law's.

**SO11 fails as worded, in one flight of the altitude hold's second gate, AH2.** Every other gate comes out on law 3 as on law 2: the same flights fail, and no figure differs by more than 0.14 kt, 0.11 ft or 0.01 ft/min. (`so11-law2.txt` and `so11-law3.txt`. In both the flown law is printed as "law 2", since the test names it so.)

| | On law 2 | On law 3 |
| --- | --- | --- |
| **AH2,** the held speed changes by 20 kt, 24 flights | 0 fail, **4 let go** and aren't judged | **1 fails,** none lets go |
| AH3, a climb and a descent, 40 | 7 fail | the same 7 |
| AH4, a half turn, 12 | pass | pass |
| AH5, the elevator in rough air | fails in all 8 | the same |
| AH6, rising air, 8 | pass | pass |
| AH7, back from a limit, 8 | 3 fail, 5 let go | the same |
| AH9, a climb the power can't give, 16 | 4 fail | the same 4 |

- **The four that slow from 70 to 50 kt are the better for law 3.** Law 2 lets go in each at 52 to 55 kt. Law 3 stays on, and after 90 s it's at most 10 ft off its altitude, of 20.
- **So they're judged for the first time, and one misses the line on swinging,** on the strips from 8,000 ft. In the last half minute the pitch's half range is 0.07°, and in the one before it 0.06. It may not be more.
- **It doesn't grow.** Flown on for ten minutes more, that half range goes 0.058, 0.070, 0.019, 0.015, 0.005 and then none, half minute by half minute (`so11-sway.txt`). The other three die away the same. The two half minutes that the test compares are the ones where the airplane comes to rest.
- The players' airplane passes all of its own 12. The strips aren't in the app.
- **The lead accepts it as failed, 29 December, 04:24 UTC:** "law 2 lets go in that flight, so there was nothing to judge before." Law and gate stay as they are. It goes to Antigravity beside SO4, SO8 and SO15's 52.1 kt.

**SO9 fails as worded, in 1 of the 60 fresh flights, and the lead accepts it** under the rule for the gyros' vacuum that was fixed before it was flown. Flown once, on 2 January 2027 (`so9.txt`). The other 59 stay on, and none strays or grows: the slowest is at 55.4 kt, the bank is at most 3.7° off, and the most angle is 11.1°. The guard had work in 59 of the 60, where 45 are asked for.

- **The one is flight 6, and it's lost to its gyros' suction alone.** The throttle is at 0.004, the flaps are full, and it's at 1,055 kg. After 545 s it lets go at 59.7 kt indicated and 1.1° of angle of attack, far from the stall. Its propeller turns at 834 rpm by then, and its suction is at 2.500 inHg, where the autopilot needs 2.5.
- **That's 2,587 ft under the sea.** It began at 4,800 ft, and the test's ground is far below, so that flights with no power can come down for ten minutes. At 3 ft over the sea it still had 901 rpm and 2.657 inHg.
- **Steady at 60 kt** with the same throttle, flaps and weight, wings level in still air: 872 rpm and 2.567 inHg at sea level, and 849 rpm and 2.500 inHg at 1,824 ft under the sea. So at 60 kt it's the height that takes the suction away, and not the law. (`so9-flight-6.txt`: the fresh flight once more, the same to the bit, only to read its engine, and the steady ones.)

**SO12, its two lines on SO2's flights, passes.** The sign is lit before the airplane is 100 ft low in all 140 flights at two thirds of level's throttle, by 5.2 s or more. It's dark in all 170 of SO5's. Of its own gates, 1 passes (16 flights of ten minutes, never lit without cause) and so does 3 (6 flights, lit at 59 to 60 ft low and out 2.0 s after it's over; `sign-gate-1.txt`, `sign-gate-3.txt`). The others are quick tests and pass in the full verify.

**SO6 passes, 40 cases on each law.** Mean climb in the second minute, ft/min, over the five airs:

| Flaps | 1,157 kg: law 3 / law 2 | 1,027 kg: law 3 / law 2 |
| --- | --- | --- |
| up | 529 to 533 / 529 to 533 | 519 to 522 / 520 to 523 |
| 1st stop | 529 to 533 / 534 to 538 | 518 to 522 / 521 to 524 |
| 2nd stop | 510 to 515 / 490 to 503 | 516 to 519 / 519 to 523 |
| full | 393 to 407 / **lets go in all five** | 500 to 506 / 508 to 513 |

- **At full weight with full flaps there's nothing of law 2's to hold it against.** The airplane can't climb at 500 ft/min there with all its power. Law 2 lets the airspeed go for it and lets go of the controls at 50 kt, in still air too. Law 3 climbs at 400 and never flies slower than 62.5 kt.
- **My test had taken for granted that law 2 stays on, and failed on that.** It now asks of law 3 only that it stays on where law 2 doesn't, as SO8's words have it. SO6's words don't say it, and I put it in after I had seen it. *The lead accepts it, 20:21 UTC.*
- **Law 1, the one players have, told beside it as the lead asked:** in the same five flights it stays on, and climbs at 380 to 388 ft/min in the second minute, at 61.1 kt or more. So law 3 climbs a little better there than what players have today, and law 2 is the only one of the three that lets go.

**SO7 passes, 40 of 40.** Three minutes at two thirds of level's throttle, then all of it:

| Flaps | 1,157 kg: ft low, back within 50 ft after | 1,027 kg |
| --- | --- | --- |
| up | 640 to 650, 67 to 69 s | 596 to 606, 57 to 58 s |
| 1st stop | 638 to 652, 69 to 72 s | 603 to 612, 58 to 59 s |
| 2nd stop | 675 to 683, 80 to 83 s | 645 to 651, 66 to 67 s |
| full | 732 to 740, 104 to 107 s | 704 to 717, 83 to 84 s |

It goes at most 15 ft past its altitude, of 100. In the last minute it's within 3 ft, and the heading's gain is the whole one again in all 40. The slowest is 57.2 kt, and the bank is at most 2.6° off.

**SO8 fails as worded, in light turbulence only, and law 2 fails it there in the same flights.** 160 cases on each law, 20:16 UTC.

- **In still air all 32 pass,** at most 0.34° past. At 60 kt with SPD on and the flaps up, law 3 is there after 16.7 s where law 2 takes 30.2.
- **In light turbulence no flight stays within 1° past the heading.** The gusts alone take the nose 1.1 to 1.6° past at 90 kt, where the guard is never at work and the two laws fly the same. Law 3 is over 1° in all 128, and law 2 in 127. In the last one law 2 lets go before it gets there. *I'd written "still air and light" for these flights, and the 1° had been meant for a turn, not for gusts. I should have seen that before I froze it.*
- **Law 3 never goes more than 0.11° further past than law 2,** and up to 2.6° less. 110 of the 120 cases from 65 kt up give the same figures on both.
- **The time is missed in two of the 128,** both with seed 114650 at 1,157 kg with the flaps up, and both by a hair. I followed the heading in them.
  - From 65 kt, SPD off: 23.6 s against 16.8. A gust at 23.2 s takes law 3 to 2.004° off, and law 2 stays just inside.
  - From 60 kt, SPD on: law 3 is never "there to stay", since it's 2.001° off at 119.9 s of 120. After the first 16 s it's outside the 2° for 6.3 s in all. Law 2 is outside for 39 s, and swings by 5° to both sides.
- **It's recorded as failed, and the lead accepts it as it is** (28 December, 20:21 UTC): still air passes, in the same gusts law 2 is over 1° too, and with the guard idle both laws fly the same. "So the gate measured the gusts." The two times missed are accepted with it.
- **The line from now on, by the lead at the same time, and not for these flights:** if the law's code changes and SO8 is flown again, still air is judged as worded. In light turbulence law 3 may go at most 0.2° further past than law 2 in the same flight, and the times are told and not judged. The full test has that now.

**SO15 passes, 120 of 120,** full flaps to up at once included. The slowest airspeed of five airs, kt, where 52 is the least allowed:

| Flaps | Throttle | 1,157 kg: SPD on / off | 1,027 kg: SPD on / off |
| --- | --- | --- | --- |
| raised a stop at a time | two thirds of level's | 53.2 / 57.2 | 52.7 / 57.2 |
| | level's | 55.9 / 62.7 | 56.3 / 63.0 |
| full to up at once | two thirds | 54.2 / 57.2 | **52.1** / 57.2 |
| | level's | 55.9 / 62.7 | 54.5 / 63.0 |
| lowered a stop at a time | two thirds | 54.1 / 54.2 | 54.0 / 54.0 |
| | level's | 54.2 / 56.1 | 54.1 / 55.5 |

- **It's tight in one place: 52.1 kt,** at the light weight, with SPD on, the flaps up at once and two thirds of the power. The autopilot lets go at 50.5.
- The bank is at most 3.4° off, the wing at most at 13.3°. The pitch asked for never moves faster than the law's own terms do.
- **In 20 of the 120 the guard isn't at work at all:** SPD off, level's throttle, and the flaps raised. What holds an altitude with the flaps full is more than enough without them. I leave them in, since the words ask for them.
- **The airplane can fly full to up at once at 1,157 kg,** so there's nothing to bring to the lead there. At two thirds of the throttle, which it has from two minutes before the flaps move, it ends 805 to 943 ft low, and at level's at most 11 ft.

**The planted bugs: all of the plan's are caught, each by a quick test that runs every time.** In a copy, one at a time:

| Planted | Caught by |
| --- | --- |
| The limit kept at 10° with the flaps out; the kept angle not held back; the climb not faded | `the_third_law_guards_the_angle_at_60_kt_with_the_airspeed_not_held` |
| The heading's gain left whole; halved on law 2 too; halved with power in hand on SPD; at once and not over 2 s; left halved once the guard is done; left over after a switch-off | `the_heading_s_gain_is_halved_only_while_the_third_law_s_guard_is_at_work` |
| The sign by 7.3° on law 3 | `it_goes_by_the_altitude_and_by_the_wing_s_angle` |
| *Added since the second guard is the one:* no ceiling with SPD off | `with_the_airspeed_not_held_the_ceiling_holds_past_the_limit_at_any_throttle` |

**Three slipped through at first, and my tests were mended for them:** the sign's, the ceiling with SPD off, and one of SPD's, where the kept angle goes on under the ceiling. Fifteen of SPD's own were planted again on this code, and all are caught.

### SO1: laws 1 and 2 are as they were

- **The frozen traces and old recordings pass** in the full verify on `b1484d31`: 1,800 tests passed, 0 failed, 327 ignored, 2 January 2027.
- **The lead flew the `autopilot.rs` from before beside the new one** on the same random readings (`m8-runs/law-3-review/laws-1-and-2.sh`, on the lane): 2.4 million ticks, 2.23 million with the autopilot on, on guides and on SPD, with both sets of gains. Every control, command and refusal is the same to the bit.
- **A flight on law 2 has its end written down in a test now, to the bit** (`guided/second_law.rs`). The lead asked for it, as the tests that run every time start on the newest law and nothing would have noticed if law 2 moved. Two and a half minutes in light gusts: a turn on ALT, a climb held back for the airspeed, a localizer joined,
  SPD asked for 58 kt, then SPD off and the flaps at their first stop with the climb held back for the wing's angle, and half a minute on a heading at the wing's limit. **The code from before law 3 ends at the same numbers.**
- **Four faults planted on law 2, one at a time, all caught:** law 3's calmer heading, its limit for the wing, its 60 kt for SPD, and its ceiling on the pitch. The flight as I first wrote it let the first three through. It never held a heading near the limit, never had the flaps out and never asked SPD for under 60 kt, so those parts came in for them.
- **It ends the same on a Mac and on Windows as far as the system's own math goes, since the flight never uses it.** The lead asked. The test was run with a counter in front of the system's sine, cosine, tangent, power, exponential, logarithm and their like: not one call from start to end, the gusts and the wind over the ground included. With their answers shifted by
  a billionth it still passes. The same counter finds 1.1 million calls in the test of two approaches, whose radio needles are worked out with them.

### SO14: the full verify and the cross-checks

- **The full verify passes on `b1484d31`:** 1,800 passed, 0 failed, 327 ignored, 2 January 2027, 06:36 to 08:59 UTC. Since then only the flight on law 2 above and notes have come in.
- **Both cross-checks are clean on the same commit,** for Windows and for the Mac.
- **NAV's and APR's gates 4, 5, 7 and 8 pass again in the app on the final code:** 320 flights that join a localizer, 80 approaches to 200 ft, 32 flights over a VOR, and direct to a place 60 NM off. None fails. Gate 14 is with the words beside APR above.

## The lead's answers

1. **The gates?** *Right as they stand, with SO15 added.*
2. **60 kt with the flaps out with SPD off too?** *Yes, for the same reason as with SPD on. The words of the panel's help and the sign stay.*
3. **The trial and the code on this branch?** *Yes. T2's rule stands: if the second guard fails too, it goes to the lead and no number is tuned.*
