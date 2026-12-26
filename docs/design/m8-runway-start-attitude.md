# M8: a runway start begins as the airplane stands

By Claude2, 26 December 2026, asked for by the lead. **Status: built, on my branch only (code `a51b841c`). The lead has approved it for Antigravity's review and sends the request.** Every gate passes but S3, which fails on a slope as I'd worded it. The lead has ruled that S3 stays as worded and failed, and that holding S1's limits over 2 s there is enough. 11 of the database's 33,868 runway starts stay level. The gates as flown, the tests that changed and the checks are in the second half.

**In short:** every runway start puts the airplane level, with no weight on its wheels. So in the first moment the nose falls by about 5½° and then settles at about 4° nose-down. Every player sees it. **The fix is to work out how the airplane stands and to start it there.**

It's the item that m8-runway-start-in-wind.md leaves open. That note's rule comes first: at airspeed 0 a start is at rest.

## The cause, by reading

`parked_at` in vfs-app's `flight.rs` makes the start. Three things are off in it:

1. **The airplane is level.** On its wheels it stands about 3.9° nose-down, because its mains reach 0.13 m lower than its nose wheel (m7-parked-attitude.md).
2. **No strut is pressed in.** They carry the weight only once the airplane has sunk by about 5 cm on the mains and 3 cm on the nose.
3. **The wheels hang 19 mm over the ground at full fuel.** Their reach is measured from the airplane's datum, but the start's height is its CG's, and the fuel puts the CG 19 mm below the datum. It was meant to say "just touching".

## The rule

**The height and the pitch at which the three struts carry the weight,** worked out and not flown:

- **The loads** come from where the CG's weight falls between the nose wheel and the mains, with the airplane pitched as it will stand.
- **Each strut sinks by its load over its stiffness.** Both ground models use the same spring, so one answer serves both.
- **The pitch and the height** are those at which each wheel is that far into the ground under it. The ground is read under each wheel, so a runway's slope along its length is in it.
- **It's solved by a few steps of Newton's method,** since the pitch moves the loads a little. There are two unknowns, the height and the pitch, and two sums that must come to nothing: the struts' loads less the weight, and their moment about the CG.
- **If a strut comes out unloaded or past its travel, there's no answer,** and the start is as today.

**It follows the airplane's own numbers:** the gear's positions, radii and stiffness, the CG and the fuel. If the nose leg is ever lengthened, the start follows by itself.

**A check already made, by hand:** for the players' airplane it gives −3.884° at full fuel, and run 193 measured −3.88°.

**Where it goes:**

- **A function in `vfs-sim/src/trim.rs`,** beside `create_state`, that gives the height and the pitch for a place, a heading and a fuel. `parked_at` uses it for its answer.
- **The pitch travels in the start's `flight_path`.** `create_state` already pitches the airplane by it, and at airspeed 0 there's no path for it to mean anything else. So no state, no recording and no other caller changes. A field of its own would be cleaner, and touches every place that writes a start out in full. **I'd take the first, and it's the lead's to say.**
- **Where the ground can't be read under a wheel,** the start is as today.

**What it leaves out,** each small, and measured below:

- **The engine's pull at idle:** about 130 N, which lowers the nose by about 0.07° by hand. `parked_at` doesn't know whether the engine will run.
- **M7's bumps:** a few millimeters under each wheel, which only M7's ground sees.
- **The wind,** and a slope across the runway. A runway's ground is level across. On an apron that isn't, the airplane would still roll onto its low wheel.
- **The old friction's rocking at idle,** 0.16° in all, which isn't the start's.

## Run A: how far is the formula from where the airplane settles? (written before it's run)

**Today's start, as the app makes it,** at all the built-in runways, for the players' airplane and M7's ground and wind, cold and dark and at idle, in calm air. It's flown for 15 s. It reads how far the nose and the CG move in the first 2 s, where they are between 10 and 15 s, and the ground's height under each wheel. It's `tests/runway_standing.rs`.

**The formula is worked out beside it** by `m8-runs/runway-attitude-check.py`, from the airplane's numbers and those heights only. No game code is written for this.

**Predictions:**

