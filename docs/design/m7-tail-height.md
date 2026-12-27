# M7: the tailplane's height

By Claude2, 27 December 2026, by the lead's order. **Status: accepted by the lead on 27 December, who lifted the hold on the air fit. Nothing in the model changes.** The height goes in after the fit, in a change of its own with Antigravity's review. The sums are `m7-strip-runs/279-tail-height.py`, on the profile's own reference (`m7-strip-reference.py`), and nothing was flown.

## In short

- **The reading holds.** Our tailplane is 0.31 to 0.37 m too low, by three drawings in two handbooks.
- **It's small for the air fit. The fit can go ahead.** None of its nine parameters would take up more than a thirtieth of its own prior's width.
- **It isn't nothing for the rest:** up to half a degree of elevator at the stall, 0.7 to 0.8% of the chord off the stability, and 3 to 4° more before the tail strikes the ground.
- **I found something larger beside it.** The drawing sets the tailplane at −3.6°, and ours is at −1.5°. That's worth about 3° of elevator. The fit doesn't see that either.

## The reading

| Drawing | The tail over the propeller's axis | How its heights check |
| --- | --- | --- |
| **172S, Figure 6-1, page 6-5** (side view, fuselage level, a scale in inches both ways) | **11.7 in** | The axis is 42.3 in over the mains' tires. The printed clearance and 5° ask for 40.8. So it's 4% tall at most |
| 172S, Figure 1-1, page 1-3 (front view) | 9.6 in as drawn, **11.2** by the printed clearance | It's squeezed: its whole cabin is 47 in tall, and page 6-14 prints 48 inside |
| F 172N, Figure 1-1, page 1.2 (side view), by eye | 10.2 in as drawn, **11.4** by its printed height | 2.41 m tall as drawn, 2.68 printed |
| **Ours** | **−2.8 in** | |

- **I trust it to about 1.5 in (4 cm).** The three agree within half an inch once each is held to a printed number. The first is the only one with a scale of its own.
- **Our wing is a little low too:** 28.7 in over the axis, where Figure 6-1 has 31.1. So there are two ways to say how far the tail is out.

| The tail belongs at | Height (z, down) | Higher than ours by |
| --- | --- | --- |
| By the wing: 19.4 in under its mean chord | −0.256 | **0.31 m** |
| By the propeller's axis: 11.7 in over it | −0.317 | **0.37 m** |

**Where ours comes from:** the older flight model's estimate, z +0.05. The airplane as we draw it has −0.20.

## What it does

**The wing's downwash at the tail,** averaged over the tail. The two changes are for the two places above.

| Flaps, C_L | Today | The change |
| --- | --- | --- |
| 0°, 0.3 (fast cruise) | 1.24° | +0.06, +0.07° |
| 0°, 1.0 | 4.14° | +0.19, +0.22° |
| 0°, 1.54 (the stall) | 6.38° | +0.29, +0.34° |
| 10°, 1.73 (the stall) | 7.69° | +0.30, +0.35° |
| 30°, 1.88 (the stall) | 9.35° | +0.29, +0.32° |

**Trimmed, without power:**

| | Today's elevator | The change |
| --- | --- | --- |
| Flaps 0°, C_L 0.3 to 1.0 | 5.5 down to 1.4 up | 0.07 to 0.30° less up |
| **At the stall, flaps 0°** | 9.1° up | **0.44 to 0.51° less up** |
| **At the stall, flaps 10°** | 6.2° up | **0.43 to 0.50° less up** |
| **At the stall, flaps 30°** | 4.2° down | **0.30 to 0.32° further down** |

- **The angle of attack moves by under 0.01°.** The tail has to carry the same load wherever it is, so only the elevator changes.
- **These elevators are the wing's and the tail's alone.** The section's own moment, the body and the stall aren't in the sum, so read the changes and not the totals. On an earlier profile, weakening the elevator by a third moved no row by more than 0.012 u (m7-idle-spins.md). So the elevator isn't what sets our stall speeds.
- **Stability:** the neutral point moves forward by 0.7 to 0.8% of the mean chord.
- **The slipstream:** 3 to 5% less of the tail sits in it. In a climb that's about 1% off the elevator's power.
- **Halving the strips' width** moves no change in these tables by more than 0.05°.

**The tail's strike,** struts out:

| | Our corner today | The corner raised | The drawing's tie-down ring |
| --- | --- | --- | --- |
| Version 1's wheels | 15.1° | 18.3 to 19.0° | 18.5° |
| Version 2's | 12.0° | 15.4 to 16.1° | **15.2°** |

So the ring strikes first, or as good as first, once the tail is at its height. That's the angle gate B would take, and the landing rolls that put our corner under the ground on version 2, at up to 13.5°, would clear.

## Would the air fit take it up?

| The rows | What moves | By |
| --- | --- | --- |
| The stalls | The tail's lift at the stall | 0.0001 of C_L, or under 0.01% of the speed |
| Climbs and the glide | The trimmed airplane's drag up by about 0.5 N, the slipstream's down by 0.3 to 0.5 N | 0.5 N of 920 at most: **0.3 ft/min** |
| Cruise | The same two, 0.4 and 0.3 N | Under 0.05% of the drag |
| Static RPM | Nothing | |

**As the parameters would see it,** if one of them took the whole 0.5 N:

| Parameter | It would move by | Its prior σ |
| --- | --- | --- |
| A3, the body's drag area | 0.0006 m² | 0.15 m² |
| A2, the tail's and fin's profile drag | 0.014 | 0.5 |
| A1, the wing's profile drag | 0.005 | 0.5 |
| A4 and A5, the lift limits | Under 0.0001 | 0.08, 0.15 |
| A6 to A9, the propeller and the engine | Nothing of their own: under 0.1% by way of the drag | 0.05 to 0.15 |

**So the fitted numbers would be the same with the tail at either height,** and mending it later wouldn't ask for another fit. The assessments after the fit do read the elevator, and there it shows.

**What this can't see:** a stalled wing's wake and the body's. The tail nearer to a stalled wing's wake might matter to the stall's depth and to the spins. No row of the fit reads either.

## Two larger things, seen on the way

- **The tailplane's incidence.** Figure 6-1 draws it 3.6° nose-down, and by its hinge line 3.7. Ours is −1.5°, an estimate. I'd trust that reading to 0.5°. Those 2.1° are worth 2.9° of elevator, **about six times what the height does.**
  - **The fit still doesn't need it.** Its note holds the incidence at its estimate because no training row sees it.
  - **In the drag it's a newton of 920 at most,** by hand. The elevator covers the whole tail. So for the same load the tail's strips meet the air at the same angle, and their drag is the same too. Only the elevator's own moment asks the tail for 0.0015 more of C_L.
  - **The idle spins might.** With it the elevator could hold the airplane deeper in the stall. I'd want a printed number before anyone moves it.
- **Which way the wing's wake runs.** Ours leaves along the body. If it left along the air, the downwash at the stall would be about 1.0° less with flaps up and 1.1° less at 30°. The truth is somewhere between. That's three times what the height does, and it's in the approved method.

## What I'd do

1. **The air fit goes ahead on the tail as it is.**
2. **The tail's height is mended afterwards, in a change of its own,** to −0.256 if the wing stays where it is. The air sees the gap to the wing first. It touches the trims, gate B's largest angle and the profile's pinned identity, and it needs Antigravity.
3. **The incidence goes with it,** once there's a source for it.
