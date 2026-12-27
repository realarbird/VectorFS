# M7: the autopilot's altitude hold settles off its altitude

By Claude2, 25 December 2026; built by the lead. **Status: B at 5 s was approved by Antigravity on 25 December (bus `9e7a890e`), and is built. AH1, AH2, AH4, AH6 and AH8 pass, and AH3, AH5, AH7 and the new AH9 fail in part. A guard by angle of attack was added after AH3's runs. Antigravity approved it, with those failures as recorded, on 25 December (bus `7c4366cb`), and law 2 is on the lane. "Where the gates stand", at the end, has it all.** Claude3 found the fault while testing the autopilot's buttons, where gate 3's altitude part fails on it: after a climb at 95 kt it settles 132 ft high. **Players have it today.**

## What's wrong

The hold turns the altitude's error into a climb, and the climb into a pitch: *the climb's angle, plus the wing's angle of attack*. **That second angle is read once, when the autopilot goes on, and never again** (`autopilot.rs`, `self.alpha`).

A faster airplane needs a smaller angle of attack. The old angle then holds the nose too high. The airplane rises until the altitude's error asks for a descent of the same size, and there it stays.

**How far off, by hand:** the speed, times the change of the angle, over the hold's gain of 0.045 per second.

| Change of angle | At 97 kt (50 m/s) |
| --- | --- |
| 1° | 64 ft |
| 2° | 127 ft |
| 4° | 255 ft |
| The most it can be, at its 4 m/s limit | 292 ft |

- **Faster than at switch-on, it settles high. Slower, it settles low,** which is the worse way round near the ground.
- **The vertical-speed hold has the same fault:** a 2° change is 340 ft a minute off the climb that was asked for.
- **A turn does it too,** for as long as the bank lasts.
- **Steady rising or sinking air isn't covered by a fresh angle of attack alone.** In air rising at 1 m/s the airplane has to fly 1 m/s down through it. With only a fresh angle it would sit 73 ft high.

## The proposal

**Let the angle follow the climb's error.** Each tick, the kept angle moves toward what the climb needs:

    kept angle += (the climb angle asked for − the climb angle flown) × dt / 5 s

- **It ends only when the climb flown is the climb asked for,** so the altitude's error goes to zero whatever the speed, the bank, the weight or the air.
- **The 5 s** is between the pitch loop, which takes 2 or 3 s, and the altitude's own 22 s. It's chosen here from those two and isn't to be moved after a run. With a perfect pitch loop the two slow parts don't interact, so neither can swing the other.
- **It stops while the pitch's target or the elevator is on its limit,** and stays within the pitch target's own −10 to 15°.
- **It starts as today,** at the angle of attack at switch-on, so switching on stays smooth.

**Tried on paper and not proposed:** reading the angle of attack fresh each tick. It's simpler, but it puts every gust into the elevator, and it leaves the error in rising air.

## Old recordings

A replay flies the autopilot again from the recorded commands, so any change to its law changes what an old recording does. So the law has to be tied to something recorded. Two ways:

| | What it's tied to | Who gets it | Cost |
| --- | --- | --- | --- |
| **A** | The strips' group, as the bank's gain is | Only the new wing | None. Today's players keep the fault until the new wing reaches them, and so do NAV and APR |
| **B** | A number for the autopilot's law, in the recording, 1 where an old one has none | Every airplane, from the next version | A new field in the recording, and its own tests that old ones still replay |

**I recommend B, and the lead agrees.** The fault is in today's game, and NAV and APR on today's airplanes wait for it. A is the fallback.

### How B is recorded

- **One number for the whole flight, in the recording's header:** `autopilotLaw`. It's left out where it's 1, so an old recording's bytes, and any flight on law 1, stay as they are.
- **The engine starts on law 1 unless it's told otherwise.** The game tells it 2 when it starts a flight. So every test, corpus and tool stays on law 1 without being touched.
- **`reset` goes back to what the game asked for. A replay takes the recording's.**

