# M8: SPD keeps the wing from the stall at slow speed

**Status, 2 January 2027: built, and flown on the final law. Nothing of it has landed, and players stay on law 1.** Gates 1, 2b, 3, 4 and 5 pass, and so do the sixty fresh flights. Gate 2a fails as first written and passes as it's flown now. Gates 6, 8 and 9 pass too. **Gate 7(c) fails as worded in 10 of 45, and the lead accepts it.** The lead chose option A of the half page (SPD adds speed past 10° of angle of attack), answered the first plan's four questions, and then approved one change to it: a floor of 60 kt in place of a limit for each flap stop. "What changed since the first plan" has why. It's flight-model code, so the plan and the code go to Antigravity together. It comes after the LOW SPD sign ([m8-autopilot-guard-sign.md](m8-autopilot-guard-sign.md)).

## What's wrong

With ALT and SPD on, nothing keeps the wing from the stall. The altitude hold's guard works only with SPD off. SPD goes by the airspeed chosen and never looks at the wing.

**Flown on today's law, on the players' airplane, at full weight** (`m8-runs/slow-speed-hold/flown.txt`):

| Slowing from 75 kt | Flaps up | 1st stop | 2nd stop | Full |
| --- | --- | --- | --- | --- |
| In still air it lets go at | 58 kt and slower | 56 and slower | 55 and slower | 53 and slower |

- **In light turbulence it lets go at 60 kt with the flaps up,** on all four seeds, about 25 s after SPD is turned down from 75. From trim at 60 it was two of four.
- **So it isn't only turbulence,** as my half page had it. SPD nearly closes the throttle, the speed falls about 4 kt past the one chosen, and by then the wing is past 15°.
- **With the flaps out it isn't 10° either.** The stall comes at a smaller angle then. At full flaps the autopilot lets go at 8.7°, by its own lowest airspeed of 50.5 kt. My half page said that A follows the flaps by itself. **It doesn't.**

## What it does

**A third law for the autopilot,** `Law` number 3. It's law 2 with two additions, both only with SPD on.

**1. SPD never aims for less than 60 kt, or than the wing needs to stay at 10°.** It aims for the fastest of three airspeeds:

- the one chosen;
- **60 kt,** whatever the flaps;
- the one at which the wing would carry the load of the moment at 10°, whatever the flaps: `airspeed × √((angle − angle of no lift) / (10° − angle of no lift))`.

The faster of the last two is smoothed over 2 s, and once it's within 0.001 m/s of where it's going it's there. All of them are the indicated airspeed that the sensors read, the same one that the guard, the chosen speed and the autopilot's own lowest airspeed go by.

| The speed at 10° in level flight | Flaps up | 1st stop | 2nd stop | Full |
| --- | --- | --- | --- | --- |
| 1,157 kg, full weight | **62.1 kt** | 56.5 | 52.1 | 48.5 |
| 1,027 kg, the lightest a player gets | 58.5 | 53.2 | 49.1 | 45.7 |

- **So in level flight the 10° matters only with the flaps up and a heavy airplane.** Everywhere else it's the 60 kt. In a bank the 10° comes sooner, 65.2 kt at 25° of bank with the flaps up.
- **The 10° goes with the weight, the bank and the load by itself:** the angle has them in it.
- **It's worked out and not a gain,** so there's no gain to tune. It hardly changes while the airplane slows, so it doesn't add a second swing to SPD's own, which takes 41 s and goes 40% past. "So many knots for each degree over 10°" does add one, and it settles between the two speeds.
- **The angle of no lift** is −3.46° with the flaps up and 8.25° less at full, by the flaps' own position. It's fitted to level flight. An error in it matters little, since at 10° itself it drops out.
- **The climb's cut for a slow airspeed** goes by the speed SPD aims for, not the one chosen.

