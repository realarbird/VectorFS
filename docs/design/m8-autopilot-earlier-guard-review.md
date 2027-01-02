# M8: the earlier guard, the lead's reading of the code

**2 January 2027, on `8e6b2965`. The law is right as written and nothing in it has to change.** One thing wasn't in the plan and goes into the note and the request. One test gets a line more. It's flight-model code, so the approval is Antigravity's.

## What I read and ran

`Added` and its one call in `crates/vfs-sim/src/autopilot.rs`, the tests in `earlier_guard.rs` and `slow_speed.rs`, and the sign's in the app. Then 64 flights and six planted changes of my own, in release. Claude3's full sets I haven't flown again.

- **The throttle can't stick at its stop.** It's held there only while the ceiling exists. With ALT, VS and the slope all off the ceiling goes in the same tick, and with SPD off what's added goes too.
- **It's never more than there's room for,** and it starts back from the stop.
- **Inside the limit it's SPD's own to the bit.**

## SPD pressed while the guard holds the nose already

Every gate starts with SPD on. But the guard also works with SPD off, when the pilot's throttle is too little for level flight. If SPD is pressed there, rule 3 of the plan opens the throttle to its stop in one tick. I flew that 64 times: both weights, the flaps' four stops, still and light, after 20 or 60 s at 0.30 to 0.35 of throttle, with SPD at the speed of the moment, at 65 or at 75 kt (`m8-runs/earlier-guard-review/spd-pressed.rs` and `.txt`).

| | As planned | As built |
| --- | --- | --- |
| Let go | none | none |
| The throttle in the first tick, SPD at the speed of the moment | 1.00 in all 32 | 0.47 to 0.74 |
| At its stop, SPD pressed after 20 s | 2.5 to 7.2 s | 0 s |
| The fastest, pressed after 20 s | 64.4 to 70.1 kt, 3.3 to 5.2 more | |
| The slowest, pressed after 20 s | 55.6 to 60.1 kt, from 1.9 less to 0.2 more | |
| Pressed after 60 s, at the speed of the moment | 0.3 to 4.4 kt faster, 1.1 slower to 1.0 faster at the slowest | |
| SPD at 65 kt | 1.1 kt slower to 1.5 faster at the fastest | |
| SPD at 75 kt | the same within 0.1 kt | |
| The lowest | from 9 ft higher to 1 lower | |

**The lead's ruling, made after the result: it stays.** Too little power is what's wrong there, and the plan is "first all the power, then the nose". Keeping the two cases apart would take another state in the law for a few knots over a few seconds. The note says it and the request tells Antigravity, who may see it otherwise. The flights are kept as an ignored test with one line: none lets go.

## My planted changes

| | Found by the quick tests |
| --- | --- |
| The smoothed angle may go under zero, so that the throttle is added late after a fast flight | **No** |
| The last bit: `throttle + self.throttle` in place of `full` | No, and it can't matter: t + (1 − t) is 1 for every t from 0 to 1 |
| What's kept may be more than there was room for | Yes |
| The throttle stays at its stop after the ceiling has gone | Yes, by four |
| The ceiling stays when ALT goes off | Yes |
| A stop in the program where the ceiling lifts "with power in hand" | Never gets there |

- **The first needs a line in the unit test:** some seconds at 5° inside the limit, then 2° past it for 1 s adds 0.4 x 0.632, as from the start.
- **The last says that `CEILING_LIFTS` is out of use in the law.** While the ceiling holds, the throttle is at its stop now, so there's never power in hand. Only the law as built, behind the test's switch, still gets there. It stays for that, and its comment should say so.