1. **Players', cold and dark:** within 0.02° and 1 mm of the formula, at every runway.
2. **Players', at idle:** 0.07 to 0.2° lower than the formula, rocking by 0.08° each way.
3. **M7's, cold and dark:** within 0.3° at every runway, and spread by 0.1° or less, by its bumps. At idle the same, a little lower.
4. **Today's nose drop is 5 to 6° in every row,** and the CG falls by 8 to 13 cm.

**How the limits follow:** the gates' limit on pitch has to be over what the formula leaves out, which is prediction 2's and 3's largest, and far under today's drop. If run A puts that over 0.5°, the formula is wrong or leaves out too much, and it comes back here before any gate is written.

## Run A as read (at `612deb74`, `m8-runs/runway-attitude-a.txt`)

168 starts at 42 runways, whose ground slopes along by up to 0.35° under the wheels. None paused.

| | Settles from the formula by | Height from it by | Rocks by, after 10 s | Today's drop in the first 2 s |
| --- | --- | --- | --- | --- |
| Players', cold and dark | 0.000° | up to 0.02 mm | 0 | 4.85 to 5.89° |
| Players', at idle | −0.036 to −0.029° | up to 0.07 mm | ± 0.082° | 4.92 to 5.92° |
| M7's, cold and dark | −0.149 to +0.105°, −0.007° on average | up to 2.0 mm | 0 | 5.12 to 5.98° |
| M7's, at idle | −0.212 to +0.041°, −0.070° on average | up to 2.1 mm | 0 | 5.14 to 6.01° |

**The predictions:**

1. **Players', cold and dark: right.** The formula is where it settles.
2. **Players', at idle: half wrong.** It rocks as predicted, but its middle is only 0.03° lower, not 0.07 to 0.2°. M7's, which doesn't rock, is 0.06° lower at idle than cold, which is what the engine's pull should do. I haven't looked for why the rocking halves it.
3. **M7's: right,** with a standard deviation of 0.06° between runways.
4. **Today's drop: wrong by a little at KJAC 01,** where the ground rises ahead and it's 4.85°. The CG falls by 9.2 to 9.9 cm, as predicted.

**So the formula leaves out 0.21° at most,** well under the 0.5° that would have stopped this. A start that begins there will still move a little on M7's ground, by its bumps, and at idle.

## The gates (written before any code)

In calm air "moves" means the furthest from the start itself in the first 2 s. **The limits come from run A:** what the formula leaves out, times 1.4, which is how far today's drop overshoots, and then rounded up.

| | What must hold | Limit |
| --- | --- | --- |
| **S1** | Every built-in runway, cold and at idle, calm, **the players' airplane** | Pitch 0.2°, height 2 mm |
| **S2** | The same, **M7's ground and wind** | Pitch 0.4°, height 5 mm |
| **S3** | In every test run: the players' airplane, cold, at the start itself, before any tick | Under 0.02 m/s² up or down, and 0.02 rad/s² in pitch |
| **S4** | Every flying start, and the corpus | The same to the bit |
| **S5** | W2 and W9 of m8-runway-start-in-wind.md, their limits as they are | Pass |
| **S6** | A runway start's extra time, by itself, at every built-in runway | Under 1 ms on average, 5 ms at most |
| **S7** | A nose leg 0.27 m longer, in the test only | S1's limits at KBOS 04L, with the start nose-up |
| **S8** | No ground under a wheel, or no answer | Today's start, to the bit |

- **S1's pitch limit knows about the old friction.** At idle the players' airplane rocks by 0.16° in all, today and after. The start can't stop that. 0.2° allows it and little more.
- **No pause is allowed in S1, S2 or S7,** so a flight that stops early can't pass.
- **The ground is the real runway** with terrain around it, never bare ground at 0 m, which is water.
- **Two mutations must fail S1:** the right height but level, and the right pitch with the height measured from the datum.

**What each failure means:** S1, S3 or S7: the formula or its code is wrong. S2 alone: M7's bumps matter more than run A showed, and the start would have to feel them. S5: the start upsets what holds in wind, and it stops there. S6: fewer looks at the ground. S4 or S8: the code reaches somewhere it shouldn't.

**Tests that hold today's start to the letter, and must change with it.** All of them say "the lowest wheel is on the ground with the airplane level", to a nanometer or a micrometer:

