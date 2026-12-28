# M8: does the autopilot's bank swing with the flaps out?

**Status, 28 December 2026: the 1,157 kg sets are flown but for main's last one. Law 2 lets go in five flights at the 2nd stop where main's autopilot doesn't at the same throttle, so by the lead's rule the players stay on law 1. The 1,027 kg sets are in the air.** What counts as a fault was written down
and pushed before any flight (`c703ad44`). Why it swings is in [m8-autopilot-flaps-swing-cause.md](m8-autopilot-flaps-swing-cause.md).
This is a measurement. It mends nothing.

## Why

While building law 3 (SPD at slow speed) I found that the airplane's own swing in yaw and roll can grow with the wing near its limit and no power left, and that
the full gain of the wing leveling feeds it: up to 18° of bank at the first flap stop. Law 2 keeps the wing at 10° with SPD off, so an airplane with too
little power can sit just there for minutes. Law 1 would have stalled and let go before that.

## What's flown

On the players' airplane, with ALT on, SPD off and HDG on, at 1,157 kg and then at 1,027:

- **Three autopilots:** law 2 on the lane (`f2ed5e2d`), law 1 on the lane, and main's own (`b6aa549c`), which has law 1 only.
- **Flaps** up, at the 1st stop, the 2nd and full. The airplane settles for a minute in still air with SPD holding 75 kt with the flaps up and 65 with them out.
- **Then SPD goes off and the throttle goes over 2 s to one of four:** shut; two thirds of what level flight took; what level flight took; and full.
  The two thirds are mine. That's where I saw the swing.
- **Wings level,** and **always turning,** with HDG kept 90° ahead so that 25° of bank is asked for.
- **Still air, and light turbulence** (1/3) on the seeds 172, 114650, 3123124719 and 3190065193.
- **Ten minutes each.** With the throttle shut it starts at 8,000 ft, else at 2,000. The ground is 3,000 m under sea level.

That's 160 flights for each autopilot at each weight.

## What counts as a fault

The bank asked for is worked out as the autopilot does it, from the heading. What's judged is how far the bank is from it, from the second minute on.

1. **It strays:** over 5° from the bank asked for, at any moment.
2. **It grows:** over the last 150 s its root mean square is over 0.5° and over 1.25 times that of the 150 s before.
3. **It lets go where law 1 doesn't.**

A flight of law 2 is **worse than main** where it has a fault that main's own flight of the same case hasn't. A flight that main's autopilot lets go of has no bank to
compare after that, so those are counted by themselves: law 2's faults there are told, and not called better or worse.

## Added after the first set: switched on with the flaps out

**The first set isn't a fair comparison at the 2nd stop and full.** The flaps go out there while the autopilot is on. Main's keeps the angle of attack it was switched on with, so with the flaps out it climbs, and the throttle
that counted as level flight's was 0.66 and 0.97 of its travel, where law 2's was 0.54 and 0.58.

So both are flown once more, on the 120 flights with the flaps out: **two minutes of settling, and the autopilot is switched off and on again a minute after the flaps went out.** That's how a pilot would mostly use it. What counts as a
fault stays as it is above. This is written before those flights.

## Added after the fair set: one throttle for both

**"Level flight's throttle" was measured wrongly in the first set.** It's the mean of the last 20 s of the first minute, and with the flaps just out the airplane was still slowing then. At the 1st stop law 2 was given 0.52 of the travel, where
level flight at 65 kt takes 0.54 to 0.55. That's enough to explain the swing in that row, which the fair set hasn't: there law 2 and main both stay on and neither swings.

So both autopilots are flown at the **same** throttles: 95, 90, 85 and 80% of 0.55, 0.60 and 0.66 of the travel at the three stops, wings level, still air and the four seeds, 1,157 kg. Once with the flaps lowered while the autopilot is on, and once
with it switched on after them. That's 60 flights each way for each autopilot. What counts as a fault stays as it is. This is written before those flights.

## As flown, 1,157 kg

Law 2 on the lane beside main's autopilot. Of 5 flights each: still air and the four seeds. Times are seconds after the throttle moved.

