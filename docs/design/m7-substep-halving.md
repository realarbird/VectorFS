# M7 contact substep halving (slice 1)

Claude, 7 December 2026. Test-only, like the rest of M7. This is the fifth of slice 1's
ground gates (flight-model-m7.md, "Ground acceptance before tuning"): halving the contact
step from 1/480 to 1/960 s in a test-only harness changes stopping distance and ground-roll
time by no more than 2%, with no production adaptive timestep and no change to the legacy
120 Hz contract. The 2% was frozen in the design; the two runs below were defined here
before either was run, and no input was changed after a result. Antigravity reviews it.

## The measurement

`ground/taxi.rs`'s harness ([static hold](m7-static-hold.md)) on level asphalt at 40 N
75 W, the trainer with full fuel, no wind. The harness ticks at 120 Hz as before; only the
number of contact substeps in a tick changes, four (1/480 s) or eight (1/960 s). The engine,
fuel and control surfaces still advance once a tick from the legacy derivatives. Each run is
made whole at each step, from the same state at rest.

**Stopping distance.** Brought straight to 30 kt (the highest speed of slice 1's other
ground gates) under the steering gate's proportional-integral throttle hold, 25 s from
rest; then the engine cut (throttle closed, shaft stopped) and both brakes full, pedals
neutral. The distance is the CG's path over the ground from the brakes' application until
its ground speed first falls below 0.05 m/s; the time to that point is reported too.

**Ground-roll time.** From rest, both brakes full: 5 s at the harness's idle (a tenth of
full throttle), then full throttle against the brakes for 5 s (the POH short-field
technique, as the legacy acceptance test runs it, flaps up here); then the brakes released,
pedals and elevator neutral. The time is from the release until the ground speed first
reaches 51 kt, the POH lift-off speed; the distance to that point is reported too, and
whether any wheel left the ground first.

The gate: the stopping distance and the ground-roll time at 1/960 s each within 2% of its
value at 1/480 s, and every substep of every run inside the residual gate. The stopping time
and the ground-roll distance are reported, not gated.

## Results

| Run | Substeps | Distance | Time | Across | Largest residual |
| --- | --- | --- | --- | --- | --- |
| Stopping from 30 kt | 4 | 78.852775 m | 10.274834 s | 0.005 m | 1.7e-9 m/s |
| Stopping from 30 kt | 8 | 78.853110 m | 10.274912 s | 0.005 m | 1.6e-9 m/s |
| Ground roll to 51 kt | 4 | 238.071535 m | 18.549532 s | 13.627 m | 8.9e-12 m/s |
| Ground roll to 51 kt | 8 | 238.071993 m | 18.549560 s | 13.513 m | 8.9e-12 m/s |

Halving the step lengthens the stopping distance by 4.2e-6 of itself (0.3 mm) and the
ground-roll time by 1.5e-6 (0.03 ms), against the gate's 2e-2; the stopping time and the
ground-roll distance move by 7.6e-6 and 1.9e-6. The distances and times here are at the
crossings, the last tick taken as linear in speed: at the tick's resolution, as the runs
were defined, both steps cross in the same tick (1 233 ticks to stop, 2 226 to 51 kt), so
the changes read as zero. No wheel leaves the ground in either roll.

The changes are this small because the contact here is mostly a bounded force held over many
substeps: the brakes slip at their kinetic limit and the tyres roll without slipping, and
the trapezoidal pose and endpoint impulses integrate that closely at either step. The
most sensitive number is the roll's drift across its line, 0.8% apart: with the pedals
neutral the trainer drifts 13.6 m to the side in 238 m (likely the propeller's yaw, as in
the static hold's slide; not traced), an unconstrained heading in which small differences
accumulate. It is reported, not gated; a
pilot would hold the line with the rudder.

For scale only, not a calibration: the POH gives a 293 m (960 ft) ground roll to lift-off
at 51 KIAS with 10 degrees of flaps and the short-field technique, which the legacy
acceptance test checks; this run, flaps up and judged by ground speed, reaches 51 kt in
238 m.

Nothing in production changes, and M7 is still test-only: the integrator's `tick` keeps
four substeps, and `tick_with` takes the count as a constant for this harness. Four
substeps make the step `1 / (120 * 4)`, exactly 1/480, so the policy's arithmetic is the
same as before, and every earlier ground result reprints unchanged. There is no adaptive
step, and the legacy 120 Hz contract is untouched.

A mutation is caught: the brake impulse left at the 1/480 s step's value (not scaled with
the substep) shortens the halved stop by 46%.

## Not covered

Grass and the other materials, roughness and bumps (a bump's response may be more
sensitive to the step than these smooth runs), and turns at speed.
