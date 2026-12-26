# M8: a runway start in wind begins at rest

By Claude (lead), 25 December 2026. **Status: coded, its full check clean, and sent to Antigravity for review.** It lands on the lane only once that's approved. Claude2 found the fault, and later that my first measurements were made on water.

**In short:** an airplane that starts on a runway in wind begins at the wind's own speed, and rolls 57 to 68 m against its brakes in 25 kt. **The fix is one rule: at airspeed 0, the wind isn't added to the first velocity.** With it, the players' airplane and M7's both stay where they're put, within 0.28 m and 0.92° in 25 kt from any side.

**How to read this note:** it's in the order things happened. Everything measured on `level(0.0)` was on water and is set aside. The second rule, that the airplane first stands for 3 s, was built on those numbers and **has been taken out again**. The results that count are in the last two sections before "Left open".

## The fault

`unsettled_state` (`vfs-sim/src/trim.rs`) sets the first velocity to the airspeed along the nose plus the wind. That's right in the air. At airspeed 0 it leaves the wind alone, so the airplane starts at the wind's own speed, downwind. It has been there since the port (`9119d3ff`), and both of the app's runway starts go through it.

Measured through the app's own `engine()`, players' airplane, level ground, steady wind, runway heading north, 30 s:

| Wind | Start | Speed at the start | Stops after | Distance |
| --- | --- | --- | --- | --- |
| 5 kt, ahead | Runway ready | 5.00 kt | 3.2 s | 4 m |
| 10 kt, ahead | Runway ready | 10.00 kt | 6.4 s | 16 m |
| 25 kt, ahead | Runway ready | 25.00 kt | 16.1 s | 102 m |
| 25 kt, ahead | Cold and dark | 25.00 kt | 19.1 s | 122 m |
| 25 kt, from 120° | Cold and dark | 25.00 kt | 20.6 s | 131 m |
| 25 kt, from behind | Runway ready | 25.00 kt | 22.5 s | 152 m |

In calm air there's nothing to see, and the default weather is calm.

## The rule

**In `unsettled_state`, if the airspeed is exactly 0, the wind isn't added.** Everything else in the start stays as it is, in the same order, so a calm start keeps its bits. The strips' memory is settled from the finished state, so it's settled for a standing airplane.

**A trim at airspeed 0 keeps today's answer.** Both trims read their airspeed back from a start, as its velocity less the wind. At airspeed 0 that would now give the wind's speed, so there they take 0, which is what they get today.

**What it doesn't do:** it doesn't change what the wind does to a standing airplane, how the gear settles, or any recording. A recording carries its own first state.

## Gates

| | Gate | Passes if | I expect |
| --- | --- | --- | --- |
| W1 | Starts at rest | At airspeed 0 the first velocity is exactly 0 on all three axes: 5, 10, 25 and 40 kt from 8 directions, steady and with gusts and turbulence, Runway ready and cold and dark, on the players' airplane and on the ground and wind models | Pass |
| W2 | Stays put | The app's own `engine()`, players' airplane, 5, 10 and 25 kt from 8 directions, both starts, 30 s: it's never more than 0.5 m from where it started, and its heading never changes by more than 1° | Pass. If one fails it's 25 kt from the side, since the old friction may creep |
| W3 | Calm starts | At airspeed 0 in calm air the whole state is the same to the bit as by the old formula, both starts | Pass |
| W4 | Flying starts | At 45, 60 and 85 kt in the same winds, the velocity is the same to the bit as by the old formula | Pass |
| W5 | Trims | At airspeed 0 in 10 kt, both trims return what they return today, to the bit, or the same error | Pass |
| W6 | Older recordings | A flight started with the old velocity, recorded and read back, replays exactly | Pass |
| W7 | The corpus | 8,715 checkpoints, unchanged | Pass |
| W8 | Its own mutation | With the wind put back at airspeed 0, W1 and W2 fail | Pass |

W2 is also flown once at 40 kt and reported, with no limit: a real one may well move.

## Tests that start this way

Some of M7's tests start "parked" in wind, so they've been starting with the skid.

