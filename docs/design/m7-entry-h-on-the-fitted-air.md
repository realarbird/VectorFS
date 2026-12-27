# M7: entry H on the fitted air

By Claude2, 27 December 2026. **Status: flown on 27 December, runs 285 and 286 (the last section). The same flights spin, with 3 to 6.5° less skid, but flatter, and they stop later.** Written before I'd seen any result of gate 7 on the fitted air. Reported only: no gate, and nothing is moved for it.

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

## As run (runs 285 and 286, 27 December)

One program built on `f2672bad`, with repair A in the solver. Both outputs were committed before I read them.

**The estimates match run 280 to the letter,** in all 42 flights. So repair A doesn't touch these spins, and what follows counts.

**In short:** the fitted air doesn't cure the skid, and it doesn't fly the same spin either. After two turns of H every flight skids 3 to 6.5° less, sits 3 to 8° higher in α, and is 5 to 7 kt slower. Those that stop take longer. Those that don't all end flat.

*(My predictions came before I knew anything of gate 7 on this air. Before the flights the lead told me four of its numbers, that G6 fails on P1 to P4.)*

### 1. The swing

82 kg, H for two turns and R. The greatest in the 6 s after full controls:

| | α | Wind from outside | Least pitch rate |
| --- | --- | --- | --- |
| H left, estimates | 43.3° | 29.0° | −65°/s |
| **H left, fitted** | 45.0° | 24.8° | −66°/s |
| H right, estimates | 41.8° | 30.4° | −69°/s |
| **H right, fitted** | 45.6° | 26.4° | −69°/s |
| R left, estimates | 47.3° | 31.4° | −68°/s |
| **R left, fitted** | 49.2° | 28.4° | −68°/s |
| The two recorded spins | 41 and 42° | 15 and 14° | −4 and 0°/s |

So the swing is as violent as before, and the skid is still nearly twice the recorded airplane's.

### 2. What makes it, by part (82 kg, H for two turns)

- **The wing drops harder,** as predicted. At 2 s all the parts together roll it in by C_l +0.027 left and +0.029 right, where the estimates have +0.020 both ways. Most of the difference is the wing's.
- **The fin does what it did.** It pulls the nose out by C_n −0.020 to −0.021 between 3 and 4 s, against −0.022 to −0.024. There's less skid for it to work on.
- **The wing's outer halves pull the nose into the turn harder at 3.5 s only:** by +0.021 against +0.012 to the left, and +0.015 against +0.012 to the right. At 3 and 4 s they pull about the same or less.
- **So no part stands out as what makes the swing on one air and not on the other.** The difference after two turns builds up later than these four seconds.
- **Left and right don't part by any one piece.** 82 kg stops to the right and not to the left on both airs, and the parts look alike during the swing. The answer isn't in these four seconds.

### 3. After two turns

| H for two turns | α | Wind from outside | Turn | Speed |
| --- | --- | --- | --- | --- |
| 5 kg, left | 47.8 → 52.5° | 27.8 → 21.8° | 175 → 178°/s | 64 → 59 kt |
| 5 kg, right | 42.5 → 48.8° | 28.1 → 21.6° | 186 → 192°/s | 68 → 61 kt |
| 82 kg, left | 36.8 → 44.9° | 25.4 → 19.0° | 183 → 186°/s | 71 → 64 kt |
| 82 kg, right | 32.9 → 36.1° | 25.0 → 21.6° | 180 → 193°/s | 75 → 70 kt |
| 144 kg, left | 32.3 → 35.0° | 23.2 → 20.0° | 176 → 188°/s | 75 → 70 kt |
| 144 kg, right | 28.4 → 31.8° | 23.1 → 19.7° | 168 → 185°/s | 80 → 74 kt |

### 4. How many spin and stop

| | Spin | Stop | Stop within a quarter turn |
| --- | --- | --- | --- |
| H, 12 flights | 12 → 12 | 6 → 7 | 0 → 0 |
| R, 12 | 12 → 12 | 6 → 7 | 0 → 0 |
| RI, 12 | 2 → 2 | 0 → 0 | 0 → 0 |
| HA, 6 | 0 → 0 | | |

- **The one more is 82 kg to the left after one turn,** in H and in R. It takes 3.75 and 2.89 turns, so it's no recovery anyone would call one.
- **Every other flight that stops takes as long or longer.** H for two turns: 1.52 → 2.08 turns, 1.12 → 1.45 and 0.50 → 0.94.
- **Those that never stop now all end flat,** at α 52 to 57° with 17 to 19° of skid. On the estimates some of them ended at α 26° with 38° of skid.

### The predictions: nine right, three wrong

| # | | |
| --- | --- | --- |
| 1 | The warning, 56.9 to 58.1 kt | **Wrong,** 56.2. I'd counted the warning's margin alone. The wing also lifts 5% more at α 12°, which is another 2.7% |
| 2 | The throttle, 0.40 to 0.48 | Right, 0.433 |
| 3, 4, 6 | Six spin; α 40 to 50°; pitch rate −55 to −85 | Right |
| 5 | Wind from outside, 26 to 33° | **Wrong,** 24.8° |
| **7** | **After two turns: within 3°, 2°, 8°/s and 3 kt** | **Wrong but for the turn rate.** α is 8° off, the skid 6° and the speed 7 kt |
| 8, 9 | The same three stop; none within a quarter turn | Right |
| 10 | R's swing | Right, though the skid is at the very edge of its 3° |
| 11, 12 | RI and HA | Right, 2 and 0 |

**Why 7 failed: my reason for it was wrong.** I wrote that the fit changes nothing where the skid sits, since the wing past 26° is the same. That looks at the airplane's α only. In the turn the outside wing meets the air at a much smaller angle. By hand from the state after two turns, without the wake or the wing's twist:

| 82 kg, left | The middle | Outside wing at half its length | At three quarters | At the tip |
| --- | --- | --- | --- | --- |
| Estimates | 37° | 22° | 16° | 9° |
| Fitted | 45° | 29° | 21° | 14° |

So the outside wing's outer half flies between 9 and 29°, all through the spin, and 12 to 26° is just where the fit has moved the lift and the drag.

### What it means

None of the four rows I'd written fits as it stands. 5 and 7 fail, the swing's skid isn't under 20°, all six still spin, and those that stop do it later but for one.

- **The skid does answer to what the fit changed,** by 3 to 6.5° for this fit. The likeliest part of it is the wing between 12 and 26°, where the least is measured. It isn't enough to explain the 20° that are left.
- **The spins got flatter with less skid.** Whether the one brings the other isn't shown.
- **For gate 7 and Antigravity:** on this air the recovery is slower and the failures are flat ones. The fit wasn't made for spins, and nothing here says it's wrong in its own range.
- **Looked into the same day (run 302, m7-both-airs-at-one-state.md): the outer wing does NOT make the difference alone.** My account of prediction 7 was wrong a second time. The outside wing's outer half makes 72 to 73% of the difference in roll. The inside wing's outer half makes 21 to 26%, though its own section hasn't changed, so that comes through the wake. The tail, fin, body and propeller make next to none of it in roll or yaw.
