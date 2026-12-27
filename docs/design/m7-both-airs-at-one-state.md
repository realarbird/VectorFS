# M7: both airs at one state of a spin

By Claude2, 27 December 2026. **Status: run on 27 December, run 302 (the last section). By the frozen rule the outer wing does NOT make the difference alone.** Reported only: no gate, no change to the profile or the fit, and no flight comes of it without asking the lead.

**The question.** On the fitted air our spins skid 3 to 6.5° less and sit 3 to 8° higher in α (m7-entry-h-on-the-fitted-air.md). I said the likeliest cause is the outside wing's outer half, which flies between 9 and 29° by a hand sum, and that I hadn't shown it. Does the outer wing alone make the difference between the two airs?

## What's run

One run, with one program.

1. **The two states:** H for two turns, 82 kg to the left, as the second turn ends, on the estimates and on the fitted air. They weren't kept in full, so those two flights of run 285 are flown again. **Their lines have to match run 285's to the letter,** or the program stops. No other flight is flown.
2. **At each state both airs are evaluated:** the same motion, controls, engine speed and lagged wake, with no time passing.
3. **The difference, fitted less estimates,** is printed for eight parts: the wing in four quarters (outside or inside of the turn, inner or outer half of the span), the tail, the fin, the body and the propeller. All three forces and all three moments, as coefficients, + its way.
4. **For each wing strip:** where it is along the span, the angle it meets the air at before its own wake, the angle after it, lift and drag on both airs.
5. **The same again with each air's own settled wake** at the tail and fin. The lagged one is the flight's, so by (2) the tail can't feel that the wing lifts more. This says whether it would. Reported beside, and not judged.

## What decides it, frozen

I judge C_l, C_m and C_n apart, at each state, on (2)'s evaluation.

- **There's a difference to explain** if any part's is at least 0.0005 in C_l or C_n, or 0.005 in C_m. Below that the two airs push alike there.
- **The outer wing alone makes it** if the outside outer half's difference is 80 to 120% of the whole, and no other part's is over 20% of the whole.
- **It does NOT make the difference alone** if that fails for any of the three moments that has a difference to explain, at either state.

**What it can't show:** how the spin gets from one state to the other. It's what pushes differently at two moments. A push in roll can end as more α by way of the turning, and only a flight shows that.

## What I expect

By hand, from the change in the section's lift and drag at each place on the wing, without the wake:

| Outside outer half, fitted less estimates | C_l | C_n |
| --- | --- | --- |
| At the estimates' state (α 37°) | +0.0068 | +0.0009 |
| At the fitted air's state (α 45°) | +0.0059 | +0.0005 |

The wake takes some of that back.

| # | | |
| --- | --- | --- |
| 1 | C_l, both states | The outer half alone: +0.004 to +0.007, and 80 to 120% of the whole |
| 2 | C_n, both states | Small: 0 to +0.0015. The outer half's is the largest part's |
| 3 | C_m, both states | Under 0.01 either way, and **no part alone.** The body's extra drag and the wing's lift do about as much as each other |
| 4 | The other three quarters of the wing | Next to nothing: under 0.0005 in C_l each. They're past 26° |
| 5 | The tail, on the flight's own wake | Under 0.002 in C_m |
| 6 | The tail, on its own settled wake | It feels the wing: over 0.002 in C_m |
| 7 | The angle the outside wing meets the air at | Within 2° of my table: 22, 16 and 9° at a half, three quarters and the tip, then 29, 21 and 14° |

**So I expect a yes in roll, a weak yes in yaw and a no in pitch.** If 3 holds and C_m has a difference to explain, "the outer wing alone" is wrong as I'd written it.

## What each result means

| If | Then |
| --- | --- |
| All three moments say alone | The note on entry H gets "shown" where it says "likeliest" |
| Roll says alone and pitch or yaw doesn't | The outer wing drives the roll, and I say which part does the rest. "Alone" goes |
| Roll doesn't say alone | My account of prediction 7 is wrong again, and the entry H note says so |
| No moment has a difference to explain | The two airs push alike at one state, and the spins part earlier, in the swing. This look can't say more |

## As run (run 302, 27 December)

Built on `ba3c69e0`. The code's two quick tests catch five planted faults. The output was committed before I read it. Both flights are run 285's to the letter, so the states are the right ones.

**The answer, by the rule: no.** Roll fails it at both states. The outer half makes 72 and 73% of the difference there, and the inside wing's outer half 21 and 26%.