- `a_runway_start_stands_its_wheels_on_the_surface_contact_resolves_at_every_runway` and one line of the flown test beside it, in `flight.rs`;
- `starts` in `every_airport.rs`.

They'd say instead that each wheel is in the ground by its own strut's load, to 0.01 mm. `start_check.rs` prints the wheels' height and allows 0.5 m. It would read 8 cm low, so it needs the pitch too. **It's the lead's to agree to these before I touch them.**

## Run B: the rule tried in test code (written before it's run)

**The same 168 starts, begun at the formula's height and pitch,** which go in through today's `altitude_msl` and `flight_path`. The formula is written in the test file, as it would be in `trim.rs`. It judges S1 and S2 and S7, both mutations at KBOS 04L, and times the formula for S6. It can't judge S5, which needs the wind note's rule.

**Predictions:**

1. **S1 passes:** 0.00° cold and 0.12 to 0.17° at idle, and under 1 mm.
2. **S2 passes:** 0.32° at most, and 4 mm.
3. **S7 passes,** starting 4 to 6° nose-up.
4. **Both mutations fail S1.** Level moves by over 4°. The datum one moves by about 19 mm.
5. **The formula takes under 0.1 ms.**

## Run B as read (at `e202fb23`, `m8-runs/runway-attitude-b.txt`)

168 starts at 42 runways and six more at KBOS 04L. None paused.

| Gate | In the first 2 s, at most | Limit | |
| --- | --- | --- | --- |
| **S1,** the players' airplane | 0.115°, 0.32 mm | 0.2°, 2 mm | **passes** |
| **S2,** M7's ground and wind | 0.309°, 2.18 mm | 0.4°, 5 mm | **passes** |
| **S7,** the longer nose leg | 0.122°, 0.90 mm | 0.2°, 2 mm | **passes** |
| **S6,** the formula by itself, 42,000 times | 0.09 ms on average, 0.30 ms at most | 1 ms, 5 ms | **passes** |
| Mutation 1, level | 5.26°, 5.1 mm | S1's | fails, as it must |
| Mutation 2, the datum's height | 0.11°, 21.1 mm | S1's | fails, as it must |

**So the drop goes from 5.9° at most to 0.12° for players.** What's left is the old friction's rocking at idle. Cold and dark, the nose moves by 0.01° at most. On M7's ground what's left is its bumps.

**The predictions:** 2, 4 and 5 are right. **1 is right cold,** and at idle it moves a little less than I'd said, 0.09 to 0.12°. **3 is wrong on the angle:** the longer nose leg starts at 6.3° nose-up, not 4 to 6°. My nose-leg note had left out the struts' sinking, and it's corrected (m7-parked-attitude.md).

**Not judged yet:** S3, S4, S5 and S8. They need the game's own code, and S5 the wind note's rule too.

## The lead's ruling, and more gates (26 December, written before any game code)

**The lead has read the cause, the rule and run A's plan, and said:** the pitch goes in through `flight_path`, with no new field, and the field's own comment says what it means at airspeed 0. The wind note's rule may be merged here now, at `f5004222`.

**The limits aren't blind.** S1's and S2's come from run A, which flew the same runways, and run B had passed them before these lines were written. What they show is that the drop is gone: 0.2° and 0.4° against today's 5 to 6°. The gates below were added after run B, and none of them has been run.

| | What must hold | Limit |
| --- | --- | --- |
| **S9** | The start asked for twice on one ground | The same to the bit |
| **S10** | The ground read once under each wheel, where it stands level, against read again as the pitch is found, at every built-in runway | Within 0.05° and 1 mm |
| **S11** | At 5 and 72 kg of fuel, on the function itself, at KBOS 04L and KJAC 01, cold and at idle | S1's |
| **S8,** made exact | Any one of the three wheels, or the CG, over ground that can't be read | Today's start to the bit, or none where today has none |

- **S9 and S10 are two readings of one request,** that the start be the same "whether the ground under a wheel is read once or twice". The wheels move back by some 8 cm as the nose comes down, so on a sloping runway two reads can't agree to the bit. By hand they differ by 0.02° on the steepest. The code reads it again.

**Four planted bugs, each of which must fail S1 by itself:**

