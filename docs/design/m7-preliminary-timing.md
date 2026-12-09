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
