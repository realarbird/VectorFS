# M7: the solver's jump when the air comes from straight behind

By Claude2, 25 December 2026, by the lead's word. **Status: repair A is in the solver since 27 December (`c0dcfaa5`), approved by Antigravity, and its gates have run again as it ships (the last section).** *Before that:* **it was chosen by the lead, and only a test build had it. The jump is measured (runs 189 to 191, and 196 from a settled stand) and has to be repaired. A and B have both passed gates J1 to J6 (runs 198 to 201). B is out, because past 90° its surfaces push harder than their own sections (run 202). A's own shape matters too, by up to 51 N on the tail (run 204). Gate J1b, on the spins, is flown (runs 231 to 233) and fails by its own rule: two of six flat spins turn over 15% faster on A. The lead has seen that and A stands ("The lead's ruling", at the end), on one condition: J1b is flown again with the section past 90° in.**

**What A is:** past 90° both limits on the lift line are multiplied by sin² of the angle, so they meet at 0 at 180°. **Its known fault:** past 90° the wing's wake still reaches the tail with the wrong sign. At 135° in 25 kt it takes 43 N of the tail's 483, where a little should be added. **Its sin² has no source, and the tail feels the choice:** with |sin| or sin⁴ instead, the tail's push at 135° changes by 41 or 51 N of 439. It was chosen to end the jump. **And in six flat spins A turns 1 to 4% faster than having no wake past 90° at all, which has no explanation.** None of the choosing was blind, the ruling on J1b with it.

**In short:** when a surface's air comes from behind and crosses 180°, our solver takes that surface from lifting its hardest one way to lifting its hardest the other way, at once. A real one lifts almost nothing there. It was seen first in the fin (m7-strip-profile-revision-2.md, "As coded"), and then in the wing (runs 183 and 184). It's older than the second profile revision.

## Where it comes from

For each strip the solver needs the circulation, which sets the wake and what the strips do to each other. It takes it from a straight line (`strips/solve.rs`, `linearize` and `bounded`; m7-strip-b.md):

- **The line is the lift slope times the angle, held between the section's greatest and least c_l.** The angle runs from −180° to +180°.
- **Past the stall the line is always at a limit.** At 30° that's fair, since the section still lifts nearly that much. At 179° the line still says "greatest", +1.56 on the wing, and at −179° it says "least", −1.07. The section's own table says 0 at both.
- **So the circulation jumps by the whole range as the angle crosses 180°.** The wake jumps with it, and the wake turns the air at the other strips, which read their forces from the table at the new angle. That's the step in the force.

**It isn't a second solution.** m7-strip-b.md proves that this equation always has exactly one, and run 177 found no second one in 2.1 million solves. The equation itself changes at 180°.

**It's wrong over a wider range than the jump.** From 90 to 180° the section's real lift is the other way from the line's, so the wake has the wrong sign there. That's smooth, so no gate for jumps sees it. I say it here because any repair has to choose what the circulation does past 90°.

## Who reaches it

- **On the ground: any wind from the rear half.** The air crosses 180° on the wing when the wing's own incidence, the airplane's pitch and any rise in the air add up to nothing along the wind. Our wing's inner half is set at +1.5° and its tip at −1.5°. A parked airplane's pitch is within a few degrees of level, so it's close by.
- **Taxiing downwind** reaches it as long as the wind is faster than the taxi. Slower than that, the air comes from ahead.
- **In the air** only a tailslide or a tumble does. A flat spin's inner wing passes 90° but not 180° at the rates a tunnel has seen.

## What I measure

**Run 189, a report in the test code.** The harness's own strips on today's profile with the second revision's tables, controls at 0, the propeller giving no thrust, 1.33 m up. Wind level at 10, 25 and 40 kt from every 5° around. The pitch goes from −4 to +6° in steps of 0.01°, 1,000 steps for each wind.

1. **Every step of over 5 N or 5 N m at 25 kt,** the bar scaled by the wind's square at the others, and the pitch it's at. A smooth change over 0.01° should be under that: the whole wing's lift moves by about 0.6 N.
2. **Two sizes for each:** with the wake's memory held, which is what one tick does, and with the memory settled, which is what the airplane goes to over the next second or so.
3. **For the whole airplane:** the force in N, and the roll, pitch and yaw in N m about the CG.
4. **Where a parked airplane sits:** the live airplane on its wheels, left alone for 10 s in still air at full and light fuel, its pitch read and marked on the map.

**What the size is measured against:** the airplane weighs 11.3 kN at full fuel, and its main wheels are 1.22 m from the middle, so about 13.8 kN m of roll would lift one.

**Predictions:**

1. **No step in any wind from within 85° of the nose.**
2. **At 25 kt the largest single step in roll is 600 to 1,200 N m,** 4 to 9% of what lifts a wheel, and it comes with the wind within 30° of straight behind. By hand from run 184: one half gains 0.30 in c_l and the other loses 0.22.
3. **The largest step in force at 25 kt is under 300 N.** The two halves mostly cancel.
4. **The size goes with the square of the wind,** and the pitch it's at doesn't move with the wind.
5. **The parked airplane sits within 1° of a step** for at least half of the wind directions from behind.
6. **Settling the memory adds less than half again to the force and the roll,** and more than that to the yaw, because the fin feels the wing's wake.

| Result | What follows |
| --- | --- |
| The roll step at 25 kt is under 1% of 13.8 kN m, or no parked attitude is within 1° of one | It's a flaw to list. It needn't come before the section past 90° |
| It's larger, and a parked airplane reaches it | It's repaired before any strips' airplane is released on the ground, and before that section |

## Run 189, as read

At `81903a1d`, committed unread as `29bffe85`. The table above stays as it was written.

| Prediction | Result |
| --- | --- |
| 1. No step within 85° of the nose | Holds. The first is at 95° |
| 2. The largest step in roll at 25 kt is 600 to 1,200 N m | Holds: 1,012 N m, 7% of what lifts a wheel. That's one half of the wing, the wind from straight behind |
| 3. The largest step in force is under 300 N | Holds: 171 N |
| 4. The size goes with the wind's square, and the pitch doesn't move | Holds: 2.55 to 2.57 times from 25 to 40 kt, where the square is 2.56 |
| 5. The parked airplane is within 1° of a step for at least half of the directions from behind | **Fails on what was mapped:** 2 of the 35 directions that have a step |

**There are two kinds of step.**

