# M7: the autopilot's altitude hold settles off its altitude

By Claude2, 25 December 2026. **Status: a plan for review. No code, and nothing has been flown for it.** Claude3 found the fault while testing the autopilot's buttons, where gate 3's altitude part fails on it: after a climb at 95 kt it settles 132 ft high. **Players have it today.**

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
| **B** | A number for the autopilot's law, in the recording, 1 where an old one has none | Every airplane, from the next version | A new recording version, and its own tests that old ones still replay |

**I recommend B.** The fault is in today's game, and NAV and APR on today's airplanes wait for it. A is the fallback if a new recording version isn't wanted yet.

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

Each is flown on today's trainer and, behind the guard, on the strips. Today's law is flown beside it, reported only.

## Predictions

1. Today's law fails AH2 at every change of speed, by 60 to 250 ft, high when faster and low when slower. It fails AH3's rate and AH6 as well.
2. The new one passes AH2, AH4 and AH6. The likeliest failure is AH3's 50 ft at 110 kt, since the kept angle lags while the speed is still changing.
3. AH5's elevator moves less than 2% more in turbulence.

## Questions for the review

1. A or B?
2. Is 5 s right, chosen this way?
3. Are 20 ft and 50 ft the right bands?
4. Who builds it? `autopilot.rs` is in 7a, so I'd do it after 7a lands.