| Fitted less estimates, on the flight's own wake | C_l | C_m | C_n |
| --- | --- | --- | --- |
| **At the estimates' state,** all of it | +0.0118 | −0.0016 | +0.0022 |
| Outside wing, outer half | +0.0085 | −0.0028 | +0.0020 |
| Outside wing, inner half | +0.0005 | +0.0002 | +0.0002 |
| Inside wing, inner half | +0.0004 | +0.0005 | 0 |
| Inside wing, outer half | +0.0024 | +0.0011 | +0.0001 |
| Tail, fin, body, propeller together | 0 | −0.0006 | 0 |
| **The rule says** | **Not alone,** 72% | Nothing to explain | Alone, 89% |
| **At the fitted air's state,** all of it | +0.0117 | −0.0007 | +0.0025 |
| Outside wing, outer half | +0.0085 | −0.0028 | +0.0024 |
| Outside wing, inner half | −0.0004 | +0.0005 | 0 |
| Inside wing, inner half | +0.0005 | +0.0007 | 0 |
| Inside wing, outer half | +0.0031 | +0.0016 | +0.0002 |
| Tail, fin, body, propeller together | 0 | −0.0007 | 0 |
| **The rule says** | **Not alone,** 73% | Nothing to explain | Alone, 95% |

### Predictions: three right, three wrong, one half right

| # | | |
| --- | --- | --- |
| 1 | C_l: the outer half alone, +0.004 to +0.007 | **Wrong twice.** +0.0085, and 72 and 73% |
| 2 | C_n: 0 to +0.0015, the outer half the largest | **Wrong on the size,** +0.0022 and +0.0025. It is the largest |
| 3 | C_m: under 0.01, and no part alone because the body does as much | **Half right.** It's small. But the body does less than the wing, and there's nothing to explain |
| 4 | The other three quarters under 0.0005 each | **Wrong** for the inside wing's outer half, five and six times that |
| 5 | The tail on the flight's own wake, under 0.002 | Right, −0.0003 |
| 6 | The tail on its own settled wake, over 0.002 | Right, +0.0081 and +0.0090 |
| 7 | The angles the outside wing meets the air at, within 2° of my table | Right, all six |

**What I'd got wrong is the wake.** I'd said it takes some of the change back. It adds to it, in two ways:

- **It passes the change on to the inside wing.** Every strip there is past 34° on both airs, where the two sections are the same. So what changes there can only have come by the wake. This doesn't alter the verdict: the rule asks where the push is, and I wrote it.
- **It moves the place where the wing stalls.** At each state one strip goes from past its greatest lift to before it: 17.9 → 16.3° at 2.9 m, and 17.4 → 16.2° at 3.9 m. Its lift goes up by 0.36 and 0.32, where the section's own table moves by 0.14 at most. By hand, that one strip is about a third of the outer half's push in roll.

### What it says about the spins

- **On the flight's own wake next to nothing in roll or yaw comes from the tail, the fin, the body or the propeller.** It's the wing with its wake.
- **The push in roll goes the way of less skid.** By hand: rolling into the turn at α 37 or 45° swings the wind toward the inside, and yawing into it swings it to the outside. With our inertias the roll's push counts 8 to 10 times the yaw's. That's the first moment only.
- **Flatter may come by way of the tail.** Once its wake has settled, the tail pushes the nose up by C_m 0.008 to 0.009 more on the fitted air, because the wing lifts more. I'd said beforehand that this isn't judged, and it isn't shown that it's enough.

### Two open oddities, by the lead's word

- **The number of strips.** At each state the stall moves by one strip between the airs, and that strip is about a third of the outer half's push in roll. This hasn't been checked against a wing with more strips.
- **The inside wing's last strip** moves far more than its neighbors: by 2.1° at the estimates' state (45.5 → 43.4° after its wake) and by 1.5° at the fitted air's (61.5 → 60.0°). They move by 0.1 to 0.4°. I don't know why, and it's left.
- **To find that strip again:** run 302, H for two turns, 82 kg, left, as the second turn ends. It's the left wing's tip strip, 5.33 m out. The left wing's 16 strips are stored first, from the root to the tip, so in the solver it's strip 15 of the wing, counting from 0.

**The line on the skid is closed for now** (the lead, 27 December). What's left would need measured data between 12 and 26°, which we don't have. It goes to Antigravity as a finding with entry H. No more runs on it.
