# M7 nosewheel steering and shimmy (slice 1)

Claude, 7 December 2026. Test-only, like the rest of M7. These are the second and third of
slice 1's ground gates (flight-model-m7.md, "Nose-wheel steering"). At 5 kt on smooth
asphalt, full pedal each way turns the CG on 7 to 12 m without brakes and on 2 to 5 m with
the inside brake, the brake taking at least a quarter off the radius. At 0, 5, 15 and 30 kt a
five degree kick to the nosewheel with the pedals neutral dies away without shimmy. The
windows were frozen in the design before any of this ran, and no input was changed after a
result. Antigravity reviews it.

## The measurement

`ground/taxi.rs`'s harness ([static hold](m7-static-hold.md)) on the level analytic plane
at 40 N 75 W, which resolves to asphalt (the harness applies no roughness), the trainer with
full fuel. From rest, a proportional-integral hold on the throttle keeps the CG at 5 kt
(about the straight taxi's 0.124 from m7-profile-revision.md, which it also starts from):
20 s straight, then
full pedal with the inside brake at its command, 30 s to settle, and the CG's path over the
last 20 s fitted by a circle (Kåsa's algebraic fit). The gate takes "the inside brake" as
the full brake command on the main inside the turn. The pedals ramp the linkage at its
60 degrees a second.

## Results

| Pedal | Inside brake | CG radius | Off the circle | Nosewheel | Linkage |
| --- | --- | --- | --- | --- | --- |
| Full right | none | 10.268 m | 3e-5 m | 9.15 deg | 10 deg |
| Full right | full | 4.592 m (-55%) | 4e-4 m | 19.84 deg | 10 deg |
| Full left | none | 10.228 m | 3e-5 m | -9.19 deg | -10 deg |
| Full left | full | 4.357 m (-57%) | 4e-4 m | -20.81 deg | -10 deg |

Every turn goes the pedal's way, holds 5 kt to within 0.001%, and every substep solves to
1e-10 m/s or better (gate 1e-6). No tyre slides and the caster never reaches its 30 degree
stop; the braked main's brake slips throughout (the wheel keeps rolling, braked within its
kinetic limit). Right and left differ by 0.4% without brakes and 5% with them, the left
turns tighter; the asymmetry was not traced (the propeller's slipstream and torque, which the
legacy evaluator carries, are the likely source).

The quasi-static estimate in m7-profile-revision.md gave 8.87 degrees and 10.58 m for the
free turn, from the spring against the trail's alignment alone; the integrated turn settles
at 9.15 degrees and 10.27 m. That estimate is a consistency check, as the revision says, and
the 0.3 m between them was not traced. The 9.4 m `wheelbase / tan(10 degrees)` reference is
the linkage's angle with no alignment.

With the inside brake the nosewheel castors past the linkage's 10 degrees: the brake's yaw
moment is held by the nose tyre's lateral force, which at the 0.08 m trail turns the caster
further in against the linkage's spring and its 20 N m limiter. A sweep of the brake command
(the ignored test `five_knot_turns_over_the_inside_brake`) shows the radius falling steadily
with it:

| Inside brake | 0 | 0.1 | 0.2 | 0.3 | 0.5 | 0.75 | 1 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Right, m | 10.268 | 9.820 | 9.412 | 9.037 | 8.372 | 6.989 | 4.592 |
| Left, m | 10.228 | 9.772 | 9.356 | 8.974 | 8.300 | 6.558 | 4.357 |
| Nosewheel right, deg | 9.15 | 9.56 | 9.97 | 10.38 | 11.18 | 13.32 | 19.84 |

The throttle the hold settles at rises from 0.123 without brakes to about 0.43 with the full
inside brake.

Two mutations are caught: the brakes swapped between the mains (the full "inside" brake on
the outside wheel turns the aircraft against its pedal) and the linkage's sign flipped.

## Shimmy

`kick` in the same harness: straight at 5, 15 or 30 kt under the same throttle hold with the
pedals neutral (at 0 kt parked on full brakes at idle), and after 30 s the caster set off
where it had settled, then 10 s more. The gate: a five degree kick either way decays to 10% of
itself within 5 s; the test also takes "no sustained or growing oscillation" as under 1% over
the last 2.5 s. Each 0.5 s window's largest angle off the settled one, from the kick:

| Speed | First 0.5 s | 0.5-1 s | 1-1.5 s | 1.5-2 s | 5-10 s |
| --- | --- | --- | --- | --- | --- |
| 5 kt | 4.31 deg | 0.003 | 0.001 | 0.000 | 0.001 |
| 15 kt | 4.33 deg | 0.018 | 0.007 | 0.003 | under 0.001 |
| 30 kt | 4.39 deg | 0.008 | 0.003 | 0.001 | under 0.001 |

Each way alike to the thousandth of a degree; residuals 1e-10 to 3e-9 m/s. The kick is gone
within half a second, which says more about the model than about shimmy: a tyre that
holds (static friction, no slip angle) drags its castering wheel back into line within about
a trail's length of rolling, a time of trail over speed (31 ms at 5 kt). Shimmy needs the
tyre's lateral give, a relaxation length, which this contact doesn't have; so the gate shows
the integrator and the linkage bring in no oscillation of their own, not a shimmy margin.
A tyre model with lateral compliance would need this gate again.

Each stop: kicked from 25 degrees towards it at 40 rad/s, at 5, 15 and 30 kt either way, the
stop takes an impulse in the first tick, the caster never passes 30 degrees, and from 5 s on
it stays within 0.002 degree of where it had settled (0.0016 at 5 kt, 0.0008 at 15, 0.0001
at 30); residuals up to 3e-8 m/s. The stop stops the caster dead. Traced at 5 kt, the caster
reaches it in the kick's second substep, that substep's contact work is -182 J, and by the
tick's end the tyre's alignment is turning it back at 1.5 rad/s from 29.8 degrees.

As first written the stop reflected the caster: the trapezoidal step bounds the angle at the
substep's end, so a caster arriving at w left at up to -w (traced at 5 kt, met at 36 rad/s,
left at -28, -44 J). The energy gate then found a caster held on its stop chattering off it,
and the stop was revised to stop the caster and hold the angle at the stop
([revision](m7-contact-integrator.md#caster-stop-revision-claude-7-december-2026)). The
other results here are the same under both to the digits shown: no steering run reaches the
stop, and solves without an active stop are unchanged bit for bit.

Parked, a five degree kick either way stays at five degrees (a stationary tyre may hold the
wheel off centre; the design asks for no forced recentring), and a kick of 3 rad/s turns the
caster about 0.65 degree before the tyre holds it; the aircraft never moves faster than
0.9 mm/s and nothing grows.

Mutations caught: the trail cut to a tenth (a stop kick fails to solve, and a rolling kick
misses the 10% gate) and the stop removed (the caster passes its limit and the integrator
refuses the state).

## Not covered

Steering at 15 and 30 kt, roughness, anything on grass, and shimmy with a compliant tyre.
These windows are engineering estimates pending independent handling review, not handbook
rows.
