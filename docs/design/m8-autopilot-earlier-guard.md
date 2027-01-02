# M8: SPD's guard begins before the throttle is at its stop

**Status, 2 January 2027: being built. The gates and predictions were fixed before any code, and the lead approved them, with EG14 and the one change allowed below added first. EG9's first part failed as first written on the first build, and the lead has ruled on it: see "EG9 as first written". No full set has been flown yet.** The lead asked for it, in case Antigravity wants it before law 3's code lands. It builds on law 3 as it is at `791a2021` and changes none of its three commits. It's flight-model code, so the plan and the code go to Antigravity.

## What's wrong

With SPD on, law 3 lowers the nose only when two things are so: the wing is past its limit (under 60 kt, or over 10°), and SPD's throttle is at its stop. When the engine weakens while the throttle is back, the second takes too long. That's gate 7(c) of [m8-autopilot-slow-speed-hold.md](m8-autopilot-slow-speed-hold.md):

- SPD opens the throttle slowly, and it's at its stop 13 to 23 s after the engine weakens. By then the airplane is at 50 to 56 kt.
- **In 7 of 45 flights the autopilot lets go,** and in 5 of the 7 LOW SPD is dark, as the sign waits for the throttle's stop too.

## The plan: first all the power, then the nose

**1. SPD adds throttle by how far the wing is past its limit.** The angle past the limit is law 3's own `past`, smoothed over 1 s. **Each degree adds 0.2 of the throttle's travel** to what SPD gives by itself. It's added at once and taken back by at most 0.1 of the travel a second.

**2. The guard begins as it does today,** once the throttle is at its stop and the wing past its limit. It just gets there sooner.

**3. While the guard holds the nose down, the throttle stays at its stop.** Otherwise the added throttle would go as the wing comes back to its limit, the guard would let the nose up again, and the two would take turns. When the guard is done, the throttle comes back by the same 0.1 a second.

- **With a whole engine the same throttle brings the airspeed back,** so the guard mostly has nothing to do. That's why I add power and don't lower the nose sooner: see "The other way".
- **SPD's own sums aren't touched.** What's added is on top of them and not part of them.
- **Nothing else changes:** not the limit, the ceiling's own numbers, the heading's calmer gain, the speed SPD aims for, or anything with SPD off.
- **A flight whose wing never goes past the limit is the same to the bit as on law 3 today.** So level flight at 65 kt and faster stays law 2's once the flaps have settled, as the lead's condition asks. *First written without "once the flaps have settled", which was wrong: letting out full flaps at 65 kt isn't law 2 to the bit any more.*
- **LOW SPD's rule stays as it is.** It lights sooner because the throttle is at its stop sooner.
- **Two more numbers in the autopilot's memory:** the smoothed angle and the added throttle. They're forgotten at switch-off and with SPD off, and copied with the rest for a tick that's put back.

## What the player notices

- **The engine weakens:** the throttle is at its stop after about 5 to 15 s where it took 13 to 23, LOW SPD lights, and the nose goes down. The airplane glides at 60 to 62 kt and the autopilot stays on.
- **Slowing down with a whole engine:** the throttle opens sooner as the airplane reaches the speed chosen. It gets less slow and less low: on paper 58 ft at most in place of 79.
- **The cost: the throttle moves more near 60 kt in turbulence.** On paper it's 4.6 a minute in place of 1.7 in light turbulence, where 1 is the whole travel. The engine can be heard doing it. At 65 kt and faster it's as now.

## Gates

**Frozen on 2 January 2027, before any code.** The commit that has them is pushed first. All on law 3, on the players' airplane (Systems). "Light", the four seeds, both weights and the flaps' stops are as in the slow-speed note, and "weakens" is its gate 7(c)'s way: the engine keeps 0.30, 0.30, 0.33 or 0.35 of its power by the flaps' stop. **"As built" is law 3 without the added throttle,** kept behind a test-only switch.

