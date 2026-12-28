# M8: does the autopilot's bank swing with the flaps out?

**Status, 28 December 2026: what counts as a fault was written down and pushed before any flight (`c703ad44`). The 1,157 kg set is flown, and a fairer comparison is in the air, see the end.** The lead asked for it before law 2 goes to main.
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