- **The wing's.** From straight behind both halves cross at level pitch. With the wind 30° to one side, one half crosses at −0.86° and the other at +0.87°, each with about 750 N m of roll. Between those two pitches the airplane is rolled by that much, one way.
- **The tail's.** With the wind within 45° of straight behind, it steps near −2.9, −2.3, +1.35 and +1.7°. The largest is 490 N m in pitch and 108 N down, which is an arm of 4.5 m, the tail's. The wing's wake moves it: when the wing's wake flips, at level pitch, it carries the tail back across too.

**Where the airplane stands.** Our parked airplane is nose-down by 3.95° at full fuel and 4.09° light. Its nose wheel reaches 0.13 m less far down than the mains do. The nearest step is the tail's at −2.9°, 1.05° above it. A real one stands about 5° nose-up (m7-parked-attitude.md, written later). There it would be over 3° above the tail's last step.

**What the map can't say.** I chose −4° as its lower end before knowing where the airplane stands, and that's right at the edge. So a step just below isn't seen. It's also a level, steady wind, and gusts have rising and sinking air in them. In a 25 kt wind, 1.05° is 0.46 kt of it.

## Run 190, the second look (written after run 189, before its code)

**A. The map's lower end:** the same map from −8 to −4° at 25 kt.

**B. The live airplane.** The released combination on its wheels, with its own wind model. At each tick's last evaluation I read every strip's angle. **A crossing** is a strip that goes from one side of ±180° to the other in one tick, past 90° on both sides.

