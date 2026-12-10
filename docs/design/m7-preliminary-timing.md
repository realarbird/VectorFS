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

## The adapter prototype's tick

Added later the same day. The adapter prototype (m7-adapter-prototype.md) runs M3's systems
and advances the engine, fuel and surfaces every substep, where the harness does them once a
tick. That's the proposal's second question, and this puts a cost on it. The same test now
times the prototype's tick too, coasting the same way. The systems engine's mixture is cut
so it can't relight. Each run also times the legacy engine, fuel and surface rates at the
state four times, which the prototype evaluates once a substep and the harness once a tick.
And it times the legacy model's own contact-mode tick on the systems trainer, coasting from
the prototype's state: four RK4 substeps, each with M3's systems. That's the tick the
adapter would replace.

The VM was noisier than for the first runs: the harness's median moved by up to 40% between
runs. Eight runs, ranges over them. The last six timed the engine rates, and the last two
the legacy tick.

| Tick, coasting at 15 kt | p50 | p95 | p99 |
| --- | --- | --- | --- |
| Harness, smooth asphalt | 241–305 us | 321–417 us | 365–630 us |
| Harness, rough grass | 295–423 us | 344–542 us | 362–988 us |
| Prototype, smooth asphalt | 557–785 us | 595–1 206 us | 621–1 261 us |
| Prototype, rough grass | 619–735 us | 685–959 us | 752–1 032 us |
| Legacy contact mode, smooth asphalt | 1 453–1 502 us | 1 621–1 896 us | 1 651–2 000 us |

Four of the legacy engine, fuel and surface rates take 159–242 us at the median, about 40
to 60 us each (242 in the noisiest run). So the prototype's tick costs about 0.3 to 0.45 ms
more than the harness's. The three extra rates are 0.12 to 0.18 ms of that. The rest is the
systems' prepare, allocate and finish every substep and the probes between them, which
aren't timed separately. Even so, the prototype's tick takes about half the legacy
contact-mode tick it would replace. That tick evaluates the full force model 24 times: four
RK4 stages and two friction relaxations in each of its four substeps.

## The production tick (8 December)

`production_tick_cost` (`ground/taxi.rs`, ignored, written with step 2a and not run until now)
times production's contact tick (`ground::live::advance`, which builds its views of the
aircraft every tick) beside the prototype's, each coasting 10 s from the same state at 15 kt on
smooth asphalt with the engine cut. Release, on the same cloud VM (4 cores of an Intel Xeon at
2.10 GHz), nothing else running, under the heavy-job lease, at the lane's `5a03b97`. Four runs,
ranges over them:

| Tick, coasting at 15 kt, smooth asphalt | p50 | p95 | p99 | Max |
| --- | --- | --- | --- | --- |
| Prototype | 742–773 us | 808–1 075 us | 936–1 227 us | 1 607–3 260 us |
| Production | 787–802 us | 901–1 035 us | 966–1 183 us | 1 159–3 057 us |

Production's tick costs about 45 us more than the prototype's at the median, 6%: the views it
builds every tick. Its p99 is about 1 ms. The prototype's median is at the top of its earlier
range (557–785 us), so this VM's speed varies between sessions by more than production's extra
cost; compare within a run, not across days.

What this doesn't say is unchanged from above: a cloud VM isn't the M4, nothing here is the
whole 120 Hz frame, the solver's own share isn't separated, and allocations aren't counted.
Step 6's measurement (m7-adapter-step6.md, gate 3) is the one that decides, against its
6 ms p99 ceiling and its 0.5 ms solver threshold.

## (f)'s cost per tick (9 December)

Claude2 ran `production_tick_cost` in release, before and after the solver note's (f)
(m7-solver-convergence.md). Before is the lane at `754a7bb`, with the binding as it was. After
is Claude2's `ea3b65f`, with (f) and the lane merged. The setup:

- Claude2's cloud VM: 4 cores of an Intel Xeon at 2.30 GHz.
- Each tree in its own worktree and target directory. The two test binaries were checked to
  differ.
- Nothing else running, started with the load average below 1.
- Four runs each, interleaved.

Both rows change, because (f) went into the prototype too.

Ranges over the four runs, in microseconds:

| Tick, coasting at 15 kt, smooth asphalt | p50 | p95 | p99 | Max |
| --- | --- | --- | --- | --- |
| Prototype, before | 497–523 | 523–594 | 536–656 | 556–1 387 |
| Prototype, (f) | 518–532 | 543–831 | 559–895 | 588–5 804 |
| Production, before | 518–568 | 543–714 | 548–757 | 573–1 377 |
| Production, (f) | 529–541 | 566–713 | 582–749 | 706–2 193 |