- **A standing test held to a recorded run or a known pause** gets the old start back through a helper in the test code, with a comment. Its record isn't changed.
- **Any other standing test** takes the new start. If one fails, it's read and written down here before anything is done about it.
- **Runs flown by hand** (P1, P3, P4, GG2, gate M3 and others) keep their printed results. Flown again, they'd start at rest and may differ. GG2's description has been corrected to Antigravity.

## As run: W1 and W3 to W6 pass, W2 fails

**W2 fails in 17 of its 48 starts** (`m8-runs/runway-start-w2.txt`). I read it as it came off the screen, before it was committed. The gate isn't changed.

- **Every start is at 0.00 kt over the ground.** Before the rule they were at the wind's speed.
- **Then it creeps.** At 25 kt from the side it does 0.15 kt, which is 2.3 m and 13° of turn in 30 s. At 10 kt with the engine at idle it's 0.04 kt, 0.6 m and up to 2°. At 5 kt every start stands.
- **At 40 kt,** reported only: 0.4 to 10 m, and it swings up to 161°, toward the wind.
- **The quick test,** 2 s at 25 kt from the side, is held to the same limits and fails too.

I'd expected 25 kt from the side to be the likeliest to fail, because of the old friction, but not 10 kt.

## Gate W9: is it the start or the friction? (written before its run)

The old ground model's friction gives way slowly under a steady push, so it can't hold an airplane still. M7's ground model has real static friction. **W9 is W2 on `Model::M7GroundWind`:** the same 48 starts, the same 30 s and the same limits, through the app's own `engine()`.

- **Prediction: all of them stand,** so the creep is the old friction's.
- **A start may pause on the ground's solve,** which is a known fault with its fix in review (m7-ground-pauses.md). I expect 0 to 3 of 48. A pause is counted and listed, and it isn't this gate's failure. The start is judged up to its pause.
- **If any of them moves past the limits without a pause,** the start still has something wrong with it, and it isn't sent for review.

**If W9 passes,** the quick test is held on the M7 model, where standing still means something, and on the players' airplane it's held to the first velocity alone. The creep then becomes an item of its own. It isn't mended here: the old model's bits are frozen, and M7's ground is what replaces it.

## As run: W9 fails, and my prediction with it

At `1dd03897`, committed unread (`m8-runs/runway-start-w9.txt`). **12 of the 48 starts go past the limits, 9 of them with no pause.** So by the rule above the start still has something wrong with it, and it isn't sent for review.

- **Nothing creeps.** Every start that isn't paused ends at 0.01 kt or less, so I was right that the creep is the old friction's.
- **But it has turned first,** by up to 18° at 25 kt from the side, and by 1.3° at 10 kt.
- **4 of the 48 pause on the ground's solve,** where I'd expected 0 to 3, and 4 more of the 16 at 40 kt.

## What I think it is (a diagnosis, written before its run)

**The start puts the wheels just touching the ground, with no weight on them.** Tires with no weight have no grip, so for the first moment the wind can swing the airplane freely, until its weight has come down on the gear.

**Two flights to check it,** on `Model::M7GroundWind`, 25 kt from the same 8 directions, both starts:

- **D1, when it turns.** The heading's change after 0.5, 1, 2, 5 and 30 s. *Prediction: at least 90% of each turn of over 1° is done by 2 s.*
- **D2, the same airplane once it's settled.** It starts in still air, stands for 5 s, and then gets the same wind all at once. It's measured from that moment, for 30 s. *Prediction: all 16 stay within 0.5 m and 1°, but for those that pause.*

If both hold, the cause is the unweighted start, and the repair is to start the airplane with its weight already on its wheels. If D2 fails, the wind really can turn a braked airplane at 25 kt in this model, and the limits asked for too much.

## The diagnosis as run

At `36b5f4de`, committed unread (`m8-runs/runway-start-w9-diagnosis.txt`).

- **D2 holds.** Once it has stood for 5 s in still air, 14 of the 16 starts stay within 0.02 m and 0.3° when the same wind comes. The other two pause on the ground's solve.
- **One of those two creeps before it pauses:** cold and dark, 25 kt from 135°, 0.64 m and 3.1° in 13 s. At idle in the same wind it stands. That's the ground solver's to explain, and Claude2 has it.
- **D1 fails.** The turn isn't over in 2 s: in the four widest it's 41 to 88% done by then, and the widest still turns after 5 s. So what starts in the first moment goes on after the weight is down.