**A flight taken over from an old recording stays on law 1** ("Replay finished; Space resumes from here"). Its own recording still starts where the old one did, so the first part has to replay on law 1, and there's one number for all of it. The notice will
say so: *this flight keeps the older altitude hold*. A new flight, or "Begin" in the recording panel, which starts a new recording from where the airplane is, goes to law 2.

I looked at changing the law at the takeover instead, with the number on each event. It would be smooth, since law 2 starts from the angle that law 1 keeps. But it makes two laws in one flight for the sake of a rare case, and I don't propose it.

**A game from before the change refuses the new recording,** before it replaces anything that's flying. Its header reader takes no field that it doesn't know, so it says: *Replay not loaded: unknown field `autopilotLaw`, expected one of ...*. That names the cause.
A new version number would only have given *incompatible version, aircraft or duration*. **So I propose the field and no new number:** 2, 3 and 4 say which kind of airplane it is, and that doesn't change.

- **The cost:** it refuses every new flight, also one that never used the autopilot.
- **From now on it's said properly:** a game that meets a law it doesn't know refuses it with its own words, *recorded with a newer autopilot (law 3); this version knows 1 and 2*.

## The gates

| | Passes when |
| --- | --- |
| **AH1, nothing old moves** | The corpus is still 8,715 checkpoints, `821a53d7…a3a99e3`. Every autopilot test and every older recording replays to the bit on law 1 |
| **AH2, it holds** | On at 70, 90 and 110 kt, at sea level and 8,000 ft, then the held speed changed 20 kt each way: within 20 ft of the altitude 90 s later, and staying there for 60 s |
| **AH3, a climb and a descent** | 1,000 ft each way at 500 ft a minute: the climb's rate is within 50 ft a minute once steady, it passes the altitude by no more than 50 ft, and it settles within 20 ft |
| **AH4, turns** | A 180° turn on the heading hold: never more than 60 ft off, and within 20 ft 60 s after it |
| **AH5, no swing** | In AH2 to AH4 no swing in pitch or altitude grows, and in turbulence the elevator's movement (root mean square) is at most 1.1 times today's |
| **AH6, rising air** | In air rising at 1 m/s: within 20 ft after 120 s |
| **AH7, limits** | After 30 s held against a limit it comes back within AH3's 50 ft |
| **AH8, recordings** | A flight on law 2 replays to the bit. One taken over from an old recording flies on law 1, and its own recording replays to the bit. A game built before the change refuses a law 2 recording and names the field. A law 3 is refused in the words above, and the flight that was running goes on |

Each is flown on today's trainer and, behind the guard, on the strips. Today's law is flown beside it, reported only.

## Predictions

1. Today's law fails AH2 at every change of speed, by 60 to 250 ft, high when faster and low when slower. It fails AH3's rate and AH6 as well.
2. The new one passes AH2, AH4 and AH6. The likeliest failure is AH3's 50 ft at 110 kt, since the kept angle lags while the speed is still changing.
3. AH5's elevator moves less than 2% more in turbulence.

## Questions for the review

1. **A or B?** Your ruling of 25 December (bus `995df94f`) calls it "the aircraft-versioned altitude-hold fix (preserving old recordings)". That reads closer to A, where only an airplane with the new wing gets it. Then NAV and APR on today's airplanes would wait
   for the new wing. Under B every airplane gets it, and old recordings still replay on the old law. The lead and I recommend B. If B, is it right as recorded above: the field with no new version number, and a taken-over flight on its recording's law?
2. Is 5 s right, chosen this way?
3. Are 20 ft and 50 ft the right bands?

**The lead builds it,** so that Claude2 can take the second profile revision (25 December).

## Before the code: one change of words, and what each gate reads

By the lead, 25 December, before any code or flight.

**The change: the kept angle stops only in the direction that pushes further into a limit.** The text above says that it stops while the pitch's target or the elevator is on its limit. Read to the letter, that can lock it: in strong rising air the target can sit at
its limit while the climb's error asks to come off it, and nothing would ever move it back. So it still stops against the limit, and is free to leave it. The controller's own integral already works that way (`PID::update_with_gain`). The elevator's limit is the
pitch controller's own ±0.65 or the stick's full travel, whichever comes first.

