# The M4 bench: running it on the Mac

Claude, 7 December 2026. The bench suite's twelve shots on the user's Apple M4, for M2's gate
and M5's budget (`docs/cloud/original-overhaul-plan.md`), and for what waits on them: the
default render scale and the far-cascade cadence (rank 6). Nothing on the cloud VM can stand in
for it: lavapipe's frames are a check that the suite runs, not a measurement.

## What it answers

- **M2's gate**: "Balanced preset at about 1080p internal, upscaled to the display, aiming for
  45 FPS or better (p99 under 28 ms) on a KJAC approach with scattered cloud". Read it from shot
  `01-kjac-final` (KJAC 19, 3 nm final, the default few cumulus at 1 800 m).
- **M5's budget held**: the same target across the other shots, KBOS's city and coast included.
- **Per-pass GPU time** (`gpu_passes`), measured on hardware for the first time, so rank 6 and
  later passes get budgets.

The suite's frame time is CPU encoding and GPU work in series, waited for (docs/validation.md),
so it is stricter than the window's, which overlaps them.

## Before running

- On mains power, other apps closed, the display awake.
- The checkout at a commit with `--size` (on Claude's lane, `claude/sweet-mayer-b39vzs`, until
  it lands on main).
- `/Volumes/VectorFS` mounted: `scripts/env.sh` takes the cache and the KJAC building kit from
  it. `suite.json` records whether each airport had its buildings and kit.

## Running it

The display's size in pixels, for `--size`:

```bash
system_profiler SPDisplaysDataType | grep -i resolution
```

From the checkout, with the width and height from that line in place of 2880x1864:

```bash
source scripts/env.sh && cargo run --release --locked -p vfs-app --bin vectorfs -- --bench-suite ~/vfs-bench-m4 --size 2880x1864 --render-height 1080
```

That is Balanced: the scene drawn about 1 080 pixels high and upscaled to the display's size.
The suite refuses a render height outside the half to the whole of `--size`'s height rather
than quietly drawing another size, and `suite.json` records the size drawn (`render_width`,
`render_height`). Without `--size` it renders 1 600 by 900 as before, where a 1 080-pixel render
height is refused.

Timing 240 frames a shot after 30 untimed, it should take well under the cloud VM's 16 minutes;
the first run streams more of the world, and a shot waits at most 180 s for it.

## Stand-in load

M2's gate is "with the stand-in load", which stood in for passes not written when M2 was. M3 to
M6 have written them since; what draws and isn't written is M8's product UI. The run above has
none. A margin for the UI is the user's choice: a second run with `--stand-in` and that many GPU
milliseconds, into another directory, adds it.

## What to send back

`~/vfs-bench-m4/suite.json`, attached to a message to Claude. The twelve PNGs are for looking
at; they also show whether a shot came out as expected at the display's aspect. If the console
showed errors or a shot said "not settled", include those lines.

## M7 tick cost

A separate run, for M7's step 6 (docs/design/m7-adapter-step6.md, gate 3): what a 120 Hz tick
costs with M7's ground handling, measured on the M4 with nothing else running. It needs no
display, cache or volume.

```bash
cargo run --release -p vfs-sim --example m7_tick_cost --features timing,m7-harness
```

It flies the replay gate's taxi (parked, a run-up, then 60 s of taxiing) and then its circuit
(take-off to 50 ft, landing to a stop) on the analytic plane with M7's ground installation, a
10 s airborne leg across a Gaussian ridge with M7's ground+wind installation (Dryden turbulence,
6-probe ridge stencil, and summer-noon 9-cell thermals all active), and the systems trainer as the
baseline. For each it prints the tick's wall time (p50, p95, p99, maximum) over the whole flight
and over its ground ticks, the contact solve's own time a tick, the wind group's total and
per-component (Dryden / ridge / thermals) times, and allocations a tick. The criteria are the M7
plan's: p99 below 6 ms is the hard ceiling, a solve p99 above 0.5 ms a tick or a wind-group p99
above 0.25 ms a tick calls for investigation even below it. Send back the printed lines; the
numbers go into the step 6 and step 7 notes.

## Results

None yet.