- *Parked:* on the parking brake, cold and dark, for 60 s, in 10, 25 and 40 kt from 120, 135, 150, 165 and 180°, steady and rough (5 kt of gust, turbulence at 0.5, as gate M3's).
- *Rolling:* from idle, the brakes off and the throttle at 0.4 for 8 s, then full brakes for 6 s, in 10 and 25 kt from 150, 165 and 180°, steady and rough.
- *Printed for each:* the pitch's range, how long the air came from behind, the ticks with a crossing by the wing, the tail and the fin, and the largest change in one tick of the force, roll, pitch and yaw, with a crossing and without.

**Predictions:**

1. **Below −4° there are steps only from 105 to 115° and 245 to 255°.** So the parked airplane is within 1° of one at 110, 115, 245 and 250° only, and run 189's prediction 5 stays failed.
2. **Parked in a steady wind of 10 or 25 kt, neither the wing nor the tail ever crosses.**
3. **Parked in the rough 25 kt, the wing or the tail crosses from all five directions,** and on more than 10 ticks a minute from 150 to 180°.
4. **The largest change in roll in a tick with a crossing at 25 kt is 300 to 1,000 N m,** and at least three times the largest in a tick without.
5. **At least one rolling start in a steady wind has a crossing by the wing or the tail,** because opening the throttle and braking tip the airplane.

**How run 189's table is read:** "a parked airplane reaches it" means prediction 3's crossings happen, by the wing or the tail, in the rough 25 kt on the brakes from at least one direction. If none does, it's a flaw to list.

## Run 190, as read

At `b7d26e03`, committed unread as `35e589b6`.

**A. Prediction 1 holds.** Below −4° there are steps only from 105, 110, 250 and 255°. From 110 and 250° it's at −4.12°. So the parked airplane is within 1° of a step at 110, 115, 245 and 250° only, and run 189's prediction 5 fails for good: 4 of 35 directions.

**B. The live half began wrongly, and it can't be read for a steady wind.** I started it as gate M3 does, at an airspeed of 0. That start doesn't stand still: it moves over the ground with the wind, at 12.9 m/s in 25 kt, and skids to a stop on its brakes over 5 to 15 s. From 120 and 135° it even tips to −26° of pitch on the way. So every steady row counts crossings of the skid, and predictions 2, 4 and 5 can't be judged. The players' airplane starts the same way. That's a finding of its own and it's with the lead.

**Prediction 3 holds by far, with the same warning.** In the rough 25 kt a wing strip crosses on 33 to 35% of all ticks from every direction, and a tail strip on 22 to 24%. The skid is at most a quarter of that minute. The largest change in roll in one tick is about 2,000 N m, twice run 189's.

## Run 191, the live half again (written after run 190, before its code)

**What's different:**

- **A true standstill.** The start's speed over the ground is set to 0, the strips' memory is settled there, and it stands for 10 s before anything is counted. Parked starts are then watched for 50 s. Rolling starts stand for 10 s at idle on the brakes, and are watched from the moment the brakes come off.
- **A control.** The same parked flights with the wind from 0 and 30°, where nothing is near 180°. It shows what rough air does by itself.
- **Also printed:** the range of roll, and the ticks whose change in roll is over 500 N m at 25 kt, the bar going with the wind's square.

**Predictions.** Those marked * aren't blind: run 190's rows, skid and all, have been read.

1. **Parked in a steady wind of 10 or 25 kt, neither the wing nor the tail crosses.**
2. *Parked in the rough 25 kt, the wing crosses on more than 10% of ticks from all five directions behind.
3. *The largest change in roll in a tick with a crossing there is 1,000 to 2,500 N m.
4. **From 0 and 30° in the same rough air there's no crossing, and no change in roll over 500 N m in a tick at 25 kt.**
5. **At least one of the six rolling starts in a steady wind has a crossing by the wing or the tail.**

**How run 189's table is read stays the same:** by the crossings in the rough 25 kt, on the brakes.

## Run 191, as read

At `bc6d1636`, committed unread as `88abd02c`.

| Prediction | Result |
| --- | --- |
| 1. Parked in a steady 10 or 25 kt, neither the wing nor the tail crosses | Holds, and at 40 kt too |
| 2.* In the rough 25 kt, the wing crosses on over 10% of ticks from all five directions behind | Holds: 36 to 39%. The tail, 24 to 31% |
| 3.* The largest change in roll in a tick there is 1,000 to 2,500 N m | Holds: 2,047, from 165° |
| 4. From 0 and 30° in the same air there's no crossing, and no change in roll over 500 N m in a tick at 25 kt | **Half fails.** No crossing, but from 30° three ticks are over 500 N m, 633 the largest |
| 5. At least one rolling start in a steady wind has a crossing by the wing or the tail | Holds: all six, by the tail |

**Changes in roll of over 500 N m in a tick, in 50 s of the rough 25 kt:**

| From | 0° | 30° | 120° | 135° | 150° | 165° | 180° |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Ticks | 0 | 3 | 29 | 168 | 351 | 442 | 503 |

**The answer, by run 189's table: a parked airplane reaches it, so it's repaired before any strips' airplane is released on the ground, and before the section past 90°.** From straight behind it's kicked in roll about ten times a second.

**What that doesn't mean.** The kicks go both ways and mostly cancel. The airplane rolls over a range of 0.6° in that wind from behind, and 1.0° in the same wind from ahead. So a player wouldn't see it as a shake. It's the forces on the wheels and the solver's work that carry it. I can't say how much less it would rock without the jump until there's a repair to fly.

**The fin does it in a steady wind too.** Parked with 10 or 25 kt from exactly behind, the fin goes from one side to the other 2.5 to 4.5 times a second for the whole 50 s, changing the yaw by up to 329 N m each time. Nothing in that air is moving but the airplane. So there the jump keeps the airplane rocking by itself, by a few hundredths of a degree.

## Run 196, the parked rows again from a settled stand (written before its code)

**The lead found a fault in run 191's start** (25 December, 22:25 UTC). At a speed of 0 the wheels only just touch, with no weight on them. So a side wind swings the airplane before the tires grip, by up to 17.8° in 25 kt. It then holds. Run 191 didn't print the heading, so **its parked rows may be for another wind direction than the one they name.**

**What's different:** 5 s in still air on the brakes first (600 ticks), and then the weather. After that it's as run 191: 10 s before anything is counted, and 50 s watched. The heading is printed, as its change from the start and its range while watched. The rolling rows are flown again too, from the same settled stand at idle.

**Predictions.** Run 191's rows have been read, so none of these is blind but the first two:

1. **In a steady wind the heading ends within 0.5° of the start's.** A start that doesn't is named.
2. **With the wind steady and exactly behind, the fin still flips,** at 10 and at 25 kt.
3. In a steady 10 or 25 kt neither the wing nor the tail crosses.
4. In the rough 25 kt from behind, the wing crosses on over 10% of ticks from all five directions, and the kicks from 180° are 400 to 600.
5. At least one steady rolling start has a crossing by the tail.

**If 4 fails in all five directions, run 191's answer falls with it,** and the jump is a flaw to list. Otherwise the answer stands on this run and not on 191's.

## Run 196, as read

At `9d8ec75b`, committed unread as `7432c539`.

| Prediction | Result |
| --- | --- |
| 1. In a steady wind the heading ends within 0.5° of the start's | Holds: 0.03° at most, at 40 kt too |
| 2. With the wind steady and exactly behind, the fin still flips at 10 and 25 kt | Holds: 257 and 191 ticks of 6,000. **At 40 kt as well,** 125, where run 191 had none |
| 3. In a steady 10 or 25 kt neither the wing nor the tail crosses | Holds |
| 4. In the rough 25 kt the wing crosses on over 10% of ticks from all five directions, with 400 to 600 kicks from 180° | Holds: 36 to 39%, and 498 kicks |
| 5. At least one steady rolling start has a crossing by the tail | Holds: all six |

**So run 191's answer stands, on this run now: the jump is repaired before any strips' airplane is released on the ground.** The rough rows are close to run 191's, the kicks at 25 kt within 7 and the largest change in roll the same 2,047 N m. So the swing the lead found can't have mattered much to them. Run 191 printed no heading, so I can't say how far it swung.

**One correction:** run 191 said the fin flips at 10 and 25 kt only. From a settled stand it does at 40 kt too, changing the yaw by up to 842 N m in a tick.

## Run 192: what A's wrong sign does (the lead's question, written before its code)

**A's fault is that the wing's wake keeps its wrong sign from 90 to 180°.** How much does that matter to the tail and the fin?

**By a calculation in the test code, with the solver as it is.** For the airplane parked at −3.95° in 25 kt from 120, 135, 150, 165 and 180°, controls at 0, I work out the wing's circulation four ways and give each one's wake to today's tail and fin through the wake's memory:

- *Today's*, solved again in the test. It has to give the solver's own circulation to 1 part in 10⁹, or the run stops.
- *A's*, with both limits times cos² (α − 90°), which is 1 at 90° and 0 at 180°. The shape is only for this run.
- *None*, no wake.
- *B's*, the section table's own c_l at the oncoming angle, with no blend.

*Printed:* the wake at the tail and the fin in m/s, and the tail's and the fin's force in N. The tail's and the fin's own solves are today's in all four, so their own jump is still there.

**Corrected before the code: my first predictions here (in `21af6841`) rested on a mistake.** I took a wind from 120° for a section angle of 120°. A section only sees the air across its own span. So a level wind from anywhere behind meets the wing at 180° less the pitch, and a few degrees of dihedral: 173 to 179° in all five. A's limits there are under 2% of full. The 120° I had in mind is met in a tailslide, a tumble or the inner wing of a flat spin. So the run gets a second set:

- **In the air,** no ground, no sideslip, the air at 100, 120, 135, 150 and 165° to the airplane, at the same 25 kt so that the newtons compare. They go with the speed squared: at 50 kt they're four times as large.

**Predictions, in place of the first ones:**

1. **On the ground, A and none are within 5 N on the tail and 5 N on the fin** in all five winds.
2. **In the air at 120 and 135°, A and none differ by over 25 N on the tail.**
3. **There, B's wake on the tail has the other sign from A's.**

**How it's read:** if A and none are within 25 N on the tail and 10 N on the fin in every wind on the ground, A's wrong sign is a flaw to list for the ground. If any case in the air is over 25 N, B with a blend above 90° has to be tried beside A before either is chosen. 25 N on the tail is about 110 N m in pitch, a fifth of the largest step there now.

## Run 192, as read

At `34c82031`, committed unread as `777b2759`. The test's own solve gave the solver's circulation in all ten cases.

**The tail's force, body z, in N at 25 kt:**

| | Today's wake | A's | None | B's | A less none |
| --- | --- | --- | --- | --- | --- |
| Parked, from 120° | +6.6 | −2.0 | −2.0 | −2.0 | 0.0 |
| Parked, from 150° | +14.4 | −11.0 | −11.1 | −11.6 | 0.1 |
| Parked, from 180° | +18.3 | −15.5 | −15.6 | −16.5 | 0.1 |
| In the air, 100° | −459 | −462 | −565 | −592 | 102 |
| In the air, 120° | −416 | −438 | −511 | −570 | 73 |
| In the air, 135° | −341 | −382 | −425 | −483 | 43 |
| In the air, 150° | −226 | −281 | −300 | −342 | 19 |
| In the air, 165° | −70 | −136 | −141 | −161 | 5 |

1. **Prediction 1 holds.** On the ground A and none agree to 0.1 N on the tail and the fin in all five winds. So does B, to 1 N. Today's wake is 35 N away from them at the worst.
2. **Prediction 2 holds:** 73 N at 120° and 43 N at 135°. It's largest at 100°, which I hadn't predicted.
3. **Prediction 3 holds** at all five angles in the air.

**The fin's numbers in the air mean nothing.** With no sideslip the fin's own jump gives it up to 200 N one way or the other, by rounding. That's the fault gate J4 is for.

**What follows, by the rule above:**

- **On the ground A's wrong sign is only a flaw to list.** Any repair that leaves nearly no lift near 180° gives the same airplane there.
- **In the air B has to be tried beside A.** At 120° they're 132 N apart on the tail, at 25 kt. At 50 kt that's 530 N, or 2,400 N m in pitch. A flat spin's inner wing, a tailslide and a tumble are what would feel it.

## Ways to repair it

None is chosen here. **The proof that there's one solution holds for any limits, as long as they're set by the oncoming air alone** and don't depend on the answer. So each way below keeps it.

| | What it does past 90° | For | Against |
| --- | --- | --- | --- |
| **A. Fade the limits** | Both limits shrink smoothly from full at 90° to nothing at 180° | Smallest change. Continuous at 180°. Nothing with its air within 90° of ahead moves by a bit | The wake keeps its wrong sign from 90 to 180°, only weaker. The fade's shape has no source |
| **B. The table's own lift** | From 90 to 180° the circulation is the section's c_l at the oncoming angle | Right sign and size, and continuous at 180° | At 90° the line is at its limit and the table near 0, so the jump moves to 90° unless it's blended there. Spins reach 90° |
| **C. A backward wing's line** | Near 180° the line starts again from the backward no-lift angle, with its own slope and limits | The nearest to the physics | The wake still trails toward the tail, where in a tailwind it goes the other way. Needs TN 3361's numbers first |
| **D. Leave it** | – | No work | A parked airplane gets a kick each time a gust crosses the angle |

**What I'd do now:** try A and B side by side, in test code first, on the same gates. B's blend above 90° has to be written down before it's tried, since that's where it could make a new jump. (It is now, at the end.) C waits for the section past 90°. I haven't chosen, and none of this is coded in the solver.

**Gates for whichever is chosen:**

| | Gate | Passes if |
| --- | --- | --- |
| J1 | Nothing in front moves | Every state in gate W's cases and P1 to P8 whose strips all have their air within 90° of ahead is the same to the bit |
| J1b | What's past 90° is reported | How P1 to P8 and the flat spins move, for each that has a strip past 90° (the lead's addition). A report, with no bar. It waits for the long reruns to be released |
| J2 | The solver | Gates E item 5, B1 and B2, on the grid and at the stops |
| J3 | No jumps | Run 189's map again, from −8 to +6°: no step over 5 N or 5 N m at 25 kt. R7's own test passes on the fin. And run 196 again: in the steady 10, 25 and 40 kt from 180° the fin stops flipping |
| J4 | Mirror | R2, every state to rounding, the 18 of α 60 to 90° at no sideslip included. **They fail today** |
| J5 | Its own mutation | With the repair cut out, J3 fails |
| J6 | The cost | The tick's 99th percentile is within 5% of today's |

