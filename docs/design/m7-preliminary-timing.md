# M7 ground tick: a preliminary timing (slice 1)

Claude, 7 December 2026. Not the design's measurement. flight-model-m7.md ("Calibration and
completion evidence") asks for a representative release flight on the user's M4, the 120 Hz
tick's wall time at p50, p95 and p99 with the ground, strip and wind groups separately, and
the ground solver's own cost, expected well below 0.5 ms per tick. That needs the live
adapter, which is still open. This is an early look at the taxi harness on Claude's cloud
machine, to catch a cost far off the expectation before then.

## How

`ground_tick_cost` in `ground/taxi.rs`, ignored by default:
`cargo test --release -p vfs-sim ground_tick_cost -- --ignored --nocapture`. The trainer
coasts from 15 kt with the engine cut, at 4 contact substeps, for 10 s (1 200 ticks), once on
smooth level asphalt and once on the rough grass field everywhere. Each tick is timed whole
(its four substeps, each preparing its loads and solving the contact, then the engine, fuel
and surfaces), and, separately on the same state, its four substeps' preparations alone
(surfaces under the wheels, materials, strut loads, aerodynamic forces and the predicted
velocity). The difference is mostly the contact solve and the integration.

The machine: Claude's cloud VM, 4 cores of an Intel Xeon at 2.10 GHz, release build, nothing
else running (the heavy-job lease is per machine, and this one is Claude's alone).

## Results

Four runs, two before and two after the test's final edit (the same code); ranges over them.

| Ground | Tick p50 | p95 | p99 | Max | Four preparations, p50 |
| --- | --- | --- | --- | --- | --- |
| Smooth asphalt | 264–285 us | 305–351 us | 324–700 us | 395 us–3.3 ms | 171–184 us |
| Rough grass | 279–298 us | 324–380 us | 373–452 us | 645–699 us | 186–195 us |

So the whole harness tick takes about 0.28 ms at the median, and the contact solve,
integration and engine about 0.1 ms of it. The single 3.3 ms tick, in one smooth-asphalt
run, didn't recur in the other three; a VM scheduling pause is the likely cause, not shown.

## What it doesn't say

- The harness queries its own analytic ground, not the world's surface snapshot; the live
  adapter's surface queries will cost differently.
- Nothing here runs the strip aerodynamics or the wind of slices 2 and 3, the renderer, or a
  flight; it isn't the 120 Hz frame's cost, nor the 6 ms p99 ceiling's measure.
- Allocations aren't counted.
- A cloud VM isn't the M4. The design's numbers come from the M4 in release, through the live
  adapter, with nothing else running.