**What 60 kt rests on.** The autopilot lets go at 50.5 kt, whatever the wing does, and slowing down SPD goes 4 to 5 kt past its speed in light turbulence. With no power left and the frozen plan's guard, the lightest airplane got down to 52.9 kt on paper with a floor of 60, 51.8 with 59 and 50.9 with 58. With the guard that's built the slowest flown in gate 5 is 55.4 kt.

**2. With no power left the pitch comes down until the wing is at its limit.** Here the lead asked which it is when SPD has nothing left to give: **it's the guard, not letting go.** *This part is new since the gates were frozen. The first one failed gate 5 in flight, see "What the flights changed".*

- **The limit** is the angle the wing would have at 60 kt with the load of the moment, or 10° if that's less. So it's passed when the airspeed is under 60 kt or the wing over 10°, and never otherwise.
- **It starts when both are so:** SPD's throttle is at its stop, and the wing is past the limit. From then on there's a highest pitch, a ceiling. It starts at the pitch of that moment, so nothing jumps.
- **The ceiling comes down** by as much as the wing is past the limit, and by as much again every 4 s. So it settles with the wing at the limit and not past it. The airplane sinks, or climbs less than asked, at about 62 kt with the flaps up and 60 with them out.
- **It lifts again** as the wing comes back under the limit, and with power in hand by 0.5° a second or more. It's gone once the climb asks for less pitch than it allows.
- **While it holds, the heading asks for half as much bank,** 0.7° for each degree in place of 1.4, going there and back over 2 s. With the whole gain the heading feeds a swing of the bank at slow speed ([m8-autopilot-flaps-swing-cause.md](m8-autopilot-flaps-swing-cause.md)). NAV keeps its whole gain. *(The first build halved the gain of the bank itself instead. That was before the cause was measured, on 28 December.)*
- **With power in hand there's no guard at all,** only the speed SPD aims for. So with SPD on law 3 can part from law 2 in two ways only: by that speed, or with the throttle at its stop.
- **With SPD off the same limit and the same ceiling are at work since 28 December,** by a plan and gates of their own: [m8-autopilot-slow-with-spd-off.md](m8-autopilot-slow-with-spd-off.md).

**Where the added speed ends: 68 kt.** SPD never aims for more than that by this rule, or for more than the speed chosen if that's faster. The most it needs on paper is 67.0 kt, in a 25° bank in light turbulence. So the cap only matters for heavy gusts or a wrong reading.

**What the pilot sees:** SPD still shows the speed chosen. **LOW SPD lights while the airplane flies a faster one:** once the speed aimed for has been more than 0.5 kt over the one chosen for 2 s. It goes out once that's been 0.2 kt or less for 10 s.

