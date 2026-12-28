# M8: does the autopilot's bank swing with the flaps out?

**Status, 28 December 2026: what counts as a fault is written down here, and nothing is flown yet.** The lead asked for it before law 2 goes to main.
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