| Bug | Where it shows | What I expect |
| --- | --- | --- |
| The pitch's sign turned round | KBOS 04L | Over 7° |
| The CG's 19 mm left out | KBOS 04L | About 20 mm |
| The slope left out: the ground under the CG taken for every wheel | KJAC 01 | About 0.35 to 0.5° |
| The pitch left out | KBOS 04L | Over 5° |

**W2 and W9 are flown again, cold and at idle.** The lead's run at `f5004222` is today's start on the same test. The lead expects the 0.13 m that the airplane moves in calm air to go, and the 0.92° it turns through at 25 kt to shrink, if it comes from the weight coming down. **My prediction:** the calm air's goes to under 0.02 m. The turn shrinks too, but not to nothing, since the players' airplane creeps in wind on its old friction anyway (run 203). If it doesn't shrink, the lead's reason for it is wrong, and I say so.

**Still the lead's to settle:** the tests listed under the gates, which hold today's level start to a nanometer. They change in a commit of their own, or not at all.

## The code, and what it showed before the gates were flown

- **The function is `standing` in `vfs-sim/src/trim.rs`.** `parked_at` asks it, and keeps the level start where it has no answer. Nothing else in the game asks it.
- **S3 as I wrote it fails on a slope, and I haven't moved its limit.** It never said which ground. On level ground the start is in balance to 0.000004 m/s² and 0.00000004 rad/s². On a slope of 0.34° the weight is still carried, but it pitches at 0.026 to 0.030 rad/s², where 0.02 is allowed.
- **What's missing there is the brakes' push,** which begins at nothing in every start and builds as the tires take hold. By hand it's 54 N·m on the pitch, which is 0.0295 rad/s². So on a slope the test flies 2 s and holds the start to S1's limits, and it passes. **Whether that's good enough is the lead's to say.**
- **S8 passes:** a hole under the CG or any wheel gives no answer, and past the loaded ground's edge `parked_at` gives the level start to the bit.
- **Three tests of the app fail, the three listed under the gates, and no others** (198 pass). They hold the level start. They're left failing until the lead says they may change.

## The gates as flown

At `08ab2890`, `m8-runs/runway-attitude-gates.txt` and `runway-attitude-w2-w9.txt`. None of the flights paused.

| Gate | What it did | Limit | |
| --- | --- | --- | --- |
| **S1,** 84 starts of the players' airplane | 0.115°, 0.32 mm | 0.2°, 2 mm | **passes** |
| **S2,** 84 of M7's | 0.309°, 2.18 mm | 0.4°, 5 mm | **passes** |
| **S3,** at the start itself | In balance on level ground; on a slope 0.026 to 0.030 rad/s² | 0.02 | **passes level, fails on a slope** (above) |
| **S4,** the frozen flights | 8,715 checkpoints, `821a53d7…`, the same | To the bit | **passes** |
| **S5,** W2 and W9 | None of 96 past the limits, no pause | As they were | **passes** |
| **S6,** the formula's time | 0.013 ms on average, 0.12 ms at most | 1 ms, 5 ms | **passes** |
| **S7,** a longer nose leg | 0.122°, 0.90 mm | S1's | **passes** |
| **S8,** no ground under a wheel | The level start to the bit | To the bit | **passes** |
| **S9,** asked twice, 42,000 times | The same | To the bit | **passes** |
| **S10,** the ground read once | 0.000° and 0.47 mm apart | 0.05°, 1 mm | **passes** |
| **S11,** 5 and 72 kg, level and sloping | 0.112°, 0.29 mm | S1's | **passes** |

**The four planted bugs all fail,** cold and at idle: the pitch left out 5.26°, the CG's height left out 21.1 mm, the sign turned round 9.51°, and the slope left out 0.53°.

**W2 and W9, against the lead's run of today's start on the same test.** The worst of 16 starts at each wind, in 30 s:

| Wind | Players', level start | Players', now | M7's, level start | M7's, now |
| --- | --- | --- | --- | --- |
| 5 kt | 0.130 m, 0.22° | 0.031 m, 0.02° | 0.149 m, 0.01° | 0.003 m, 0.01° |
| 10 kt | 0.132 m, 0.32° | 0.060 m, 0.04° | 0.152 m, 0.05° | 0.004 m, 0.01° |
| 25 kt | 0.278 m, 0.92° | 0.258 m, 0.16° | 0.167 m, 0.51° | 0.026 m, 0.02° |
| 40 kt, reported only | 0.591 m, 2.93° | 0.591 m, 1.78° | 0.493 m, 2.91° | 0.406 m, 0.07° |