Production's median moved by −35, +8, +22 and −6 us from pair to pair, a mean of −3 us. The
before runs alone spread over 50 us. The prototype's moved by −3, +19, +33 and +8 us, a mean of
+14 us, within its own spread before of 27 us. The two large maxima (5.8 ms and 2.2 ms) are
single spikes that didn't repeat. The p99 is under 0.9 ms in every run.

So whatever (f)'s plane costs per tick is below what four 10 s runs on this VM can resolve,
about ±15 us at the median. Production's extra over the prototype, about 10 to 45 us at the
median, is smaller here than on 8 December. Compare within a run, as above. Step 6's
measurement on the M4 still decides.

## Where step()'s time goes (10 December)

Claude2, at the lead's request, after step 6's tick cost (m7-adapter-step6.md, G) came to
about 3.7 ms at the median through `SimulationEngine::step`. That's against about 0.5 to
0.8 ms for production's contact tick and 0.15 to 0.2 ms for an airborne
`dynamics::advance`. This is measurement only. No branch has a code change. The proposal
that follows from it is in m7-tick-cost-proposal.md, for review.

### How

- **The flight.** `m7_tick_cost`'s flight on step 6's tree (`eaf31c0`): the replay gate's taxi
  script from rest (60 s), then its circuit to a stop on the analytic plane. It's flown once
  with the installation (`trainer_m7_ground`) and once with the systems trainer. Each tick is
  counted as a ground tick or an airborne tick by its contact mode after the tick.
- **The timers.** A scratch build of that tree with `Instant` timers around each part of
  `step_with_dt` and `snapshot_with_cost`, and inside the advance's two paths. The build also
  timed `RecordingTerrain`'s three queries, the ISA atmosphere (`isa_with_qnh`) and its
  pressure-altitude inversion (`altitude_from_pressure_with_qnh`). A counting global allocator
  gives allocations and bytes per part. The parts nest, so the terrain and the atmosphere
  rows are inside the step's rows, not added to them. The scratch build isn't committed.
- **Callgrind.** Instruction counts over the installation's first 400 ticks, all on the
  ground, to see what's inside the parts.
- **The machine.** Claude2's cloud VM: 4 vCPUs of an Intel Xeon at 2.30 GHz, in release
  (`debug = "line-tables-only"`), with nothing else running.
- **The runs.** Three runs of the timed build, interleaved with three runs of the clean
  `m7_tick_cost` from the same tree, so the timers' own cost shows.

The clean runs' whole-flight tick, in ms:

| Clean `m7_tick_cost`, three runs | p50 | p95 | p99 | Max |
| --- | --- | --- | --- | --- |
| The installation | 3.680–3.730 | 4.303–4.509 | 4.960–5.306 | 11.1–22.9 |
| The systems trainer | 4.157–4.180 | 4.557–4.839 | 5.139–5.726 | 10.8–21.7 |

The timed build's ground-tick median, 3.76 to 3.79 ms for the installation, is within 2% of
the clean runs' 3.69 to 3.78 ms. So the timers don't change the picture.

### Results

Each cell gives the mean µs per tick, as a range over the three runs, and then allocations
per tick, which were the same in every run.

| Part | Installation, ground | Installation, airborne | Systems trainer, ground | Systems trainer, airborne |
| --- | --- | --- | --- | --- |
| Ticks in the flight | 14 045 | 2 741 | 13 989 | 2 739 |
| **The whole tick** | **3 904–3 979**; 2 427 | **3 315–3 357**; 1 632 | **4 256–4 355**; 3 068 | **3 197–3 276**; 665 |
| Checks before the advance | 20–21; 34 | 20; 34 | 6; 34 | 6; 34 |
| `installation()` and the legacy views | 17–18; 106 | 17–18; 106 | 0; 0 | 0; 0 |
| Sensors before the advance | 1 003–1 020; 214 | 987–996; 184 | 995–1 015; 110 | 975–998; 80 |
| The advance | 756–775; 1 284 | 226–232; 606 | 1 212–1 244; 2 685 | 208–218; 373 |
| The event, the second legacy view and the commit | 6–7; 101 | 6–7; 101 | 1; 0 | 1; 0 |
| The snapshot | 2 100–2 136; 687 | 2 056–2 083; 600 | 2 040–2 087; 237 | 2 006–2 050; 177 |
| … its sensors | 1 002–1 018; 213 | 985–994; 183 | 990–1 011; 109 | 972–993; 79 |
| … its systems frame | 1 053–1 073; 126 | 1 038–1 055; 96 | 1 049–1 074; 126 | 1 033–1 056; 96 |
| … its ground frame | 23–24; 234 | 13; 207 | — | — |
| … its installation, legacy views and state | 18; 113 | 17–18; 113 | 0; 2 | 0; 2 |
| Inside the parts: `RecordingTerrain` | 97–100; 1 099 | 41–42; 412 | 186–192; 2 260 | 40–42; 403 |
| … its samples per tick | 122 | 46 | 251 | 45 |
| Inside the parts: the ISA atmosphere | 3 039–3 088 | 2 915–2 943 | 3 185–3 252 | 2 897–2 958 |
| … its calls per tick | 311 | 301 | 327 | 301 |
| … of which pressure-altitude inversions | 2 814–2 860 | 2 790–2 818 | 2 803–2 864 | 2 772–2 832 |
| … inversions per tick | 6 | 6 | 6 | 6 |