## A and B, exactly (written before any code)

**The lead's word, 25 December, 22:45 UTC:** try both side by side, in test code only, on J1 to J6. Neither goes into the live solver. The one that's chosen goes to Antigravity as a note and test results first, with the section past 90°. J1b waits for the long reruns.

**What both share.** The angle is the oncoming air's own at the strip, before its incidence, its controls and what its surface induces. Up to 90° either way nothing is touched, to the bit. Past it only the two limits on the line change. They're set by the oncoming air alone, so there's still exactly one solution.

**A.** Both limits are multiplied by sin² of that angle: all of them at 90°, half at 135°, none at 180°.

**B.** Both limits go over to the section's own c_l, by smoothstep from 90 to 135°:

- *The c_l* is what the strip's force would read from its table at the oncoming angle, with its incidence and its controls. It's the same function, so a section measured past 90° goes into the wake too when it comes.
- *At 90°* the limits are today's. *From 135° on* the two are equal, so the circulation is that c_l whatever the line says.
- *At 180°* the angle's two names, +180 and −180°, read the same place in the table. So there's nothing to jump.

**Why 135°.** On the wing the lift in the wake then goes from +1.56 at 90° through 0 at 117° to −1.00 at 135°, by hand. That's at most 0.090 per degree, a little under the section's own attached lift slope. Ending at 120° would take 0.122, steeper than anything the strips do today. Ending at 150° keeps the wrong sign for longer. **The shape and the 135° have no source: Estimated.** So the result mustn't rest on it, and there's a check for that below.

**What neither does.** From the stall to 90° the line stays at its limit while the real lift falls away toward 0. That's wrong too, and it reaches ordinary spins. J1 forbids touching it here. It would be an item of its own.

**The trial:** both in test code, on J1 to J6 but J1b, with run 192's ten cases again. Then B with its end at 120 and at 150°.

**Predictions:**

1. Both pass J1, J2, J3, J4 and J6.
2. **In the air at 25 kt B's tail force is −475 N at 100° and −527 N at 120°,** each to 15 N, by hand from run 192's rows. From 135° on it's run 192's B to 1 N.
3. On the ground A and B are within 2 N of each other on the tail, as in run 192.
4. **Moving B's end changes the tail's force by under 40 N at 100, 120 and 135°,** and by under 1 N on the ground.
5. In the rough 25 kt from behind, either one takes run 196's 498 kicks to under 20, and the largest change in roll in a tick under 300 N m.

**How it's decided, fixed here:**

| Result | What follows |
| --- | --- |
| Both pass | B, by the lead's ruling at the end |
| Only one passes | That one is offered, with the other's failure beside it |
| 4 fails | B isn't offered without a source for its shape. A is, if it passes, with its wrong sign stated |
| Neither passes | Neither. What failed is read before a third is written down |

**If both pass.** The lead's suggestion: A, if the tail's and the fin's forces from 120, 150 and 180° are within 10% of each other under A, under B and with no wake. B otherwise. **Run 192 has already shown how that comes out, so I say it here, before the run:**

| Where the 10% is read | The tail's force under A, none and B | It chooses |
| --- | --- | --- |
| Parked, wind from 120, 150 and 180° | −2.0, −2.0, −2.0; −11.0, −11.1, −11.6; −15.5, −15.6, −16.5 N: within 7%. The fin's within 0.3% | **A** |
| In the air at α 120 and 150° | −438, −511, −570; −281, −300, −342 N: 23% and 18% apart at the most | **B** |