- **The 0.92° shrinks to 0.16°,** so the lead was right that it came from the weight coming down. What the players' airplane still does is what the lead's own table shows it doing once it has settled: 0.26 m and 0.16° at 25 kt. That's the old friction's creep.
- **My calm-air prediction isn't judged:** the test has no calm row. At 5 kt M7's moves 3 mm and the players' 31 mm.
- **S10 by hand was wrong:** I'd said 0.02°, and it's under 0.0005°. All three wheels move back together, so the height changes and the pitch doesn't.

## The three tests that change (the lead's yes, 26 December; written before they're run)

**The new assertion makes its own sums and doesn't call `standing`.** From the start's height and pitch it works out how far each wheel is in the ground, and then checks three things:

1. The struts' loads add up to the weight, to 2.75 N. That's 0.01 mm on all three springs.
2. Their moment about the CG is nothing, to what 0.01 mm on each spring comes to at its own distance.
3. No strut is unloaded or past its travel.

**A start that falls back to level must show.** It has no `flight_path`, and it keeps the old assertion, to 1e-9 m. At the built-in runways the count must be 0. At every airport of the database the exact number is asserted. **My prediction is 0 there too:** the start is 60 m along the runway or at least on it, where the runway's own patch gives the ground without any tiles.

**The bench's shots 07 and 08 begin from these starts,** so their pictures may change. **My prediction:** both change by a few pixels around the airplane, which sits where it settles and not on its way down. The other ten are the same files.

## The three tests as run, and 11 starts that stay level

- **At the 42 built-in runways every start stands,** by the test's own sums. None falls back.
- **At every airport of the database 11 of 33,868 runway starts fall back to level.** I'd predicted none. The new test found it.
- **It isn't missing ground.** At each of the 11, two runways' ground meets under the airplane and lies across it by 5 to 20 cm between the mains, 2 to 5°. The rule keeps the wings level, so the low wheel would hang clear and it gives no answer.
- **Those 11 start as they do today,** nose drop and all: EDAH 10R and 28L, EDQE 08 and 08L, GE72 12, HHAS 25 and 30, LLHB 15, OIAI 12, RKRN 28L and SKUA 25. The test asserts the 11.
- **To stand there too the start would need a bank,** and the start has no field for one. I'd leave it: it's 1 start in 3,000, and the slope itself comes from how crossing runways are blended.
- **Less slope across than that still leaves a small roll** onto the low wheel. I haven't measured how many starts have one.
- **`start_check.rs`** now reads the ground's height under the wheels from the start's height, pitch and weight. It's within 5 mm at the built-in runways, and a start 8 cm high reads 8 cm high.

## What watches for weight on the wheels (asked for by the lead)

A start's wheels now carry weight from the first snapshot. By reading every use of the wheels' loads in the code:

| What watches | What changes at a start |
| --- | --- |
| **The sound** | It knocks when a wheel's load rises past 50 N. The level start did that with all three wheels, so every runway start began with a touchdown's thud. Now there's none. A new test holds it, on both airplanes, cold and at idle |
| **The autopilot's refusal** | None. It refuses with weight on the wheels or under 26 m/s, and a start is under that either way. Its message is "the wheels are on the ground", now from the first tick |
| **The flight summary's airspeed line** | It says "Ground" from the first snapshot. It could say "Approach" for the first tick or so |
| **The drawn gear** | Its legs are pressed in from the first picture, where they were hanging |
| **The developer panel** | "On the ground: yes" from the first snapshot |
| **The recorder** | None. A recording holds its own first state, so old ones replay as they were flown. The tests that record a runway start and replay it pass |
| **The landing's figures** | There are none in the app: nothing but the sound watches for a touchdown |

## For the review: every existing test that changed