| | Passes if | Paper: as built | Paper: planned |
| --- | --- | --- | --- |
| **EG1.** Gate 7(c)'s own 45 flights | **Nothing lets go** in five minutes. The slowest airspeed is printed | 51.3 kt | none; 53.1 kt; the guard begins after 4 to 15 s |
| **EG2.** LOW SPD in those 45 | 7(c) as it's worded: lit before the airplane is 100 ft low, and from there to the end | not met in 4 | met in all, 6.5 s before at the least |
| **EG3.** Level at 60, 65 and 75 kt as the engine weakens, 96 flights of two minutes | Nothing lets go | 51.6 kt | none; 53.8 kt |
| **EG4.** In a 25° bank at 60 kt, 40 flights | Nothing lets go | 7 let go | none; 53.0 kt |
| **EG5.** Sixty fresh flights, `m8-runs/earlier-guard/fresh.tsv`, flown once on the final code | See below | 15 of 41 let go | 0 of 41 |
| **EG6.** The whole engine, slowing: SPD's gate 3, 80 flights, and 60 more from 75 and 65 to 60 kt with the flaps out | Nothing lets go. In each flight it's at most 5 ft lower than as built and at most 0.5 kt slower. With the flaps out to 60 kt, LOW SPD lights in at most 3 of the 60, and goes out again | 79 ft low, 54.2 kt | 58 ft low, 55.6 kt; never lower in any, 0.2 kt slower at most; never lit |
| **EG7.** The whole engine, slow for ten minutes: the flights of SPD's gate 7(b), 24 | At most 30 ft low. LOW SPD changes at most once in the last nine minutes. After the first 10 s the guard has work for at most 5 s. The throttle moves at most 8 a minute, by its changes from second to second | 18 ft; 1.7 a minute | 20 ft; never at work; 4.6 a minute |
| **EG8.** The engine weakens for a minute, then is whole again, 40 flights | Nothing lets go, at most 78 kt, and two minutes later it's within 50 ft of its altitude | 69.1 kt, 21 ft | 73.3 kt, 22 ft |
| **EG9.** The same to the bit | SPD's gate 2a as flown now: law 2's ~~for the whole flight~~ **from where the flight has settled** (the lead's ruling, 2 January). Its gate 2b's 96: as built until the first tick with the wing past its limit. Ten flights of SO2 with SPD off: as built for the whole flight | | |
| **EG9b.** The minute in which gate 2a's flights and approaches settle with the flaps out (the lead's, 2 January) | Beside as built: the slowest airspeed is no slower, the height is never more than 5 ft different, and nothing lets go | | not on paper: it has no flaps moving |
| **EG10.** Law 3's gates with SPD on | SPD's gates 1, 3, 4, 5, 7(a), 7(b), 7(d) and M7GroundWind's line, as worded. NAV's and APR's gates in the app, and its gate 14 | | gate 4's swings are 1.57, 0.13 and 0.02 kt at 58, where as built they're 0.72, 0.05 and 0.01 |
| **EG11.** Recordings | A flight with the added throttle at work replays to the bit, also from the middle. Laws 1 and 2 are as they were | | |
| **EG12.** Cost | At most 0.05 µs a tick more than as built | | |
| **EG13.** The full verify and both cross-checks | | | |
| **EG14.** A descent with the whole engine: SPD at 60 kt and VS at 500 ft/min down, from 65 kt, both weights, the flaps' stops, still and light, 40 flights of three minutes | Nothing lets go. In each flight the mean rate of descent over the last two minutes is within 50 ft/min of as built. After the first 10 s the guard has work for at most 5 s | 493 to 500 ft/min; 56.5 kt | 493 to 500 ft/min, at most 1 apart; 57.1 kt; the guard is never at work |

