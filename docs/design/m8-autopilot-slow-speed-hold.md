# M8: SPD keeps the wing from the stall at slow speed

**Status, 27 December 2026: a plan, no code.** The lead chose option A of the half page (SPD adds speed past 10° of angle of attack) and asked for two things in the plan: how recordings carry it, and where the added speed ends. The gates below are frozen once the lead has answered the four questions at the end. It's flight-model code, so the plan and the code go to Antigravity. It comes after the LOW SPD sign ([m8-autopilot-guard-sign.md](m8-autopilot-guard-sign.md)).

## What's wrong

With ALT and SPD on, nothing keeps the wing from the stall. The altitude hold's guard works only with SPD off. SPD goes by the airspeed chosen and never looks at the wing.

**Flown on today's law, on the players' airplane, at full weight** (`m8-runs/slow-speed-hold/flown.txt`):

| Slowing from 75 kt | Flaps up | 1st stop | 2nd stop | Full |
| --- | --- | --- | --- | --- |
| In still air it lets go at | 58 kt and slower | 56 and slower | 55 and slower | 53 and slower |

- **In light turbulence it lets go at 60 kt with the flaps up,** on all four seeds, about 25 s after SPD is turned down from 75. From trim at 60 it was two of four.
- **So it isn't only turbulence,** as my half page had it. SPD nearly closes the throttle, the speed falls about 4 kt past the one chosen, and by then the wing is past 15°.
- **With the flaps out it isn't 10° either.** The stall comes at a smaller angle then. At full flaps the autopilot lets go at 8.7°, by its own lowest airspeed of 50.5 kt. My half page said that A follows the flaps by itself. **It doesn't,** see question 1.

## What it does

**A third law for the autopilot,** `Law` number 3. It's law 2 with two additions, both only with SPD on.

**1. SPD never flies slower than the wing's limit asks.** Each tick it works out the airspeed at which the wing would carry the load of the moment at the limit angle:

    slowest = airspeed × √((angle − angle of no lift) / (limit − angle of no lift))

- **SPD aims for the larger of the speed chosen and this one,** smoothed over 2 s. At full weight with the flaps up it's 62.1 kt.
- **It goes with the weight, the bank and the load by itself:** the angle has them in it. A lighter airplane gets a lower speed.
- **It's worked out and not a gain,** so there's no gain to tune. It hardly changes while the airplane slows, so it doesn't add a second swing to SPD's own, which takes 41 s and goes 40% past. "So many knots for each degree over 10°" does add one, and it settles between the two speeds.
- **The limit** is 10° with the flaps up, 8.5° at the first stop, 6.4° at the second and 4° at full, with straight lines between. Each is 5.5° under where today's law lets go. In level flight at full weight that's 62.1, 59.3, 57.9 and 57.0 kt.
- **The angle of no lift** is −3.46° with the flaps up and 8.25° less at full. It's fitted to level flight. An error in it matters little, since at the limit itself it drops out.
- **The climb's cut for a slow airspeed** goes by the speed SPD aims for, not the one chosen.

**2. Past the limit the climb gives way.** Here the lead asked which it is when SPD has nothing left to give: **it's the guard, not letting go.**

- From the limit to 1.5° past it, a climb asked for fades to none, and the kept angle isn't let past that point.
- **With power in hand it does little,** since SPD brings the angle back to the limit.
- **At full power with the angle still past the limit** it holds the wing at up to 1.5° past, and gives up height for it. The airplane sinks, or climbs less than asked, at about 59 kt with the flaps up.
- It goes by the angle and not by whether the throttle is at its stop. A guard that comes and goes with the throttle would swing against it.

**Where the added speed ends: 68 kt.** SPD never aims for more than that by this rule, or for more than the speed chosen if that's faster. The most it needs on paper is 67.0 kt, in a 25° bank in light turbulence. So the cap only matters for heavy gusts or a wrong reading.

**What the pilot sees:** SPD still shows the speed chosen. **LOW SPD lights** once the speed aimed for has been over 1 kt more than the one chosen for 2 s, and goes out after 2 s without. The window works that out from the sensors with the simulation's own function, so nothing new is in the snapshot.

## Recordings

- **A new flight's recording says `"autopilotLaw":3`.** The field is there already.
- **Recordings on laws 1 and 2 replay as they did, to the bit.** Law 3 is tested for by name wherever it differs, and a replay sets the law from its recording.
- **An older build refuses one on law 3 before it reads the body:** "recorded with a newer autopilot (law 3); this version knows 1 and 2". One from before law 2 refuses it for a field it doesn't know. Neither plays it wrong.
- **A guide (NAV and APR) is taken on laws 2 and 3.** Two tests of the law today ask for law 2 exactly: in `autopilot.rs` and in `recording.rs`. A third in `guide.rs` decides whether NAV and APR are offered. All three change.
- The smoothed speed is one more number in the autopilot's own memory. It starts at the first look with SPD on, is forgotten with the rest at switch-off, and is copied with it for a tick that's put back.

## Gates