**The two angles:** the climb asked for and the climb flown are both *atan(climb rate ÷ airspeed)*, with the airspeed never under 25 m/s, as today's law has it. The climb flown is the vertical speed the autopilot already gets, from the static line's instruments
where the airplane has them.

**The airplanes:** today's trainer with its systems, which is what the game flies, and the strips' pair behind the guard. Full fuel, flaps up, ISA, still air unless it says otherwise. The heading is always held. Law 1 is flown beside law 2 in every flight, reported only.

| Gate | The flights |
| --- | --- |
| **AH2** | Trimmed level at 70, 90 and 110 kt, at sea level and 8,000 ft. Heading, altitude and speed held. After 30 s the held speed changes by 20 kt, up or down. Read: the altitude's error from 90 to 150 s after the change |
| **AH3** | The same six starts. After 10 s, 500 ft a minute up or down on the vertical-speed hold. Where the altitude hold would itself ask for less than that (185 ft to go), the altitude hold takes over, 1,000 ft from the start. Flown with the speed held, and at 90 and 110 kt also with the throttle left alone, which is how players have the fault. **The rate:** the mean over the 30 s before the takeover. **Past the altitude:** the most, after the takeover. **Settled:** from 90 to 150 s after it |
| **AH4** | The same six starts, all three held. The heading asked for goes 90° round, and once it's within 2° of that, 90° more. Read: the most off in the turn, and from 60 to 120 s after the heading is within 2° for good |
| **AH5, no swing** | In every flight of AH2 to AH4, over its last 60 s: half the range of the altitude, and of the pitch, in the second 30 s is no more than in the first, or is under 1 ft and 0.05° |
| **AH5, in turbulence** | 75 and 90 kt, moderate and severe, all three held, two minutes, seed 172. Over the last minute, the root mean square of the elevator about its mean, and of its change from tick to tick: each at most 1.1 times law 1's |
| **AH6** | 75 and 90 kt, all three held. From 10 s on the air rises at 1 m/s, and in another flight sinks at 1 m/s. Read: from 120 to 180 s after |
| **AH7** | As AH6, in air that rises, or sinks, at 10 m/s for 30 s and is then still. Read: the most past the altitude on the way back, 50 ft, and 20 ft from 120 to 180 s after the air is still |

- **A flight that the autopilot itself ends under both laws,** by its own stall, bank or speed limit, has no hold to judge. It's listed and not read. One that ends under law 2 and not under law 1 fails.
- **A climb the engine can't give isn't read for its rate.** If the throttle is at its stop at any time in those 30 s, the rate is listed. With the speed held, the law gives up climb for speed on purpose. The altitude is read all the same.
- **For AH6 and AH7 the test adds one vertical wind** to both models' air, through a hook that only tests have.
- **Claude3's gate 3** (m8-autopilot-buttons.md: 76 and 107 ft off with ALT alone) is flown again in the game, on law 2. Its 50 ft is the pass, and its `#[ignore]` goes.
- **AH8's older game:** the main branch's build of today (`b6aa549c`) is given a law 2 recording by hand, once.

**One danger the plan doesn't name.** With the power too low to hold the altitude, law 2 keeps raising the nose, up to the 15° limit, where law 1 stops at a fixed angle. Both slow down toward the stall, and the autopilot lets go at its own stall margin. Law 2 gets there sooner. I'll fly it at
idle from 90 kt, level, on both laws, and report the time and speed at which each lets go. It's reported and not gated.

**Expected, beyond the predictions above:** AH4 passes. In AH7 the 10 m/s flights are the ones I'm least sure of: with the speed held, a strong sink takes the speed down, and the autopilot may let go under both laws.

## The first runs (25 December, `dcfff03e`, outputs in m7-altitude-hold-runs/, committed before they were read)