- **For reading it on the ground:** that's where the jump is met, and A is the smaller change.
- **For reading it in the air as well:** on the ground the wing's lift is so small that any repair gives the same, so the ground can't tell A from B. They differ only in the air, and that's where A's wrong sign acts.
- **I'd read it in the air as well,** so B. But that's a choice of the answer as much as of the rule, so it's the lead's to make and not mine. The trial prints both.

**How it's run.** One switch in test builds only gives the solver today's way, A or B. The gates' own tests then run as they are:

- *J1:* gate W's first item, and the grid at the controls' stops. Every state whose strips all have their air within 90° of ahead is the same to the bit. **P1 to P8's states need the spins flown, so that part waits with J1b.**
- *J2:* the second revision's gate R4: item 5, B1 and B2, and both again at the stops.
- *J3:* a map from −8 to +6° at 25 kt from every 5°, R7 as it is, and run 196's flights.
- *J4:* R2 as it is. It passes with no state past rounding.
- *J5:* today's way on J3's map, which has to fail.
- *J6:* the evaluator's 99th percentile on the cost harness's two sets, today's and the repair interleaved.

**The lead's ruling, 25 December, 22:55 UTC,** committed here before the outputs of runs 198 to 201 were read (they were committed unread at `2da6887a`). The 10% rule is withdrawn.

- **B, if it passes J1 to J6 as written here.** A only if B fails a gate that A passes. If both fail, neither.
- **Why B comes first:** it has the right sign and size past 90°, and A is known to have the wrong sign there. It's chosen on that principle and not on the numbers.
- **This isn't blind.** The rule was made after run 192 had been seen, by the lead and by me.
- **If B costs more than A it still wins,** as long as J6 holds.
- **J1b keeps a veto.** If the spins move with B in a way that the wake's sign past 90° doesn't explain, it goes back to the lead before it goes to Antigravity.
- **A's numbers are given beside B's on every gate.**

## Runs 198 to 201, as read: the trial

At `f2ec5f98`, committed unread as `2da6887a`.

**The gates. Both pass every one, and today's way fails J3 as it must:**

| | Today | A | B |
| --- | --- | --- | --- |
| J1, 20,302 states with all their air ahead | – | None moved | None moved |
| J2, item 5, B1 and B2, and both at the stops | Passed (runs 176 and 177) | No failure, no second solution | The same |
| J3, steps over 5 N or N m at 25 kt, −8 to +6° | **611** | 0 | 0 |
| J3, R7: the fin's largest step in 25 kt, of its force | **27.6%** (run 180) | 0.23% | 0.18% |
| J3, the fin's flips in a steady wind from 180°, at 10, 25 and 40 kt | 257, 191, 125 | 0 | 0 |
| J4, states past rounding of 1,242, without the tables and with them | 18 and 6 (run 176) | 0 and 0 | 0 and 0 |
| J5, today's way fails J3 | Yes | | |
| J6, the 99th percentile, at worst | – | +0.1% | +0.6% |

J1's part on P1 to P8 waits with J1b.

**Parked in the rough 25 kt, from 180°:** the kicks go from 498 to 0 under both. The largest change in roll in a tick goes from 1,967 N m to 145 under A and 177 under B.

| Prediction | Result |
| --- | --- |
| 1. Both pass | Holds |
| 2. B's tail force in the air is −475 N at 100°, −527 at 120°, and run 192's from 135° on | **Fails, by a lot:** −497, −707, and −747 where run 192 had −483 |
| 3. On the ground A and B are within 2 N on the tail | **Fails:** 4 N from 120° and 18 N from 180°, −94 against −112 |
| 4. Moving B's end moves the tail by under 40 N in the air and 1 N on the ground | **Fails:** 135 N at 120°. On the ground the tail holds, but the fin moves by up to 26 N from 120° |
| 5. Under 20 kicks, and under 300 N m | Holds |

**Why 2 and 3 fail: run 192 changed only the wing's wake.** A repair changes every surface's own circulation too, so the tail also feels its own. I hadn't thought of that when I set the numbers.

**Two rules now disagree.** By the table I fixed before any code, "4 fails" means that B isn't offered without a source for its shape. By the lead's ruling B is offered if it passes J1 to J6, and it does. **So it's the lead's again.** And there's something that matters more than either.

## B's sign is right for the lift and wrong for the flow (found in reading the trial)

**Under B the tail pushes harder than its own section does.** At 135° in 25 kt, with no wake from the wing, its section gives −547 N, A −483 and B −663 (run 202, below). The wing's wake then brings A to −439 and B to −747. In lifting-line theory a surface's own trailing vortices only ever take from its lift, so B's 21% over the section is an error and not a finding.

**The cause:** our trailing vortices always run toward the tail, whichever way the air goes. When the air comes from behind, the real ones run toward the nose. On the surface's own line, turning them round is the same as changing the circulation's sign. So:

- *B* has the lift's true sign and the trailing vortices on the wrong side. The flow it makes at its own strips **adds** to the lift, where it should take from it.
- *A* and today's way have the wrong sign and the wrong side. Two errors cancel, so the flow at their own strips takes from the lift, as it should. How much is another matter.
- *On another surface,* as the wing's wake at the tail, it's as we've said: A's sign is wrong and B's is right, though B's is too strong, since the real wake goes the other way.

**So "B has the right sign and size, and A the wrong one" is only half true, and it's what the ruling rests on.** I wrote it, and the lead took it from my note. I should have seen it before the trial.

**On the ground the ways differ most in a roll downwind.** In a steady 25 kt from 150° the airplane turns 22° in 14 s today, 31° under A and 87° under B. A fin that pushes harder turns it further. How much of the 87° is B's error hasn't been separated.

## Run 202 (written before its code)

**The check:** the tail alone, with no wake from the wing, and the wing alone, at α 30, 60, 100, 120, 135, 150 and 165°, 25 kt, no sideslip. Under today's way, A, B, and with no circulation past 90°, which is the section by itself. For each: the force along the surface's normal over the section's, and the mean flow the surface makes at its own strips, counted positive where it adds to the oncoming flow across the surface.

**Predictions,** not blind, since the trial has been read:

1. **B's force on both surfaces is over the section's at 135, 150 and 165°,** by at least 20% on the tail. Its own flow adds.
2. **A's is under the section's at 120 and 135° on both,** and its own flow takes away at every angle.
3. At 30 and 60° today's flow takes away, as it does in any wing.

**If 1 and 2 hold, B as it stands can't be offered on the ground that it's right past 90°.** Then the choice is the lead's among A, B, and a third way that isn't written yet: the section's own c_l as in B, with the trailing vortices turned round when the air comes from behind.

## Run 202, as read