All on law 3, on the players' airplane (Systems), at 2,000 ft and full weight unless a gate says otherwise. "Light" is a turbulence of 1/3, on the seeds 172, 114650, 3123124719 and 3190065193. M7GroundWind flies gates 1, 3 and 5 too. That's written down and not judged, since no player flies it.

| | Passes if | Paper says |
| --- | --- | --- |
| **1.** 58 and 60 kt from trim, light, ten minutes | It stays on, at most 30 ft low | 13.0°, 21 ft |
| **2.** The same as law 2, bit for bit, wherever the slowest speed stays under the one chosen: level from trim at 65, 75, 90 and 110 kt in still air, at 75, 90 and 110 in light, a climb at 500 ft/min at 75, and an approach on APR at 90 with full flaps | Every tick's state is the same | nothing asked |
| **3.** From 75 kt to 58 and to 50, light, at each flap stop, five minutes, and 65 kt in a 25° bank | It stays on, and the last minute's mean airspeed is within 1.5 kt of the paper's | 12.9, 11.7, 9.9 and 7.8°; 62.1, 59.3, 57.9 to 58.3 and 57.0 to 58.0 kt; 65.5 in the bank |
| **4.** 58, 60 and 62 kt, a minute of light, then still air | In each 40 s after it, the airspeed's highest less its lowest is at most 0.6 of the 40 s before, until it's under 0.3 kt | 0.67, 0.13, 0.02 kt at 58 and 60 |
| **5.** No power left: VS 1,000 ft/min at 60 kt from 8,000 ft; and 60 kt level, with the throttle held to 0.3 of its travel | It stays on for five minutes, light and still. The angle is at most 3° past the limit in still air | 12.4° and 335 ft/min; 12.2° still, 13.6° light, 320 ft/min down |
| **6.** Recordings: laws 1 and 2 | Every frozen trace and old recording is as it was. One on law 3 replays to the bit, also from the middle. A build that knows two laws refuses it by the words above | |
| **7.** The sign | Lit in gate 3's flights within 5 s of SPD aiming over 1 kt more. No more than one change a minute in gate 1's last nine minutes. Never lit in gate 2's | |
| **8.** Cost | At most 0.05 µs a tick more than law 2 | |
| **9.** The full verify and both cross-checks | | |

**How the throttle is held in gate 5** without changing the airplane: the test caps the throttle the autopilot gives, as a test-only seam like the others in `autopilot.rs`.

**Gate 2's words differ from the half page's** ("wherever the angle stays under 10°"). Slowing toward 58 kt, SPD has to stop at 62 before the angle is there, or it goes past.

**Planted bugs:** the limit fixed at 10° for every flap stop (3); no smoothing (4, or it's found not to matter); no guard (5); the guard only at full throttle (5); the climb's cut by the speed chosen (5); the cap left out (a test of its own, by a made-up reading); law 3's speed on law 2 (6); the smoothed speed kept over a switch-off (6); a guide refused on law 3 (gate 2's approach).

## How good the paper is

`m8-runs/slow-speed-hold/paper.py` has the airplane as a point with lift, drag and a quick pitch, and the autopilot's holds written out again. Its output is `paper.txt`.

- **SPD's own step from 62 to 63 kt:** 63.47 kt at the top after 21 s, and 63.41 after 21 s in flight.
- **It's too kind to today's law by about 0.8°** slowing with the flaps up: 13.9° at 59 kt where 14.7 was flown. At 58 kt, where the flight let go, it stays on. So I took the band of 1.5° over 2 or 3°: with 3° it came within 0.1° of letting go with no power left.
- **At full flaps it's too harsh** by a knot or two, near the autopilot's lowest airspeed.
- **In severe turbulence** (1.0) it lets go at 60 kt on both laws, within seconds. Law 3 doesn't claim that.

## What it costs the player

- **SPD at 58 kt with the flaps up flies 62.** Today it lets go there, and at 59 and 60 kt it sits at 11 to 12°, past the start of the stall reading.
- **Slowing to those speeds it goes lower for a moment** than today: 95 ft on paper with the flaps up, where today's is 76 at 60 kt, and up to 180 ft at full flaps from 75 to 50 kt. Today's lets go there.
- At 65 kt and faster in level flight nothing changes.

## Questions for the lead

1. **May the limit come down with the flaps?** The half page had 10° throughout, and you chose A on that. With 10° throughout, on paper it still lets go at 56 kt with the second stop or full flaps, on all four seeds. **I'd let it come down,** and the plan is written so.
2. **Gate 1's height: 30 ft, where the half page said 20.** Today's law is up to 23 ft low at 62 to 70 kt in the same air, and 27 at 60. So 20 would ask more of this than the altitude hold gives anywhere. This is from flights before the plan, not from a result of it.
3. **M7GroundWind flown and not judged:** all right?
4. **SPD shows the speed chosen while it flies a faster one,** with LOW SPD lit. That's something a player notices. My default is as written. The other way is to move the number itself, which loses what the pilot chose.
