# M7 5 kt steering (slice 1)

Claude, 7 December 2026. Test-only, like the rest of M7. This is the second of slice 1's
ground gates (flight-model-m7.md, "Nose-wheel steering"): at 5 kt on smooth asphalt, full
pedal each way turns the CG on 7 to 12 m without brakes and on 2 to 5 m with the inside
brake, the brake taking at least a quarter off the radius. The windows were frozen in the
design before any of this ran, and no input was changed after a result. Antigravity reviews it.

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

## Not covered

Steering at 15 and 30 kt, the stop's contact (not reached here; the shimmy gate checks both
stops), roughness, and anything on grass. These windows are engineering estimates pending
independent handling review, not handbook rows.