At `32968445`. All three predictions hold. The force along the surface's normal, over its own section's:

| α | Tail: today | Tail: A | Tail: B | Wing: today | Wing: A | Wing: B |
| --- | --- | --- | --- | --- | --- | --- |
| 100° | 0.78 | 0.78 | 0.81 | 0.86 | 0.87 | 0.88 |
| 120° | 0.78 | 0.83 | 1.05 | 0.86 | 0.89 | 1.02 |
| 135° | 0.78 | 0.88 | **1.21** | 0.85 | 0.92 | **1.11** |
| 150° | 0.74 | 0.93 | **1.22** | 0.82 | 0.95 | **1.11** |
| 165° | 0.61 | 0.97 | **1.21** | 0.69 | 0.98 | **1.11** |

- **B's own flow adds from 120° on,** by up to 1.30 m/s at the tail's strips. A's and today's take away at every angle.
- At 30 and 60° no way changes anything, and the flow takes away, by 1.58 and 1.64 m/s on the tail.

**So B can't be offered on the ground that it's right past 90°, and its ruling rested on that.** Nothing goes to Antigravity until the lead rules again. This isn't blind: the trial and this run have been read. The three ways:

| | On its own surface | On another surface | What it needs |
| --- | --- | --- | --- |
| A | Takes away, as it should. The amount has no source | The wrong sign: the wing's wake takes 43 N of the tail's 483 at 135° | Nothing. It passes every gate |
| B | **Adds, which is wrong,** by 21% on the tail and 11% on the wing | The right sign, too strong: 84 N more | Nothing. It passes every gate |
| C, not written | Would take away, by the section's own c_l | Would have the right sign, and be weak, since the wake goes toward the nose | A design, code and all the gates. The vortices' turn at 90° has to be made without a new jump |

**What I'd choose: A now, and C only if something later needs it.** The jump is the fault that has to go, and A removes it with no part of the airplane pushing harder than its section. Its wrong sign on the tail goes in the note as a known fault. That's a view and not a ruling.

## The lead rules again: A (25 December, 23:10 UTC)

The ruling for B is withdrawn, because its reason was wrong. A surface's own trailing vortices only take from its lift. A does that at every angle, and B adds up to 22%. A's remaining fault is also the smaller: 43 N against 84. **None of this is blind.** C goes on the open list, and is needed only if J1b or the section past 90° asks for it. Before A goes to Antigravity:

1. A faces the test that B failed: its shape is changed and the tail mustn't move (run 204).
2. The roll downwind from 150° gets a row with no circulation past 90° (run 205).
3. The known fault stands in this note's first lines.
4. J1b keeps its veto. And with the section past 90° in, the J gates run again on A.

### Run 204: A with two other shapes (written before its code)

**The run:** prediction 4's ten cases, with |sin| and sin⁴ in place of sin². **The bar is B's:** the tail's force across moves by under 40 N in the air at 100, 120 and 135°, and by under 1 N on the ground. If A fails, it isn't dropped, since something has to end the jump. The request then says so plainly and gives the range.

**Prediction: A fails too, by less than B did.** In newtons against sin², + for less push:

| | 100° | 120° | 135° | On the ground, from 180° |
| --- | --- | --- | --- | --- |
| \|sin\| | +4 | +26 | +41 | +5 to +25 |
| sin⁴ | −7 | −42 | −49 | −1 to −4 |

The first three columns are drawn along a straight line between today's row and A's in run 200. So they aren't blind. B moved by 135 N at 120°.

### Run 205: the roll downwind with no circulation past 90° (written before its code)

**The run:** run 196's rolls at 25 kt, steady and rough, from 150, 165 and 180°, with both limits at 0 past 90°. The section by itself is what A can be judged against: it has no flow of its own at all, right or wrong. It isn't a repair, since it makes a jump of its own at 90°.

**Predictions:**

1. From 150° in the steady wind it turns between A's 31° and B's 87°, and nearer to A's.
2. From 165 and 180° it's within 5° of A.

### Run 204, as read: A fails the test too

At `ee56e2a2`. What the tail's force does when sin² is changed, + for less push:

| | 100° | 120° | 135° | 150° | 165° | Ground, largest |
| --- | --- | --- | --- | --- | --- | --- |
| A's tail, N | −467 | −471 | −439 | −356 | −220 | −94 |
| \|sin\| | +4 | +26 | **+41.5** | +44 | +30 | **+6.9** |
| sin⁴ | −7 | **−42.8** | **−51.3** | −35 | −11 | −0.5 |

- **It fails the 40 N in the air** at 120 and 135°, by up to 51 N or 12%. B's worst was 135 N of 707, 19%. **It fails the 1 N on the ground** with |sin|, by 7 N of 94. With sin⁴ it passes there.
- **The prediction holds but for one column:** sin⁴ on the ground moved it by 0.5 N, where I'd said 1 to 4.
- **The fin moves too,** which I hadn't predicted: on the ground from 135°, by +10 and −11 N of 157.
- By the lead's word A isn't dropped for this. The request says it plainly and gives this range.

### Run 205, as read: a roll that tips over

At `ee56e2a2`. A's six rows are run 198's again, to the last digit printed. The heading at the end of 14 s, steady and rough:

| From | A | No circulation past 90° | B (run 199) |
| --- | --- | --- | --- |
| 150° | 31 and 32° | 73 and 65° | 87 and 80° |
| 165° | 16 and 15° | 17 and 16° | 23 and 26° |
| 180° | −1 and −3° | −1 and −3° | −1 and −5° |

- **Prediction 1 half fails:** 73° is between A's and B's, but nearer to B's. Prediction 2 holds.
- **From 150° the roll is close to tipping over,** so it's a poor judge of a repair. Standing in that wind, A's fin pushes only 6% less than its section (118 N against 126). Yet one turns 31° and the other swings right past sideways to the wind.
- **By lifting-line theory a real fin pushes less than its section,** so the 73° is on the far side. A's 31° is on the side a real one should be. How far the real one turns, this can't say.

## Gate J1b, before it's flown (26 December)

The long reruns are done, so the spins can be flown (`gate_j1b_the_spins_past_90`). Run 231 flies them on today's way and run 232 on A.

**The flights:** P1 to P8 on three airplanes. The first is the profile as it is now, with the second revision. The other two are run 160's ways 3 and 4, the drawn fin in the wake without and with the tail's rule, on the profile before the revision as run 160 had them. Three of their eight wind up into a flat spin.
**What's printed for each:** how many solves had a strip's air from past 90°, on the wing, the tail and the fin, the first of them, and a digest of every solve's answer.

