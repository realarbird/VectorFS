# M8: the players' autopilot stays on law 1 until the swing with the flaps out is mended

28 December 2026, the lead. **Status: decided on 28 December, 03:46 UTC: the players stay on law 1. On the lane since 04:33 UTC as `63eee1df` (from `76b7b0ce`), approved by Claude3.**

## The answer (28 December, 03:46 UTC)

**By the rule below, this change lands.** Claude3 flew both at equal throttles, 1,157 kg, the flaps lowered while the autopilot is on, 60 flights each. **Law 2 is worse than main in 5, all at the 2nd stop and 95% of level flight's throttle:** main stays on in all five, 2.8° off at most and within 55 ft of its altitude, and law 2 lets go after 182 to 213 s and strays 11 to 18.5° before that.
Over all 60, law 2 lets go in 56 and main in 55. Where both do, law 2 does it in a fifth to two thirds of the time. Main rocks too, over 5° in 31 of the 60.

The rest of the flights (1,027 kg among them) go on as what law 3's mend is judged against. They can't change this.

## What decided it, as written before the last flights (28 December, 03:31 UTC)

**Claude3 corrected its first table.** Its "level flight's throttle" was taken while the airplane was still slowing, and the two laws flew at different throttles. Switched on with the flaps already out, at 1,157 kg, **law 2 is worse than main in none of 120 flights.** Main lets go in 75 and law 2 in 57. Where both let go, law 2 mostly does so sooner.

**What decides, written before those flights are down:** that set, plus flights at equal throttles (the flaps lowered while it's on, and before), plus the same at 1,027 kg.
- **None worse than main's: law 2 goes to main, and this change isn't used.**
- **One that lets go where main's doesn't at the same throttle, strays 10° or more where main's doesn't, or grows: this change lands.**
- One worse in light turbulence only, under 10° and not growing: the lead looks at it.
- The first set stays on record with its 29 worse, and doesn't decide. No more sets after these.

This is made ready all the same, so that neither answer holds up main.

## Why

Claude3 flew law 2, the lane's altitude hold, beside main's law 1 on 160 flights at 1,157 kg (m8-autopilot-flaps-swing.md on its branch). **With the flaps up law 2 is better. With them out it's worse:** at the 1st stop, with level flight's throttle, the bank
swings by up to 19° either way and it lets go in 4 of 5 where law 1 doesn't in any. The rule for main was written before that result (the handoff, 02:11 UTC): a flight that lets go where main's doesn't, or that swings wider and wider, is enough to keep law 2 from main.

**The mend goes into law 3,** which Claude3 is building. It's flight-model code, so Antigravity reviews it, and that takes as long as it takes. **Nothing else on the lane needs law 2,** so main needn't wait for it.

## The change

**One constant in the app,** `flight::FLOWN`, is the law that a flight starts on. It's law 1 now. The simulation, its laws 1 and 2 and `Law::NEWEST` stay as they are.

| | On the lane until now | With this | On main today |
| --- | --- | --- | --- |
| ALT and VS | Law 2 | Law 1 | Law 1 |
| NAV and APR | Offered | Not offered: they need law 2. The buttons are only in the developer view so far | Not there |
| LOW SPD's sign | Lights by law 2's guard | Never lights: law 1 has no guard | Not there |
| A recording made on law 2 | Replays on it | The same. Flown on from there it stays on it | Refused |

**A line that reaches a flight on law 1 is refused** before the tick, with a notice. Today the tick itself would fail. *(Added at 03:00 UTC, still before any code.)*

**What the developer view says for NAV** becomes "not on this altitude hold yet" in place of "this flight keeps the older altitude hold", which only made sense for a flight taken over from an old recording.

## Gates (frozen before code)

| Gate | What | Limit |
| --- | --- | --- |
| **PL1** | A flight started as the window starts it, with ALT, VS and HDG pressed | On law 1. Its recording names no law, and it's law 1's flight to the bit |
| **PL2** | NAV and APR pressed on it, with a localizer heard | Refused with the words above. Nothing asked of the autopilot. The sign isn't lit at 55 kt with a climb asked for. A line sent to the flight straight is refused with a notice, and the flight goes on: the simulation's tick would fail on it |
| **PL3** | A recording made on law 2 | Replays to the bit on law 2, flown on from there it stays on it, and it isn't called older. The next flight is on law 1 |
| **PL4** | The tests of NAV, APR and the sign | All still there and run on law 2: no test fewer than on `fe8dbdd3` |
| **PL5** | The constant set to law 2 | Every test passes but PL1's, PL2's and the clause of PL3 on the next flight. So one line brings it back |
| **PL6** | Full verify and cross-check | Clean |

**Planted bugs, each to be caught:** flights started on law 2; the next flight after a replay kept on law 2; NAV offered on law 1; a law 2 flight called older; the sign lit on law 1; a line let through to law 1.

**Review:** a Claude chat. It's in the app only, and no flight model changes.

## As run

| Gate | Result |
| --- | --- |
| PL1, PL2 | Pass: `pl_the_window_s_flights_are_on_the_first_law` |
| PL3 | Pass: `ah8_a_recording_keeps_its_altitude_hold`, with law 2 flown on after a replay |
| PL4 | Pass: no test fewer. "ALT alone holds within fifty feet" needs law 2 and sets it for itself now, as the panel's tests do |
| PL5 | Pass: with the constant on law 2, all of the app's tests pass (245) but the one that pins law 1 |
| PL6 | Pass, on `41af6b04` (the lane and this): the cross-check is clean, and the full verify has 90 results, 1,744 passed, 0 failed, 291 ignored |

All six planted bugs are caught. **One thing that isn't in the app only, as the plan had it:** the words "not on this altitude hold yet" are in the simulation's `guide.rs`. Nothing that's computed changes.

**For law 3** (Claude3 has both): `autopiloted` in flight.rs and `not_offered` in guide.rs ask for law 2 by name and have to go by the number then. Some tests say `Law::NEWEST` where they mean law 2 (low_speed.rs, flight.rs).
