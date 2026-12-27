# M7: why the heading hold rocks the wings at low speed on the strips

By Claude2, 25 December 2026, at the lead's request. **Status: the newest law, a heading gain on a straight line from 55 to 65 kt, is in the live code on this branch, for the airplane with the strips only (runs 304 to 307, at the end). It passes HH1 to HH3, HH5 and HH6, and HH4 from 65 kt up. HH4 at 60 kt is recorded as failed as first worded. Antigravity approved it on 27 December, with HH4 tightened there, and it passes the new words (run 311, at the end).** What follows began as a diagnosis and a plan. Any fix is step 7's,
after Antigravity's review. The plan and the predictions were frozen at `8f82ac0e`, before any run.

## The answer

- **The heading loop drives it.** The autopilot turns every degree of heading into 1.4° of bank. In this swing the nose goes from side to side as far as the wings do, about a third of a cycle apart, and the
  autopilot answers that as if the airplane were turning. Its ailerons then feed the swing. With the bank just held level and the heading left alone, it's gone at every speed.
- **The airplane is stable by itself.** With nobody flying, the same swing dies away at 55 to 90 kt.
- **It isn't new.** The current model does the same below about 59 kt. The strips move that up to about 69 kt, at full weight with the flaps up.
- **A player would meet it.** Switching on is enough to start it, and light turbulence keeps it going at 60 and 65 kt.
- **A real 172S's autopilot may not be switched on below 70 KIAS.** That alone wouldn't cure ours: 70 kt is where the swing starts, and at 8,000 ft it neither grows nor dies there.
- **What I'd do:** halve the bank's gain, from 2.5 to 1.25, only where the strips are installed. Whether ours should also refuse to switch on below 70 KIAS is the user's choice.