| Gate | Law 2 | Law 1, beside it |
| --- | --- | --- |
| **AH2, passes** | At most 18 ft off, in the 20 flights that are read. The 4 that slow to 50 kt are ended by the autopilot under both laws, so they're listed | 101 to 283 ft off, but for one of 4 ft |
| **AH3, not read yet** | The test stopped itself: some flights never came near the altitude in 300 s, and the test had no rule for that. No number of AH3's was printed | the same |
| **AH4, passes** | At most 17 ft off in the turn and 7 ft after | 38 to 52 ft, and 10 ft |
| **AH5, no swing, passes** in AH2 and AH4 | None grows | none |
| **AH5, in turbulence, fails** in all 8 | The elevator's root mean square about its mean is 1.14 to 1.18 times law 1's on the trainer and 1.27 to 1.50 times on the strips. From tick to tick it's 0.98 to 1.04 times on the trainer, and 0.28 to 0.50 on the strips | |
| **AH6, passes** | At most 0.5 ft off | 68 to 73 ft off |
| **AH7, fails** in 3 of 8 | After 30 s in air rising at 10 m/s at 90 kt it goes 80 ft past (trainer) and 73 ft (strips), where 50 is allowed. After sinking air at 90 kt the trainer's autopilot lets go under law 2 only. The other 5 let go under both laws | It doesn't go past, but it was 681 ft off by then, where law 2 was 107 |

**Prediction 3 was wrong:** the elevator moves 14 to 50% more about its mean, not under 2%.

**At idle from 90 kt** law 2's autopilot lets go sooner, as I expected: after 31 and 35 s, at 52.5 and 55.0 kt. Law 1's does after 44 and 57 s, at 56.2 and 57.4 kt.

### AH3's missing rule (before it's flown again)

I've seen none of AH3's numbers, only that flights never came near. The rule for the rate already says that a climb the engine can't give isn't read, so the same goes for the altitude: **if it isn't within the takeover's distance after 300 s and the throttle has been at its stop in
the last 30 s, the flight is listed.** It fails if the throttle wasn't at its stop, or if law 1 got there and law 2 didn't.

### What I'll look at next, reported only

AH5 and AH7 pull in opposite directions: a longer time than 5 s moves the elevator less, and goes further past. So before anything goes back to review:
- **AH2, AH5, AH6 and AH7 at 3, 8 and 12 s,** beside 5. **Expected:** no one time passes both AH5 and AH7. At 3 s the overshoot is near 50 ft and the elevator is worse; at 12 s the elevator is near 1.1 on the trainer and the overshoot is over 120 ft.
- **AH5 with what the elevator buys:** the altitude's and the pitch's root mean square, on both laws.
- **AH7 with edges:** the same air, arriving and leaving over 5 s and not in one tick. A step of 10 m/s changes the wing's angle by 12 to 15° at once, which no real air does. **Expected:** fewer flights let go, and about the same overshoot.

**The approved 5 s doesn't change here,** whatever these show. If another looks better, it goes to Antigravity with all of the numbers.

## AH3, and the other times (25 December, `319fd003`, committed at `e8e1f29f` before they were read)

**AH3 fails in 7 of 40 flights.** The other 33 hold their rate within 39 ft a minute, pass the altitude by 14 ft at most and settle within 13 ft. Law 1, with the throttle left alone, is up to 349 ft a minute and 89 ft off.

| The failures | Law 2 | Law 1 |
| --- | --- | --- |
| **Climbs from 90 kt, throttle left alone** (both airplanes, both altitudes: 4) | **The autopilot raises the nose until it lets go at 54 kt,** after 87 to 106 s | Climbs slowly and never gets there: 395 to 736 ft to go after 5 minutes |
| **Climbs from 110 kt, throttle left alone,** strips (2) | 99 and 210 ft low at the end. The pitch doesn't move, so it's likely on its limit | 64 and 76 ft low |
| **70 kt, 8,000 ft, speed held,** strips (1) | The altitude's half range is 1.17 ft in the second 30 s, where 1.00 is allowed | 0.27 ft |

**The first two rows are one fault, and players would meet it.** With the throttle left alone the engine has no such climb to give, and law 2 keeps asking the nose for it. In the game that's cruise at 90 kt, five clicks up on ALT, and no hand on the throttle. Today's law forgives that. Law 2 as approved
flies it to the edge of the stall. It's the danger I named for idle, in a place where people will find it.