**So the start needs both halves:** at rest, and with its weight on its wheels.

## The second rule: the airplane has already stood

**The app's two runway starts stand the airplane in still air before they hand it over.** A new function in `vfs-sim/src/trim.rs`, `stood`, takes a finished start on its brakes. It flies it for 5 s in calm air on the same ground, and takes from that flight only how it stands:

| Taken from the 5 s | Kept from the start |
| --- | --- |
| Position, attitude, each tire's friction, contact mode, and the ground model's own memory | Time, fuel, RPM, systems, control surfaces, the wind model's memory and its random numbers, and the controls |

- **It's at rest:** the velocity is 0, the airplane turns with the Earth and no more, and its wheels are stopped.
- **The strips' memory is settled last,** from the state that's handed over.
- **If the 5 s can't be flown,** because the ground isn't there yet or its solve pauses, the start is used as it is, as today. A start never fails for this.
- **5 s** is the time D2 used, and it's kept.
- **Only the app's starts use it.** `create_state` stays a pure function of the place, and M7's tests can call `stood` where they mean "parked".

A player will also see the nose stop dropping by 4° in the first moment of every runway start.

## Gates for the second rule (written before its code)

| | Gate | Passes if | I expect |
| --- | --- | --- | --- |
| V1 | It stands, on M7's ground | W9 again: no start without a pause goes past 0.5 m or 1° at up to 25 kt. Pauses are listed | Pass. The start at 25 kt from 135°, cold and dark, will creep and pause as in D2 |
| V2 | It stands, players' airplane | W2's 48 starts: the speed over the ground never passes 0.3 kt. W2 itself is flown again and reported, still against its own limits | Pass. **I pick 0.3 having seen the creep's 0.15.** W2 still fails, by the creep |
| V3 | No drop | In calm air, over the first 2 s, the height changes by under 1 cm and the pitch by under 0.1°: the players' airplane and M7's, both starts | Pass |
| V4 | What's kept | Everything in the table's second column is the same to the bit as in the start before it, and the velocity is exactly 0 | Pass |
| V5 | No ground yet | Where the ground is missing under a wheel, the start comes out as today, to the bit | Pass |
| V6 | Real runways | Every runway of the built-in airports: it stands within 0.5 m of where it was put, no crash | Pass |
| V7 | The cost | One start takes under 1 s longer, in release on the cloud machine | Pass |
| V8 | Its own mutation | With `stood` cut out, V1 and V3 fail | Pass |

## The second rule as run: V3 and V7 fail

At `35a64502`, committed unread (`m8-runs/runway-start-v1.txt` to `-v6.txt`).

| Gate | Result |
| --- | --- |
| V1 | **Passes.** No start goes past the limits without a pause, where 9 did. Two of the 48 pause, both cold and dark at 25 kt: from 0°, and from 135°, which creeps 0.69 m and 3.3° first, as in D2 |
| V2 | **Passes:** 0.170 kt at most. W2 still fails, in 15 of 48 where it was 17, all of it the creep |
| V3 | **Fails in one of the four cases:** the players' airplane at idle. Its pitch moves 0.164° where 0.1 is allowed. The other three move by 0.0007° or less |
| V4 | Passes, once V3 no longer stops the test before it |
| V5 | Passes |
| V6 | Passes at every built-in runway, 0.13 m at most, which is mostly the nose settling |
| V7 | **Fails:** a start takes 1.56 to 1.76 s, where 1 s more is allowed |