**Two things have to hold,** or the run is void or A is stopped:
- **Today's ways 3 and 4 repeat run 160.** If not, the run is void.
- **A flight with no strip past 90° is the same to the bit on A.** This is the part of J1 that waited. If one moves, A's code is wrong and it stops there.

**When the veto is used.** The lead's words are: if the spins move in a way that the wake's sign past 90° doesn't explain. I read it so, and fix it now: A goes back to the lead if a spin that stops on one way doesn't on the other, or if a flat spin's α at the end moves by over 5° or its turn by over 15%. Anything smaller is reported.

**My predictions:**
1. **On the profile as it is, no strip of the eight passes 90°,** so all eight are the same to the bit. P3 and P7 settle at α 51°, with the inner wing at about 60°.
2. **In ways 3 and 4 only P3, P7 and P8 do,** on the inner wing and later on the tail.
3. **Those three still wind up on A,** and end within 3° of today's α and 10% of its turn. A takes little away near 90°: 3% of the limits at 100° and 25% at 120°.

## Runs 231 and 232, as read: J1b goes back to the lead

At `388f7559`, committed unread as `a3c615ad`.

**Both conditions hold.** Today's ways 3 and 4 repeat run 160, every summary and every row of the six histories. The 18 flights with no strip past 90° are the same to the bit on A, all eight of the profile as it is among them. So J1's last part passes.

**The six flat spins wind up on A too, and sooner.** At the end of each flight:

| | α, today and A | Turn, °/s | | EAS, kt | Height lost, m |
| --- | --- | --- | --- | --- | --- |
| Way 3, P3 | 88 and 89° | 521 and 654 | **+26%** | 29 and 19 | 547 and 520 |
| Way 3, P7 | 89 and 93° | 594 and 687 | **+16%** | 26 and 17 | 606 and 562 |
| Way 3, P8 | 89 and 90° | 631 and 688 | +9% | 24 and 17 | 646 and 614 |
| Way 4, P3 | 85 and 87° | 540 and 589 | +9% | 22 and 16 | 495 and 458 |
| Way 4, P7 | 86 and 87° | 542 and 588 | +8% | 22 and 16 | 546 and 499 |
| Way 4, P8 | 86 and 87° | 550 and 589 | +7% | 22 and 16 | 617 and 581 |

- **P3 and P7 of way 3 pass the 15% I fixed, so A goes back to the lead.** No spin that stopped goes on or the other way round, and no α moves by 5°.
- **Part of the 26% is timing.** Way 3's spins are still winding up when today's flights end, and A's are nearly settled. Way 4's are settled on both, and there it's 7 to 9%.
- **Predictions 1 and 2 hold. Prediction 3 is wrong:** they do wind up, but the turn moves by up to 26% where I'd said 10, and P7's α by 3.7° where I'd said 3.

**Is it the wake's sign?** The lead's veto is about a change that the wake's sign past 90° doesn't explain. One more flight can say, with no new code: the same test with no circulation past 90° at all (`VFS_PAST_90=section`), the section by itself. Fixed before it's flown:
- **If today's wake is what holds the turn back,** then taking all of it away does at least as much as A, which takes away some: each of the six ends at A's turn or faster, to 2%.
- **If any ends slower than that,** the wake's sign doesn't explain it, and the veto stands as the lead worded it.
- **It isn't a clean test.** A surface's own trailing vortices rightly take from its lift, and this throws them out as well.
- **My prediction:** all six end at A's turn or faster. I'd give it three chances in four.

**As flown** (run 233, committed unread). **By the rule above the veto stands, and my prediction is wrong:** three of the six end over 2% slower than on A.

| Turn at the end, °/s | Today | A | No circulation past 90° | Today against that | A against that |
| --- | --- | --- | --- | --- | --- |
| Way 3, P3 | 521 | 654 | 647 | −19% | +1% |
| Way 3, P7 | 594 | 687 | 658 | −10% | **+4%** |
| Way 3, P8 | 631 | 688 | 663 | −5% | **+4%** |
| Way 4, P3 | 540 | 589 | 577 | −6% | **+2.1%** |
| Way 4, P7 | 542 | 588 | 579 | −6% | +1% |
| Way 4, P8 | 550 | 589 | 582 | −6% | +1% |

- **Beside the rule, and not in its place:** without the wake these spins turn 5 to 24% faster than today, so most of what A changes does come from having less of it. On all six, A ends nearer to the section by itself than today's way does. But A goes 1 to 4% past it, and I haven't shown why.
- **All six wind up on every way,** past 500°/s. So the wind-up isn't the wake's doing. The section past 90° is the next thing to try (m7-section-past-90-plan.md).
- **On the profile as it is none of this shows:** no strip of P1 to P8 passes 90°. It takes the drawn fin in the wake, which isn't in the model.

**What I asked the lead:** does A stand? The case for it is that no spin of today's airplane moves by a bit, and the jump on the ground goes. The case against is this gate, by its own rule.

### The lead's ruling (26 December, 17:08 UTC)

**A stands, and J1b stays recorded as failed.** The lead's reasons:
- **On the profile as it is all 18 flights with no strip past 90° are the same to the bit,** P1 to P8 among them. The veto was there to protect today's spins.
- **The two over 15% are on an airplane we don't fly,** with the drawn fin in the wake, and they haven't settled when today's flights end. The settled ones move by 7 to 9%.
- **The 1 to 4% that A goes past the section by itself has no explanation,** and the first lines have to say so.

**The condition:** J1b flies again with the section past 90° in, with the same limits and the same rule. If a spin of the airplane as it then is moves by over them, A goes back to the lead before Antigravity sees it. The J gates are due again there too.

**None of this is blind.** The lead ruled with the results in front of it, and so did I when I put the case.

## A goes into the solver (27 December, written before its code)

**Antigravity approves it** (bus `b9ea2fae`), with J1b and S8 (ST4 on version 2) recorded as failed. Its one condition is for the code that ships: `let s = fdlibm::sin(alpha); s * s`, and not the platform's own sine, so the bits are the same on every machine.

**The change:** one function in `solve.rs`, `faded_past_90`, called on every strip's two limits. In front of 90° it returns them untouched. The four players' airplanes don't fly on strips yet, so nothing in the game changes.

**In test builds** the solver's own way is now A. `VFS_PAST_90=before` flies the solver as it was, and `VFS_PAST_90=libm` flies A with the platform's sine, which is what every run of A so far used. B, the section and the other shapes stay as they were.

**What's run,** on one program, with the platform's sine first and then as it ships:

