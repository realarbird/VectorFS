# M8: SPD keeps the wing from the stall at slow speed

**Status, 27 December 2026: the gates are frozen, and nothing is coded or flown on the new law yet.** The lead chose option A of the half page (SPD adds speed past 10° of angle of attack), answered the first plan's four questions, and then approved one change to it: a floor of 60 kt in place of a limit for each flap stop. "What changed since the first plan" has why. It's flight-model code, so the plan and the code go to Antigravity together. It comes after the LOW SPD sign ([m8-autopilot-guard-sign.md](m8-autopilot-guard-sign.md)).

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

The faster of the last two is smoothed over 2 s. All of them are the indicated airspeed that the sensors read, the same one that the guard, the chosen speed and the autopilot's own lowest airspeed go by.

| The speed at 10° in level flight | Flaps up | 1st stop | 2nd stop | Full |
| --- | --- | --- | --- | --- |
| 1,157 kg, full weight | **62.1 kt** | 56.5 | 52.1 | 48.5 |
| 1,027 kg, the lightest a player gets | 58.5 | 53.2 | 49.1 | 45.7 |

- **So in level flight the 10° matters only with the flaps up and a heavy airplane.** Everywhere else it's the 60 kt. In a bank the 10° comes sooner, 65.2 kt at 25° of bank with the flaps up.
- **The 10° goes with the weight, the bank and the load by itself:** the angle has them in it.
- **It's worked out and not a gain,** so there's no gain to tune. It hardly changes while the airplane slows, so it doesn't add a second swing to SPD's own, which takes 41 s and goes 40% past. "So many knots for each degree over 10°" does add one, and it settles between the two speeds.
- **The angle of no lift** is −3.46° with the flaps up and 8.25° less at full, by the flaps' own position. It's fitted to level flight. An error in it matters little, since at 10° itself it drops out.
- **The climb's cut for a slow airspeed** goes by the speed SPD aims for, not the one chosen.

**What 60 kt rests on.** The autopilot lets go at 50.5 kt, whatever the wing does, and slowing down SPD goes 4 to 5 kt past its speed in light turbulence. With no power left and the guard holding, the lightest airplane gets down to 52.9 kt on paper with a floor of 60, 51.8 with 59 and 50.9 with 58.

**2. Past the limit the climb gives way.** Here the lead asked which it is when SPD has nothing left to give: **it's the guard, not letting go.**

- **The limit** is the angle the wing would have at 60 kt with the load of the moment, or 10° if that's less. So it's passed when the airspeed is under 60 kt or the wing over 10°, and never otherwise.
- From the limit to 1.5° past it, a climb asked for fades to none, and the kept angle isn't let past that point.
- **With power in hand it does little,** since SPD brings the airspeed back.
- **At full power with the angle still past the limit** it holds the wing at up to 1.5° past, and gives up height for it. The airplane sinks, or climbs less than asked, at about 59 kt with the flaps up and 57 with them out.
- It goes by the angle and not by whether the throttle is at its stop. A guard that comes and goes with the throttle would swing against it.

**Where the added speed ends: 68 kt.** SPD never aims for more than that by this rule, or for more than the speed chosen if that's faster. The most it needs on paper is 67.0 kt, in a 25° bank in light turbulence. So the cap only matters for heavy gusts or a wrong reading.

**What the pilot sees:** SPD still shows the speed chosen. **LOW SPD lights while the airplane flies a faster one:** once the speed aimed for has been more than 0.5 kt over the one chosen for 2 s. It goes out once that's been 0.2 kt or less for 10 s.

- **It also lights when the guard holds the climb back with no power left,** since SPD's own speed may be 60 then too: a climb is wanted, by the same rule as with SPD off, and the angle has been past half of the 1.5° for 2 s. It goes out after 10 s without.
- **With SPD on it says LOW SPD for good. LOW PWR would be wrong here,** since SPD has the throttle and there's nothing for the pilot to add. If the user picks LOW PWR for the case with SPD off, this one still says LOW SPD. That word is asked with the next batch of questions, with a picture of this one too.
- **The first plan's rule was wrong** (over 1 kt, and out after 2 s). At 61 and 61.5 kt with the flaps up, on paper in light turbulence, it changes 13 times a minute, and at 59 kt with full flaps it never lights. The gate didn't ask about those speeds. It does now.
- **On paper it also lights in a climb on VS at 60 kt in light turbulence** with power in hand, where it needn't. That's at the floor itself, and I leave it.
- The window works it out from the sensors with the simulation's own function, so nothing new is in the snapshot.

## Recordings

- **A new flight's recording says `"autopilotLaw":3`.** The field is there already.
- **Recordings on laws 1 and 2 replay as they did, to the bit.** Law 3 is tested for by name wherever it differs, and a replay sets the law from its recording.
- **An older build refuses one on law 3 before it reads the body:** "recorded with a newer autopilot (law 3); this version knows 1 and 2". One from before law 2 refuses it for a field it doesn't know. Neither plays it wrong.
- **A guide (NAV and APR) is taken on laws 2 and 3.** Two tests of the law today ask for law 2 exactly: in `autopilot.rs` and in `recording.rs`. A third in `guide.rs` decides whether NAV and APR are offered. All three change.
- The smoothed speed is one more number in the autopilot's own memory. It starts at the first look with SPD on, is forgotten with the rest at switch-off, and is copied with it for a tick that's put back.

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

**What I expect that paper doesn't say:** paper is about 2 kt too kind to the first gust from trim. Flown on law 2, 65 kt in light got down to 60.5 kt, where paper has 62.4. So on the approach at 65 kt the airspeed may come within half a knot of 60, or touch it. It should still be law 2's to the bit there, as the guard only cuts climbs and an approach has none.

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

## The engine stopped with SPD on: told, and no gate

**Written on 2 January 2027, before it's flown.** The lead asked for it, as a player can stop the engine with the mixture, the fuel or the ignition. The flights are gate 7(c)'s own 45, with the mixture pulled to idle cut-off at the moment the slower speed is asked for, on law 2 and on law 3, once each. They come after the two fresh sets. No set that's flown covers it: with the throttle held to nothing, the engine still idles.

**What I expect:**
- **Law 2 lets go in all 45,** within 10 to 40 s, at 50 to 57 kt.
- **Law 3 lets go in all 45 too, in two ways.** In 15 to 30 of them it's as with the weak engine, at 49 to 56 kt after 10 to 25 s, since the guard waits for the throttle to reach its stop. The others settle at 60 kt and go on down, until the propeller turns too slowly for the pump that drives the gyros. That's after 20 to 200 s, at 55 to 62 kt.
- **LOW SPD** lights in about half of law 3's flights, 13 to 25 s after the engine stops, and in none of law 2's.
- **Law 3 is worse in none.** Worse is: it lets go more than 1 s sooner than law 2 in the same flight, or at an airspeed more than 1 kt lower.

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