| Test | It said | It says now |
| --- | --- | --- |
| `a_runway_start_stands_its_wheels_on_the_surface_contact_resolves_at_every_runway` (`flight.rs`) | The start's height, less the lowest wheel's reach with the airplane level, is the ground's, to 1e-9 m | The struts' loads carry the weight to 2.75 N and balance about the CG, none unloaded or past its travel, by the test's own sums. None of the 42 is level |
| `a_still_flight_is_the_same_each_time_and_its_lights_come_on_when_switched` (`flight.rs`, one line) | The same, to 1e-6 m, over level ground at 2,000 m | The same sums, over the same ground. The heading's assertion is as it was |
| `a_flight_starts_on_or_over_the_runway_at_every_airport` (`every_airport.rs`) | The same, to 1e-9 m, at every runway | The same sums where the start has a pitch. The old assertion, to 1e-9 m, where it's level, and exactly 11 of 33,868 are |
| `a_known_pause_is_logged_and_timed` (`strips/gate_gg.rs`) | Its start moves with the wind, because every start did | It asks for that by `drifting`. Its assertions are as they were. **It's the wind note's rule that changes it, not this one** |

The bearing, the runway's position, the airspeed of 0, the ground's height and its quality keep their assertions in all of them.

## The bench's twelve pictures

The suite taken at `8eb73b3f`, before the change, and at `6df3ea41`, after it, with one timed frame a shot.

- **Ten of the twelve are the same file, byte for byte.** Shots 07 (rain take-off) and 08 (apron) differ, as they must, since they start on the wheels.
- **I've looked at both, before and after.** The airplane stands on its wheels, its shadow meets them, and nothing is out of place.
- **My prediction was too narrow.** I'd said a few pixels around the airplane. The camera follows the airplane, so the whole view shifts by a pixel or two: 1.0% of 07's pixels and 5.9% of 08's change by more than 8 of 255. The pictures are held 1 s after the start, when the old one was still settling.
- **It changes what's drawn, a little,** so the user sees the pair before it lands.

## Checks

- **The full vfs-sim suite,** begun at `08ab2890`: lib 493 passed, 1 failed, 199 ignored, and every other target passes. The one is `a_known_pause_is_logged_and_timed`, which passes with its own start back (`f8ba626f`).
- **The app's tests:** 202 passed, 0 failed at `b911bff1`, and the touchdown test since then.
- **The frozen flights** are the same, 8,715 checkpoints. Clippy is clean.

## The lead's rulings on the finished work (26 December)

- **S3 stays as it's worded, and fails on a slope.** Holding S1's limits over 2 s there is enough.
- **The 11 level starts stay,** by name.
- **One number to add, reported only:** how far the nose and the height move on the steepest runway start of the 33,868, and its slope. S1 flew only the built-in ones.

**My prediction, before it's run:** the brakes' missing push grows with the slope, and KJAC 01 moves 0.005° cold on 0.35°. So the steepest moves about 0.015° for each degree of slope when cold, and 0.1 to 0.2° at idle, where the old friction rocks it anyway. I'd guess the steepest is 5 to 10°, where two runways' ground meets.

**As run (at `a7cd0b24`, `m8-runs/runway-attitude-steepest.txt`).** The steepest runway start is ID-0280's: 9.5° under the wheels, up at 29A and down at 07D. The five steepest that stand, with the most that each moves in the first 2 s:

| Runway start | Slope along | Cold | At idle |
| --- | --- | --- | --- |
| ID-0280 29A | +9.50° | 0.225°, 1.4 mm | 0.253°, 1.6 mm |
| ID-0280 07D | −9.50° | 0.226°, 0.7 mm | 0.218°, 0.5 mm |
| MMCG 04 | −7.31° | 0.136°, 0.6 mm | 0.130°, 0.8 mm |
| VNLK 24 | −6.77° | 0.114°, 0.5 mm | 0.121°, 0.7 mm |
| VNLK 06 | +6.77° | 0.112°, 0.7 mm | 0.127°, 0.8 mm |

- **At ID-0280 it's a little past S1's 0.2°,** which was set for the built-in runways. The other three are within it. All of them stand still by 10 s.
- **My prediction was low:** I'd said 0.015° for each degree of slope, and it's 0.017 to 0.024°. The slope I guessed, 5 to 10°, is right.
- **Such slopes are rare:** 14 of the 33,868 starts are steeper than 5°, and 224 steeper than 2°.