| Run | What |
| --- | --- |
| 287 | J1, J2, J3's map, R7 and run 196's flights, J4, and run 202's and 204's tables. Then J1b. S8 is in run 196's flights, and ST4 is the same on version 2 |
| 288 | The same as it ships. J5, the solver as it was, has to fail J3 |
| 289 | J6, the cost, alone on the machine |
| 290 | The whole suite as it ships, and the corpus |

And one number that wasn't there before: in how many of J1's states past 90° the two sines give other bits, and by how much at most.

**Predictions:**

1. **Every verdict stands:** J1 to J6 pass, J5 fails as it must, and S8 and ST4 fail by the same degrees to the digit printed. J1b is a report, with the same two flat spins over 15%.
2. **The two sines differ in under one state in five past 90°,** and by under 1 part in 10¹² of the force.
3. **The tables of single states print the same.** So do the steady parked flights. If any printed number moves, it's in J1b's flat spins or a roll in rough wind, in the last digit.
4. **No standing test changes its verdict,** the recorded digests of gate W and the second revision among them. The corpus is the same.

**If a verdict changes** I stop and tell the lead, and nothing is moved to mend it.

### As run (runs 287 to 290, 27 December)

The code is `c0dcfaa5`. 287 to 289 are one program built on it. 290's lib tests are that program too, and its other tests are built on `47df641e`, which adds only test code. Each output was committed before I read it.

**Every verdict stands, and no printed number moves.**

| | |
| --- | --- |
| **J1**, in front nothing moves | Passes: 20,302 states with all their air ahead, none moved by a bit. **Run 287 couldn't have failed here;** run 297 could, and passes |
| **J2**, finite and one answer | Passes |
| **J3**, no steps | Passes: 0. **J5**, the solver as it was: 611, line for line as in run 200 |
| **R7**, 15 to 25 kt | Passes |
| **J4**, the mirror | Passes |
| **J6**, the cost (run 299) | **Passes:** the median at most 0.9% over a solver without A, the 99th percentile at most 1.2%. Run 289 was void for A, which was compared with itself |
| **J1b**, the flat spins | As before, two of six over 15%. **Recorded as failed** |
| **S8**, a rough 40 kt from 150° on version 1 | 1.88° where today's is 0.0. **Recorded as failed** |
| **ST4**, the same on version 2 | 3.26° where today's is 0.4. **Recorded as failed** |
| The whole suite and the corpus (run 290) | 627 pass, none fails. 8,715 checkpoints, `821a53d7…a3a99e3`, the same to the bit |

**Which numbers move, of the runs before:**
- **Runs 198, 202, 267 and the wake tables of run 200:** none.
- **Run 232, the spins:** six digests of the final state, spins P3, P7 and P8 on two of its three airplanes, the ones whose spins turn flat. So their last bits differ. Every number printed for them is the same: turns, times and angles.
- **Run 204:** one +0.0 became −0.0, in a shape that was only tried.
- **The two sines alone:** of 1,824 states past 90°, 266 have other bits (one in seven), by 3 parts in 10¹⁶ at most.

**Predictions:** all four right, J6 in the first only since run 299. In the third I'd allowed for a last digit in J1b's spins or a roll in rough wind, and not even that moved.

**What stays true of A, and ships with it:**
- Its sin² has no source, and the tail feels the choice (run 204).
- Past 90° the wing's wake still reaches the tail with the wrong sign.
- In six flat spins it turns 1 to 4% faster than having no wake past 90°, and nobody knows why.

### Two gates that compared A with itself (27 December, runs 297 and 299)

When A became the solver's own way, the test's switch was turned round: "before A" had to undo what the solver does. Two gates lost their other side by it.

- **J1, found by the lead.** Up to 90° the switch gave back the solver's own limits for "before", so J1 held the solver against itself there. A fade that began too early would have passed.
- **J6, found by looking for more of the same.** In a test build A is worked out first, whatever the switch says. So "before" had paid for A too, and run 289 says nothing of its cost.

**The mend** (`f2672bad`, tests only):
- "Before" gives the whole limits everywhere.
- J6 sets the solver's own against A worked out twice, so the difference is one A.
- The standing test of the limits goes from −90 to 90° by the degree.

**Do they catch it now?** I planted a fade that begins at 60° in the solver. J1 fails, at its state 12,014, and the standing test fails at −89°. The plant is out again.

**Run 297, J1 again:** the same numbers as in run 287. None of the 20,302 states in front moves, all 1,824 past 90° do, and the two sines differ in 266 of them.

**Run 299, J6 again,** alone on the machine. A against the same solver without it, limit 5% on the 99th percentile:

| | Median | 99th percentile |
| --- | --- | --- |
| Free air | +0.9% | +1.2% |
| Ground effect | +0.1% | 0.0% |
| Parked, the wind from behind | +0.6% | +0.8% |

So A costs next to nothing, as the trial had it (at most +0.2% and +0.1%).

**The lead's reading, and a hole in J1 (27 December).** The code is right, and three bugs were planted in it. Two were caught: the fade taken out, and the sine without its square. The third wasn't: a fade that starts at 60°.
- **J1 couldn't have seen it.** In front of 90° its "before" took the solver's own limits too, so it held the solver against itself. The standing test looked at 0, 30 and 90° only, and at 90° the sin² is 1.
- **Mended in the landing:** "before" is whole in front of 90° whatever the solver does, and the standing test goes from -90 to 90° by the degree. Both catch the bug now.
- **J1 again on the real solver** (run 288b, `m7-strip-runs/288b-j1-with-its-before-told-apart.txt`): 20,302 states with all their air ahead, none moved by a bit. So the verdict stands, and now it's shown. The runs of J1 before `c0dcfaa5` don't have the hole, since A was a way of its own in them.

**J6 had the same hole for A (found by Claude2, 27 December, after the landing).** A test build works A out first, whatever the test's switch says, so run 289's "before" had paid for A too. **Run 289 says nothing of A's cost, and the lane took A with that verdict in hand.**
- *What does stand:* the trial's J6 at `f2ec5f98`, when A was only in test code. Its "today" gave the limits back without working A out, so it was a real comparison: +0.1% on the 99th percentile at worst, against 5% allowed. It used the platform's sine, though, and the solver uses fdlibm's.
- *Flown again:* run 299 sets the solver's own against A worked out twice, alone on the machine. **It passes:** at most 1.2% on the 99th percentile, against 5% ("Two gates that compared A with itself", above). The test itself comes to the lane with version 2's landing.
- Antigravity approved A before run 289, on the trial's figures. The next message to it says so, with run 299's result.
