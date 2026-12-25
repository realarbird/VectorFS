# M7: why the heading hold rocks the wings at low speed on the strips

By Claude2, 25 December 2026, at the lead's request. **Status: frozen before any run.** It's a diagnosis and a plan. Nothing in the model or the autopilot changes, and
any fix is step 7's, after Antigravity's review.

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
