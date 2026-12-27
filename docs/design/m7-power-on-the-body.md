# M7: what power takes from the airplane without its fin, on paper

By Claude2, 27 December 2026, by the lead's order. **Status: summed (255), with the lead.** A paper sum only. No model code. The method and the rule were committed at `03b31b90`, before it was run.

## In short

- **The two parts give a little over half of the loss: about 2.8 of the 5.** The propeller's side force is 0.25 of it, as the lead's own sum had it. The wash over the front of the body is 2.5.
- **The wash does less than its speed suggests.** The air in it is faster, but it's also turned toward the propeller's axis, so the body meets it at a smaller sideslip. A slice far back is pushed 1.8 times as hard at full power, not 2.4 times.
- **About 2.4 has no explanation here.**
- **It wouldn't mend 44a.** Its sideslip 2.5 s after the rudder would go from 7.9° to between 9 and 10°, where 27° was flown. **Even an airplane with no stiffness in yaw at all would only reach about 15° in this sum.** So the main cause of that miss isn't here.

## The question

In [NASA TN D-7149](https://ntrs.nasa.gov/citations/19730016341) the airplane without its fin loses about 5 (C_n per degree of sideslip × 10,000) between no thrust and full power, T/qS 0.30. Ours loses nothing (m7-power-on-the-fin.md). Two things could do it: **the propeller's side force,** and **its wash over the body.** The lead asks for both, with a source beside each number, and what they'd do to entry 44a.

| α | 0° | 4° | 8° | 12° | 16° | 18° |
| --- | --- | --- | --- | --- | --- | --- |
| No fin, T/qS 0 | −6 | −6 | −4 | −2 | +1 | +2 |
| No fin, 0.30 | −11.2 | −10.8 | −9.1 | −7.1 | −4.2 | −1.1 |
| **The loss** | **−5.2** | **−4.8** | **−5.1** | **−5.1** | **−5.2** | **−3.1** |

Each number is read to about 0.7, so a loss is good to about 1.

## The numbers, and where they're from

| | Value | From |
| --- | --- | --- |
| Wing area and span | 16.25 m², 11.20 m | D-7149, page 4 |
| Propeller | 2 blades, 2.07 m across | Measured on figure 2(a), whose 8.61 m is 1,199 pixels at 300 dots an inch |
| Blade angle | 20° | D-7149, page 5 |
| Propeller ahead of the moment center | 2.09 m | Measured on figure 2(a) |
| Side force of two blades at 20°, no thrust | 0.094 per radian, on the disk's area | [NACA Report 819](https://ntrs.nasa.gov/citations/19930091896), figure 5, where the 20° curve meets the line of zero thrust |
| Its rise with thrust | f(a) = (1+a)[(1+a) + (1+2a)²] / [1 + (1+2a)²] | The same, equation (1a) |
| The inflow a | [√(1 + 8T_c/π) − 1] / 2, with T_c = thrust / (ρV²D²) | The same, page 2 |
| The slipstream's turn toward the propeller's axis | A = 2a(1+2a) / [1 + (1+2a)²] of the sideslip, plus about 0.02 from the side force | [NACA ARR L4I12a](https://ntrs.nasa.gov/citations/19930092551), equation (8) |
| The body's depth along its length | 27 stations | Measured on figure 2(a) |

**What isn't known:** the propeller's blade width. Report 819's is 0.072 of the diameter at three quarters of the radius. Its side force goes nearly in step with the width, and light propellers are 0.06 to 0.08 there.

## The method

**1. The propeller** pushes sideways ahead of the center of gravity, by Report 819, as a coefficient on the wing's area and span. What counts is the difference between T/qS 0.30 and 0, since the blades were on in both.

**2. The body,** by slender-body theory. A slice of it is pushed sideways by the density, times the air's speed along it, times the speed across it, times how fast its cross-section grows. The cross-section is π/4 times the depth squared, times 1.25 for a body that's nearer to a rounded box than an ellipse. That factor is mine and Estimated: a circle has 1.0 and a square 1.5.

- **In the wash both speeds change.** Far back the speed along it is 1 + 2a of the stream's. By L4I12a the sideslip there is less, by 1 − A. So the push goes up by (1 + 2a)²(1 − A), which is **1.8 at T/qS 0.30 and not 2.4.**
- **Near the propeller it's less,** since the wash speeds up over about one radius: a[1 + x/√(x² + R²)], the actuator disk's own. I let the speed across grow in the same way.
- **The front,** up to the deepest section, is taken as the theory gives it.
- **The rear** doesn't follow the theory: the flow lets go, and it gives only part of what it should. So at each α the rear is *what was measured with no thrust, less the front*. In the wash it's scaled by its own factor.
- **Two ways, because the wash doesn't reach all of the rear at a high α:** *the front alone in the wash,* and *all of the body in it.* The truth is between.

**3. Entry 44a** has T/qS 0.31 to 0.41 and α 15 to 27° in the first 2.5 s after its rudder. The body's part is carried over by the two bodies' volume, 0.86 (m7-strip-profile-revision-2.md), and the propeller's by our own disk, 1.93 m, 1.745 m ahead of the CG. The yaw inertia is that entry's own, 2,999 kg·m².

For the sideslip I use one axis only: a steady push from the rudder against a spring, the airplane's own C_n. At 45 kt and α 16° ours is 9.8. That leaves out the roll, the damping and the change of α, so it's only good for the size.

## How it's read, fixed now

| Result | What follows |
| --- | --- |
| The measured loss lies within the two ways' range, to 1, at four of the six α or more | **The two parts explain it.** The lead decides whether it's worth building, after the air fit and on the strips' provider only |
| They give a quarter of it or more at four α or more, but not that | They explain part, and the sum says how much. Building them would mend that part and no more |
| Less than a quarter | It's something else |

**What I expect, not blind,** since I've done it roughly in my head: the propeller 0.25 of the 5, the front of the body 1.5 to 2, and all of the body about 3 at α 0°. So the middle row. **At 16 and 18° "all of the body" should come out smaller than the front alone,** because there the rear steadies the airplane, and the wash makes it steadier.

## As summed (run 255)

C_n per degree of sideslip × 10,000, between no thrust and T/qS 0.30:

| α | 0° | 4° | 8° | 12° | 16° | 18° |
| --- | --- | --- | --- | --- | --- | --- |
| **Measured** | −5.2 | −4.8 | −5.1 | −5.1 | −5.2 | −3.1 |
| The propeller | −0.25 | −0.25 | −0.25 | −0.25 | −0.25 | −0.25 |
| The front of the body in the wash | −2.5 | −2.5 | −2.5 | −2.5 | −2.5 | −2.5 |
| **Both** | **−2.8, 53%** | −2.8, 58% | −2.8, 54% | −2.8, 54% | −2.8, 53% | −2.8, 89% |
| With the rear in the wash as well | −3.7, 71% | −3.7, 77% | −2.2, 43% | −0.7, 13% | +1.6 | +2.4 |

**By the table: the middle row,** they explain part. It's met at all six α with the front alone. With all of the body in the wash it's met only at 0, 4 and 8°.

- **The front alone fits the shape better.** The measured loss is the same from 0 to 16°, and so is the front's. The rear changes its sign on the way. That would fit a wash that leaves the rear of the body, but the sum doesn't show that it does.
- **How sure the front's number is:** 2.0 to 3.0, by the factor for the section's shape alone. The blade's width moves the propeller's by 0.05.
- **A check on the theory:** for the whole body it gives −15, where −6 is measured. That's the rear letting go, and it's why the rear isn't taken from the theory.
- **What the sum leaves out:** the wash over the wing's roots and the tailplane, and whether a faster flow lets go later on the rear of the body.
- **What I expected:** the propeller and the middle row are right, and so are the rear's sign at 16° and "about 3" at α 0° (3.5). The front came out at 2.5, where I'd said 1.5 to 2.

**A correction to what I was given.** The lead's note put half of the body in the wash at 2.5 times the stream's pressure, which adds 4.5. It took the sideslip in the wash to be the stream's. By L4I12a's equation (8) it's 0.72 of it at T/qS 0.30.

## Entry 44a

| T/qS | The propeller | The front of the body | C_n, 9.8 now | Sideslip at 2.5 s, 7.9° now |
| --- | --- | --- | --- | --- |
| 0.31 | −0.21 | −2.2 | 7.4 | 9.2° |
| 0.38 | −0.24 | −2.6 | 7.0 | 9.5° |
| 0.41 | −0.25 | −2.8 | 6.8 | 9.6° |
| With the whole measured loss | | | 4.6 | 11.0° |
| With no stiffness at all | | | 0 | 14.5° |

**It's one axis, so it's good for the size and no more.** It takes the rudder's push as what gives 7.9° now, and leaves out what the bank and the path do to the sideslip. The airplane has only 2.5 s, and that's too short for the stiffness to decide how far it gets.

**With all of the body in the wash it goes the other way,** to 7.0 to 7.2°, since at α 16° the rear steadies the airplane.

**A mistake of mine, mended.** The first run of this part used a yaw inertia of 2,700 and an arm of 1.80 m, typed without looking them up (its text is at `ff886967`). With the entry's own, the angles above are 0.2 to 0.5° smaller, and the last is 1.1° smaller. Nothing it says has changed.

**So for 27° in 2.5 s something else has to differ:** a stronger rudder in the wash, less inertia, or less of the turn lost to the roll. I haven't looked at any of the three here.

## What I'd suggest

**Don't build it now.** The propeller's part is too small to matter. The body's is worth 2 to 3, but it rests on a theory and a factor of mine, and it leaves nearly half unexplained. If it's wanted later, after the air fit, the measured −5 on T/qS is a better source than this sum, and it goes on the strips' provider only.