**EG5 in full.** `fresh.py` takes every number from a hash: 1,000 to 1,157 kg, 1,000 to 9,000 ft, any flaps, heading and wind, an engine that keeps 0.10 to 0.50 of its power from 0 to 40 s after a slower speed is asked for, 50 to 64 kt chosen, level, turning or climbing.

- **Seven of the first 48 aren't judged:** 3, 6, 14, 17, 18, 22 and 48. On paper their throttle is at its stop already when the engine weakens, so no guard can begin sooner. Two of them let go on paper: climbs at full power that lose over 80% of it. They're told beside law 3 as built. *If another flight has its throttle there as flown, it's still judged.*
- **The other 41 pass if at most 2 let go, and none that stays on as built.** I'd like to ask for none, but paper doesn't carry it. Its slowest is 50.9 kt in flight 47, 51.4 in 42, 51.5 in 29 and 51.6 in 11. The autopilot lets go at 50.5, and flights differ from paper by up to 1.6 kt downward. **So I expect 0 to 3 to let go.**
- **The last 12 are rougher than any gate asks.** They're told beside law 3 as built and not judged.

**EG9 as first written failed, on the first build.** Two of gate 2a's 23 flights and its 8 approaches at 65 kt part from law 2, 6.7 s into the minute in which full flaps settle. The airspeed dips to 58.7 kt as the flaps go out, so the wing is 0.6° past its limit for a moment, and throttle is added. As built, law 3 does nothing there, as the throttle isn't at its stop. It's small: the throttle goes to 1.00 in place of 0.96 at 1,157 kg, and to 0.92 in place of 0.88 at 1,027, the slowest airspeed is 0.1 kt faster, and the height is the same to 1 ft. I asked the lead before I changed the gate or the law. They ruled that EG9 reads from where the flight has settled, with EG9b as a bound on the minute before. For that the added throttle is off in the tests while the flaps settle. The other way was a band past the limit in which nothing is added. It would cost every flight some of the time that the guard gains, so neither of us wanted it.

**EG14 is the lead's,** added before any code. The other gates are all level, turning or climbing. In a descent the throttle starts near idle, where added throttle has the most to push. On paper it's between idle and half there, so it's far from its stop. In turbulence of 0.5 the rates are 2 ft/min apart at most.

**The one change allowed, fixed by the lead before any flight.** If EG6 or EG7 fails at 0.2 a degree, it may go to 0.15, once. Then every gate but EG5 is flown again. EG5 flies only on the final code, and there's no second drawing of flights. No other number moves without the lead.

**Told, and no gate:**
- **The bank and the heading as the throttle opens, in EG4's 40 flights.** More power brings the nose up and yaws the airplane, and paper has neither. I print the most that each strays in the 10 s after the engine weakens, beside as built. *A weakened engine has less of both to give, so I expect at most 2° more in either.*
- **The engine stopped, gate 7(c)'s 45 flights.** On paper 19 let go in place of 45, 16 of them for the gyros' suction. Flown as built it's 42. **I expect 10 to 30.** Worse in none, by the line of the slow-speed note: more than 1 s sooner, or at an airspeed more than 1 kt lower.
- **Eight approaches on APR at 65 kt with full flaps, where the engine weakens at 1,000 ft over the runway.** I expect the airplane to leave the slope with LOW SPD lit, as with SPD off. What should happen then is question 1 of law 3's request to Antigravity.

