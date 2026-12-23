# M7: three changes to the strips' data, and which of them the air fit must wait for

The lead, 23 December 2026. **Status: a plan for review, its one measurement run.** Nothing in the profile, the model or a gate
changes here. **The result: the air fit has to wait for the twist alone.**

Claude2's comparison with NASA's rotary balance (m7-strip-rotary-balance.md, on its branch) proposes three changes, "decided
before the air file is frozen":
1. the wing's drag past the stall from a measurement, in place of our estimate;
2. a yaw resistance for the turning fuselage;
3. the wing's twist.

This note says how each would be done, from which source, and in what order. It also asks a question that the proposal didn't:
**does the air fit read any of them?** The fit's 40 rows are stalls, climbs, level speeds, RPMs, fuel flows and a glide, all in steady,
straight flight. A change that moves no row can be made after the fit without fitting again.

## The measurement

An ignored test, `the_rows_beside_the_proposed_changes` in `strips/fit/runs.rs`. It predicts the 40 rows at the estimates, then again
with each change below, and prints each row's move in units of that row's own u. **It compares the model with itself.** It prints no
observation and no residual, so it says nothing about how well the model fits.

| Version | What changes |
| --- | --- |
| Drag, low | The wing's drag at 20.5° is 0.30, NACA TN 3361's 0012 at 20°, not our 0.12 |
| Drag, high | The wing's drag at 20.5° is the one that makes its chordwise force +0.05, the 0012's, at our own lift: 0.48 |
| Twist | The wing's incidence runs linearly from +2° at the root to −1° at the tip |

- **In both drag versions** the lift and the moment stand. From the lift's peak to 20.5° the chordwise force runs linearly. From there to
  90° the drag is Viterna-Corrigan's as now, only started from the new value.
- **The yaw resistance isn't run,** because the model has no place for it yet. It acts on yaw and sideslip rates, and none of the 40 rows
  turns or yaws.

**The rule, frozen now:** a change is one the fit doesn't read if every row moves by less than 0.05 u. The fit doesn't have to wait
for such a change. Any other change is decided before the real fit runs.

### Predictions, before the run

1. **Drag, both versions:** every row but the three stalls is identical to the bit, since no strip is past its peak in them. The stalls
   move by less than 0.05 u, which is 0.15 KCAS.
2. **Twist:** the stalls come 0.5 to 1.5 KCAS faster, 0.2 to 0.5 u. The level speeds move by up to 0.5 KTAS, 0.5 u. The climbs
   move by less than 0.15 u.
3. **So the fit has to wait for the twist alone.**

### The result

Run once at `4650e07d`; its output was committed unread (`docs/design/m7-calibration-runs/19-rows-beside-profile-changes.txt`).

| Version | Rows identical to the bit | The largest move | The fit reads it? |
| --- | --- | --- | --- |
| Drag, low | 37 of 40 | 0.006 u, the stall at flaps 30 | No |
| Drag, high | 37 of 40 | 0.013 u, the same | No |
| Twist | 1 of 40, the static RPM | **0.28 u**, the same | **Yes** |

| Prediction | Held? |
| --- | --- |
| 1. The drag moves only the stalls, by less than 0.05 u | **Yes.** They come up to 0.04 KCAS slower |
| 2. The twist: stalls 0.5 to 1.5 KCAS faster | **Yes:** 0.70 to 0.83 |
| Level speeds by up to 0.5 KTAS | **Yes:** at most 0.22, slower |
| Climbs by less than 0.15 u | **Not at altitude:** 0.17 u at 10,000 ft and 0.19 at 12,000 |
| 3. The fit has to wait for the twist alone | **Yes,** by the rule |

I made no prediction for the glide. The twist improves it by 0.06 u.

**What this doesn't show.** It's measured at the estimates, and the fit moves away from them. The drag's margin is about four times under the
rule, so I don't expect that to matter, but the real run's report should repeat the drag versions at its answer. The spins and slice 2's
gates do read the drag, so they still have to wait for it.

## Each change

### 1. The drag past the stall

