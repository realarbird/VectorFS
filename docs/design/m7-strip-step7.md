# M7 slice 2, step 7: admission, the factory and the app's switch

Claude2, 25 December 2026, at the lead's request. **Status: the plan was approved on 25 December. 7a is coded, run ("7a as run" and "Rule A as run", at the end) and approved, and the lead is landing it: gate C2 failed as frozen, and rule A is the answer. 7b to 7d aren't coded.** The gates below were frozen at `124770e8`; the lead's additions, at the end, came before any code. 7a was coded ahead of Antigravity's review, at the lead's request.

It's the last step of m7-strip-aerodynamics.md's order, the one that lets the user fly the strips. It's written against `d5d46150`: step 6 and the recording limits, on top of the profile's
revision. Step 6 itself is still in review (`0e103bb1`), so an answer there can change this.

## The proposal in short

1. **Four parts, so that most of the work needn't wait for the calibration.** 7a is everything in `vfs-sim` behind today's guard. 7b opens the guard, with the frozen data. 7c is the app and
   the M4 run. 7d is the user's flights.
2. **One aircraft becomes flyable:** ground, wind and strips together. The strips without wind are refused by name in every build a user can run.
3. **It's off by default, from the command line only (`--m7-strips`),** in no menu and never saved. Without the flag nothing changes.
4. **Two starts would go wrong if step 6's code were simply opened,** both found by reading:
   - both runway starts change the engine's speed after the state is built, so a memory made with the state is already out of date;
   - the app would call a failed strip solve "waiting for terrain".

## The order, and what each part waits for

| Part | What | Waits for |
| --- | --- | --- |
| **7a** | `vfs-sim`, guard still on: the two fields, the empty polar id, the trim, the memory, the bank's gain, the crash rule | Step 6 landed, and this plan approved. It can be coded on today's numbers |
| **7b** | Admission and the factory, in one commit | 7a landed, and everything in item 9's first list |
| **7c** | The app's flag, title, messages and panel; the M4's cost | 7b landed |
| **7d** | The user's flights | 7c landed, and the M4 under its limit |

**Why 7b waits for the calibration.** From 7b on, a change that moves one bit of a flight takes a v2 (m7-strip-step6.md, section 1). The data may still change without one. But if a rerun gate
fails on the calibrated numbers and its fix is in the code, that fix is free before 7b and costs a new ID after it.

**There's a circle to break.** The calibration's gate 5 needs the user's own flights, and they need the flag. So the flag comes before M7 is finished, and turning it on by default comes after.
Item 9 keeps the two lists apart.

## 1. Admission (7b)

**By identity alone, as step 4 did for the ground group.** The aircraft is admitted if it has schema 1, the ID `vectorfs-native-m7-ground-wind-strips-v1`, revision 1, all three groups, and passes every
check of each. No other switch in the simulator.

- **The guard's meaning shrinks.** `admitted()` takes the model: true with the wind group, and without it only on a test's thread that holds an `Admit`. `Admit` stays, for the test-only pair and for planting faults.
- **The strips without wind are refused by name.** This is step 6's note for this step. `model_id_of` returns the test-only ID wherever strips are admitted, so opening the guard as it stands would fly and
  record that pair. It returns an `Option` instead: `None` for a pair that isn't admitted, and each caller refuses on `None`. The callers are `checked_installation`, `Recording::new` and `Recording::validate`.
- **Still refused, everywhere:**
  - the strips without the ground group, or without the wind group;
  - any other ID, revision or schema, and the right groups under another model's ID;
  - the group without its memory, the memory without its group, a memory of the wrong length or with a value that isn't finite;
  - a definition that fails any of step 3a's checks.
- **One check is added: Q1 also refuses an empty polar id.** The lead's note for this step (handoff, 16 December). S1 already refuses an empty surface id. It has to come before admission, since refusing more afterwards
  would refuse a recording that v1 had made.
- **The numbers aren't pinned by admission.** Another valid strip definition under the same ID is admitted, as with the ground group. The recording's digest already tells them apart, and the calibration's tools need to fly changed
  copies. The factory's own numbers are pinned by a test (item 2).
- **`strips/mod.rs` allows dead code outside tests.** That line goes, and whatever the compiler then finds unused in production becomes test-only.

## 2. The factory and its data

**`aircraft::trainer_m7_ground_wind_strips()`** (7b). No existing factory changes by a byte.

| Part | From |
| --- | --- |
| Strips | The profile's approved revision, with the frozen air file applied |
| Engine losses (A8, A9) | The air file. They're fields of the aircraft, so **this aircraft's engine is no longer the systems trainer's** |
| Ground | The ground profile with the frozen ground fit applied. **Only here:** that fit is made on the strips' air, so the two older M7 factories keep today's ground numbers |
| Wind | Today's wind profile |
| Everything else | `trainer_with_systems()` |

**The two new fields (7a).** Step 5 left the propeller's two factors, A6 for thrust and A7 for power, at 1, and only the test harness can change them. The file will almost surely move both.
- **They go in the strip group,** as `propeller: { thrustFactor, powerFactor }`. There the legacy aircraft can't carry them, `kept.rs` compares them without a change, and the digest covers them.
- **They're required, with no default,** so a file without them can't quietly mean 1. No strip recording exists outside the tests, so nothing breaks. The profile's own pin moves once, with this reason.
- **They go in before admission whatever the file says,** because adding a field later changes every digest.
- **They multiply the thrust and the propeller's torque where those are worked out,** after the coefficients' clamps. Everything without strips passes 1, and multiplying a finite number by 1 changes no bit.
- **They're not the harness's sums to the bit.** The harness adds (A6 − 1) times the thrust afterwards, and gets the torque back from a second evaluation at throttle 0. The two can differ in the last digits,
  so P3 has a tolerance. Copying the harness would double that evaluation, seven more a tick.
- **A check of their own:** both finite and in 0.5 to 2. The fit's bounds, 0.8 to 1.2, are the fit's business.