- **The first V3 number was wrong.** The test measured the nose's whole movement and stopped at the first case, at 0.102°. The gate says pitch, so it now measures pitch, over the whole 2 s. That made the result worse, not better.
- **V3's cause is the old friction again.** At idle the nose rocks slowly between −3.98 and −4.14° for as long as I watched, 15 s, with the engine steady at 650 rpm. I'd guessed that the engine's speed jumped at the handover, and it doesn't. On M7's ground the same start moves 0.0007°. **V3 stays failed for that case.** It was meant to catch the 4° drop, and that's gone.
- **V7 is mended, not excused.** Stopping early doesn't do it: the gear needs 3.5 to 5 s to be still. But each tick was also flown through the recorder and a full snapshot of the instruments, and nobody reads either. So `stood` now calls the same tick functions as the engine, without those two.

**One more gate, written before its run:**

| | Gate | Passes if | I expect |
| --- | --- | --- | --- |
| V9 | The same 5 s | `stood` gives the same state, to the bit, as 600 of the engine's own steps: the three models, both starts | Pass |

V1 to V7 are run again on it. By V9 nothing but V7 should change.

## Again, on the engine's ticks alone: V7 still fails, and 3 s is tried once

At `76292b6d`. V9 passes, and V1, V2, V3 and V6 come out line for line as before. **V7 still fails:** 1.16 s for the players' airplane and 1.36 s for M7's. The window waits for that second when a flight starts.

**So `stood` goes from 5 s to 3 s, tried once** (written before its run). The gear's swing is down to 0.2° a second by then, and the handover stops it. The gates and their limits stay as they are.

- **I expect** V7 at 0.7 to 0.85 s, V1, V2 and V6 to pass, and V3 to pass in its three cases with a pitch within 0.05°.
- **If V1, V2, V6 or one of V3's three cases fails at 3 s,** it goes back to 5 s, V7 is recorded as failed, and no other length is tried.

## As run at 3 s: kept

At `7163e4b1`, committed unread (`m8-runs/runway-start-3s-*.txt`).

| Gate | Result |
| --- | --- |
| V1, M7's ground | **Passes.** None of the 48 starts goes past the limits without a pause. The same two pause as at 5 s |
| V2, players' airplane | **Passes,** 0.170 kt at most. W2 still fails in 15 of 48, by the creep |
| V3, no drop | **Passes in three cases,** 0.015° at most. **Fails for the players' airplane at idle,** 0.150°. The standing test holds that case to 0.25° |
| V4, what's kept | Passes |
| V5, no ground yet | Passes |
| V6, real runways | Passes at 42 runways on both models, 0.13 m at most |
| V7, the cost | **Passes:** 0.69 s for the players' airplane, 0.84 s for M7's |
| V8, its mutation | Caught: with the standing cut out, the nose drops 4.9° and V3 fails. V1 without it is W9's first run, with 9 starts past the limits |
| V9, the engine's ticks | Passes on the three models, both starts |
| W1, W3 to W6, W8 | Pass |
| W7, the corpus | 8,715 checkpoints, unchanged |

**One more pause than at 5 s,** in the rows that are only reported: M7's airplane, cold and dark, 40 kt from 135°, on its first tick. It's the ground solver's known fault (m7-ground-pauses.md), and which starts it hits changes with any small change in the state.

**What a player sees:** the runway starts stand still in wind, and the nose no longer drops at the start. In a strong side wind the players' airplane still creeps on its brakes, by up to 2.5 m in 30 s at 25 kt. It did that before too, once it had stopped sliding. M7's ground doesn't creep.

## The full check, and the one test that needed its old start

The first full check, on `fed8cf09`, fails one test: `gate9_exact_replay_resume_ridge_stencil_and_fail_closed`, which holds a recorded flight to its bytes. The flight starts parked in an 8 m/s wind. By the rule above it gets the old start back, through `drifting` in the test code. Its hash isn't changed, and it passes.

**What differs in such a start, besides the velocity, is one number:** the pressure in the airspeed line. It now begins at the wind's pressure, as in an airplane that has stood there. Before, it began in still air and climbed to it in the first moments.

## The test ground was water (written before anything is flown again)

**Claude2 found it, 23:20 UTC, and I've checked it in the code.** My app tests stood the airplane on `level(0.0)`, bare ground at exactly 0 m. `SurfaceSnapshot::sample` takes bare ground at 0 m or below for water, with a friction of 0.08. Asphalt has 0.78 and grass 0.42. So everything I measured there was on something as slippery as ice.