**One number may be enough.** The profile runs Viterna-Corrigan from the last measured lift, 1.14 at 20.5°, with an estimated drag
there. That method leaves the section a chordwise force of (B2 − A2) cos²α, and only B2 depends on the starting drag:

| Starting drag at 20.5° | Chordwise force at 20.5, 32, 45 and 60°, positive aft |
| --- | --- |
| 0.12, ours | −0.28, −0.23, −0.16, −0.08 |
| 0.30, the 0012's drag | −0.12, −0.10, −0.07, −0.03 |
| 0.48, the 0012's chordwise force | +0.05, +0.04, +0.03, +0.01 |
| *Measured, the 0012 (TN 3361)* | *+0.05, +0.05, +0.01, −0.02* |

So the method isn't at fault. Started from a measured chordwise force, it follows the measurement to 60°. I'd keep the method and change
its starting point, not replace the table.

**What has to be settled is the 2412's own value,** which is somewhere from 0.12 to 0.48. The 0012 has lost most of its lift by 20°
(0.69), and ours hasn't (1.14), so the 0012's drag can't be taken as it is.
- **A better source:** SERI/STR-217-2559 (Ostowari and Naik, 1985) measured the NACA 4412 to 110° at Reynolds numbers to
  1.0 × 10⁶, with a section model and at aspect ratios 6, 9 and 12. It's cambered and 12% thick, as the 2412 is. It also measures what
  the aspect ratio does, which the profile's item 4 has no source for.
- **To do:** read its 4412 curves twice, as the profile's own charts were read, then propose the starting drag and its range.

### 2. The turning fuselage

- **A source on the forces:** NASA TR R-29 (Polhamus, 1959), "Effect of Flow Incidence and Reynolds Number on Low-Speed Aerodynamic
  Characteristics of Several Noncircular Cylinders With Applications to Directional Stability and Spinning". It measured fuselage-like
  cross sections broadside to the flow, and applies them to a spinning body by the crossflow method.
- **The shape:** the loft's own fuselage depth and width along its length, cut into stations. Each station's force comes from the air's
  velocity across it, the turn included, so the resistance to yaw follows and isn't a separate number.
- **It's new physics in the body element,** so it needs its own note, with gates before code: zero at no crossflow, symmetric left and right, no
  energy added, and no double counting with the body drag (A3), which the fit moves.
- **The last point can reach the fit.** If the crossflow force also acts in pitch, it would add drag at an angle of attack, and the
  rows would see it. The note has to say which, and rerun this measurement.
- **The rotary balance stays the check.** Nothing is fitted to it.

### 3. The twist

- **It needs a figure for the 172 that one of us has read.** What we have is second hand: a search result quotes Cessna's structural repair
  manual as giving 3°37' for the 172. NASA's model B has 3°, from +1.5° at the root to −1.5° at the tip, but the report doesn't name
  the airplane.
- **The user might have it:** the twist check is in the repair manual's wing chapter. I'd ask for that page with the handbook pages they're
  already looking for.
- **If no source comes,** the choices are model B's 3° marked Estimated, or none, as now. That's a question for the review.
- It moves the trims and the stall, so every gate of slice 2 that evaluates the profile reruns.

## The order

1. The measurement: done. The fit waits for the twist.
2. The twist's source, then a decision on it. **After that nothing here holds up the real
   air fit,** if question 1 is answered yes. Its other conditions stand (D1 to D7 ruled on, the handbook's pages, the selection's hash).
3. The 4412's curves, then the drag's proposal. It can go on beside the fit.
4. The fuselage's note, the same.
5. One revision of the profile with everything approved, then slice 2's gates once (m7-calibration-gates-rerun.md), the rotary balance
   comparison, and the spins that don't stop.

**The spins are judged by flying them,** not by the rotary balance. Nothing here promises that they'll stop.

## Questions for the review

1. **The rule:** may the real air fit run without waiting for a change that moves no row by 0.05 u?
2. **The drag:** keep Viterna-Corrigan and measure its starting drag, in place of a new table?
3. **The twist:** with no source on the 172's own, 3° marked Estimated, or none?
4. **The fuselage:** a crossflow force on the loft's stations, in its own note?