**How the file gets in.** Production carries numbers, not the fit's code: a generated `m7-strip-profile-calibrated.rs` beside the profile, included as the other profiles are. A test applies the frozen file to the profile again and compares every number
to the bit. The other way is to move the fit's `overlaid` into production, where it can fail at a start and has to be kept for good (question 2).

## 3. The strips' own trimmed start (7a)

`trim_installed` trims M7's other models on the legacy wing. The strips must never do that (bus `effed86b`), so its match gets a third arm with a trim of its own.

**Reusable from the harness:** `trim_with`, which is `trim_aircraft`'s statements over any rates function, and equal to it to the bit on the legacy (gate H item 9). `trim_strips` shows the use: at every trial the memory is at its targets.

**What must differ from the harness:**
- **Systems.** The harness trims an aircraft without systems and adds them afterwards. `trim_aircraft` trims with them running. The new trim does as `trim_aircraft` does, so that the engine's power in the trim is the
  power in flight.
- **Wind.** The harness refuses any. The new trim uses `trim_aircraft`'s rule: the steady mean wind, with no turbulence. As with M7's wind model, ridge lift and thermals arrive on the first tick.
- **A trial that fails.** `trim_with` gives up at the first solve that fails, even at a trial point it would never have kept. In the line search a failed trial is now just not an improvement, and the step is halved. A failure at the first guess
  or in the Jacobian still ends the trim, with the solve's own error. The legacy's solve never fails, so gate H item 9 still holds.
- **Trials are built on the aircraft without its flight model,** so building one doesn't work out a memory.

`trim_aircraft` itself isn't touched.

**Where it can't trim.** On the profile before its revision, step 4 found no trim with full fuel at 50 and 52.5 kt with the flaps up, or at 50 kt with 10 and 30. No start in the app is that slow: its approach start is 85 kt, flaps up. A start that can't trim returns
`TrimFailed`. **It never falls back to the legacy wing, or to the current model.**

## 4. The first memory (7a)

**The rule: the memory is made last, from the finished state.** It's the targets at that state, in the mean wind: the wing as if it had been there for a while.

**Why "last" matters.** `create_state` always builds at 2,400 rpm. A cold start then stops the engine, and "Runway ready" sets 650 rpm. A memory made in `create_state` would hold the wash of a propeller at 2,400 rpm in both.

| Start | How the state is built | Its memory |
| --- | --- | --- |
| On final | The strips' trim, then the systems | The targets at the trimmed state |
| Cold and dark | `create_state_with_systems`, engine stopped | The targets there: zeros in still air |
| Runway ready | `create_state`, then the app sets 650 rpm and the systems | The targets at 650 rpm |
| `from_state`, `reset` | Given by the caller | The state's own. It's required, and never made up |
| The recording restarted once the terrain is in (`Begin`) | `reset` with the state it has | The state's own |
| A replay | The recording's first state | The recording's |
| Flying on after a replay | The replay's last state | That state's |

- `create_state` and `create_state_with_systems` give the group its memory as their last act. A public `trim::settle_strips(aircraft, environment, state, controls)` does the same for a caller that changes the state afterwards, as the app's
  "Runway ready" does. For an aircraft without strips it does nothing.
- **If the targets fail, the start fails** with the solve's error. Zeros instead would be a made-up state that looks like a good one.
- **A parked airplane in a tailwind** has the air coming from behind the wing. m7-strip-b.md's envelope covers it on paper, and gate M3 flies it.

## 5. The autopilot (7a)

**Half the bank's gain, only with the strip group:** 1.25 where it's 2.5. This is option 1 of m7-strip-heading-hold.md, which has the cause, the runs and the gates HH1 to HH6. They're taken over unchanged, and the lead agrees with the option.

- **The gain comes from the aircraft at each use** and is stored nowhere else. The engine's `reset` clears the controller, a replay starts from a new one, and the aircraft is a public field. A gain set once when the engine is built could go
  stale in any of those.
- **HH2 to HH6 run twice:** in 7a on the profile's revision, and in 7b on the calibrated numbers. If one fails in 7b, 7b stops and it's reported. The gain isn't adjusted to pass.
- **HH6 trusts the linear model because of the quiet start's check (H6b),** which was added later. The one first frozen failed at 60 kt, on a swing that had already grown to its full size. The note says so.

**Under 70 knots: nothing here.** This item once left the user a choice, whether the engine should refuse to switch the autopilot on below 70 knots, with the strips only. Antigravity dropped it on 25 December (bus `995df94f`). The app's own
refusal does the job: it covers every airplane, it acts before the engine sees the command, and it leaves recordings and replays as they are.

## 6. The app (7c)

**The flag: `--m7-strips`.** Off by default. It means all three groups, with or without `--m7-ground` and `--m7-wind`. The title ends " - M7 ground+wind+strips". `flight::Model` gets a fourth value, and a restart or a new airport keeps it, as today.

**Nothing is saved.** The two older flags aren't in the settings file, and neither is this one. So an old settings file reads as it does today, and the next launch without the flag flies the current model.

**Going back to the current model:** quit, and start without the flag. There's no switch in flight, since a flight's aircraft is fixed when it starts.

**Old recordings.** A recording loads only on the aircraft that made it, as now, and the panel shows the refusal. A strip recording made before the calibration, or on the revision, is refused by its digest. None exists outside the tests.

**If a menu ever offers it** (not this step): the settings need a version 2. A file from version 1 must mean the current model. A model this build doesn't know must fall back to the current one with a notice, and not set the whole file aside.

**A failed solve.** `PauseReason::AeroSolveFailed` reaches the app and nothing there knows it. The title would say " - waiting for terrain".
- **The title says " - air solve failed; restart the flight".** "Restart" is deliberate. The app tries the same tick again 120 times a second, as it does for the ground. But a tick's first evaluation is at the state it starts from, where of all the pilot can move only the
  trim counts. So a failure there usually won't clear by itself.