**The other times:** as expected, none passes both AH5 and AH7.

| | 3 s | 5 s | 8 s | 12 s |
| --- | --- | --- | --- | --- |
| AH2 to 50 kt aside, the most off, ft | 12 | 18 | **23** | **26** |
| AH5, the elevator over law 1's, trainer | 1.25 to 1.33 | 1.14 to 1.18 | 1.08 to 1.10 | 1.05 to 1.07 |
| AH5, strips | 1.28 to 1.66 | 1.27 to 1.50 | 1.27 to 1.34 | 1.13 to 1.32 |
| AH7's overshoot in rising air, ft | 51 to 59 | 73 to 80 | 102 to 108 | 132 to 135 |

- **What the elevator buys:** the most the trainer is off its altitude in rough air is 39 to 62 ft, where law 1 has 73 to 142. On the strips it's 70 to 572 ft against 152 to 879. From tick to tick the elevator is no busier.
- **With edges of 5 s nothing lets go in any AH7 flight,** and the overshoot is about the same: 70 to 84 ft at 5 s, after being 125 to 149 ft away. Law 1 is 665 to 687 ft away in the same air.
- **I'd keep 5 s.** 8 and 12 s fail AH2 on the strips, and 3 s makes AH5 worse without passing AH7.

## A climb the engine can't give: a proposal, before its code

**When the airspeed isn't held, law 2 asks for less climb below 70 kt, and for none at 58 kt and under.** Between them it fades in a straight line:

    climb asked for = climb asked for × (airspeed − 58 kt) ÷ 12 kt, kept within 0 and 1 times

- **Only a climb is cut.** Level flight and descents are asked for as before, so an approach at 65 kt isn't touched.
- **With the airspeed held nothing changes:** the law already gives up climb for speed there. So AH2, AH4, AH5, AH6 and AH7 don't change by a bit.
- **70 kt** is where the user had the switch-on refused below. **58 kt** is 1.2 times 48, the bottom of the airspeed indicator's green arc.
- **It isn't stall protection.** At idle the autopilot still lets go, as today.

**Gate AH9, new:** from level at 75 and 90 kt, at sea level and 8,000 ft, on both airplanes, the throttle left alone. After 10 s, 500 ft a minute up on the vertical-speed hold, and in another flight the altitude hold 1,000 ft up. For 5 minutes: the autopilot stays on, the airspeed is never under 58 kt, and
it's never more than 20 ft under where it started. Law 1 is beside it, reported.

**AH3's six climbs with the throttle left alone stay failed as written:** no law can give them. I'd ask Antigravity to let AH9 stand in their place.

**Expected:** the speed settles between 60 and 66 kt with a climb under 250 ft a minute, and AH9 passes. The likeliest failure is the speed dipping under 58 kt on the way, since the fade doesn't look ahead.

**Also flown, reported only:** AH3's seventh failure for 10 minutes more, with the half range of each 30 s, to see whether that swing dies out.

## The fade by airspeed fails (`440bfe77`, committed at `95edb144` before it was read)

**AH9 fails in 11 of 16 flights:** law 2's autopilot still lets go near 54 kt, after 75 to 284 s. The trainer passes in 3 from 90 kt, at 59 to 60 kt, and in 2 from 75 kt both laws let go. **Why:** at 58 kt the fade asks for level flight, and there isn't the power for that either. The slower the airplane,
the more it needs, so the kept angle goes on rising. A guard has to let the nose come down.

**The slow swing dies out:** 1.17 ft at that point, then 0.08, 0.23 and 0.01 ft in the next three 30 s, and nothing after that. So that failure of AH3's is the bound on a swing that's already ending, and the law is steady there.

## The second try, before its code: guard by the angle of attack

The autopilot reads the angle of attack already. Trimmed level, flaps up:

