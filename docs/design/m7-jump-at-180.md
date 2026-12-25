# M7: the solver's jump when the air comes from straight behind

By Claude2, 25 December 2026, by the lead's word. **Status: the cause is found by reading the code. The measurements and predictions are fixed here before they're run. No solver code is written, and nothing in the model changes.**

**In short:** when a surface's air comes from behind and crosses 180°, our solver takes that surface from lifting its hardest one way to lifting its hardest the other way, at once. A real one lifts almost nothing there. It was seen first in the fin (m7-strip-profile-revision-2.md, "As coded"), and then in the wing (runs 183 and 184). It's older than the second profile revision.

## Where it comes from

For each strip the solver needs the circulation, which sets the wake and what the strips do to each other. It takes it from a straight line (`strips/solve.rs`, `linearize` and `bounded`; m7-strip-b.md):

- **The line is the lift slope times the angle, held between the section's greatest and least c_l.** The angle runs from −180° to +180°.
- **Past the stall the line is always at a limit.** At 30° that's fair, since the section still lifts nearly that much. At 179° the line still says "greatest", +1.56 on the wing, and at −179° it says "least", −1.07. The section's own table says 0 at both.
- **So the circulation jumps by the whole range as the angle crosses 180°.** The wake jumps with it, and the wake turns the air at the other strips, which read their forces from the table at the new angle. That's the step in the force.

**It isn't a second solution.** m7-strip-b.md proves that this equation always has exactly one, and run 177 found no second one in 2.1 million solves. The equation itself changes at 180°.

**It's wrong over a wider range than the jump.** From 90 to 180° the section's real lift is the other way from the line's, so the wake has the wrong sign there. That's smooth, so no gate for jumps sees it. I say it here because any repair has to choose what the circulation does past 90°.

## Who reaches it

- **On the ground: any wind from the rear half.** The air crosses 180° on the wing when the wing's own incidence, the airplane's pitch and any rise in the air add up to nothing along the wind. Our wing's inner half is set at +1.5° and its tip at −1.5°. A parked airplane's pitch is within a few degrees of level, so it's close by.
- **Taxiing downwind** reaches it as long as the wind is faster than the taxi. Slower than that, the air comes from ahead.
- **In the air** only a tailslide or a tumble does. A flat spin's inner wing passes 90° but not 180° at the rates a tunnel has seen.

## What I measure

**Run 189, a report in the test code.** The harness's own strips on today's profile with the second revision's tables, controls at 0, the propeller giving no thrust, 1.33 m up. Wind level at 10, 25 and 40 kt from every 5° around. The pitch goes from −4 to +6° in steps of 0.01°, 1,000 steps for each wind.

1. **Every step of over 5 N or 5 N m at 25 kt,** the bar scaled by the wind's square at the others, and the pitch it's at. A smooth change over 0.01° should be under that: the whole wing's lift moves by about 0.6 N.
2. **Two sizes for each:** with the wake's memory held, which is what one tick does, and with the memory settled, which is what the airplane goes to over the next second or so.
3. **For the whole airplane:** the force in N, and the roll, pitch and yaw in N m about the CG.
4. **Where a parked airplane sits:** the live airplane on its wheels, left alone for 10 s in still air at full and light fuel, its pitch read and marked on the map.

**What the size is measured against:** the airplane weighs 11.3 kN at full fuel, and its main wheels are 1.22 m from the middle, so about 13.8 kN m of roll would lift one.

**Predictions:**

1. **No step in any wind from within 85° of the nose.**
2. **At 25 kt the largest single step in roll is 600 to 1,200 N m,** 4 to 9% of what lifts a wheel, and it comes with the wind within 30° of straight behind. By hand from run 184: one half gains 0.30 in c_l and the other loses 0.22.
3. **The largest step in force at 25 kt is under 300 N.** The two halves mostly cancel.
4. **The size goes with the square of the wind,** and the pitch it's at doesn't move with the wind.
5. **The parked airplane sits within 1° of a step** for at least half of the wind directions from behind.
6. **Settling the memory adds less than half again to the force and the roll,** and more than that to the yaw, because the fin feels the wing's wake.

| Result | What follows |
| --- | --- |
| The roll step at 25 kt is under 1% of 13.8 kN m, or no parked attitude is within 1° of one | It's a flaw to list. It needn't come before the section past 90° |
| It's larger, and a parked airplane reaches it | It's repaired before any strips' airplane is released on the ground, and before that section |

## Ways to repair it

None is chosen here. **The proof that there's one solution holds for any limits, as long as they're set by the oncoming air alone** and don't depend on the answer. So each way below keeps it.

| | What it does past 90° | For | Against |
| --- | --- | --- | --- |
| **A. Fade the limits** | Both limits shrink smoothly from full at 90° to nothing at 180° | Smallest change. Continuous at 180°. Nothing with its air within 90° of ahead moves by a bit | The wake keeps its wrong sign from 90 to 180°, only weaker. The fade's shape has no source |
| **B. The table's own lift** | From 90 to 180° the circulation is the section's c_l at the oncoming angle | Right sign and size, and continuous at 180° | At 90° the line is at its limit and the table near 0, so the jump moves to 90° unless it's blended there. Spins reach 90° |
| **C. A backward wing's line** | Near 180° the line starts again from the backward no-lift angle, with its own slope and limits | The nearest to the physics | The wake still trails toward the tail, where in a tailwind it goes the other way. Needs TN 3361's numbers first |
| **D. Leave it** | – | No work | A parked airplane gets a kick each time a gust crosses the angle |

**I'd look at A first, and at B if A's wrong sign shows up in anything we can check.** I'd want the measurements before saying more.

**Gates for whichever is chosen:**

| | Gate | Passes if |
| --- | --- | --- |
| J1 | Nothing in front moves | Every state in gate W's cases and P1 to P8 whose strips all have their air within 90° of ahead is the same to the bit |
| J2 | The solver | Gates E item 5, B1 and B2, on the grid and at the stops |
| J3 | No jumps | Run 189's map again: no step over 5 N or 5 N m at 25 kt. And R7's own test passes on the fin |
| J4 | Mirror | R2, every state to rounding, the 18 of α 60 to 90° at no sideslip included. **They fail today** |
| J5 | Its own mutation | With the repair cut out, J3 fails |
| J6 | The cost | The tick's 99th percentile is within 5% of today's |