**What the lead found** (m7-strip-profile-revision.md, "A finding", on the lead's branch at `10ec3da6`; run 89): trimmed with the flaps up and given a 3°/s roll rate, the heading hold
lets the wings swing. It dies away at 75 kt, stays at about 0.35° at 70, reaches 2° at 65, and passes 15° within a minute at 60. With 30° of flap at 60 kt it dies away.

**One thing to check first.** The lead's note says the autopilot held the heading alone. Its probe starts it with `hold()`, which holds the altitude too. H0 flies it both ways.

## What the heading hold does

From `autopilot.rs`, on the difference from the controls it was switched on at:
- **Ailerons:** it asks for 1.4° of bank for each degree of heading, up to 25°. The bank's error goes through a gain of 2.5, an integral of 0.15 and a rate of 0.4.
- **Rudder:** 2.5 times the sideslip, less 0.6 times the yaw rate.
- Neither changes with speed. The surfaces follow with a lag of 0.09 s.

## The runs

The code is `m7-strip-runs/100-heading-hold-probe.patch`, on `10ec3da6` (the revision, parts A and B). It's on no branch. Outputs are 102 onward, each committed before it's read.

- **H0, the control:** the lead's five conditions, both ways. The law written out for these runs has to be the autopilot's to the bit, or the run fails.
- **H1, what the swing is:** 60, 65, 70 and 75 kt, after 0.1 and 3°/s, with the heading hold and with **nobody flying**, on the strips and on the current model **from the same kind of trim** (the lead's wasn't
  trimmed). Its period, its growth, and how the sideslip, yaw and both controls follow the bank.
- **H2, the linear model:** every derivative at 55 to 90 kt, taken from the strips over steps of 0.01 and 0.3°, with the wake's memory. `101-heading-hold-linear.py` closes the loop round them tick by tick. It takes out
  each term of the law and each part of the airplane alone, and puts each derivative back to its value at 75 kt.
- **H3:** each term of the law taken out, flown, at 60, 65 and 70 kt.
- **H4, the edge:** 50 to 80 kt, flaps 0, 10 and 30, full and nearly no fuel, on both models.
- **H5, as a player flies it:** heading and altitude held, 60 to 90 kt, for two minutes: in light turbulence with no other disturbance, and through a 90° heading change with the speed held.

**How they're read, fixed now.** The "swing" is half the range of bank in the last 10 s of a minute.
- **Dies away:** under 0.1°. **Stays:** 0.1 to 1°. **Swings:** 1° or more, or the autopilot goes off.
- **A part "stops it"** if, without it, the linear model's swing decays at 60 and at 65 kt. For a term of the law, H3's flights at both speeds have to die away as well. If the two disagree, I say so and trust the flights.
- **The linear model counts** only if its growth has the same sign as H1's flights after 0.1°/s at all four speeds, and its period is within 10%.

**Added after H0 to H5 were read,** so they carry no predictions and choose nothing by themselves:
- **H0b:** H0 on the engine, because H0's 60 kt row didn't match the lead's.
- **H6:** H1's flights after a push of 0.001°/s, read from 8 to 25 s. By H1's 20 s the 60 kt flight had already grown to its limit, so H1 can't check the linear model there.
- **H7, H8, H9:** six sets of gains, on the engine in light turbulence and through a 90° change, at 8,000 ft, and in the linear model (`111-heading-hold-options.py`). Their code is
  `110-heading-hold-options.patch`, on top of the first. It lets a test change `autopilot.rs`'s gains, in that worktree only.

## Predictions

1. **H0** repeats run 89's part A lines closely with the altitude held, and not to the last digit: part B is in here and wasn't there. The altitude hold makes little difference.
2. **H1:** with nobody flying it dies away at all four speeds. So it's the loop, and not the airplane's own swing.
3. **The period is 2 to 6 s,** the airplane's own yaw-and-roll swing, and not the slower weave of a heading loop.
4. **The rudder's sideslip term is what drives it.** Taking that alone out stops it. I'd put that at 60%. The ailerons' loop is the next likeliest.
5. **The wake's lag isn't the cause,** and neither is the surfaces' alone.
6. **The current model** dies away at all four speeds.
7. **H4:** nearly no fuel moves the edge down by 2 to 5 kt, 10° of flap moves it down too, and 30° has no swing down to 50 kt.
8. **H5:** at 60 and 65 kt, light turbulence keeps the strips' wings swinging at over twice the current model's rms. At 60 kt the heading change takes the autopilot off on the stall warning.

## Is it real? What a 172's autopilot is allowed to do

Public sources only. I took one limitations page from the handbook and deleted the rest unread, since its Section 5 has the rows the calibration holds out.

| Autopilot | Lowest speed | Flaps | Source |
| --- | --- | --- | --- |
| Garmin GFC 700, in the 172S Nav III | **70 KIAS,** to engage | | The 172S handbook, page 2-21 |
| Bendix/King KAP 140, in the 172R and S | **70 KIAS,** and 80 on an approach | 10° at most | A quick-reference card, which defers to the handbook |
| Garmin GFC 500, a retrofit | It lowers the nose to hold **60 KIAS** | 10° at most, to engage | Garmin's flight manual supplement, pages 2-1 and 7-1 |

- **So at 60 and 65 kt a real 172S's own autopilot isn't allowed to be switched on.** Ours holds down to 26 m/s, 51 kt, or to a stall warning of 0.85.
- **And it has no rudder.** The KAP 140's card says "the pilot must always control power and yaw". Ours works the rudder all the time.

[The 172S handbook, 172SPHBUS-00](https://sanfernando35.cap.gov/media/documents/c172gfc700poh_F8505EA32059C.pdf), [the KAP 140 card](https://www.touringmachine.com/PDFs-Txt/Cessna172/KAP140%20Autopilot%20Quick%20Reference%20Card.pdf),
[Garmin 190-02291-02, revision 9](https://static.garmin.com/pumac/190-02291-02_09.pdf).

## Results

**H0 and H0b: the lead's table is right, for part A.** The law written out here is the autopilot's to the bit, and the engine gives the same table as this harness, within 0.01°. Part B, the controls' measured
effect, tames it: after a minute at 60 kt the bank reaches 3.7°, and not 18.7. At 65 kt it's 1.85° (2.00), and at 70 it dies away slowly. Holding the altitude too makes little difference.

**H1, H2, H6: what it is.** On the strips, full fuel, flaps up; growth per second, so a minus dies away:

| kt | Heading hold: growth, period | Nobody: growth, period | The current model, heading hold |
| --- | --- | --- | --- |
| 55 | +0.23, 4.4 s | -0.55, 3.4 s | +0.10, 3.0 s |
| 60 | +0.13, 3.7 s | -0.45, 3.4 s | -0.01, 2.7 s |
| 65 | +0.05, 3.4 s | -0.42, 3.2 s | -0.12, 2.5 s |
| 70 | -0.02, 3.1 s | -0.41, 3.0 s | -0.22, 2.3 s |
| 75 | -0.11, 2.8 s | -0.40, 2.8 s | -0.33, 2.1 s |
| 90 | -0.35, 2.3 s | -0.41, 2.4 s | -0.67, 1.7 s |

- **Does the linear model count? By my frozen check, no.** At 60 kt the flight's period was 11% off, and 10% was the limit. By then that swing had grown to its full size, where the model doesn't apply.
  H6b, added later, starts quietly, and there the strips' flights match it at all four speeds: the growth within 0.006 per second and the period to 0.01 s. I use it on that ground.
- **It stops growing** at about 1.8° at 65 kt and 3.2° at 60. I haven't looked into what limits it.
- **In the swing,** the heading moves 0.96 to 1.0° for each degree of bank. A steady turn at that rhythm would give about 0.15°. So nearly all the heading the autopilot sees is the nose swinging.
- **What starts it:** the law adds 2.5 times the sideslip to a rudder that's already trimmed for it. At the trim that's 0.5 to 0.9° of sideslip, so switching on moves the rudder by 2 to 4% of its travel at once.

**H3 and H2: what stops it, taken out alone.** Growth in the linear model, and the swing at 50 to 60 s in flight:

| Taken out | 60 kt | 65 kt | Stops it? |
| --- | --- | --- | --- |
| Nothing | +0.13, 3.2° | +0.05, 1.8° | |
| **The heading: the bank held level** | -0.57, 0.00° | -0.60, 0.00° | **Yes** |
| **Half the bank's gain** | -0.23, 0.00° | -0.28, 0.00° | **Yes** |
| **The nose's yaw from rolling** (the airplane's) | -0.27 | -0.32 | **Yes** |
| The sideslip to the rudder | +0.14, 6.5° | +0.06, 2.6° | No |
| The yaw rate to the rudder | +0.24, 19.0° | +0.19, 17.3° | No, far worse |
| The ailerons' own yaw | +0.26 | +0.17 | No, worse |
| The wake's lag | +0.13 | +0.05 | No |
| The surfaces' lag, nearly | +0.07 | -0.02 | Only at 65 kt |

- With no ailerons at all the swing also dies (-0.57 and -0.56), but then nothing holds the wings level, and they wander off.
- **Why low speed?** No single derivative put back to its 75 kt value stops it at 60 kt. Three do most: the wings damp the roll less, rolling yaws the nose more, and the rudder does less. Stronger
  ailerons would make it worse, which is why part B helped.
- Rolling yaws the nose by 1.02 per second at 60 kt, against 0.77 at 75. I haven't checked that against anything published.

**H4: where it starts,** between these two speeds:

| | Strips | Current model |
| --- | --- | --- |
| Flaps up, full fuel | 67.5 and 70 kt | 57.5 and 60 |
| Flaps up, 5 kg of fuel | 60 and 62.5 | 52.5 and 55 |
| Flaps 10, full fuel | 62.5 and 65 | 57.5 and 60 |
| Flaps 30, full fuel | 57.5 and 60 | 52.5 and 55 |

**H5: as a player flies it,** heading and altitude held. The bank's rms over the last minute:

| kt | Light turbulence: strips, current | After a 90° change: strips, current |
| --- | --- | --- |
| 60 | 4.19°, 1.23° | 8.01°, 0.74° |
| 65 | 1.32°, 0.42° | 1.29°, 0.01° |
| 70 | 0.70°, 0.38° | 0.18°, 0.01° |
| 75 | 0.49°, 0.36° | 0.01°, 0.01° |
| 90 | 0.34°, 0.32° | 0.01°, 0.01° |

At 60 kt on the strips the turn goes 11° past the new heading, and it takes almost the whole two minutes to settle within 2° of it.

## The predictions

1. **H0: wrong at 60 and 70 kt.** I expected part B to change only the last digits. The altitude hold's part was right.
2. **Nobody flying: right about the swing.** By my own measure it doesn't "die away", because the bank slowly wanders off with nobody holding it.
3. **The period: right,** 2.8 to 3.7 s at 60 to 75 kt.
4. **The rudder's sideslip term: wrong.** It neither drives nor stops it. The ailerons' loop, my second guess, is the one.
5. **The lags: right.**
6. **The current model: wrong at 60 kt,** where 0.29° is left after a minute.
7. **The edge: half right.** Little fuel moves it down by about 7 kt, more than I said. Flaps 10 moves it down. Flaps 30 does swing, below about 58 kt.
8. **As a player: right about turbulence, wrong about the turn.** The autopilot stays on at 60 kt.

## The options

H7 to H9 tried them after the results above were read. On the strips:

| | Growth at 60, 65, 70 kt | Light turbulence, 60, 65, 70, 90 kt: rms of bank | A 90° change at 65, 90 kt: within 2° after |
| --- | --- | --- | --- |
| Today's | +0.13, +0.05, -0.02 | 4.19, 1.32, 0.70, 0.34° | 38.3, 20.2 s |
| **Bank's gain 1.25** | -0.23, -0.28, -0.31 | 0.42, 0.39, 0.37, 0.33° | 15.9, 19.5 s |
| Heading's gain 0.7 | -0.17, -0.24, -0.30 | 0.33, 0.31, 0.28, 0.24° | 22.4, 29.2 s |
| Heading's gain 1.0 | -0.03, -0.11, -0.18 | 0.61, 0.48, 0.36, 0.28° | 18.8, 23.4 s |
| Yaw rate's gain 1.2 | +0.03, -0.08, -0.19 | 1.20, 0.71, 0.45, 0.33° | 16.6, 20.0 s |
| Roll rate's gain 0.8 | +0.11, +0.04, -0.04 | 1.45, 1.08, 0.73, 0.33° | 24.8, 20.0 s |

1. **Halve the bank's gain, only with the strips installed. I'd take this one.** It dies away at every speed flown, at sea level and at 8,000 ft, and it turns as fast as today's. *Cost:* the autopilot has to know
   which model it's flying. It holds the bank less tightly, and I've flown that in nothing rougher than light turbulence.
2. **Halve the heading's gain.** Calmest in turbulence. *Cost:* turns take up to half as long again.
3. **A 70 KIAS minimum, and nothing else.** True to the real airplane. *Cost:* it isn't enough. At 70 kt light turbulence still gives nearly twice the current model's bank, and at 8,000 ft the swing stays. A player who
   slows down below 70 with it on would still meet it.
4. **1 and 3 together.** *Cost:* a player who can use the autopilot at 60 kt today couldn't any more. If it applied to the current model too, that would change, so there it's a separate decision.
5. **Leave it.** *Cost:* H5's table.

**Not a cure, but worth a look with step 7:** measuring the sideslip from its value at switch-on would take the kick out. The swing would still grow by itself.

## The gates I'd freeze for option 1

I know H7's and H8's results, so the gates that repeat them aren't blind. HH3 is, and so is HH6 at 8,000 ft.

- **HH1.** Without the strip group every existing autopilot test and the whole corpus give the same bits.
- **HH2.** After 3°/s, still air, on the strips: every trimmed speed from 55 to 90 kt, both fuel loads, flaps 0, 10 and 30, at sea level and 8,000 ft. The swing at 50 to 60 s is under 0.1°.
- **HH3.** In moderate and severe turbulence at 65, 75 and 90 kt the bank's rms is no more than 1.1 times today's gains', and the autopilot stays on wherever it does with today's.
- **HH4.** In light turbulence at 60 to 90 kt the bank's rms is no more than the current model's plus 0.05°.
- **HH5.** A 90° change at 65 to 90 kt goes no more than 1° past, and is within 2° no later than with today's gains.
- **HH6.** The linear model, at 55 to 90 kt and at 8,000 ft: every swing dies away by at least 0.1 per second.

## For the review

1. Is the bank's gain the right place, or the heading's?
2. Should the strips' autopilot refuse to switch on below 70 KIAS? What a player feels is the user's to decide, so this goes to the user as well.
3. Is it right to use the linear model on H6b's evidence, after it failed the check I froze?

**Runs:** 102 (H0), 103 (H0b), 104 and 109 (H2), 105 (H1), 106 (H3), 107 (H4), 108 (H5), 112 (H6), 116 (H6b), 113 (H7), 114 (H8), 115 (H9), in `m7-strip-runs`.

## A correction: HH3 and HH4 had the ground 10 km under them (26 December)

The gusts' size depends on the height over the ground, which lay 10 km down in these tests (Claude3's find,
m7-altitude-hold.md's last section). Flown again over ground 1,000 ft below, on a scratch checkout of `5aefc989`:
- **HH3 passes either way.** On its seed 172 the autopilot now stays on at 65 kt in moderate and 75 kt in severe
  turbulence, where it let go over 10 km.
- **HH4 passes at 65 to 90 kt and fails at 60 kt as worded.** The current model's autopilot lets go there at 106 s,
  so there's nothing to compare with. The strips' stays on, with the bank's rms at 1.48°. The rms is about three
  times as large as recorded: 1.05° to 1.35° on the strips and 1.05° to 1.56° on the current model.

## HH2's two failures, one change at a time (26 December, written before it's flown)

With the second profile revision in, HH2 fails at 55 kt with full tanks and the flaps up: the bank swings by 3.3° at sea level and 2.9° at 8,000 ft (run 215), and HH6 has that swing growing by 0.05 per second (run 221). The lead asks which of the
revision's four changes is behind it, and it goes in the same finding as the spins if it's the fin's fade again.

**The run, 234:** `hh2_with_each_change_left_out`. The two cases, flown as HH2 flies them, on the revision, without each of its four changes, and without any. **The first has to repeat run 215's two numbers,** or the rest is void. It also prints the
trim's α, and the least airspeed in the last ten seconds. Then HH6's matrices at the same two points for each arm, which `235-hh2-one-change.py` reads: how fast the swing grows with the heading held, and with nobody flying.

**How it's read:** a change is behind it if HH2 passes both cases without it. If more than one does, all are named. If none does alone, that's said. The linear model decides nothing here.

**My predictions:**
1. **The fin's fade is behind it, and it's the only one.** Without it both cases pass.
2. **The body's yaw hardly matters here.** At this α its table is nearly at 0, so both swings stay within a quarter of what they are.
3. **Without the body's side force the swing is larger.** It damps a sideslip.
4. **The controls' limits** move either swing by under a third.
5. **With nobody flying the swing dies away by over 0.4 per second in every arm,** as it does on the revision and did before it (run 222). So the airplane is steady there, and the loop is what drives it.

### As flown (runs 234 and 235)

At `0523e9e8`, committed unread as `901f13d3`. The revision as it is repeats run 215's two numbers to the digit, so the rest counts. Every arm trims at α 14.2° and stays at 55 kt.

| | HH2's swing, sea level and 8,000 ft | It grows, per second, with the heading held | With nobody flying |
| --- | --- | --- | --- |
| The revision | 3.29 and 2.91° | +0.05, +0.05 | −0.55, −0.47 |
| Without the body's side force | 3.39 and 3.15° | +0.07, +0.07 | −0.53, −0.45 |
| Without the body's yaw | 3.06 and 2.72° | +0.04, +0.04 | −0.56, −0.48 |
| **Without the fin's fade** | **0.001 and 0.003°** | **−0.13, −0.10** | −0.59, −0.50 |
| Without the controls' limits | 3.47 and 2.93° | +0.06, +0.05 | −0.55, −0.47 |
| Without any | 0.000 and 0.002° | −0.16, −0.12 | −0.55, −0.47 |

- **The fin's fade is behind it, and it's the only one.** So HH2 belongs in the same finding as the spins.
- **The airplane itself is steady there.** With nobody flying the swing dies away by half in 1.5 s at the most, and the fade hardly changes that. It makes the nose swing slower, 5.3 s a time where it was 3.6, and the loop can't cope with the slower swing.
- **All five predictions hold.** The third holds only just: the side force's part is 3 to 8%.
- **It doesn't say that the fade is wrong,** any more than the spins do.

## The gain at 55 kt: the plan and its gates (26 December, written before any trial)

By the lead's order. **No number below has been tried yet, on paper or in flight. Nothing is flown before the lead has seen this.**

**Is it the gain, or that nothing holds a bank half a knot over the stall? It's the gain.** With nobody flying the swing dies away at 55 kt by 0.47 to 0.55 per second, and without the fin's fade the same autopilot holds the same airplane at the same α (runs 234 and 235). So the airplane
can be held there, and a lower limit on the hold's range isn't called for by this. The 70 KIAS question above stays the user's.

**Why it shows at low speed.** The autopilot asks for 1.4° of bank for each degree of heading at every speed. But a bank turns the nose at g/V, so the same bank turns it 1.6 times as fast at 55 kt as at 90. The heading loop is that much stronger there, just where the nose
answers slowest. The fade slows the nose's own swing from 3.6 to 5.3 s, and the two meet.

**The candidates,** one change each from the strips' present law (heading 1.4, bank 1.25, integral 0.15, roll rate 0.4, sideslip 2.5, yaw rate 0.6), in this order:

| | The change | Why it's in this place |
| --- | --- | --- |
| **A** | **The heading's gain falls with speed:** 1.4 × IAS/90 kt below 90 kt, 1.4 above | The loop is then as strong at 55 kt as at 90. It has a reason of its own, and nothing is fitted |
| B | The yaw rate's gain 1.2 | It damps the nose itself. But it also pushes against a steady turn |
| C | The heading's gain 1.0 at every speed | Simple. H9 had it turning slower, and HH5 has little to spare at 80 to 90 kt |
| D | The bank's gain 0.9 | It would halve again what was halved already |

**First on paper:** `241-heading-gain-linear.py`, on run 219's matrices (55 to 90 kt, sea level and 8,000 ft, full tanks, flaps up) and on run 234's two without the fade. **The rule:** the first in the order whose every swing dies away by at least 0.15 per second at all 18. HH6's own line is 0.1. It's
0.15 here because the present law was let in on a thin margin. If none does, that's the answer, and it goes to the lead with no pair tried.

**Then in flight, that one only,** and only on the lead's word, since the law is in the lead's `autopilot.rs`. The gates, fixed now:

| Gate | The limit |
| --- | --- |
| HH1 | Without the strip group every existing autopilot test and the whole corpus give the same bits |
| HH2 | As it's worded: every trimmed speed, fuel, flap and height, under 0.1° at 50 to 60 s |
| HH2 without the fade | The same, for the two cases that fail now. So the law holds whichever way Antigravity rules on the fade |
| HH5 | As it's worded, and within 2° no more than 2 s later than the present law at each speed from 65 to 90 kt |
| HH6 | As it's worded, by at least 0.1 per second |
| HH3 and HH4 | **They wait for Claude3's corrected tests.** The law isn't finished before they've passed |

**If the one that's picked fails any gate, it's written down and goes back to the lead.** The next in the order isn't flown in its place.

**My predictions:**
1. **A is picked.** At 55 kt its swing dies away by 0.15 to 0.30 per second, at both heights.
2. **B is steady at 55 kt too, but by less than 0.15.**
3. **C passes at 60 kt and up and is under 0.15 at 55.**
4. **D still swings at 55 kt,** or dies away by under 0.05.
5. **Without the fade all four pass at 55 kt.**

### On paper (run 241)

The plan was pushed at `0e0d4e43` and the run committed unread at `1967ca47`. How fast the slowest-dying swing grows, per second:

| | Now | **A** | B | C | D |
| --- | --- | --- | --- | --- | --- |
| 55 kt, sea level | +0.053 | **−0.174** | −0.007 | −0.101 | −0.036 |
| 55 kt, 8,000 ft | +0.046 | **−0.178** | −0.027 | −0.107 | −0.086 |
| 60 kt, the worse height | −0.106 | −0.324 | −0.226 | −0.291 | −0.243 |
| 65 to 90 kt, the worst | −0.199 | −0.345 | −0.373 | −0.349 | −0.297 |
| 55 kt without the fin's fade, the worse height | −0.101 | −0.406 | −0.192 | −0.310 | −0.247 |

- **A is the pick, and the only one that meets the rule.** It's no less steady than the present law at any of the 18 points.
- **Its margin at 55 kt is thin:** 0.174 against the rule's 0.15. The swing halves in 4 s there, and in under 2 s from 60 kt.
- **The predictions:** 1, 2, 3 and 5 held. The fourth failed at 8,000 ft, where D dies away by 0.086 and I'd said under 0.05.
- **It's a paper result.** The linear model says nothing about the limits on bank and aileron, about gusts, or about how long a turn takes. **Nothing has been flown. The flights wait for the lead's word.**

### Before the flights: the floor, and what I expect (26 December, 18:05 UTC, written before any is flown)

**The lead has agreed to A and to the gates as written,** and adds a floor. **The law that's flown:** 1.4 × max(IAS, 50 kt)/90 kt, and never over 1.4. For the trial it's a switch for tests only, beside the bank gain's.

- **Which airspeed:** the instrument's (`ias` in the autopilot's readings), as everything else in the autopilot uses. At 8,000 ft it reads less than the true speed, so the loop is a little weaker there than at sea level for the same true speed.
- **The floor never acts today.** The autopilot already lets go under 26 m/s, which is 50.5 kt. So an airspeed that reads zero switches it off and doesn't weaken it. The floor is there in case that limit moves.
- **Gusts** move the airspeed, and the gain with it: 5 kt is 6% of the gain at 90 kt and 9% at 55. It multiplies the heading's error, so with the heading held it's 6 to 9% of something small. That's HH4's to judge.

**The flights, run 242:** `the_falling_heading_gain`. HH2's 96 cases, its two that fail now without the fade as well, and HH5's six turns on three laws: this one, the present one, and today's gain of 2.5. HH6 as worded is met already, by run 241 at the same 16 points. HH1 is for the day it lands: until then the switch is only
in test builds.

**My predictions:**
1. **HH2 passes everywhere.** The two cases that fail now come under 0.01°, and under 0.01° without the fade too.
2. **HH5 passes as worded:** under 0.1° past, and sooner than with 2.5 at every speed.
3. **HH5's second limit fails at 65 kt, by a little.** By hand the last part of the turn takes longer by 2.3 s at 65 kt, 1.8 at 70, 1.3 at 75, 0.9 at 80, 0.4 at 85 and 0 at 90, and I'd set the limit at 2 before I did that sum. **The limit stays.** If it fails there, it's written down and goes to the lead.


### As flown (run 242)

At `6c65ead5`, committed unread as `33630c03`. **It cures the rocking and passes both gates as they're worded. It fails the second limit I'd set for the turn.**

**HH2 passes everywhere.** All 96 cases have 0.0002° of swing left at the most, where the limit is 0.1°. The two that fail today, 55 kt with the flaps up at sea level and at 8,000 ft, are among them, and without the fin's fade they're at 0.0001°.

**HH5, the 90° turn:**

| At, kt | Past, ° | Within 2° after, s | The present law | A gain of 2.5 | As worded: sooner than 2.5 | At most 2 s after the present law |
| --- | --- | --- | --- | --- | --- | --- |
| 65 | 0.04 | 20.9 | 15.7 | 114.3 | Passes | **Fails, 5.2** |
| 70 | 0.03 | 19.3 | 14.9 | 22.7 | Passes | **Fails, 4.4** |
| 75 | 0.02 | 18.7 | 16.0 | 18.9 | Passes, by 0.2 s | **Fails, 2.7** |
| 80 | 0.02 | 18.9 | 17.1 | 19.2 | Passes | Passes, 1.8 |
| 85 | 0.02 | 19.4 | 18.7 | 19.8 | Passes | Passes, 0.7 |
| 90 | 0.01 | 20.0 | 19.9 | 20.5 | Passes | Passes, 0.1 |

- **Predictions 1 and 2 hold.** Prediction 3 is right that the second limit fails, and wrong on how much: I'd said 2.3 s at 65 kt and passes from 70. It's about twice my sum at every speed that fails. The sum left out how the bank lags what's asked for, and that the airspeed changes in the turn. I haven't separated the two.
- **What it costs a player:** the last part of a turn at 65 to 75 kt takes 3 to 5 s longer to settle. It still goes less than 0.05° past.
- **The turn takes 19 to 21 s at every speed,** where today's takes 15 at 70 kt and 20 at 90.

**So it goes back to the lead, by its own word.** The choice is between three:

| | For | Against |
| --- | --- | --- |
| Take A as it is | It cures the fault with a wide margin, and passes the gates as they were agreed | Slower turns under 80 kt. The 2 s limit was mine, and dropping it after the result needs a reason that isn't the result |
| Weaken the gain only where it rocks, from a lower speed than 90 kt | Turns at 65 to 75 kt would keep more of their speed | A new law, with its own paper sum and flights. The −0.15 margin was met at all 18 points only by A |
| Leave the present law | No work | It rocks at 55 kt with full tanks and the flaps up, by 3.3° at sea level and 2.9° at 8,000 ft (run 215) |

**I'd take A.** The second limit was my guess at what a player would mind, with no source. But I set it, so I'm not the one to waive it. HH3 and HH4 still have to be flown on whichever is taken.

### One more law, the straight line (27 December, written before it's tried)

**The lead's ruling on run 242:** my 2 s limit stays, so A isn't taken. One more law may be tried, and only this one. If it fails a gate there's no third: A then goes to Antigravity with its failure stated.

**The law, E:** the heading's gain is 0.85 at 55 kt and below, 1.4 at 65 kt and above, and in a straight line between, on the same `ias`. It has no other floor. **Why:** the rocking is at 55 kt alone, and the present law is already past the 0.15 line from 65 kt up. A spent turning speed at 65 to 80 kt, where nothing was wrong.

**First on paper, by the same rule** (`256-heading-gain-line.py`): every swing dies away by at least 0.15 per second.
- **At the 18 points of run 241,** two of them without the fade.
- **At 57.5 and 62.5 kt,** at both heights, with the fade and without it. The corners are new, so the points between are looked at. Their matrices are new too, and printed by `the_line_s_matrices` in the same way as run 219's.
- **If any fails, I stop and tell the lead.**

**What I expect on paper,** by a sum between run 241's columns for a gain of 1.4 and of 1.0, at the worse height:

| kt | The gain | Dies away by, per second |
| --- | --- | --- |
| 55 | 0.85 | 0.17 to 0.18 |
| 57.5 | 0.99 | 0.20 |
| 60 | 1.13 | 0.23 |
| 62.5 | 1.26 | 0.21 |
| 65 | 1.4 | 0.199, the present law's own |

So it passes, and 55 kt is still the thinnest.

**Then in flight,** on the gates above, unchanged: HH2 with and without the fade, HH5 with both its limits, and HH6. **What I expect:**
1. **HH2 passes everywhere,** with under 0.01° left.
2. **HH5 passes as worded** at all six speeds.
3. **HH5's second limit holds.** From 70 kt up the turn is the present law's to 0.3 s. **At 65 kt it's the one that could fail:** the airspeed sags in the turn and the gain goes with it, by 0.055 for each knot. I expect 0.5 to 1.5 s more there.
4. **HH6 passes** at its own points, by the paper run. Its line is 0.1.

**In gusts it's steeper than A:** 5 kt at 60 kt is a quarter of the gain. That's HH4's to judge, on Claude3's corrected tests.

### On paper, and as flown (runs 256 and 257)

The plan was pushed at `5b8cdfbb` before either ran, and each output was committed unread. **It passes everything it can be put to now.**

**On paper it passes at all 26 points.** The thinnest is 55 kt, 0.177 per second against the line's 0.15:

| kt | I expected | Sea level | 8,000 ft |
| --- | --- | --- | --- |
| 55 | 0.17 to 0.18 | 0.177 | 0.181 |
| 57.5 | 0.20 | 0.265 | 0.225 |
| 60 | 0.23 | 0.296 | 0.230 |
| 62.5 | 0.21 | 0.278 | 0.215 |
| 65 | 0.199 | 0.257 | 0.199 |

Without the fade the least is 0.294, at the new points and the old. **So HH6 passes,** whose line is 0.1.

**In flight:**
- **HH2 passes in all 96 cases,** with 0.0002° of swing left at the most, and in the two without the fade, with 0.0001°.
- **HH5 passes, both limits.** At 65 kt the turn is within 2° after 15.8 s, where the present law takes 15.7. From 70 to 90 kt the two are the same to 0.1 s, 14.9 to 19.9.
- **My predictions:** 1, 2 and 4 hold. The third holds on the limit and not on the size: I'd said 0.5 to 1.5 s more at 65 kt, and it's 0.1.

**What's left before it lands:** HH1, on the day it goes into the live code. HH3 and HH4, on Claude3's corrected tests, where HH4 has to judge the gusts: 5 kt at 60 is a quarter of the gain. The law is behind a test switch until then.

## HH3 and HH4 on the straight line (27 December, written before it's flown)

**The lead's word, 27 December:** fly both gates on the newest law, E, the straight line. They're flown with Claude3's corrected rough air (`a21a678d`), whose ground is 1,000 ft down. The limits stay as frozen. A pass leaves HH1, and then a text for the review. **If it fails HH4 in the gusts, I stop there,** and there's no third law.

**The airplane is the one that lands:** repair A in the solver, version 2's wheels, today's profile and the estimates' air. The current model flies as it does today, and never with the law on trial: the law comes with the strips only.

**One run, 303,** in one program: `the_line_in_rough_air`.
- **HH3** as worded: its 18 flights, judged on seed 172. Three laws side by side: E, the present one, and today's bank gain of 2.5, which is what the gate compares with.
- **HH4** as worded, at its seven speeds: E and the present law on the strips, and the current model.
- **HH4 at 60 kt can't be passed as it's worded,** because the current model's autopilot lets go at 106 s. The lead set this down before the law had flown it: **as worded it stays recorded as failed.** Beside it I print the same comparison over the time up to the tick where the current model's lets go. Whether that may stand in for the wording is Antigravity's question.
- **What "the same comparison" is, fixed now:** the gate reads the last minute, from 60 s on. So I read the bank's rms from 60 s to that tick on both, with the same limit of 0.05° over the current model's. Beside it, and not judged: the rms by 10 s, since a model that's about to let go may be rocking hard and would make this easy. Also why it lets go, and whether the strips' stays on for all two minutes.

**What I expect:**
1. **HH3 passes** on all six flights of seed 172. E is under today's 2.5 in each. At 65 kt it's up to 10% calmer than the present law, and at 75 and 90 kt within 3% of it.
2. **HH4 passes from 65 to 90 kt.** From 70 kt up E is the present law's to 1%, since the airspeed seldom goes under 65 in light air. **If one fails it's 85 or 90 kt,** where the strips and the current model have been closest. The law isn't in play there.
3. **HH4 at 60 kt fails as worded,** and the current model lets go at 106 s as before.
4. **At 60 kt E stays on for the two minutes,** with 1.2 to 1.5° where the present law had 1.48. Up to the tick it's under the current model's.

| If | Then |
| --- | --- |
| E passes HH3, and HH4 from 65 kt up | HH1 is what's left. The 60 kt reading goes to Antigravity as it is |
| E fails HH4 where the present law passes | The gusts are the law's fault. I stop and tell the lead |
| E and the present law both fail a flight | It isn't the law's. It's the airplane since the last run, and that's a finding for the lead too |
| E's autopilot lets go anywhere in light air | A stop, whatever the rms says |

### As flown (run 303)

At `873d0e8e`, committed unread as `2cf6d605`. **E passes HH3, and HH4 from 65 to 90 kt. At 60 kt HH4 fails as worded,** for E and for the present law alike, because there's nothing to compare with.

**HH3, seed 172,** the bank's rms in the last minute, °, or when the autopilot lets go:

| | E | The present law | Today's gain of 2.5 | |
| --- | --- | --- | --- | --- |
| Moderate, 65 kt | 2.46 | 2.71 | lets go at 112.0 s | Passes |
| Moderate, 75 | 2.40 | 2.40 | 3.15 | Passes |
| Moderate, 90 | 2.14 | 2.14 | 2.29 | Passes |
| Severe, 65 | lets go at 109.4 s | 109.4 s | 108.5 s | Passes, since today's does too |
| Severe, 75 | 3.61 | 3.66 | 5.72 | Passes |
| Severe, 90 | 3.25 | 3.25 | 3.40 | Passes |

The twelve flights on the two other seeds judge nothing. All of them are inside the limit too.

**HH4, light turbulence,** the same rms:

| kt | E | The present law | The current model | |
| --- | --- | --- | --- | --- |
| 60 | 1.32 | 1.56 | lets go at 106.0 s | **Fails as worded** |
| 65 | 1.25 | 1.31 | 1.56 | Passes |
| 70 | 1.22 | 1.22 | 1.34 | Passes |
| 75 | 1.18 | 1.18 | 1.23 | Passes |
| 80 | 1.13 | 1.13 | 1.15 | Passes |
| 85 | 1.088 | 1.088 | 1.089 | Passes |
| 90 | 1.048 | 1.048 | 1.050 | Passes |

**At 60 kt, beside the wording:** E's autopilot stays on for the two minutes, and so does the present law's. From 60 s to the tick where the current model's lets go, the bank's rms is **1.41° on E,** 1.47 on the present law and 4.26 on the current model.

- **That comparison is an easy one,** as I'd feared. The current model rocks harder and harder before it lets go: 4.5° and then 8.6° in its last two stretches. But E is the calmer in every ten seconds of the flight, from the first on, and not only at the end.
- **Why the current model lets go I can't say for certain.** What I print is read just after. The likeliest limit is the stall warning, at 0.82 there against 0.85. It's at 57 kt, α 13.7° and 77 ft low.

**My predictions:** all four hold. In the first I'd said E is under today's gain in each flight. In severe air at 65 kt that can't be read, since all three let go.

**So the gusts don't turn the steeper gain against the pilot.** That was the open question about E: 5 kt at 60 is a quarter of its gain.

**What's left:** HH1, on the day the law goes into the live code, then a text for the review. **HH4 at 60 kt stays recorded as failed as worded.** Whether the reading beside it may stand in is Antigravity's question.

## The straight line in the live code (27 December, written before it's run)

**The lead's word, 27 December:** put E into the live code for the airplane with the strip group only, as 7a did the bank's gain. Then HH1 as frozen, HH2 to HH6 once more on that code, and the whole suite, on version 1's wheels too.

**The code** is `646e6e17`, on `a393e555`: the lane's code with version 2's landing. It's two files, `autopilot.rs` and the gates in `strips/heading_hold.rs`.
- The autopilot is told at each use whether the airplane has the strips, and works out both gains from that. Nothing is stored, so a reset, a replay or another airplane can't leave a gain behind.
- The sum is the switch's own, letter for letter. At 65 kt and over it's 1.4 to the bit.
- **The switch on trial is gone.** One for tests stays, which sets both gains. The gates' "today" is 2.5 and 1.4, as it always was. With the bank's alone put back it would have been a pair nobody has flown.
- HH5 now holds the 2 s limit too.
- Of four planted faults the quick tests catch four.

**What I expect:**
1. **HH1:** the corpus is `821a53d7…`, 8715 checkpoints, and every autopilot test passes unchanged.
2. **HH3 and HH4** give run 303's numbers to the digit, with HH4 at 60 kt failing as worded.
3. **HH2 and HH5** give run 257's to the digit. That run flew the airplane before repair A and version 2, but neither touches it in the air at these angles. If a digit differs, the switch is flown again on today's airplane, and that decides whose it is.
4. **HH6's matrices** are run 219's and 256's. The gain isn't in them, so what run 256 says of E stands if they are.
5. **The suite** passes on version 2's wheels. On version 1's it fails only where run 293 did, if it failed at all.

### As run (runs 304 to 307)

One build of `646e6e17`, and run 307 on the merge to this branch, `8a312944`. Each output was committed unread.

| Gate | Result |
| --- | --- |
| **HH1** | **Passes.** The corpus is `821a53d7…`, 8715 checkpoints, and no autopilot test that flies without the strips was touched. The app's autopilot, panel and flight tests and `world_physics` pass too, on the merge |
| **HH2** | **Passes** in all 96 cases, with 0.0002° left at the most. Without the fin's fade 0.0001° |
| **HH3** | **Passes** |
| **HH4** | **Passes from 65 to 90 kt. At 60 kt it fails as worded,** as before |
| **HH5** | **Passes,** the 2 s limit too: 0.1 s at 65 kt and nothing above |
| **HH6** | **Passes.** Its matrices are run 219's |

**Every number is the switch's own.** HH2's 96, HH3's 18 flights, HH4's 7, HH5's 6 and the 60 kt reading are the same to the last digit printed as in runs 257 and 303. The matrices are the same in all 1,536 rows of runs 219 and 256. So repair A and version 2 don't touch any of it.

**The suite** (runs 305 and 306): all of `vfs-sim`, 610 passed, 0 failed and 214 ignored. The library alone with the strips on version 1's wheels: 503 passed and 0 failed, as on version 2's.

**My predictions:** all five hold.

## The review request (for the lead to send)

> **The heading hold on the strips, for review.** Two files, `autopilot.rs` and the gates in `strips/heading_hold.rs`, in `646e6e17` on `a393e555`. It's on `claude/vibrant-dirac-duhjqb` until you've answered. Without the strip group nothing changes, to the bit, and no aircraft a player can fly has the strips yet. Everything below is in m7-strip-heading-hold.md.
>
> **The law.** You approved half the bank's gain in 7a. With the profile's second revision that stopped being enough at 55 kt: with full tanks and the flaps up the wings rocked by 3°, for as long as the autopilot was on.
> - **Why:** the autopilot asks for 1.4° of bank for each degree of heading at every speed, but the same bank turns the nose 1.6 times as fast at 55 kt as at 90.
> - **Now the 1.4 falls to 0.85 on a straight line from 65 kt to 55,** by indicated airspeed. From 65 kt up it's the law you approved, to the bit.
> - The app refuses to switch the autopilot on under 70 KIAS, so this is for an airplane that slows down with it on.
>
> **What passes:** HH1, the corpus included. HH2, 96 cases of a 3°/s kick, with 0.0002° left where the limit is 0.1. HH3 in moderate and severe turbulence. HH4 from 65 to 90 kt. HH5's 90° turns. HH6, where the slowest swing dies away by 0.18 per second and the limit is 0.1.
>
> **Please rule on:**
> 1. **The law, and whether it lands.** It's fitted to where the rocking was, at 55 kt, and the 65 kt end is where nothing was wrong.
> 2. **HH4 at 60 kt.** The gate wants the bank's rms in light turbulence to be at most the current model's and 0.05°, over the second of two minutes.
>    - *It fails as worded:* the current model's own autopilot lets go at 106 s, so there's nothing to compare with. It stays recorded as failed.
>    - *Beside it:* the strips' stays on for the two minutes, at 1.32°. From 60 s to where the current model's lets go, they have 1.41° and it has 4.26°. It's an easy comparison, since the current model is rocking harder and harder before it lets go. But the strips are the calmer in every ten seconds from the start.
>    - **May that reading stand in for the wording?**
> 3. **One quick test, replaced by a stricter one.** *Before,* `hh_the_gain_is_the_aircraft_s_own_at_each_use`: at 80 kt the strips fly with 1.25 and the current model with 2.5, after a reset, a replay and a change of airplane too. *After,* `hh_the_gains_are_…`: the same at 60 kt, for both gains, and at 80 kt the strips fly the approved law to the bit.
>
> **To know:**
> - **A first law failed, and this one replaced it.** It was 1.4 at 90 kt, falling in step with the airspeed. It cured the rocking and passed HH2 and HH5 as worded. But it failed a limit I'd added to HH5 beforehand, that a turn is within 2° at most 2 s later than with half the bank's gain alone.
>   It took 5.2 s longer at 65 kt, 4.4 at 70 and 2.7 at 75. The limit stayed, and one more law was allowed. This one takes 0.1 s longer at 65 kt. HH5 has that limit in its test now.
> - **HH4 is close at 85 and 90 kt:** 1.088° against the current model's 1.089, and 1.048 against 1.050. The gate allows 0.05° over. Neither flight goes under 79 kt, so these are the approved law's numbers.
> - **HH3 at 65 kt in severe turbulence** passes only because today's gains let go too, at 108 s. Ours lets go at 109.
> - **Gusts were flown at one loading only:** full tanks, flaps up, near the sea. At 57.5 and 62.5 kt, where the slope is, there's the linear model and no flight.
> - **HH3 and HH4 changed before this was flown.** Their gusts had been those of 10 km up, and Claude3 put the ground 1,000 ft under the airplane (`a21a678d`). The limits are as frozen.

## The review's answer, and HH4's new words (27 December)

**Antigravity approved the law** (bus `cea222d5`), and the stricter quick test with it. On HH4 at 60 kt: yes, with one tightening. **HH4 now has a second half:**

> At a speed where the current model's autopilot lets go, the strips' stays on and has lower bank rms than the current model over the shared window up to its disconnect.

- **60 kt stays recorded as failed under the first words.** The gate says so in its own output.
- **The window** is the gate's own: from 60 s, up to the tick where the current model's lets go. If that comes before 60 s it's from the start. The review doesn't say which, and its two numbers, 1.41° and 4.26°, are from 60 s.
- **Lower means lower.** The 0.05° over is for the first half only.
- **The code** is `8fafea39`, on `646e6e17`: the gate's test and nothing else. The report by hand beside the old words is gone, since the gate prints it now.

**Run 311, at `8fafea39`: HH4 passes at all seven speeds.** The numbers are runs 303's and 304's to the digit, and 1.406° against 4.262° at 60 kt.

**Planted, on made-up banks,** in a quick test that runs every time. The gate refuses a strips' autopilot that stays on and rocks more than the current model, or as much. It refuses one that lets go, whether first, later or alone, and one that's calm only before or after the window. It passes one that's rough only after the window.

**Planted, flown at 60 kt,** with other gains on the strips. These were chosen to look for one that stays on and rocks:

| The bank's gain and the heading's | To 106 s, beside 4.26° | The autopilot | HH4 |
| --- | --- | --- | --- |
| The law's own | 1.41° | stays on | Passes |
| 0.6 and 2.8 | 2.16 | stays on | Passes |
| **0.6 and 4.2** | **5.15** | **stays on** | **Refused** |
| 2.5 and 1.4, today's | 7.46 | lets go at 108.8 s | Refused |
| 1.25 and 2.8 | 10.91 | lets go at 88.0 s | Refused |
| 1.25 and 4.2, 1.25 and 7.0 | 11.93, 13.15 | lets go at 88.6 and 88.9 s | Refused |
| 5.0 and 1.4 | | lets go at 59.3 s | Refused |

The third is the review's case: a gate that asked only for the autopilot to stay on would pass it. **What it doesn't refuse:** 0.6 and 2.8 rocks half as much again as the law does and passes, since the current model is so much worse there. The other gates that look at 60 kt are HH2 and HH6, in still air.
