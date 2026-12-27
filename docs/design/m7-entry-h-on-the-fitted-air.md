# M7: entry H on the fitted air

By Claude2, 27 December 2026. **Status: approved by the lead as written, and coded (the last section). Nothing has flown.** Written before I'd seen any result of gate 7 on the fitted air. Reported only: no gate, and nothing is moved for it.

**The question.** The real air fit (run 30) has moved the wing. Do the spins of run 280 change with it, and does the skid?

**The air:** `m7-calibration-runs/30-the-real-air-fit-air.json`, SHA-256 `b1cf0da4…`, by the pin in `calibrated.rs`. It's a candidate until Antigravity has approved it. If the file or the profile changes, these flights are void.

## What the fit changes past the stall

Read from the two wing sections, with a print in a scratch build that isn't kept.

| Section α | 12° | 16° | 18° | 20° | 22° | 24° | 26° and over |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Lift, estimates | 1.387 | 1.546 | 1.274 | 1.157 | 1.139 | 1.141 | 1.146 |
| Lift, fitted | 1.463 | 1.685 | 1.374 | 1.222 | 1.172 | 1.150 | the same |
| Drag, estimates | 0.017 | 0.027 | 0.068 | 0.112 | 0.232 | 0.381 | 0.537 |
| Drag, fitted | 0.023 | 0.036 | 0.088 | 0.136 | 0.259 | 0.393 | the same |

- **Past 26° nothing of the wing's has changed.** The parameters fade out there. The tail and fin have 6% more drag at small angles, and their lift is the same.
- **Between 16 and 26° the lift falls off more steeply.** By hand, a plain wing rolling at pb/2V 0.2 has 20 to 45% less damping at α 20 to 26°. At pb/2V 0.1 and α 18 to 20° it drives the roll harder. So the wing should drop harder.
- **The body has 0.15 m² more drag area,** which is about 1% of what a spin at α 37° has.
- **The propeller gives 7% less thrust,** and there's more drag, so the throttle that holds 70 kt goes up. H and R keep it until the spin starts.
- **The warning's margin** goes from 6.25 to 5.5°, by the fit's own rule. Its speed should fall by 4.2%.

## The flights

All as run 280 flew them: the same entries, loadings, recovery and rule for a spin (`no_aileron.rs`, unchanged). One test program, built once and run from a copy. **The estimates fly first in it, and have to match run 280 to the letter.** If they don't, nothing after them counts.

| Run | Flights | |
| --- | --- | --- |
| 285 | H held for two turns: 5, 82 and 144 kg, left and right | 6 on each air |
| 286 | H for one turn (6), R (12), RI (12), HA (6) | 36 on each air |

**R is in it because it copies the recorded pull,** so it's the fair one to put beside the recorded airplane.

## What's read, in this order

1. **The swing,** the 6 s after full controls: the greatest α, the most wind from outside, the least pitch rate, and when each comes. Beside run 280's and both recorded spins, with the script of run 284.
2. **What makes the swing,** by part, each half second from 1 to 4 s after full controls: C_l, C_m and C_n of the wing's halves, the tail, the fin and the body. For 82 kg to the left, on both airs.
3. **After one turn and after two:** α, sideslip, rates, speed and load factor.
4. **How many spin, stop, and stop within a quarter turn.** Run 280 has 12, 6 and 0 of H's 12.

## Predictions

"Today" is run 280.

| # | | Today | On the fitted air |
| --- | --- | --- | --- |
| 1 | H's warning | 59.9 kt | 56.9 to 58.1 |
| 2 | H's throttle at 70 kt | 0.349 | 0.40 to 0.48 |
| 3 | H for two turns: how many spin | 6 of 6 | 6 of 6 |
| 4 | 82 kg left, the swing: greatest α | 43° | 40 to 50° |
| 5 | The same: most wind from outside | 29° | 26 to 33° |
| 6 | The same: least pitch rate | −65°/s | −55 to −85 |
| 7 | 82 kg left, after two turns: α, sideslip, turn rate, speed | 37°, −25°, 183°/s, 71 kt | Within 3°, 2°, 8°/s and 3 kt |
| 8 | H for two turns: which ones stop | 82 kg right and both with 144 kg | The same three. I'm least sure of 82 kg to the left, which could go either way |
| 9 | H's 12: stops within a quarter turn | 0 | 0 |
| 10 | R's swing, 82 kg left | 47°, −31°, −68°/s | Within 5°, 3° and 15°/s |
| 11 | RI, at idle: how many spin | 2 of 12 | 2 to 6, since the wing drops harder |
| 12 | HA: how many spin | 0 of 6 | 0 to 2 |

**In short: a sharper entry into the same spin.** The skid isn't cured, because the fit changes nothing where the skid sits.

## What each result means

| If | Then |
| --- | --- |
| 5 to 7 hold | The fit doesn't touch the skid. What makes it is in something the fit doesn't move, and reading 2 says which part to look at |
| The most wind from outside in the swing is under 20° | The section between 16 and 26° decides the skid. That's where the next look goes, and it's where the least is measured |
| Fewer than 6 spin | The entry is on an edge on this air, and H isn't a fair test case for later changes until that's understood |
| More of them stop, or sooner | Good, and still reported only. Reading 2 has to say why before anyone relies on it |

**What it can't settle:** the recorded airplane's weight and CG aren't known. Its α and sideslip are its wingtip booms', with their motion taken off by a guess at where they sit.

## As coded (27 December, before any flight)

`spin_entries/fitted.rs` has two reports by hand, `h_for_two_turns` (run 285) and `the_other_entries` (run 286), and `285-the-swing.py` reads both with run 284's script. The air is by the lead's pin, `dc5d0738`, cherry-picked as it is.

- **The estimates' flights are checked by the program itself.** Each has to have run 280's words and its rows to the letter. If one doesn't, the test fails before the fitted air has flown.
- **What makes the swing is also printed for 82 kg to the right,** by the lead's word: the same loading stops there and not to the left.
- **`no_aileron.rs` did change in one way.** The plan says it wouldn't. Reading 2 needs the state while full controls are held, so the flight now calls a second reader on each of those ticks. It's given the state and can't change it, and the check on run 280 covers it.
- **The solver has repair A in it now** (`c0dcfaa5`). Run 280 was flown without it, so the check says too whether A touches H's spins.
- **A standing test** checks that loading the airplane keeps what the fit changed: the polars, the body's drag, the propeller's two factors, the engine's losses and the warning's margin.
