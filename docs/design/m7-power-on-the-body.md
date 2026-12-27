# M7: what power takes from the airplane without its fin, on paper

By Claude2, 27 December 2026, by the lead's order. **Status: the method and the rule, written before the sum is run.** A paper sum only. No model code.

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

**3. Entry 44a** has T/qS 0.31 to 0.41 and α 15 to 24° in the first 2.5 s after its rudder. The body's part is carried over by the two bodies' volume, 0.86 (m7-strip-profile-revision-2.md), and the propeller's by our own disk, 1.93 m, 1.8 m ahead of the CG. For the sideslip I use one axis only: a steady push from the rudder against a spring, the airplane's own C_n. At 45 kt and α 16° ours is 9.8. That leaves out the roll, the damping and the change of α, so it's only good for the size.

## How it's read, fixed now

| Result | What follows |
| --- | --- |
| The measured loss lies within the two ways' range, to 1, at four of the six α or more | **The two parts explain it.** The lead decides whether it's worth building, after the air fit and on the strips' provider only |
| They give a quarter of it or more at four α or more, but not that | They explain part, and the sum says how much. Building them would mend that part and no more |
| Less than a quarter | It's something else |

**What I expect, not blind,** since I've done it roughly in my head: the propeller 0.25 of the 5, the front of the body 1.5 to 2, and all of the body about 3 at α 0°. So the middle row. **At 16 and 18° "all of the body" should come out smaller than the front alone,** because there the rear steadies the airplane, and the wash makes it steadier.