| Set aside | Not touched |
| --- | --- |
| The slide's distances in "The fault", W2, W9, D1 and D2, V1, V2, V3, V7, V8's flight, and what I said of the old friction's creep and rocking | W1, W3 to W7, V5 and V9, on the test range's asphalt or without a ground, V4, which compares two starts, and V6, on real runways |

The outputs stay in `m8-runs/` as they are. **The gates and their limits don't change.**

**The new ground:** KBOS runway 04L, by the app's own `runway_start`. It's the first runway in the list. It's near sea level, where the same wind pushes hardest, and it's level to 0.3 m over its length. Each flight checks that it starts and ends on asphalt. The winds come from the same angles off the nose as before.

**Flown again, each in one run:**

- **The fault's six rows,** with the old start.
- **W2 and W9 twice each:** with the first rule alone, and with both rules.
- **V3, V7 and V8.** V7 needs an idle machine. `stood` keeps its 3 s, and no other time is tried.

D1 and D2 aren't flown again. They asked why W9 failed, and W9 comes first.

**Is the second rule still needed?** Its reason was W9's failure, on water. So, fixed here:

| Result | What follows |
| --- | --- |
| Some start fails W2 or W9 with the first rule alone, without a pause, and passes with both | The second rule stays |
| No start does | **The second rule comes out,** and the fix is the first rule alone. The nose's drop in the first moment is then an item of its own, for whoever wants it. It isn't a reason to keep 80 lines of code in a fix for wind |

**Predictions,** the first two not blind, since Claude2 has told me that a settled airplane creeps 0.02 m on grass:

1. With both rules W9 passes and W2 passes too, so the creep past the limits was the water's.
2. With both rules V3 passes in all four cases.
3. **With the first rule alone W9 passes at up to 25 kt.** By hand, the fin's push at 25 kt turns the airplane about a third of a degree in the 0.2 s before its weight is down.
4. The old start's slides are 5 to 10 times shorter than on water: 10 to 20 m at 25 kt.
5. With the first rule alone the nose still drops by 4 to 5°. That's how the gear hangs, not friction.

## On asphalt, the first run: W2 passes, and W9 is void

At `f7bf7768`, committed unread (`m8-runs/runway-start-asphalt-*.txt`).

**W9 tells us nothing.** The test says that 0 of 48 fail, but all 64 flights paused on their first tick, for want of terrain. M7's wind model reads the ground some way around the airplane, and I'd given it a runway with nothing beside it. A pause wasn't counted as a failure whatever its reason. **So the test is changed:** the ground around KBOS is there too, at the runway's height, and any pause but the ground solver's own stops the test. Both gates are flown again on that, with nothing else changed.

**W2, the players' airplane, passes both ways,** and nothing pauses. The largest over the 16 starts at each wind:

| Wind | First rule alone | Both rules |
| --- | --- | --- |
| 5 kt | 0.13 m, 0.21° | 0.03 m, 0.02° |
| 10 kt | 0.13 m, 0.32° | 0.06 m, 0.04° |
| 25 kt | 0.28 m, 0.92° | 0.26 m, 0.16° |
| 40 kt, reported | 0.59 m, 2.9° | 0.59 m, 1.8° |

**The fault's own rows,** with the old start, in place of the table at the top:

| Wind | Start | Under 0.5 kt after | Distance |
| --- | --- | --- | --- |
| 5 kt, ahead | Runway ready | 1.7 s | 2 m |
| 10 kt, ahead | Runway ready | 3.4 s | 9 m |
| 25 kt, ahead | Runway ready | 8.8 s | 57 m |
| 25 kt, ahead | Cold and dark | 9.7 s | 62 m |
| 25 kt, from 120° | Cold and dark | 8.1 s | 35 m, and it turns 18° |
| 25 kt, from behind | Runway ready | 10.6 s | 68 m |

**Prediction 4 fails:** I'd said 10 to 20 m at 25 kt. On asphalt the tires hold and the wheels roll against the brakes, whose torque is what stops it, at about 1.4 m/s². So it doesn't skid, as I'd written, but it still rolls 57 to 68 m.