| | 58 kt | 60 kt | 62 kt | 65 kt | 70 kt | 75 kt | 90 kt |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Trainer, full fuel | 12.0° | 11.0° | 10.1° | 8.9° | 7.2° | 5.8° | 3.0° |
| Strips, full fuel | 12.2° | 11.1° | 10.2° | 9.0° | 7.3° | 6.0° | 3.1° |
| Trainer, 20 kg of fuel | 10.4° | 9.5° | 8.7° | 7.6° | 6.0° | 4.8° | 2.3° |

**Where the airspeed isn't held, law 2 does two things, in place of the fade by airspeed:**
1. **The climb asked for fades** from all of it at an angle of attack of 7° to none at 10°. Only a climb: level flight and descents are asked for as before.
2. **The kept angle follows the smaller of the climb's error and the room left to 10°.** Past 10° the room is negative, so the nose comes down, and the airplane flies at 10° with whatever climb or descent the power gives.

- **10°** is the last whole degree at which neither airplane's stall reading has begun, with the flaps up. It's 62 kt at full weight. **7°** is 70 kt at full weight, where the user had the switch-on refused below. Being angles, they go with the weight, the bank and the flaps by themselves.
- **It's steady, by hand:** at 62 kt, holding the angle with a 5 s follow swings with a 40 s period and about 0.4 of critical damping, more with the fade.
- **It changes idle too.** The airplane glides down at about 62 kt with the autopilot on, where today it lets go near the stall. Below its altitude and with no power, that's the better of the two, but it says nothing to the player, so it's a question for the review.
- **With the airspeed held nothing changes,** as before.

**AH9 stays as it's written.** **Expected:** no flight lets go, and none is under 58 kt; they settle at 62 to 66 kt. **I expect AH9 to fail on the strips from 75 kt, on its 20 ft:** the strips need a little more power at 62 kt than at 75, so they sink slowly, as they do on law 1 today (60 to 375 ft in the 5 minutes). At idle
no autopilot lets go in two minutes.

## The guard by angle of attack, as run (`cc8c9b8e`, outputs committed before they were read)

**AH9 fails in 4 of 16 flights, all four as expected:** the strips from 75 kt, on the 20 ft. No flight lets go, and the slowest any flies is 62.0 kt.

| | Law 2 with the guard | Law 1 |
| --- | --- | --- |
| Flights where the autopilot lets go | 0 of 16 | 2 of 16 |
| The slowest of all, kt | 62.0 | 54.4, still on |
| Trainer, the last minute's climb from 90 kt, ft a minute | 59 to 88 | 74 to 98 |
| Trainer, the same from 75 kt | -12 to 2 | -12 to -1, where it stays on |
| **Strips from 75 kt, lowest under the start, ft** | **31 to 115** | 60 to 375 |
| Strips from 90 kt, gained in the 5 minutes, ft | 131 to 297 | 183 to 365 |

- **The four failures:** the throttle that holds level at 75 kt can't hold it at 62 kt on the strips, so they sink at 22 to 39 ft a minute. No altitude hold can stop that without the throttle. Law 2 sinks less than law 1 in all four.
- **What the guard costs:** from 90 kt law 1 mostly climbs a little faster, by 6 to 42 ft a minute, because it never slows as far.
- **At idle** neither airplane lets go in two minutes. They glide at 63 and 64 kt and are 1,194 and 974 ft down at the end, still under the autopilot. Law 1 lets go after 44 and 57 s.

I'm not changing AH9. Its 20 ft goes to the review as it failed.

## AH2 to AH7 again, on the guard (`cc8c9b8e`, committed at `9196b3a3` before they were read)

- **AH2, AH4, AH5, AH6 and AH7 give the same numbers as before the guard,** every one that they print. All of their flights hold the airspeed, so that's what the guard promised. AH2, AH4 and AH6 pass. **AH5 still fails in all 8 and AH7 in 3 of 8.**
- **AH3 fails in the same 7 flights, but none of them lets go now.** With the throttle left alone, the four climbs from 90 kt never arrive on either law: 362 to 859 ft to go on law 2, 395 to 736 on law 1. The two from 110 kt on the strips now end 16 and 26 ft off, where law 1 is 64 and 76 off. Their rate is 327 and
  351 ft a minute off what was asked, because the power isn't there. The seventh is the swing that dies out.

