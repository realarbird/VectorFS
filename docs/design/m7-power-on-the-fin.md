# M7: does the fin's fade hold with power on?

By Claude2, 26 December 2026, by the lead's order. **Status: run once (240), written up, not reviewed.** The plan, the limits and the predictions were pushed at `119f6ec5`, before any value was read from the power-on charts, and the charts' values at `cca73ce1`, before ours was run. Static loads, reported only. Nothing in the model changes.

## In short

- **By the rule fixed beforehand, the fade is too strong with power on, but only just.** At α 16° the real fin's gain from power is over ours by 0.61, and at 18° by 0.30, which is the limit itself. At 12° it's within it. The chart scatters by about that much.
- **It's a small amount:** our fin is short by 2.1 of 11.2 at α 16°, and by 0.8 of 9.0 at 18°.
- **It doesn't make our airplane too weak in yaw.** With power on, the whole of ours still turns into the wind harder than theirs at every α: by 13 at 0°, 7 at 12°, and 3 at 16°.
- **What's behind that is bigger than the fade: power takes about 5 from the real airplane without its fin, at every α to 16°, and nothing from ours.** I first named our propeller's missing side force as the cause. **The chart doesn't show that,** and the lead's sum by hand gives it 0.2 of the 5. The wash over the body is the better suspect. On paper the two together give a little over half of it (m7-power-on-the-body.md).
- **Both of these were seen in 44a's own range:** its T/qS is 0.31 to 0.41.

## The plan, as written before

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

## The charts, read once by eye, before ours was run

C_n per degree of sideslip × 10,000, half the difference between 8° each way. At zero thrust they're the earlier readings (m7-sideslip-at-full-scale.md).

| α | 0° | 4° | 8° | 12° | 16° | 18° |
| --- | --- | --- | --- | --- | --- | --- |
| With the fin, T/qS 0 | 13 | 10 | 9 | 8 | 8 | 9 |
| With the fin, 0.14 | 11.7 | 11.4 | 8.8 | 6.4 | 7.2 | 11.1 |
| With the fin, 0.30 | 10.9 | 10.4 | 9.1 (6.3) | 7.4 (5.2) | 7.0 | 7.9 |
| Without it, 0 | −6 | −6 | −4 | −2 | +1 | +2 |
| Without it, 0.30 | −11.2 | −10.8 | −9.1 | −7.1 | −4.2 | −1.1 |
| **The fin's, 0** | 19 | 16 | 13 | 10 | 7 | 7 |
| **The fin's, 0.30** | 22.1 | 21.2 | 18.2 (15.4) | 14.5 (12.3) | 11.2 | 9.0 |
| **The gain** | 1.16 | 1.33 | 1.40 (1.18) | 1.45 (1.23) | 1.60 | 1.29 |
| **Less the gain at 0°** | | | | +0.29 (+0.07) | +0.44 | +0.13 |

At 0.30 the whole airplane's C_Y is −118, −110, −108, −102, −103 and −79, and its C_l −22, −17, −12, −15, −21 and −20.

- **In brackets:** at α 8 and 12° the drawn curve for 8° of sideslip passes 0.004 below its own points in figure 13(c). The numbers outside are from the points.
- **The points scatter more than I can misread them.** At α 14°, which isn't in the plan, the fin's is 8.9 at 0.30, under both its neighbors. So 0.3 is a tight limit for this chart.
- **Fixed now, before ours is run:** the points are what's judged. If the curve gives another row of the table, nothing is concluded.
- The propeller costs the whole airplane about 5 at every α to 16° (without its fin, 0.30 against 0), and the fin gains about the same back. That's why the report sees no major effect.

## As run (240)

With no thrust the test gives run 238's numbers, which is its check. Per degree of sideslip × 10,000, at T/qS 0.30:

| α | 0° | 4° | 8° | 12° | 16° | 18° |
| --- | --- | --- | --- | --- | --- | --- |
| The fin's C_n, theirs | 22.1 | 21.2 | 18.2 | 14.5 | 11.2 | 9.0 |
| The fin's C_n, ours | 29.3 | 26.3 | 21.8 | 16.0 | 9.1 | 8.2 |
| The gain, theirs | 1.16 | 1.32 | 1.40 | 1.45 | 1.60 | 1.29 |
| The gain, ours | 1.39 | 1.40 | 1.43 | 1.41 | 1.22 | 1.20 |
| **Theirs over ours, each less its own at 0°** | | | | +0.26 | **+0.61** | **+0.30** |
| Without the fin, theirs | −11.2 | −10.8 | −9.1 | −7.1 | −4.2 | −1.1 |
| Without the fin, ours | −5.2 | −5.0 | −3.4 | −1.6 | +0.7 | +0.8 |
| **The whole airplane, theirs** | 10.9 | 10.4 | 9.1 | 7.4 | 7.0 | 7.9 |
| **The whole airplane, ours** | 24.1 | 21.3 | 18.4 | 14.4 | 9.8 | 9.0 |

**By the table: the second row.** It's met at two of the three, by the points and by the drawn curve alike. At 18° it's met by under 0.02, so one more careful reading could undo it.

**The predictions:**
1. **Theirs between 1.1 and 1.6, and steady within 0.3: failed in part.** It's 1.16 to 1.60, but it moves by 0.44 at 16°.
2. **Ours between 1.3 and 1.7, and steady within 0.1: failed.** It falls to 1.22 and 1.20 at 16 and 18°. I don't know why yet.
3. **The fade holds: failed.**
4. **44a over 0.30: held.** 0.31 at the rudder, 0.34 at 1.5 s and 0.41 at 3 s.

**Seen beside it, not predicted:**
- **R5's limit of 4 for the whole airplane's C_n is met with power only from 16°.** R5 itself is at zero thrust, where it passes.
- **The propeller.** In `aerodynamics.rs` it has a thrust along the airplane, a torque and a gyroscopic moment, and no force across. A real one in sideslip pushes sideways ahead of the center of gravity, which turns the nose away from the wind. The tunnel's difference without a fin
  is −5.2, −4.8, −5.1, −5.1 and −5.2 from 0 to 16°, then −3.1. That also holds whatever power does to the body, so it isn't the propeller's alone.
- **Which way it moves 44a:** the right way. With it our airplane would skid more under power for the same rudder, and the F 172N's 27° against our 7.9° is the miss. At idle it does nothing, or little.

## What I'd suggest

1. **Leave the fade as it is.** The finding is real by the rule, but it's at the chart's own scatter, and mending it alone would make our yaw with power stiffer still, away from the measured.
2. **What power does to the airplane without its fin is the thing to look at next.** (Corrected on 26 December, 18:05 UTC: this said the propeller's side force.) The lead has ordered a paper sum of both parts, the propeller's side force and the wash over the body, for this report's own airplane. No code.