- **It also lights when the guard holds the climb back with no power left,** since SPD's own speed may be 60 then too: a climb is wanted, by the same rule as with SPD off, SPD's throttle is at its stop, and the wing has been past its limit or within 0.5° of it for 2 s. It goes out after 10 s without. *(Changed with the guard. It was "past half of the 1.5°", and the wing doesn't go there any more.)*
- **With SPD on it says LOW SPD for good. LOW PWR would be wrong here,** since SPD has the throttle and there's nothing for the pilot to add. If the user picks LOW PWR for the case with SPD off, this one still says LOW SPD. That word is asked with the next batch of questions, with a picture of this one too.
- **The first plan's rule was wrong** (over 1 kt, and out after 2 s). At 61 and 61.5 kt with the flaps up, on paper in light turbulence, it changes 13 times a minute, and at 59 kt with full flaps it never lights. The gate didn't ask about those speeds. It does now.
- **On paper it also lights in a climb on VS at 60 kt in light turbulence** with power in hand, where it needn't. That's at the floor itself, and I leave it.
- The window works it out from the sensors with the simulation's own function, so nothing new is in the snapshot.

## Recordings

- **A new flight's recording says `"autopilotLaw":3`.** The field is there already.
- **Recordings on laws 1 and 2 replay as they did, to the bit.** Law 3 is tested for by name wherever it differs, and a replay sets the law from its recording.
- **An older build refuses one on law 3 before it reads the body:** "recorded with a newer autopilot (law 3); this version knows 1 and 2". One from before law 2 refuses it for a field it doesn't know. Neither plays it wrong.
- **A guide (NAV and APR) is taken on laws 2 and 3.** Two tests of the law today ask for law 2 exactly: in `autopilot.rs` and in `recording.rs`. A third in `guide.rs` decides whether NAV and APR are offered. All three change.
- The smoothed speed, the ceiling and how far the heading's gain has gone are three more numbers in the autopilot's own memory. They're forgotten at switch-off, the speed with SPD off too, and copied with the rest for a tick that's put back.

## Gates

**Frozen on 27 December 2026, before any code of law 3 and any flight on it.** The commit that has them is pushed first.

All on law 3, on the players' airplane (Systems), at 2,000 ft and full weight unless a gate says otherwise. "Light" is a turbulence of 1/3, on the seeds 172, 114650, 3123124719 and 3190065193. **Both weights** are 1,157 kg and 1,027. The lighter one is flown with full tanks and less load, so that the weight stays put.

| | Passes if | Paper says |
| --- | --- | --- |
| **1.** 58 and 60 kt from trim, light, ten minutes | It stays on, at most 30 ft low | 13.0°, 21 ft |
| **2a.** The same as law 2, to the bit, for the whole flight: level from trim at 65, 75, 90 and 110 kt in still air and at 75, 90 and 110 in light; at 65 kt in still air at each flap stop, both weights; a climb at 500 ft/min at 75; **an approach on APR at 65 kt with full flaps in light, both weights, every seed,** and one at 90 | Every tick's state is the same | nothing asked |
| **2b.** Level at 60, 62 and 65 kt in light, at each flap stop, both weights | It's law 2 to the bit until the first tick where law 2's own airspeed is under 60 kt or its wing over 10° | parts one tick after that at the soonest, and never at 65 with flaps out |
| **3.** From 75 kt to 58 and to 50, light, **at each flap stop and both weights,** five minutes; and 65 and 50 kt in a 25° bank with the flaps up and full | **Nothing lets go,** and the last minute's mean airspeed is within 1.5 kt of the paper's. The slowest airspeed is printed, and one under 52 kt is said in the note even though it passes | slowest 55.0 kt; ends at 62.2 and 60.3 kt with the flaps up, 60.0 with them out, 65.2 to 65.5 in the bank (60 to 65 at full flaps) |
| **4.** 58, 60 and 62 kt with the flaps up and 58 at full, a minute of light, then still air | In each 40 s after it, the airspeed's highest less its lowest is at most 0.6 of the 40 s before, until it's under 0.3 kt | 0.8 to 1.2, then 0.11 to 0.19 kt |
| **5.** No power left: VS 1,000 ft/min at 60 kt from 8,000 ft; and 60 kt level, **at each flap stop and both weights,** the throttle held to 0.30, 0.30, 0.33 and 0.35 of its travel | **Nothing lets go** in five minutes, light and still. With the flaps up at full weight the angle is at most 13° in still air. The slowest airspeed is printed as in 3 | slowest 52.9 kt; 12.2°; sinks at 320 to 420 ft/min |
| **6.** Recordings: laws 1 and 2 | Every frozen trace and old recording is as it was. One on law 3 replays to the bit, also from the middle. A build that knows two laws refuses it by the words above | |
| **7.** The sign | (a) Lit in gate 3's flights within 5 s of SPD aiming over 0.5 kt more. (b) At 58, 60, 61, 61.5 and 62 kt with the flaps up and 59 at full, light, ten minutes: no more than one change in the last nine. (c) Lit in gate 5's flights before the airplane is 100 ft low, and from there to the end. (d) Never lit in gate 2a's | (b) lit once and stays |
| **8.** Cost | At most 0.05 µs a tick more than law 2 | |
| **9.** The full verify and both cross-checks | | |

**M7GroundWind** flies gates 1, 3 and 5 too, at full weight. Its numbers are written down and not judged, since no player flies it. **One thing is judged: where law 2 stays on, law 3 has to stay on.**

**How the throttle is held in gate 5** without changing the airplane: the test caps the throttle the autopilot gives, as a test-only seam like the others in `autopilot.rs`.

**Gate 2 has the lead's condition in it:** where the speed chosen is 60 kt or more and the wing is under 10°, SPD is law 2's to the bit, flaps in and out. Said by the tick, it has to have the airspeed itself in it too, as 2b has. A gust takes an airplane that's holding 60 or 62 kt under 60 for a moment, and that's where the guard starts.

**What I expect that paper doesn't say:** paper is about 2 kt too kind to the first gust from trim. Flown on law 2, 65 kt in light got down to 60.5 kt, where paper has 62.4. So on the approach at 65 kt the airspeed may come within half a knot of 60, or touch it. It should still be law 2's to the bit there, as the guard only cuts climbs and an approach has none. *(Wrong, see "What the flights changed", 4.)*

**Which run every time:** the whole of gates 3 and 5 is some 110 flights, so the full set is an ignored test with its output kept beside this note. The standing tests keep the flaps up at full weight and full flaps at 1,027 kg, one seed each.

**Planted bugs:** no floor, the 10° alone (3 and 5, at 1,027 kg); no 10°, the floor alone (3, flaps up); no smoothing (4 or 7, or it's found not to matter); no guard (5); the guard only at full throttle (5); the guard on with the speed over 60 and the wing under 10° (2); the climb's cut by the speed chosen (5); the cap left out (a test of its own, by a made-up reading); the lift's sign lost when the wing pushes down (a test of its own); law 3's speed on law 2 (6); the smoothed speed kept over a switch-off (6); a guide refused on law 3 (gate 2a's approach); the sign out after 2 s and not 10 (7b); the sign without the guard's part (7c).

## How good the paper is

`m8-runs/slow-speed-hold/paper.py` has the airplane as a point with lift, drag and a quick pitch, and the autopilot's holds written out again. Its output is `paper.txt`. The sign's part is `paper_sign.py`.

- **SPD's own step from 62 to 63 kt:** 63.47 kt at the top after 21 s, and 63.41 after 21 s in flight.
- **It's too kind to today's law by about 0.8°** slowing with the flaps up: 13.9° at 59 kt where 14.7 was flown. At 58 kt, where the flight let go, it stays on. So I took the band of 1.5° over 2 or 3°: with 3° it came within 0.1° of letting go with no power left. That was tried with the first plan's limits.
- **At full flaps it's too harsh** by a knot or two, near the autopilot's lowest airspeed.
- **In severe turbulence** (1.0) it lets go at 60 kt on both laws, within seconds. Law 3 doesn't claim that.

## What it costs the player

- **SPD at 58 kt with the flaps up flies 62** at full weight, and 60 with them out. Today with the flaps up it lets go there, and at 59 and 60 kt it sits at 11 to 12°, past the start of the stall reading.
- **Speeds that can't be held any more:** in still air today's law holds 57 kt at the first stop, 56 at the second and 54 at full. On law 3 those fly 60, with LOW SPD lit. The lead takes that, as the handbook's slowest approach is 61.
- **Slowing to those speeds it goes lower for a moment** than today: on paper 93 ft with the flaps up, where today's was 74 to 83 flown at 60 kt, and up to 120 ft with them out from 75 to 50 kt. Today's lets go there.
- At 65 kt and faster in level flight nothing changes.

## What changed since the first plan

**The first plan had a limit for each flap stop:** 10, 8.5, 6.4 and 4°. The lead approved it and asked for flights at the lightest weight too. On paper it fails those.

- **At 1,027 kg, from 75 kt to 50, it lets go on all four seeds with the second stop and with full flaps,** by the autopilot's own lowest airspeed and not by the stall. A lighter airplane reaches the same angle at a lower speed. The first plan said that the limit "goes with the weight by itself". It does, and for that lowest airspeed it's just what it shouldn't do.
- **It also said that each limit is 5.5° under where today's law lets go. At full flaps that wasn't so:** today's law lets go at 8.7 to 8.9° there, by the same airspeed, so 4° was 4.7 under. What the 4° really rested on was 57 kt at full weight, 6.5 kt over that airspeed.
- **So the floor is put where it belongs, on the airspeed.** With it the four limits do nothing more on paper: with 10° at every stop nothing lets go in any case tried, at 1,157, 1,027 and 926 kg.

## What the flights changed

**The gates' words are as they were frozen. The law isn't, nor is the way two of them are flown.** Each change came after I had seen a result, so each needs the lead's word and Antigravity's. The failed first runs are kept flight by flight in `m8-runs/slow-speed-hold/first-runs.txt`.

**1. The guard for no power left is a new one.** The frozen plan let a climb fade to none from the limit to 1.5° past it. Gate 5 failed on it: 17 of 45 flights let go, by the stall in 14. The other three had come down to the test's ground, which was at sea level.

- **It held the wing past the limit and left it there,** so it had the stall reading's whole room to lose. In still air the airplane swung by ±900 ft/min every 9 s.
- **On top of that, a swing in yaw and roll grows by itself** with no power left and the wing past its limit. The autopilot's own heading hold feeds it.
- **Less of a fade isn't enough.** Held 0.5° past the limit, 4 of the flights still let go. Held at the limit, 2 did. Twice as fast, none did, but the airplane pitched hard all the time.
- **What's built brings the wing back to the limit** and asks for half as much bank meanwhile. It's tied to the throttle's stop, which the plan had argued against for fear of a swing. No flight showed one: with power back after 60 s it's level again.
- A ceiling that also works with power in hand failed gate 1, 50 to 76 ft low where 30 is allowed.

**2. The speed aimed for has to come back to 60 kt to the last bit.** Gate 2b failed on 8 of 96 flights, all at full weight with the first or second stop of flaps and SPD turned from 65 to 60 kt. The smoothing starts at 62.1 kt with the flaps up and creeps toward 60, and it never quite got there. So SPD was told 60 kt and a hair, and the flight wasn't law 2's to the bit. That was a fault against the lead's condition, and the 0.001 m/s mends it.

**3. How gate 2b looks at the first tick.** Eight more flights failed it, from trim at 60 and 62 kt with the flaps up. The airplane is past the limit before the first tick there. The test looked at the airspeed and angle only after each tick, so it called the parting too soon. It now looks at what the laws read on the first tick too.

**4. How gate 2a's approach is flown.** As first flown the flaps went out as the approach began, in light turbulence and with full weight. The airspeed fell to 58.1 kt with the throttle at its stop, and two of the eight parted from law 2, at 7.7 and 8.4 s. That's the guard doing what it's for: under 60 kt with no power left. Now the airplane settles for a minute in still air with the flaps out first, like every other flight with flaps. **So the plan's sentence that "the guard only cuts climbs and an approach has none" was wrong:** with the throttle at its stop it works on an approach too. **Gate 2a's words allow the approach as first flown, so it fails as first written.** The settling is a proposal for the lead to rule on.

**5. The ground in the tests is 3,000 m under sea level,** since with no power left the airplane comes down some 2,000 ft.

## As run on the final law, 29 December to 2 January

On the players' airplane. After these gates had first passed on 27 December, law 3 got a guard for SPD off and a calmer heading hold ([m8-autopilot-slow-with-spd-off.md](m8-autopilot-slow-with-spd-off.md)). So all of them were flown again on the final law, and this is that run. The logs are in `m8-runs/slow-speed-hold/`, and the failed first runs of 27 December are in `first-runs.txt`.

| Gate | Result |
| --- | --- |
| **1** | Pass: 8 of 8 stay on. Slowest 56.3 kt, at most 13.0°, at most 17 ft low |
| **2a** | **Fails as first written:** two of the eight approaches at 65 kt part, at 7.7 and 8.4 s. Passes with the flaps out a minute before: all 9 approaches and all 23 other flights are law 2's to the bit. The approaches get down to 61.2 to 61.8 kt. *So the guard is never at work in them.* Approaches where it is are in the other note, under SO10 |
| **2b** | Pass, 96 flights: 16 part, none too soon, 52 leave the range without parting, and 28 never leave it. Failed at first on 16, see changes 2 and 3 above |
| **3** | Pass: 80 of 80 stay on. The slowest is 53.2 kt, so none is under 52. The last minute is at 62.1 to 62.2 kt with the flaps up at full weight, 60.0 to 60.2 in the others, and 64.9 to 65.5 in the bank where paper says so. At most 86 ft low on the way |
| **4** | Pass: the swings of 40 s after 40 s are 1.13, 0.19 and 0.03 kt at 58; 0.88, 0.15 and 0.02 at 60; 0.51, 0.15 and 0.03 at 62; and 0.78, 0.19 and 0.05 at 58 with full flaps |
| **5** | Pass: 45 of 45 stay on. Slowest 55.4 kt, at most 13.4°. The 40 level ones end at 59.9 to 62.4 kt, sinking at 209 to 341 ft/min. The five asked to climb at 1,000 ft/min climb at 281 to 297. In still air with the flaps up at full weight it's at most 12.3°, of 13. Failed at first on 17 of 45, see change 1 |
| **6** | Pass, in the full verify: every frozen trace and old recording is as it was. A flight on law 3 replays to the bit, also from the middle, and the build before it refuses a recording on law 3 in words, by its own test |
| **7** | (a) Pass: 64 of 64, lit 2.0 s after SPD aims faster, and it stays lit. (b) Pass: in all 24 it's lit once and stays. **(c) Fails in 10 of 45:** in 7 the autopilot lets go, and in 3 the sign lights 3.7 to 5.0 s after the airplane is 100 ft low. See below. (d) Pass: never lit in the 23 flights or the 8 approaches |
| **8** | Pass: 0.007 µs a tick more, of 0.05 allowed, three times on a quiet machine (0.0065 to 0.0069). *It times the two functions that look at the wing each tick, and not the ceiling's few sums.* The guide's own gate has 0.49 µs of 2 allowed |
| **9** | Pass on `b1484d31`, 2 January 2027: 1,800 passed, 0 failed, 327 ignored, and both cross-checks are clean |
| **Sixty fresh flights** | Pass, flown once, on 2 January 2027. All 48 that are judged stay on, the slowest at 53.5 kt and at most at 12.5°, and the guard had work in all 48. They end at 59.8 to 62.0 kt. The 12 in rougher air stay on too, the slowest at 52.4 kt, and law 2 stays on in none of those 12 (`fresh.txt`) |
| **Beyond the gates** | 84 more flights: other seeds, a bank, rougher air, power back after a minute, less or no throttle. **81 stay on,** the slowest at 53.1 kt. The other 3 have the engine throttled to nothing, and the autopilot lets go when its gyros run out of suction, at 54 to 60 kt with the wing far from the stall |
| **M7GroundWind** | **Pass: where law 2 stays on, law 3 does.** 81 flights on each: law 2 lets go in 77 and law 3 in 40. With no power left law 3 stays on in all 25 and law 2 in none. Slowing down and from trim it's no answer for this model: law 3 lets go in 40 of 56, by the stall reading: at 13.5 to 15.8° with the flaps up and 8.9 to 12.8° with them out. No player flies it |

### Gate 7(c): the engine weakens while the throttle is back

Gate 5 takes the power away by giving SPD no more than 0.30 to 0.35 of the throttle. SPD is then at its stop from the first moment, and the guard is ready. The sign goes by the whole throttle, so it can't be tried that way, and it stays dark in most of those flights. So gate 7(c) weakens the engine instead, to the same shares, at the moment the airplane is asked to slow down from 65 to 60 kt. That's harder on the law, and I hadn't seen it: SPD's throttle has to go all the way up first, and the guard waits for that.

| The same 45 flights | Law 2 lets go | Law 3 lets go | (c) not met on law 3 |
| --- | --- | --- | --- |
| In the app, as the gate flies them (`gate-7c.txt`) | 45, after 13 to 59 s | **7, after 16 to 25 s,** at 49.9 to 55.7 kt | 10 |
| The same in the simulation's own tests, in other air (`weak-engine.txt`) | 45 | 2 | 4 |
| Level at 60, 65 and 75 kt, the engine weakened the same way: 96 flights beside the gates, two minutes each | 64 | 2, both at 60 kt | *(no gate)* |

- **What happens:** the throttle is at about half as the airplane comes down through 60 kt, and it's only at its stop 13 to 23 s after the engine weakens. Until then ALT still holds the height, and the airplane is at 50 to 56 kt. It lets go for the stall reading at full weight, and for the airspeed at the light one. The other way, a guard that works before the throttle's stop, is for a later plan of its own, if Antigravity doesn't want it first.
- **The sign doesn't help there:** it's dark in 5 of the 7, as it waits for the throttle's stop too.
- **In the game** only the mixture does this, pulled back to about a quarter. Nothing else there takes so much of the engine's power and leaves it running.

**Planted bugs: all caught by the quick tests** that run every time, each bug planted alone. Those in the law: no floor, no 10°, no smoothing, never quite 60, no guard, the guard also with power in hand, the guard 3° early, a ceiling that never lifts, one that only sinks with the angle, the climb cut by the speed chosen, no cap, the lift's sign lost, law 3's speed on law 2, a guide refused on law 3, and the smoothed speed or the ceiling kept over a switch-off. Those in the sign: out after 2 s and not 10 (7b and 7c's standing flights fail), and without the guard's part (7c's).

- **One got through at first:** the kept angle going on up under the ceiling. Its test was mended, and it catches it now.

## The engine stopped with SPD on: told, and no gate

**Written on 2 January 2027, before it's flown.** The lead asked for it, as a player can stop the engine with the mixture, the fuel or the ignition. The flights are gate 7(c)'s own 45, with the mixture pulled to idle cut-off at the moment the slower speed is asked for, on law 2 and on law 3, once each. They come after the two fresh sets. No set that's flown covers it: with the throttle held to nothing, the engine still idles.

**What I expect:**
- **Law 2 lets go in all 45,** within 10 to 40 s, at 50 to 57 kt.
- **Law 3 lets go in all 45 too, in two ways.** In 15 to 30 of them it's as with the weak engine, at 49 to 56 kt after 10 to 25 s, since the guard waits for the throttle to reach its stop. The others settle at 60 kt and go on down, until the propeller turns too slowly for the pump that drives the gyros. That's after 20 to 200 s, at 55 to 62 kt.
- **LOW SPD** lights in about half of law 3's flights, 13 to 25 s after the engine stops, and in none of law 2's.
- **Law 3 is worse in none.** Worse is: it lets go more than 1 s sooner than law 2 in the same flight, or at an airspeed more than 1 kt lower.

**As flown, on 2 January 2027** (`engine-stopped.txt`), once each:

| | Law 2 | Law 3 |
| --- | --- | --- |
| Lets go | 45 of 45 | **42 of 45.** The three that stay on are climbs begun at 70 kt with the flaps up |
| When | 8 to 16 s after the engine stops | 10 to 19 s |
| At | 49.4 to 57.3 kt | 49.5 to 58.8 kt |
| Why | 9 for the gyros' suction, the others for the stall reading or the airspeed | 17 for the gyros' suction, 8 for the stall reading, 17 for the airspeed |
| LOW SPD before that | never | in 17 of the 42, 0.3 to 17 s before. In 25 it stays dark |

- **What the player sees:** on law 2 the autopilot goes off 8 to 16 s after the engine stops, with no sign before it. On law 3 it goes off 10 to 19 s after, with LOW SPD lit first in two flights of five. On both, AP OFF flashes, and the airplane is at 50 to 59 kt and up to 150 ft low.
- **Law 3 is worse in one, by the line above,** where I'd said in none: 1,027 kg, flaps up, seed 172. It lets go 2.4 s later than law 2, but at 52.2 kt where law 2 has 53.9. Law 3 goes there for the gyros' suction with the stall reading at 0.51, and law 2 for the stall reading. *The lead's answer, 2 January: it's told and doesn't hold the request, as law 3 is further from the stall there. My line stays as written, and the request names the flight as over it.*
- **I was wrong about the time, too.** I'd expected the flights that the guard catches to go on for 20 to 200 s. But the propeller slows with the airplane, and at 52 to 57 kt it turns too slowly for the gyros 15 to 19 s after the engine has stopped. A later guard that works before the throttle's stop has to reckon with that.

## Sixty fresh flights for the new guard

**Chosen on 28 December 2026 and pushed before any of them is flown.** The guard for no power left was changed after gate 5 had failed on it, and its numbers were found on gate 5's own flights. So the lead asked for at least
45 that it wasn't designed on. They're in `m8-runs/slow-speed-hold/fresh.tsv`, and `fresh.py` takes every number from a hash: 1,000 to 1,157 kg, 1,000 to 9,000 ft, any flaps, any heading and wind, gusts, a throttle at 0.6 to 1.0 of gate 5's, a chosen speed
of 50 to 64 kt, level, turning at 25° of bank or climbing. Five minutes each, on new seeds.

- **Passes if** in the first 48 nothing lets go. Their turbulence goes up to a third, as gate 5's does. A slowest airspeed under 52 kt is told.
- **The guard has to have worked in at least 45 of them:** the throttle at its stop and the wing past its limit at some time. If it's fewer, `fresh.py` goes on from 61 with the same rule until it's 45.
- **The last 12 are rougher than any gate asks** (0.42 and 0.5). They're told beside law 2's, and not judged.
- **No number of the law changes for them.** If one lets go, that's the result, and the lead has it.

## The lead's answers

1. **May the limit come down with the flaps?** *Yes, at first. Then, with the paper above: yes to the 60 kt floor with 10° at every flap stop instead.*
2. **Gate 1's height, 30 ft where the half page said 20?** *Yes, once the evidence is in the folder.* It's part 5 of `flown.txt`: from trim, today's law is 20 to 23 ft low at 62 to 70 kt in light turbulence, and 21 to 27 at 60. So 20 would ask more of this than the altitude hold gives anywhere. Those flights are from before the plan.
3. **M7GroundWind flown and not judged?** *Not on its numbers, but where law 2 stays on, law 3 has to.*
4. **SPD shows the speed chosen while it flies a faster one, with LOW SPD lit?** *My default stands. It goes to the user with the next batch, with a picture, together with the sign's word.*
5. **Gate 7(c) fails in 10 of 45. Does the law change?** *No. It goes down as failed as worded and is named in the request's first lines, with law 2's 45 of 45 and the two other sets beside it. A guard that works before the throttle's stop goes on the open list as a later plan of its own, and Antigravity is asked whether it has to come before law 3 may be used.*
6. **The engine stopped with SPD on?** *Told, and no gate. See its section for the one flight that's over my own line.*
