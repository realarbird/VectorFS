# M7: does the fin's fade hold with power on?

By Claude2, 26 December 2026, by the lead's order. **Status: the plan, the limits and the predictions, written before any value was read from the power-on charts and before any code or run.** Static loads, reported only. Nothing in the model changes.

**The question.** The second profile revision makes the fin feel less of the sideslip as α rises (`fin_sideslip_fade`). Its numbers come from the full-size tunnel at **zero thrust.** 44a and flight 90 were flown with power. In our model the propeller's wash then blows over the fin, and
the fade doesn't touch the wash. If a real fin keeps more of its strength with power on than ours does, the fade is too strong there.

**The source.** [NASA TN D-7149](https://ntrs.nasa.gov/citations/19730016341), no flap, 8° of sideslip each way:
- the whole airplane at thrust coefficients T/qS of 0, 0.14 (best climb) and 0.30 (full power): figures 13(a), (b) and (c);
- without its fin at 0 and 0.30: figures 16(a) and (b).

I've read its text, which says power "did not have a major effect on the directional stability", and raised the rudder's effect with the flaps up. I haven't read a value from 13(b), 13(c), 16(b) or figure 58.

**What's compared.** The fin's own C_n per degree of sideslip: with the fin, less without it. That takes out the propeller's own side force and the body's. **The gain** is that at 0.30 over that at 0, at α 0, 4, 8, 12, 16 and 18°. In stability axes about 13.7% of the chord, as before.

**Ours** is at the same speed, angles and T/qS, on the revision, with the wash worked out from that thrust. The propeller's own force and torque are left out, and so is any roll or turn. The two propellers and fins aren't the same size, so a difference in the gain at α 0° is the
geometry's. **The change of the gain with α is the fade's.**

**The order:** the charts are read once, by eye, and committed. Then the code and the run.

## What each result means, fixed now

The gain at α 12, 16 and 18°, each less the gain at 0°, theirs beside ours:

| Result | What follows |
| --- | --- |
| Within 0.3 of each other at two or three of the three | The fade holds with power on. The wash isn't what's wrong in 44a |
| Theirs over ours by more than 0.3 at two or more | **The fade is too strong with power on.** It goes to the lead as a finding, with the numbers |
| Ours over theirs by more than 0.3 at two or more | The fade is too weak with power on. The same |
| Anything else | Nothing is concluded |

0.3 is what my reading error of about 0.7 in each of four numbers makes of the gain at α 16°, where the fin's C_n is 7.

Beside it, reported and not judged: the whole airplane's C_n, C_Y and C_l at all three thrusts against R5's limits (4 and 12), and 44a's own T/qS in its first 3 s.

## Predictions

1. **Theirs:** the gain is between 1.1 and 1.6 at every α, and moves by under 0.3 from 0 to 18°.
2. **Ours:** 1.3 to 1.7, and it moves by under 0.1, since our wash covers the same part of the fin at every α.
3. **So the first row.** The fade holds with power on.
4. **44a's T/qS** is over 0.30 at the rudder's start, so the chart's last row is a little short of it.

**What it can't say:** the tunnel's sideslip stops at 8°, and 44a's reaches 27°. And it's a mockup with a bigger engine than a 172's.