**The first set: the flaps lowered with the autopilot on, each with its own "level's throttle".** It doesn't decide, see above. Law 2 lets go in 71 of 160 and main in 85. By the words above 29 of law 2's are worse than main, all with the flaps out: 24 let go where main stays on, and five swing at the 1st stop at 0.52 of the travel. In 42
main lets go and law 2 stays on, 25 of them with the flaps up. Lets go, and the most degrees off with the wings level, law 2 / main:

| Flaps | Throttle | Wings level | Turning | Most off, ° |
| --- | --- | --- | --- | --- |
| Up | shut | 0 / 5 | 0 / 5 | 9.1 / let go before the second minute |
| | two thirds | 0 / 5 | 0 / 5 | 1.7 / 4.4 |
| | level's | 0 / 0 | 0 / 5 | 0.9 / 1.9 |
| 1st stop | shut | 5 / 5 | 0 / 5 | let go before the second minute, both |
| | two thirds | 4 / 5 | 0 / 5 | 21.7 / 7.7 |
| | level's | 4 / 0 | 0 / 5 | 19.2 / 2.8 |
| 2nd stop | shut | 5 / 5 | 5 / 5 | let go before the second minute, both |
| | two thirds | 5 / 5 | 4 / 5 | 12.6 / 6.5 |
| | level's | 5 / 0 | 4 / 0 | 11.6 / 1.4 |
| Full | shut | 5 / 5 | 5 / 5 | let go before the second minute, both |
| | two thirds | 5 / 0 | 5 / 5 | law 2 let go before the second minute / 2.7 |
| | level's | 5 / 0 | 5 / 0 | law 2 let go before the second minute / 1.6 |

At full throttle neither lets go, and neither is over 1.6° off.

**The fair set: switched on with the flaps out. None of law 2's 120 is worse than main.** Law 2 lets go in 57 and main in 75. In 18 main lets go and law 2 stays on, one of which strays (1st stop, two thirds, still air, 20.3°). Lets go, and when, law 2 / main:

| Flaps | Throttle | Wings level | Turning | Most off, ° |
| --- | --- | --- | --- | --- |
| 1st stop | shut | 5 / 5, 17-62 / 16-23 s | 0 / 5, main 14-17 s | 29.7 / let go before the second minute |
| | two thirds | 4 / 5, 54-68 / 60-73 s | 0 / 5, main 40-45 s | 22.1 / 10.7 |
| | level's | 0 / 0 | 0 / 5, main 160-183 s | 1.5 / 1.5 |
| 2nd stop | shut | 5 / 5, 13-23 / 17-23 s | 5 / 5, 14-19 / 16-20 s | let go before the second minute, both |
| | two thirds | 5 / 5, 32-84 / 65-75 s | 4 / 5, 20-28 / 43-52 s | 12.3 / 9.6 |
| | level's | 0 / 0 | 4 / 5, 64-164 / 197-215 s | 1.6 / 1.6 |
| Full | shut | 5 / 5, 12-16 / 15-22 s | 5 / 5, 12-14 / 17-21 s | let go before the second minute, both |
| | two thirds | 5 / 5, 27-31 / 57-66 s | 5 / 5, 23-27 / 47-54 s | law 2 let go before the second minute / 6.5 |
| | level's | 0 / 0 | 5 / 5, 68-76 / 180-200 s | 1.8 / 2.5 |

**One throttle for both, the flaps lowered with the autopilot on, wings level. Five of law 2's 60 are worse than main, all at the 2nd stop and 95%.** Law 2 lets go in 56 and main in 55. Four of law 2's are better, at the 1st stop in still air, where it stays on but rocks by 18° and sinks. "Feet" is where it lets go or ends, asked
2,000. Law 2 / main:

| Flaps, share | Lets go | When, s | Most off, ° | Feet |
| --- | --- | --- | --- | --- |
| 1st, 95% | 4 / 5 | 314-323 / 453-476 | 19.9 / 10.2 | 1,778-1,800 and 941 / 1,859-1,929 |
| 90% | 4 / 5 | 173-209 / 235-250 | 18.3 / 9.9 | 1,749-1,793 and 344 / 1,865-1,919 |
| 85% | 4 / 5 | 121-139 / 159-174 | 18.7 / 7.9 | 1,743-1,787 and −83 / 1,871-1,922 |
| 80% | 4 / 5 | 92-102 / 121-134 | 19.6 / 7.1 | 1,763-1,790 and −468 / 1,874-1,920 |
| **2nd, 95%** | **5 / 0** | 182-213 / none | 18.5 / 2.8 | 1,873-1,943 / 1,952-2,055 |
| 90% | 5 / 5 | 88-143 / 305-312 | 11.4 / 13.6 | 1,845-1,956 / 1,943-1,991 |
| 85% | 5 / 5 | 57-113 / 196-211 | 13.0 / 10.0 | 1,819-1,958 / 1,949-2,000 |
| 80% | 5 / 5 | 44-96 / 145-159 | 12.0 / 5.9 | 1,807-1,958 / 1,954-2,004 |
| Full, 95% | 5 / 5 | 98-105 / 433-449 | 5.5 / 4.5 | 1,980-1,990 / 2,035-2,090 |
| 90% | 5 / 5 | 57-62 / 231-248 | 4.2 / 6.1 | 1,972-1,982 / 2,041-2,092 |
| 85% | 5 / 5 | 43-47 / 152-172 | let go before the second minute / 6.7 | 1,966-1,976 / 2,048-2,105 |
| 80% | 5 / 5 | 34-38 / 114-131 | let go before the second minute / 6.7 | 1,962-1,972 / 2,056-2,111 |

**One throttle for both, switched on with the flaps out. None of law 2's 60 is worse than main.** Main lets go in all 60, law 2 in 56. The four it stays on in are the 1st stop in still air again, rocking by 18°. Law 2 / main:

| Flaps, share | Lets go | When, s | Most off, ° | Feet |
| --- | --- | --- | --- | --- |
| 1st, 95% | 4 / 5 | 342-352 / 398-418 | 17.8 / 12.1 | 1,768-1,794 and 1,027 / 1,885-1,945 |
| 90% | 4 / 5 | 188-228 / 209-222 | 18.3 / 9.0 | 1,711-1,791 and 440 / 1,890-1,937 |
| 85% | 4 / 5 | 130-158 / 140-155 | 20.6 / 8.2 | 1,717-1,793 and −15 / 1,896-1,940 |
| 80% | 4 / 5 | 91-113 / 105-119 | 21.4 / 6.9 | 1,737-1,819 and −420 / 1,900-1,945 |
| 2nd, 95% | 5 / 5 | 223-250 / 480-532 | 12.2 / 14.8 | 1,857-1,937 / 1,989-2,039 |
| 90% | 5 / 5 | 104-173 / 241-247 | 11.1 / 11.6 | 1,807-1,943 / 1,993-2,033 |
| 85% | 5 / 5 | 68-134 / 156-167 | 11.4 / 7.2 | 1,785-1,945 / 1,999-2,040 |
| 80% | 5 / 5 | 50-117 / 112-126 | 11.4 / 5.7 | 1,756-1,947 / 2,004-2,048 |
| Full, 95% | 5 / 5 | 118-129 / 368-385 | 5.5 / 4.7 | 1,968-1,978 / 2,059-2,101 |
| 90% | 5 / 5 | 67-73 / 200-211 | 4.7 / 5.4 | 1,961-1,970 / 2,065-2,103 |
| 85% | 5 / 5 | 49-55 / 134-147 | let go before the second minute / 6.1 | 1,955-1,965 / 2,071-2,109 |
| 80% | 5 / 5 | 40-44 / 98-112 | let go before the second minute / 6.0 | 1,951-1,960 / 2,078-2,120 |

## Still to come: 1,027 kg

The first set and the fair set, and then both kinds with one throttle for both. **"Level's throttle" for the light weight** is the mean of what the two autopilots took in the fair set, still air, wings level, to 0.01 of the travel. That's fixed here before those are flown. After them there are no more sets, by the lead's word.

The flight programs, the scripts and every flight's row are in `m8-runs/flaps-swing`.