Inside the installation's ground advance (756 to 775 µs), its four substeps together take:

- binding and assembly, 221 to 226 µs;
- the contact solve, 179 to 183 µs;
- the legacy engine, fuel and surface rates, 177 to 181 µs;
- M3's systems, 148 to 151 µs;
- `Tick::new` and the setup, 20 to 22 µs.

The `timing` feature's solve alone is 174 to 178 µs a tick at the mean. In the clean runs it is
0.053 to 0.055 ms at the median, 0.610 to 0.613 ms at p95 and 0.687 to 0.705 ms at p99.

The legacy ground advance on the systems trainer (1 212 to 1 244 µs) breaks down as:

- RK4's 16 derivative evaluations, 695 to 712 µs;
- eight friction relaxations, 347 to 355 µs;
- the systems, about 150 µs.

### What's inside: the pressure-altitude inversion

Callgrind puts 22.5 million instructions in a ground tick of the installation. Of them:

- `fdlibm::ddpow::pow`, the double-double power, takes 73%;
- `atmosphere::isa_with_qnh` takes 66.5%, almost all of it in that `pow`, at about 23 500
  instructions a call;
- the contact solver takes 4.4%.

The ISA atmosphere is about 9.8 µs a call, and it calls `pow` twice: once for the pressure and
once for the viscosity, `pow(t, 1.5)`. Nothing in the workspace reads the viscosity. It's
there to mirror the TypeScript source's `isa()`.

`altitude_from_pressure_with_qnh` inverts the ISA pressure by bisection. Like the source's
`altitudeFromPressure`, it makes 48 halvings of −1 000 to 86 000 m, each evaluating the full
ISA and reading only its pressure. That's about 470 µs an inversion. A tick makes six:

- **Two in each sensor read.** The indicated altitude inverts at QNH and the pressure altitude
  at 1 013.25 hPa. With standard QNH, as in these flights, they're the same inversion.
- **Two in the pitot frame.** `altitude_pressure_rate` repeats the pressure altitude's
  inversion on the same static pressure, and evaluates two constant bounds, `isa(−1 000)` and
  `isa(86 000)`, besides.

Four of the six repeat an input among the last eight inversions. Three are the repeats
within a call above: one in each sensor read and one in the pitot frame. The fourth is the
step's sensor read, at the state and static pressure the previous snapshot read.

So the 2.8 ms a tick outside the physics is almost all these six inversions, about 288
evaluations of the ISA. The same inversions run on both aircraft and in every phase of
flight. The physics' own atmosphere is one full ISA per force evaluation: about 20 a ground
tick for the installation and 36 for the systems trainer, or 0.2 to 0.35 ms.

Two more observations:

- **The step's first sensor read is discarded when the autopilot is off.** That's about 1 ms
  a tick in both of these flights. `Autopilot::update` returns its input without reading the
  frame when it isn't engaged. The read still logs terrain queries for the recording, and its
  error still fails the tick.
- **What's left is small.** `RecordingTerrain` costs about 0.1 ms on the installation's ground
  tick and 0.19 ms on the trainer's. On the analytic plane each sample makes 9 allocations and
  hashes the plane's identity with SHA-256; the world's terrain will cost differently. It
  accounts for 45% of the installation's ground tick allocations and 74% of the trainer's.
  The installation check builds its roughness field once for each rough material, 4 times a
  check. There are 3 checks a tick, plus `Tick::new`'s two builds, for about 0.07 ms. The
  legacy views' clones cost about 15 µs and 300 allocations.

### What it doesn't say

The M4 isn't this VM, the analytic plane isn't the world's terrain, and nothing here renders.
Step 6's gate 3 on the M4 still decides against the 6 ms p99 ceiling. The solver's p95 and p99
are above the design's 0.5 ms expectation. They're the physics' own (four substeps a tick), and
this doesn't separate them by sweep count.
