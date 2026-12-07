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

Not yet run.