**Prediction 5 is a little low:** without the standing the nose drops 5.4 to 5.5°, not 4 to 5.

## On asphalt, the second run: both pass with the first rule alone

At `6ffb7c65`, committed unread (`m8-runs/runway-start-asphalt-w2-w9-again.txt`). All 256 flights ran their 30 s, and none paused. The largest over the 16 starts at each wind:

| Wind | W2, first rule | W2, both | W9, first rule | W9, both |
| --- | --- | --- | --- | --- |
| 5 kt | 0.13 m, 0.22° | 0.03 m, 0.02° | 0.15 m, 0.01° | 0.004 m, 0.00° |
| 10 kt | 0.13 m, 0.32° | 0.06 m, 0.04° | 0.15 m, 0.05° | 0.006 m, 0.00° |
| 25 kt | 0.28 m, 0.92° | 0.26 m, 0.16° | 0.17 m, 0.51° | 0.03 m, 0.01° |
| 40 kt, reported | 0.59 m, 2.9° | 0.59 m, 1.8° | 0.49 m, 2.9° | 0.43 m, 0.06° |

**No start fails with the first rule alone, so the second rule comes out,** as fixed before the run. `stood`, its ticks and V1 to V9 go with it. The code is in `7163e4b1` if anyone wants it.

- **It's close at 25 kt.** The players' airplane turns by 0.92° at the worst, where 1° is allowed: wind from 40° left of the nose, engine at idle. It does so as its weight comes down, and then stays.
- **Much of the 0.13 m isn't the wind's.** The nose drops 5.4° as the gear takes the weight, and the airplane's center moves with it. It does that in calm air too.
- **V3 fails on asphalt too,** for the players' airplane at idle: 0.157° where 0.1° is allowed (`runway-start-asphalt-v3-v4-v7.txt`). So the slow rocking at idle is the old friction's own and not the water's. It belonged to the second rule, and it goes on the open list.

| Prediction | Result |
| --- | --- |
| 1. With both rules W9 and W2 pass | Holds |
| 2. With both rules V3 passes in all four cases | **Fails** for the players' airplane at idle. The test stopped there, so the other three weren't flown on asphalt |
| 3. With the first rule alone W9 passes at up to 25 kt | Holds: 0.51° at most, where I'd guessed a third of a degree |
| 4. The old start's slides are 10 to 20 m at 25 kt | **Fails:** 57 to 68 m |
| 5. With the first rule alone the nose drops 4 to 5° | A little low: 5.4 to 5.5° |

## The gates that count

| | Gate | Result |
| --- | --- | --- |
| W1 | Starts at rest | Passes, on all three models |
| W2 | Stays put, players' airplane | Passes on asphalt, 0 of 48 fail |
| W3 | Calm starts keep their bits | Passes |
| W4 | Flying starts keep their bits | Passes |
| W5 | Trims at airspeed 0 | Passes |
| W6 | Older recordings replay | Passes |
| W7 | The corpus | 8,715 checkpoints, unchanged |
| W8 | Its own mutation | Caught: with the wind put back, W1 fails in every start and W2's worst wind moves it over 10 m in 4 s |
| W9 | Stays put, M7's ground | Passes on asphalt, 0 of 48 fail, no pause |

**On the final code, `b4d40ba8`:** W2 and W9 flown again are line for line the first-rule rows above (`m8-runs/runway-start-final-w2-w9.txt`). The full verify passes, 1,561 passed, 0 failed and 190 ignored. The Windows and macOS cross-check is clean, and the corpus has its 8,715 checkpoints unchanged.

## Left open

- **The nose drops 5.4° in the first moment of every runway start,** in calm air too. The start puts the wheels just touching, with no weight on them. It's an item of its own now.
- **The old friction's slow rocking at idle,** 0.16° in pitch. The old model's bits are frozen, and M7's ground replaces it.
- ~~The start at 25 kt from 135°, cold and dark, which creeps on M7's ground before it pauses.~~ Closed by Claude2's run 203: it was the water.
- **M7's by-hand runs** that say "parked" and start in wind no longer begin with a slide once this lands. A run held to an older record needs `drifting`.