- **The way out is what's there now:** the pause menu's restart, or the developer panel's.
- **The flight keeps a record,** as it does for the ground: the last failure's tick, substep, surface and reason, and how many different ticks have failed. It outlives a recovery and a replay, and a new flight clears it. The ground's record stays as it is.
- **The panel gets a "Strips" section,** only with the flag: the stall warning, the memory's largest tail and fin values, that record. Everything is read from the snapshot, and nothing is worked out in the app.
- **Without the panel, a player sees only the window's title.** That's enough for a flag, and not for a default (item 9).

**A start that fails.** A restart keeps the old flight and reports why, as now. At launch the app ends with the error, which should name the flag. It doesn't quietly fly the other model.

## 7. The dive that pauses where it should crash (7a)

**Proposed: a solve that fails at a stage under the crash height ends the tick as a crash.** Step 5's own suggestion was that *any* stage under that height does. This is narrower: it changes only ticks that would have paused, so every tick that commits today is the same to the bit.

- **Only in the air.** Each contact substep starts from a state that has already passed the crash check.
- **Only `AeroSolve` errors,** and only when the stage that failed is under 0.4 m by `below_the_crash_height`. A failure anywhere higher still pauses.
- **What's left is the tick's starting state,** its time one tick on, marked crashed, its memory unchanged. It's a state that was already accepted, so its snapshot can't fail. The wreck is drawn at most about 2.5 m from where it hit, at 300 m/s.
- **The engine commits it like any crash:** the tick counts, the input is recorded, and a replay ends the same way.

**Is it worth it?** It's rare: one dive in about 200 tries, far past what the airplane reaches. But the alternative is a player who dives into the ground and gets a frozen window, and it's a few lines. It has to come before v1 is fixed or it takes a v2.

## 8. The cost on the user's M4 (7c)

`m7_tick_cost` gets the new factory: the same taxi, circuit and wind leg that it flies now, on the strips. The command doesn't change.
- **New numbers:** the strips' own time in a tick (evaluations, targets, comparing and preparing), through the `timing` feature, and the allocations a tick.
- **The limit is the plan's: the whole tick's p99 under 6 ms,** in the air and on the ground. Over it, 7d doesn't start.
- **A look is due, but nothing stops, if the strips' own p99 is over 1 ms.** The contact solve's 0.5 ms and the wind's 0.25 ms stay.
- **It needs the user's computer,** with nothing else running. Step 6's cloud figures are a guide only: medians near 0.79 ms in the air and 1.79 on the runway, p99 up to 1.18 and 2.45.

## 9. What must be true first

**Before 7b, so before anyone can fly it:**
1. Step 6 and 7a are landed.
2. The profile's revision is approved in both parts. Part B isn't yet.
3. The air file is frozen, then the ground file, each with its hash.
4. The slices' gates are rerun on those numbers, and each failure has a reviewed answer. **Gate 7's revision 1 is expected to fail G5 on the profile's revision,** so its answer has to exist first.
5. The one held-out evaluation has passed. A miss means a refit, so nothing should be fixed under an ID before it.

**Before 7d, the user's flights:** the M4's p99 is under 6 ms, and 7c's gates pass.

**Before it's on by default, or in a menu, which is its own later step and the user's decision:**
1. The user's flights are done, and what they found is fixed or accepted.
2. The stall and spin assessment is done (m7-calibration-gates-rerun.md, section 7).
3. A failed solve says so inside the window.
4. The settings' version 2, if it's in a menu.

### The runbook for the user's flights (7d)

At KJAC, in the packaged app, with `--m7-strips --dev`. Fly each once without `--m7-strips` too, in either order. For each: fine, or what felt wrong, in your own words. Nothing is tuned during it. **Save a recording from the developer panel after each flight,** since one that goes wrong
can then be replayed exactly. Keep each under nine minutes of moving controls, the recording's limit.

1. **Taxi.** From cold and dark: start, hold on the brakes at idle and at run-up power, taxi, turn both ways, stop. Does it stay put, and does the tail feel right in the propeller's wash?
2. **Take-off and climb.** The run, the rotation, how much right rudder it wants, the climb at 74 kt.
3. **The pattern.** Level turns at 30° and 45°, slowing down, each flap setting and how the nose moves with it, the approach, the flare, the landing roll.
4. **Slow flight and stalls, at 3,000 ft above the ground or more.** Flaps up and full, power off and on, level and in a 20° bank. Does the horn come first? Does a wing drop, and does it recover with the nose lowered?
5. **The autopilot.** Heading and altitude at 90 kt and then 70, with one 90° turn. Do the wings stay still?
6. **A gusty crosswind landing:** 12 kt across the runway, gusting to 20.
7. **Spins, only if the assessment says they're worth judging.** One each way, with power off.

If the title says "air solve failed": save the recording first, then restart. If anything else looks broken, the same.

## Which of step 4's lessons apply

m7-adapter-step4.md did this for the ground group.

| Step 4 | Here |
| --- | --- |
| Admission by identity, with no other switch | The same |
| Tests of each near miss, in a build without the test guard | The same, in a new `tests/m7_strip_admission.rs`. **It matters more here,** since the guard stays for the test-only pair: a unit test can pass only because it holds an `Admit` |
| List the tests whose meaning changes before the code | The same, below. Step 6 left one out and had to reverse a frozen assertion |
| The guard is left with faults only | Not quite: it also keeps the pair without wind |
| A parked start from the real factory | The same, and here the memory depends on the engine's speed (item 4) |
| Limits pinned by a test until a later step lifts them | Not needed: the trim comes with the factory |
| Other numbers under the same ID are admitted | The same, and the factory's own are pinned by a test |

## The tests whose meaning changes

**In 7b, unless marked 7a,** each by the smallest change that says the new thing:

| Test | Today | Then |
| --- | --- | --- |
| `gate_s.rs`, `s2_the_guard_admits_the_matched_pair_and_nothing_else` | Both pairs are refused without the guard | The pair with wind is taken with and without it. The one without wind is as today |
| The same test, with the guard on (7a; **added 25 December, before the trim's code**) | No entry point builds a state for either pair: `new`, `new_with_systems`, `create_state_with_systems`, `trim_installed` | The pair with wind is built and trimmed, as items 3 and 4 say. The one without wind is refused as today |
| `gate_t.rs`, T7's two tests | The guard off refuses all five flights' recordings | They fly the released aircraft, so they're accepted. T7's refusals move to the pair without wind |
| `ground/live.rs`, `the_wind_model_refuses_the_strip_group_and_its_memory` | Refused as "strip aerodynamics" | Still refused, but the reason is now the definition's own first failing check: the test's group has no surfaces |
| `tests/m7_strip.rs`, gate 3, on both older factories | Refused by every entry point | The same assertions: neither has the released ID |
| `strips/validation.rs`'s and step 3a's lists (7a) | 43 checks | Q1 is wider, and the propeller's check is added |
| The strip groups that tests write out by hand, in `ground/live.rs` and `tests/m7_strip.rs` (7a) | No propeller fields | The two fields at 1. No assertion changes |

**These don't change:** `installed_refuses_the_strip_group_and_its_memory`, `flight_model_contract.rs`, `m7_admission.rs`, `m7_wind_admission.rs` and every pin of a factory's bytes. If the code finds another test that has to change, the work stops and this table is amended for review first.

## The gates, frozen now

### 7a, with the guard on

1. **P1, nothing else moves.** The corpus (8,715 checkpoints, sorted SHA-256 `821a53d7…a3a99e3`), the v2, v3 and v4 replays, every factory's pinned bytes, and steps 5's and 6's gates.
2. **P2, factors of 1.** With both at 1, every load and rate at F2's 11 states and gate H's scripted flight are the same bits as before the fields existed.
3. **P3, factors away from 1.** At 0.8 and 1.2, each alone and both together, at F2's 11 states: force, moment, thrust, the RPM's rate and the memory's targets match the harness's to 1e-9 of their size. A file without either field, or with one outside its check, is refused.
4. **Q1.** An empty polar id is refused, by that check.
5. **TR1, the trim is the airplane's own.** At 65 to 110 kt every 5, flaps up, full and light fuel, at sea level and 8,000 ft: the residual on the engine's own rates is at most 1e-3, as `trim_aircraft` asks. Flown 10 s with the controls untouched in still air, the airspeed stays within
   0.5 kt, the pitch within 0.5° and the bank within 1°.
6. **TR2, every start the app can make on final.** 85 kt, full and light fuel, at 0, 3,000, 6,451 and 9,000 ft, at 20 °C under standard, standard and 30 °C over, in wind of 0, 15 and 30 kt from ahead, behind and each side: all trim.
7. **TR3, a failed trial.** With a failure planted at a trial point, the trim halves its step and finishes. Planted at the first guess, it returns the solve's error. Gate H item 9 still holds to the bit.
8. **M1, the memory is the state's.** For each start in item 4's table that makes one, it equals the targets at the start's final state to the bit. Cold and dark in still air, it's all zeros.
9. **M2, the memory is kept.** `reset`, `Begin`, a replay and flying on after one each keep the state's memory to the bit. `from_state` and `reset` without one are refused.
10. **M3, parked in wind.** Cold and dark, and at 650 rpm, in 5, 15, 25 and 40 kt from 24 directions: every start gives a memory, and the strips' solve doesn't fail in the first second of ticks.
11. **HH1 to HH6,** as frozen in m7-strip-heading-hold.md. And after a `reset`, a replay, or a change of the engine's aircraft, the gain in use is the aircraft's own.
12. **C1, the dive.** Step 5's own case, 75° down at 260 m/s from about 2 m, ends as `Crashed`, and its recording replays to the same state.
13. **C2, a search for more.** 200 to 300 m/s every 20 and 70 to 88° down every 2, each from 2 to 5 m every 1 cm: 18,060 dives. (Under 2 m a tick is in contact mode.) No dive ends on a failed solve. The number that take the new way out is reported. Every dive that doesn't take it is the same to the bit as without the rule.
14. **C3, only there.** A failure planted at each stage of a tick well above the ground still pauses, and leaves the engine as it was.

### 7b

1. **A1, near misses,** in `tests/m7_strip_admission.rs`, built without the test guard. The factory is taken by every entry point: `new`, `from_state`, `new_with_systems` both ways, `reset`, `step`, `advance`, `Recording::validate`, `begin_replay`. Each single change is refused by all of them, the engine unchanged: the ID, revision and schema;
   each group removed; the memory missing, short, or NaN; one failure for each of the strip checks' letters.
2. **A2, the strips without wind** under their test-only ID are refused by every one of those entry points in that build, and can't be recorded.
3. **A3, the data.** The factory's strip group, engine losses and propeller factors equal the frozen file applied to the profile, to the bit, and the digest is the one the rerun gates printed. The ground group likewise. The other factories' bytes are pinned as before.
4. **A4, the fit's rows.** Every training row, flown on the factory's aircraft, agrees with the frozen fit's own prediction to 1e-6 of its size.
5. **A5, steps 5's and 6's gates on the factory's aircraft without an `Admit`,** wherever they fly the released pair. TR1, TR2, M1, M3, and HH2 to HH6 again on it too.
6. **A6, parked.** From the factory's cold start, 60 s on the brakes in still air: the CG moves at most 0.02 m, and its speed is at most 0.001 m/s, over the last 30 s, with every tire and brake stuck at the end. It's the ground group's own gate.
7. **P1 again,** and the full verify, with the Windows and macOS lint.

### 7c

1. **B1, without the flag nothing moves.** Every app test passes unchanged, but for the added cases. The twelve bench pictures, before, after and before again on one warm cache: any that match between the two "before" runs must match "after" too.
2. **B2, the three starts with the flag,** through the app's own `engine()` and `tick()`: on final 60 s; cold and dark, started and idled 60 s on the brakes; runway ready 60 s. No pause. The memory is the start's own (M1), 650 rpm included.
3. **B3, recording.** 30 s of each, saved, loaded and replayed: every tick's state the same, the memory included. The other three models refuse it, and this one refuses theirs.
4. **B4, a failed solve,** set as the engine leaves one, since the app can't reach `vfs-sim`'s planted faults. For one tick, the title has the new words, the flight then runs on, and the record keeps the failure with a count of 1. Retried 100 times at one tick, the count is still 1. A terrain wait, a ground failure and a crash keep their words.
5. **B5, the flag.** All eight combinations of the three flags give the right model and title. A restart and a new airport keep it. A settings file from before is read the same, and one written with the flag on has nothing of it.
6. **B6, the M4's cost,** as in item 8.

## Predictions

- **7a:** P1 to P3 pass, with P3 within 1e-12. TR1's residual is under 1e-5 nearly everywhere, and the airplane drifts under 0.1 kt in 10 s. TR2 trims everywhere, in 5 to 12 steps. M3 has no failure.
- **The likeliest to fail is HH3 or HH6 at 8,000 ft,** the two that nobody has seen. After them, TR1's bank: nothing holds the wings level, so a small roll at the trim can grow in 10 s.
- **C2's count is a guess: 100 to 2,000 of the 18,060 dives take the new way out,** most of them at 75° or steeper. At 300 m/s a tick falls 2.5 m, so by geometry nearly a third of the steepest could.
  But step 5's 200 dives had none.
- **7b:** the near misses are all refused. A4 is within 1e-9. HH2 to HH6 pass on the calibrated numbers, with less to spare than on the revision, since more drag means more power and more wash.
- **7c:** nothing moves without the flag. On the M4 the tick's p99 is under 1.5 ms in the air and 3 on the ground, and the strips' own is under 1 ms.
- **What I expect the user to notice first:** the trim change with flaps, and how much the rudder matters at low speed.

## The bugs to plant

Each alone, and each has to be caught by a gate above.

**7a**
- the thrust's factor on the propeller's torque, and the other way round;
- a factor applied to the force and not to the thrust that the wash reads;
- a missing factor read as 1;
- the trim on the legacy wing;
- the trim without its systems; the trim in still air when there's wind;
- a failed trial ending the trim;
- the memory made before the engine's speed is set; the memory left at zero on final;
- `reset` making a new memory;
- the bank's gain set once and kept through a change of aircraft; the new gain on every aircraft;
- the crash rule on any stage, failed or not; on a failure at any height; on errors that aren't the strips';
- the crashed tick committed without its time or its input.

**7b**
- the pair without wind admitted;
- the ID checked and the revision not;
- the factory with the ground numbers of the older ones;
- the factory without the engine's losses from the file;
- one number of the generated file changed in its last digit.

**7c**
- the failed solve's title left as the terrain's;
- the count going up with every retry;
- the runway start without `settle_strips`;
- `--m7-wind` winning over `--m7-strips`;
- the flag written to the settings.

## Every "step 7" that was left for this one

| Where | What it left | Here |
| --- | --- | --- |
| m7-strip-aerodynamics.md, order | Admission, the factory, the switch, the user's flights | All |
| m7-strip-step3.md, 21, 219, 222, 547 | The memory's refusal, and the factory's first memory | 1, 4 |
| m7-strip-step3a.md, 25; `strips/validation.rs:3` | The checks unused until admission | 1 |
| m7-strip-step4.md, 349; step4b.md, 308 | The user's flights | 9 |
| m7-strip-step5.md, 40 | The propeller's two fields | 2 |
| m7-strip-step5.md, 103 | The app's message | 6 |
| m7-strip-step5.md, 126, 194; `trim.rs:36` | The states and the trim refused | 3, 4 |
| m7-strip-step5.md, question 6 | The dive | 7 |
| m7-strip-step6.md, 4, 19, 22, 128; `strips/live.rs:35` | v1 fixes the code; the trim refused | 1, 3 |
| m7-strip-step6.md, 103, 137 | The M4's cost | 8 |
| m7-strip-step6.md, 195 | The pair without wind | 1 |
| m7-strip-profile-revision.md, 157; the lead's handoff, 312 | The heading hold | 5 |
| The lead's handoff, 60 | The empty polar id | 1 |

The other mentions aren't this step's. m7-strip-step1.md's three, `wind/field.rs`, `recording.rs:295`, `ground/live.rs:1317` and `tests/m7_strip.rs` mean slice 3's steps 7a and 7b, for the wind.

## Not in this step

- The strips on by default, in a menu, or switched in flight.
- Any tuning from the user's flights.
- Shorter recordings, or a message inside the window.
- The speeds the app displays for this airplane (`v_speeds`): they're the handbook's, and stay.
- The autopilot's other gains, and its altitude and speed holds.

## Questions for the review

1. **Four parts, with 7a coded now?** It changes nothing a user can reach, and it finds problems while the calibration waits. The risk is redoing its gates if the calibration changes the code.
2. **The calibrated profile as a generated file,** checked against the frozen one, or the fit's overlay moved into production?
3. **The held-out evaluation before 7b,** as proposed? The other way is to let the user fly on frozen but unproven numbers, which gives the flights sooner, and a miss would then cost a second set.
4. **The crash rule:** only a failed solve under the crash height, as proposed, or step 5's wider form? The wider one could end a tick that today commits.
5. **The calibrated ground numbers in this factory only,** so that the two older M7 models don't change?
6. **1 ms for the strips' own p99,** as the point where someone looks?

**For the user, and nothing waits on them yet:** later, whether the strips become the default (item 9).

## The lead's answers (25 December, before any code)

Antigravity still has the last word on all of it.

1. **Four parts, with 7a coded now.** It lands only once Antigravity has approved this plan, step 6 and the code.
2. **The generated file,** checked against the frozen one.
3. **The held-out evaluation before 7b.** One more reason: a user's flights before it could steer a refit.
4. **The narrow crash rule.**
5. **The calibrated ground numbers in the new factory only.**
6. **1 ms.**

**Added to the gates and the bugs, before the code:**
- **P3: the harness and the fields.** The harness applies A6 and A7 itself, so a group with fields away from 1 would get them twice there. The harness refuses a group whose fields aren't exactly 1. **A bug to plant:** without that refusal.
- **A1 and A2 also read a recording from its bytes** (`Recording::from_bytes`). A file of the pair without wind is the likeliest way in.
- **TR1:** if the bank fails, its growth rate is reported beside it, and the limit stays.
- **One commit each** for the fields (with Q1), the trim, the memory, the gain and the crash rule.
- **If the corpus or an older gate moves, the work stops** and the lead is told.

**A correction to the table of changed tests (25 December, before the trim's code).** I had S2 changing only in 7b. With the guard on it also says that no entry point can build a state with the group, and building one is what 7a adds. It's the slip
step 6 made with the same test. The new row is above. `trim_installed` and `create_state` take the released pair only; the one without wind stays refused, guard or not.

## The search behind the table (25 December, before the gain's and the crash rule's code)

The lead asked for this after S2 was missed twice. I searched `gate_s.rs` and `gate_t.rs` for every assertion that something is refused, isn't built or pauses. Each one that runs with the guard on is here, and so are the ones that say what the guard itself does.

| Test | What it says | 7a | 7b |
| --- | --- | --- | --- |
| S2 | Guard on: the group alone and the memory alone are refused by `from_state`, `reset`, `step` and `advance` | No | No |
| S2 | Guard on: no entry point builds a state for either pair | **Yes:** the pair with wind is built | The pair without wind: as the first table says |
| S2 | Guard on: the factory's own recording, under the group's names, is refused | No | No |
| S2 | Guard on: a surface with no strips, a short memory, one that isn't finite, the factory's ID, and no ground group are refused | No | No |
| S2 | Guard off, or dropped: all of it is refused, the pair's own recording too | No | **Yes,** as the first table says |
| S2, the panic | The guard and its fault are gone after a panic | No | **Yes,** if the guard stays for the pair without wind it keeps its meaning for that pair alone |
| S6, a failed tick | A failure planted in the first frame, at each stage, at each substep or in the targets pauses and commits nothing | No: its stages are 10 km up, far over the crash height | No |
| S6, a snapshot | It comes back not valid, and doesn't pause | No | No |
| S6, a crash | It ends as `Crashed`, with a failure planted in the targets too | No: neither dive's stages fail | No |
| T4 | A step that waits for terrain pauses and changes nothing | No | No |
| T5 | 21 planted failures each pause and leave nothing in the recording | No: the air's are planted 5 m up or higher | No |
| T6 | A changed aircraft, memory or header is refused before anything is replaced | No | No |
| T7 | Guard off: every strip recording is refused | No | **Yes,** as the first table says |
| T8, the key | A changed definition that fails its checks isn't kept | No | No |

So nothing but S2's second row changes in 7a, and the first table was right about the rest. The panic test's row is new: 7b has to say what it means then.

## 7a as run (25 December)

**The code is five commits on `claude/vibrant-dirac-duhjqb`,** with the guard still on: the fields `e118bb44`, the trim `b2474540`, the memory `b489849c`, the gain `71c1b83f`, the crash rule `491a1b7e`. P2's digests were taken before the first, at `582a5e4d`.

| Gate | Result |
| --- | --- |
| P1, the corpus | Pass: 8,715 checkpoints, `821a53d7…a3a99e3`, on the final code |
| P1, the older gates | **One fails, and not from 7a:** step 6's T3, the circuit. See below |
| P2, factors of 1 | Pass |
| P3, factors away from 1; Q1 | Pass, within 3.8e-15 |
| TR1 | Pass, 40 starts: residual at most 5.5e-6; in 10 s, at most 0.0067 kt, 0.004° of pitch, 0.0005° of bank |
| TR2 | Pass: all 216 trim, in 3 steps each |
| TR3 | Pass: 3 steps, and 4 past a failed trial |
| M1, M2 | Pass |
| M3 | Pass for the strips: no failure in 192 starts. **Two of the 192 didn't fly their full second,** because the ground's solver failed: cold, 5 kt from 90° and from 105° |
| HH1 | Pass |
| HH2 (run 130) | Pass: 96 of 96 cases trim and fly; the worst swing is 0.0024° |
| HH3 (run 131) | Pass: the bank's rms is 0.84 to 0.97 of what today's gain gives. It holds on at 75 and 90 kt in moderate turbulence, and at 90 in severe, as today's does |
| HH4 (run 132) | Pass: at worst 0.006° over the current model, at 90 kt. At 60 kt it's 0.42° against 1.23° |
| HH5 (run 133) | Pass: at most 0.03° past, and within 2° sooner than with today's gain at every speed. At 65 kt it takes 15.9 s against 38.3 |
| HH6 (runs 134 and 135) | Pass, 16 of 16: the slowest dies away at 0.117 per second, at 55 kt and 8,000 ft. With today's gain, six of the 16 grow |
| C1 | Pass |
| **C2 (run 136)** | **Fail: 21 of 18,060 dives still pause** |
| C3 | Pass |

**The suite:** `vfs-sim` and `vfs-core` in release, 593 passed and 5 failed. The 5 are GF3, F3, `the_replay_is_run_03_s`, `a_watched_entry_is_run_01_s` and `d7_s_entries_follow_the_plot`. They failed with the same numbers before 7a, and `0d054bd1` updates them for the revision. The merge with `0d054bd1` cleared them: 466 of 466 in the library.

### C2 fails, and the rule is left as it is

The 21 dives are all at 86 or 88° down and 220 m/s or faster. Each pauses because the wing's solve fails at a stage a little over the crash height. In the ones I traced (300 m/s at 88°), it was at 0.409 and 0.438 m. The rule only takes failures under 0.4 m. Step 5 put the failures "under about 0.4 m at 89°", and I took that for a limit; it was a rough reading, from fewer heights.

**I haven't changed the rule or the gate,** since both were frozen before the run. A probe of 303 dives, before I committed the rule, had already shown me 4 such heights, so I expected this result.

**The choice, for the lead and Antigravity:**
- **A, proposed: ask where the tick was going.** A failed solve ends the tick as a crash if its stage is under the crash height, *or* if the tick's starting height less its starting sink over the tick is. All 21 dives would have ended their tick at 0.23 to 0.29 m by that sum. Like the rule now, it changes only ticks that would have paused. A new C2 would need another grid beside this one, since the rule would have been chosen from this one's failures.
- **B, a higher line,** 0.5 m say. It's simpler, but the number would come from the failures themselves.
- **C, leave it.** All 21 are over 420 kt and nearly vertical, and the pause is fail-closed. C2 would then have to be recorded as failed.

The rest of C2 held: 2,540 dives take the new way out, and every other one is the same to the bit as without the rule.

**C1's dive has its controls at neutral.** With the trim's controls from 90 kt, as step 5 flew it, the revised profile's dive gets past the failure and crashes in the ordinary way. It starts at 2.01 m.

### Step 6's T3 fails on the revision

T3's circuit ends in a pause from the **ground** contact solver, `NotConverged` (residual 1.1048975769543807e-6 m/s). **The resume itself passes,** and so do its replays and the flight with the memory at zero. The one that pauses is the last, resumed with the memory put "at its targets" on purpose: 3,008 ticks after the resume at 4,399, in the landing roll at about 37 kt. (Corrected by the lead, who read it from the log.)

| Commit | T3's circuit |
| --- | --- |
| The lane, `dd1c41ac` | Passes |
| The profile revision, `0d054bd1` | Fails |
| This branch before 7a, `582a5e4d` | Fails, with the same digits |
| This branch with 7a | Fails, with the same digits |

So it comes with the revision's data, and 7a doesn't move it. It isn't the strips' solve. It's a by-hand test, so a full verify doesn't show it.

**The same solver pauses an airplane that's only parked, without the strips too.** On the landed model (`--m7-ground --m7-wind`), cold and dark on the brakes in 3 to 15 kt from near the beam, about 12 of 240 directions pause within 3 s, and a retry of the tick fails again. With the strips it's 16 of 240 (run 117). After a power cut on the brakes it's 12 of 192, and the strips fail in none (run 118). m7-solver-convergence.md doesn't cover this case. It's outside 7a, and nothing is changed for it.

### Against the predictions

- **TR2's steps were wrong:** 3 everywhere, not 5 to 12.
- **C2's count was wrong:** 2,540, not 100 to 2,000. They start at 70°, not mostly at 75° and up.
- **"The likeliest to fail is HH3 or HH6" was wrong.** Both pass. C2 failed, and I hadn't named it.
- P1 to P3, TR1 and M3 went as predicted, but for T3.

### The bugs planted

- **Caught, 6 for the fields, 3 for the trim, 4 for the memory, 2 for the gain, 5 for the crash rule.** The last was first missed: C1's recording filled in the lost input from the start's own. C1 now changes the QNH before its step, and it's caught.
- **One isn't caught, because it changes nothing:** the trim without its systems gives the same bits, since a running start's controls have to be at the engine's reference anyway (`systems/validation.rs`).

### For the review

**S2 changes again,** the second change to the same frozen test. Both need Antigravity's yes; it has given it for the first only.

| | Before | After |
| --- | --- | --- |
| Step 6, approved | With the guard, the engine refuses to record or replay the pair | With the guard, the pair's recording is made and valid; once the guard drops, it's refused |
| 7a, not ruled on | With the guard, no entry point builds a state for either pair | With the guard, every entry point builds the pair with wind and the engine flies it. The pair without wind is refused, as before |

**This branch isn't the lane's code.** It has the profile revision's parts A and B under 7a. The profile's pin and P2's digests were taken on it, so on the lane alone those would have to be taken again.

**Files outside `strips/` that 7a touches:** `aerodynamics.rs`, `autopilot.rs`, `engine.rs`, `ground/live.rs`, `sensors.rs`, `systems/mod.rs`, `trim.rs`, and `flight_model.rs` in `vfs-core`. The engine has no refusal under 70 kt (item 5).

**Run numbers.** Runs 130 to 136 were first pushed as 120 to 126, and moved because the lead's own 120 to 128 came first. Their contents are as written, so 135 names its input by the old number.

## Rule A and gate C4, frozen before any code (25 December)

The lead agrees with A and leaves the choice to Antigravity, since it changes a rule after a result. **C2 stays recorded as failed, at 21.** A is coded in a commit of its own, on top, so that a "no" takes nothing else with it.

**Rule A.** A failed solve in an airborne tick ends it as a crash if the stage that failed is under the crash height, as now, *or* if the place its starting velocity leads to in one tick is. Over level ground that's the starting height less the
starting sink over the tick, as I put it above. Taking the place itself also reads the ground there and not where the tick began.

**It can't touch a slow or shallow descent.** Under 2 m a tick is in contact mode, so an airborne one starts at 2 m or higher, and has to fall 1.6 m in 1/120 s to meet the new clause. That's a sink over 192 m/s, 373 kt. Rising ground could make up
part of it, but only at a like closing speed.

**Where it can be wrong:** the tick might have ended just over 0.4 m, still flying. I've seen one: 300 m/s at 88° from 2.80 m, by the clause 0.30 m and in fact 0.41 m, without a failed solve. The flight would then crash one tick sooner than it might have.

**One of my own assertions reverses.** C3's gate is "well above the ground", and that stays. My test also said that a failure at the *first* stage of a 60° dive at 300 m/s from 2.05 m still pauses. Under A that dive is going into the ground, so it crashes.

**Gate C4:**
1. **Fast:** 210 to 310 m/s every 20, 71 to 89° down every 2, from 2.005 m every 1 cm to 4.995 m: 18,000 dives. No point is C2's or the probe's. None ends on a failed solve, and every tick that doesn't take the rule's way out is the same to the bit as without the rule.
2. **The clause's word:** every tick of those that meets the new clause with a solve that works ends as a crash, or the next one does.
3. **Slow and shallow:** 30 to 180 m/s every 30, at 3, 10, 20, 35, 50 and 65° down, from 2.005 m every 5 cm: 2,160 descents, each to its crash, its contact mode or 2 s. The new clause is never met, and no solve fails.
4. **C3 again,** with planted failures at every stage of two more dives that must still pause: 300 m/s at 10° from 2.5 m, which is fast but isn't sinking, and 60 m/s at 45° from 2.05 m, which is low but slow.

**Predictions:** the new clause takes 15 to 60 of the 18,000, and the old one 2,400 to 3,200. Between 50 and 500 ticks meet the clause and end flying, and all of those crash on the next. Part 3 has none of either.

**Bugs to plant:** the clause without a failed solve; the airspeed for the sink; the starting height alone; two ticks for one.

### Rule A as run

**C4 failed the first time and passed the second. The rule's and the gate's words are as frozen.** Two mistakes of mine came between the runs:

| | Run 139, `e291d612` | Run 140, after the fix |
| --- | --- | --- |
| Fast, still pausing | **15 of 18,000,** all at 89° | 0 |
| Take the rule's way out | 3,254, 31 by the path alone | 3,269, 46 by the path alone |
| The clause met with a solve that works | Miscounted | 2,335 ticks: 1,209 crash at once, and 1,126 on the next |
| Slow and shallow, the clause met | Miscounted | 0 of 2,160 |
| **C4** | **Fails** | **Passes** |

- **The code did less than the rule says.** The rule is for a failed solve in an airborne tick. After its four stages a tick has one more solve, the wake memory's targets where it ended. The 15 dives ended at about 0.41 m and failed there. Now the rule covers it.
- **The test counted ticks that weren't airborne.** One that starts under 2 m is in contact mode whatever the last one was.
- **C3 gained two checks:** one of those dives, and a planted failure in the targets for part 4's two dives, which must still pause.

**With A, C2's own 18,060 dives have no pause either,** but C2 stays recorded as failed: A was chosen from its failures. C4's dives are the evidence for it.

**The predictions:** 46 by the path was inside 15 to 60. The old way's 3,223 was just over my 3,200. Ticks that end flying were 1,126, not 50 to 500, and all crash on the next tick, as predicted. **So A brings the crash one tick, 1/120 s, early at most in anything flown here,** and only where a solve fails.

**The four planted bugs are caught.**

**If the answer is C (leave it) or B,** the rule's commit and the fix on top of it are reverted, and nothing else goes with them.

**The full verify passed on `f6d02ffc`,** which has this code and the lane at `5bcc6961`: 1,484 passed, 0 failed, 153 ignored, every source rebuilt.

## 7a is approved

Antigravity, 25 December (bus `12f4dad1`), at `f6d02ffc`, on all eight items below: S2's second change; crash rule A, with C2 recorded as failed at 21; C3's reversal; landing behind the guard; and the four older pieces. Step 6's T3 stays recorded as failing
until the contact solver is diagnosed. The lead lands it.

## The review request for 7a (for the lead to send)

> **Step 7a, for review:** the propeller's two factors, the strips' own trimmed start, their first memory, the bank's gain, and the crash rule. Test-only: the guard is still on, and no aircraft a player can fly changes. The plan is the one you approved in 4bcce13a. Results: m7-strip-step7.md, "7a as run", "Rule A and gate C4" and "Rule A as run". It's on the lane with the profile's revision under it.
>
> **Please rule on:**
> 1. **S2, a frozen test, changed a second time.** *Before:* with the guard, no entry point builds a state for either pair. *After:* with the guard, every entry point builds the pair with wind, and the engine flies it. The pair without wind is refused as before. You've ruled on step 6's change to the same test (recording the pair), not on this one.
> 2. **The crash rule: A, B or C.** Gate C2 failed as frozen: 21 of 18,060 near-vertical dives over 420 kt still paused. It stays recorded as failed.
>    - **A,** which the lead and Claude2 recommend, also counts a failed solve as a crash where the tick's starting velocity leads into the ground. It's in commits of its own, `e291d612` and `59eb377b`.
>    - Its new gate, C4, has 18,000 other dives and 2,160 slow or shallow descents. **It failed once and passed the second time,** with the rule's and the gate's words unchanged: the code had covered less than the rule says, and the test had counted ticks that weren't airborne.
>    - **A can end a flight one tick, 1/120 s, before it would have hit,** and only where a solve fails. From 2.80 m at 300 m/s and 88°, for one, the clause says ground, and the tick ends at 0.41 m, still flying.
>    - **B** is a higher line than 0.4 m, and **C** leaves the pause. Either way A's two commits are reverted, and nothing else goes with them.
> 3. **C3's assertion, reversed by A.** C3 had been run and had passed. *Before:* a failure planted at the first stage of a 60° dive at 300 m/s from 2.05 m pauses. *After:* it's a crash, since that dive is going into the ground. The gate's own words, "well above the ground", haven't changed.
> 4. **Whether 7a lands,** still behind the guard.
>
> **Also on this branch, and not reviewed by anyone but the lead.** All of it is test-only or docs, and none of it changes the model:
> 5. **`strips/rotary.rs`, with m7-strip-rotary-balance.md:** the strips beside NASA CR-3097's rotary balance (`2bb620a3`, `7300de65`). It sits under commits you've approved.
> 6. **`strips/spin_entries/skid.rs`, with m7-skid-or-roll.md's "As run":** the static diagnosis you ruled next (`86752287`). It opens a few items of `script2.rs` and `spin_diagnosis.rs` to it, and gate 7 revision 1 keeps its last flight's end state for it.
> 7. **m7-idle-spins.md,** docs only: the elevator near the stall. It hasn't been sent to you before.
> 8. **m7-control-factors.md,** docs only: you had it as background to the revision's part B.
>
> **Known, and not from 7a:** step 6's by-hand T3 fails in one of its flights, from the ground contact solver, as you've ruled it may until that's diagnosed.