**Planted bugs:** no added throttle (EG1, EG2); three times as strong (EG7); not smoothed (EG7, or it's found not to matter); taken back at once (a test of its own); the throttle not held while the guard works (a test of its own, and EG1 if it swings); added with the wing under its limit too (EG9); added with SPD off (EG9); added on law 2 (the flight on law 2 with its end written down); either number kept over a switch-off or with SPD off (EG11).

**Which run every time:** of EG1, EG3, EG4, EG6 and EG8 one flight each at full weight with the first flap stop, in light turbulence, and EG9 and EG11 in short. The full sets are ignored tests with their output kept beside this note.

## How good the paper is

`m8-runs/earlier-guard/paper.py` has the airplane of the slow-speed note's paper and law 3 as it's built. Its output is `paper.txt`. I flew gate 7(c)'s 45 again on law 3 as built, recorded them, and put them beside it (`flown.txt`):

- **The slowest airspeed is within 1.6 kt below paper's and 2.5 above, 0.1 below on average.** The guard begins after 13 to 23 s in flight and 11 to 20 on paper.
- **With a whole engine paper is about a knot too kind:** SPD's gate 3 got down to 53.2 kt and 86 ft low in flight, where paper has 54.2 and 79.
- **Paper has no roll or yaw.** In gusts the stall reading lets go at a smaller angle than paper's stall, 12.3° at the first flap stop and not 14. So I count what goes over the smallest angle seen in flight too: 17 of the 45 as built, where 2 to 7 let go in flight, and none as planned.
- **The plan's rule on the recorded flights themselves,** without paper: the added throttle would be at its stop after 5 to 15 s, 3 to 10 s sooner than it was. In the two that let go here it would have begun 9 and 4 s before that.
- **Paper has been wrong about this guard before.** The first one passed on paper and failed gate 5 in flight, by a swing of the bank that paper can't show. This one uses the guard that's been flown since, only sooner, so I think that risk is smaller. EG1, EG4 and EG5 are there to find out.

## How strong: 0.2 a degree

| Each degree adds | Over the gusts' stall, EG1 | Slowest, EG1 | The guard at work with a whole engine, EG7 in turbulence of 0.5 | Lowest there |
| --- | --- | --- | --- | --- |
| nothing (as built) | 17 of 45 | 51.3 kt | never | 27 ft |
| 0.15 | 1 | 52.9 | 0 s after the first 10 | 29 ft |
| **0.2** | **0** | **53.1** | **0 s** | **30 ft** |
| 0.25 | 0 | 53.6 | up to 78 s | 68 ft |
| 0.3 | 0 | 54.2 | up to 92 s | 74 ft |

**Stronger isn't better.** From 0.25 on, gusts alone open the throttle to its stop, the guard starts with a whole engine, and the airplane swings between the two. So 0.2 has room on both sides, and a first change after a failed gate would have to stay under 0.25.

## The other way, and what this doesn't do

- **A guard at a line of its own, whatever the throttle does.** With a whole engine it gives up height where power would do: 302 ft low in EG6 on paper, with the line at 1.5° past the limit, and 171 ft at 2.5°. And LOW SPD would need a new rule, since the throttle isn't at its stop then. A ceiling that also worked with power in hand failed SPD's gate 1 in flight too.
- **A stopped engine still ends in AP OFF in some flights.** At 60 kt the propeller turns just fast enough for the gyros, and 15 to 20 s at under about 58 kt lose them. Helping that would take a faster glide, which is another choice.
- **A climb at full power that loses most of it** isn't helped, as above.
- **Severe turbulence** isn't claimed, as in the slow-speed note.

## The lead's answers, 2 January 2027

1. **Is it part of law 3, or a law 4?** *Part of law 3, as long as recordings on law 3 exist only in tests. When it's built I look whether one is kept in the repository, in a release or in a fixture. If there is one, or if players can fly law 3 by then, it's law 4.*
2. **EG5 allows 2 of 41 to let go. Is that the right line?** *Yes, and none that stays on as built. I drew the flights and ran them on paper before I wrote the line. If it fails, it has failed as worded.*
3. **The throttle moves more near 60 kt in turbulence, and it's heard.** *It goes to the user with the next batch, with two short sound recordings at 60 kt in light turbulence, as built and as planned. Nothing of it reaches players before they get law 3.*

**When:** after the finer clouds' check, in commits of its own on top of law 3's. If the answer to law 3's request changes something under it, it stops there and the lead hears of it. It goes to Antigravity as one request, with the plan, the code and the flights.