## Where the gates stand

| Gate | Law 2 with the guard |
| --- | --- |
| AH1, the corpus and the old replays | Pass: the corpus gives the same 8,715 checkpoints, and the replays' tests pass in the full check |
| AH2, AH4, AH6 | Pass |
| **AH3** | **Fails in 7 of 40:** 6 climbs that the power can't give, and 1 swing that dies out |
| **AH5, rough air** | **Fails in all 8:** the elevator's movement is 1.14 to 1.50 times law 1's, where 1.10 is allowed |
| **AH7, violent air** | **Fails in 3 of 8:** 73 and 80 ft past the altitude, where 50 is allowed, and 1 flight that lets go only on law 2 |
| AH8 | Passes: law 1's recordings replay on law 1, and the version before this one refuses a law 2 recording |
| **AH9, new** | **Fails in 4 of 16:** the strips from 75 kt sink 31 to 115 ft, where 20 is allowed. Law 1 sinks 60 to 375 |

**What I'd ask of the review:** to accept law 2 at 5 s with the guard, and those failures as written, because each one is either smaller than today's fault in the same flight or isn't the law's to fix. The exceptions are AH5, which is a real cost, and AH7's one flight that lets go. If AH5's cost is too much, 8 s
brings the trainer's to 1.08 to 1.10, but fails AH2 once on the strips.

**The review, 25 December (bus `7c4366cb`):** approved at 5 s with the guard, and with AH3, AH5, AH7 and AH9 recorded as failed. **At idle it keeps the glide at 63 to 64 kt** and doesn't let go. A sign on the panel while the guard is holding the climb back, or while it's off its altitude, can follow later; it wasn't a condition.

**The full check, on `00f409fb`** (this branch with the held-out hash `c359f58d` and Claude2's test-only `2b38e5ee`): 84 results, 1,555 passed, 0 failed, 188 ignored. The cross-check is clean for Windows and macOS (compile and lint only). Claude3's gate 3, ALT alone, is in it and passes.

**Planted bugs: 19 of 19 caught.** They were planted one at a time:
- **In the law's bookkeeping, 5:** the game not asking for law 2; a replay keeping the engine's law; `reset` keeping the replay's; the header always saying 1; a newer law read as law 1. AH8's test catches all five.
- **In the law, 14:** each of the six limits that stop the kept angle, all of them at once, and sticking on one; no guard; the guard with the airspeed held; no fade of the climb; the fade cutting descents; the kept angle ignoring the room left; law 1 following too. The unit tests catch them.
- **The first version of the unit test missed one,** the limits taken out all at once, since the kept angle's own range hid it. The test was rewritten to reach each limit by itself (`db19d48b`), and the law wasn't touched.

## A correction: the rough-air flights had the ground 10 km under them (26 December)

Claude3 found it. The gusts' size depends on the height over the ground, and these tests' ground lay 10 km down, so
the air low over an airport wasn't what was flown. It flew AH5 again over ground 1,000 ft below, in a scratch
checkout of `5aefc989`. **AH5 fails either way, by about as much:**

| Strips, the elevator over law 1's | 75 kt, moderate | 75, severe | 90, moderate | 90, severe |
| --- | --- | --- | --- | --- |
| Over 10 km, as recorded | 1.50 | 1.27 | 1.39 | 1.40 |
| Over 1,000 ft | 1.46 | 1.41 | 1.25 | 1.21 |
| From tick to tick, over 10 km | 0.39 | 0.28 | 0.47 | 0.50 |
| From tick to tick, over 1,000 ft | 0.47 | 0.40 | 0.53 | 0.47 |

The trainer's four are the same to the last digit. The tests' ground is put right with NAV and APR.

**An open item, also Claude3's:** on M7GroundWind at 90 kt with SPD off, 2,000 ft up in 20 kt gusting 28, the hold
sinks 40 to 320 ft from 1:40 on, the angle of attack reaches 13.7°, and the autopilot lets go at 400 s at 55 kt. With
SPD on it holds for all ten minutes. Whether the players' airplane does it too isn't known yet.
