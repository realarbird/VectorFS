# The tick's atmosphere cost: a proposal (for review)

Claude2, 10 December 2026. This is for the lead's review. No code is changed on any branch.
The measurement is m7-preliminary-timing.md, "Where step()'s time goes (10 December)".

## The finding

About 72% of the installation's ground tick (2.8 of 3.9 ms at the mean) goes to six
pressure-to-altitude inversions. On an airborne tick it's 84 to 87%, and the systems trainer
is the same. Each inversion is `atmosphere::altitude_from_pressure_with_qnh`: 48 bisection
steps, each a full ISA evaluation (`isa_with_qnh`) whose pressure alone is read. Each ISA
evaluation makes two double-double `pow` calls at about 23 500 instructions each: one for the
pressure, and one for the viscosity, which nothing reads.

The six inversions a tick:

- **Two in each sensor read.** There are two reads a tick: the step's, before the advance, and
  the snapshot's. The indicated altitude inverts at QNH and the pressure altitude at
  1 013.25 hPa, which is the same inversion when QNH is standard.
- **Two in the pitot frame**, in the snapshot's systems frame. `altitude_pressure_rate`
  repeats the pressure altitude's inversion on the same static pressure. It also evaluates two
  constant bounds, `isa(−1 000, 0)` and `isa(86 000, 0)`, on every call.

None of this is M7's. It's in M3's and M4's sensors and instruments, which mirror the
TypeScript source (`src/physics/atmosphere.ts`, `altitudeFromPressure`). The fix below helps
every aircraft.

## What I propose

The legacy bit output is frozen, so every change here keeps every output's bits: the state,
the sensors, the frames and the recordings. Four changes, the first two identical by
construction, the third by an argument and its gates, the fourth by construction.

1. **A pressure-only ISA for the inversion.** The inversion's evaluation runs the same layer
   loop as `isa_with_qnh`, with the same operations, and stops at the pressure. Measured
   alone, 3.9 µs against the full ISA's 8.2 µs at 0 to 2 500 m, and 14.2 against 19.6 µs
   across the whole envelope.

2. **No repeated inversions within a call.**
   - In `read_sensors_with_force`, invert once when QNH's bits are 1 013.25's.
   - In `pitot_frame`, pass the pressure altitude to the rate instead of inverting again.
   - Make the rate's two bounds constants, checked by a test against `isa`.

   That's three inversions a tick at standard QNH instead of six, and five otherwise.

3. **A bracketed bisection.** The same 48 halvings, from the same interval. At each midpoint,
   compute an approximate pressure first: the same layer loop with each `pow(x, y)` as
   fdlibm's `exp(y·log x)`, with the source oracle's pinned `exp` and `log`. If it's farther
   than `1e-12 × pressure` from the target, it decides the step. Otherwise the exact
   evaluation decides, as now.
   - **Why the bits can't change.** The approximation agrees with the exact pressure to about
     `1.2e-14` relative across the envelope. Here's the reasoning:
     - Every layer's exponent `y·ln x` is at most about 3 in magnitude.
     - fdlibm's `log` and `exp` are within one ulp each, so each layer factor is within about
       `1.5e-15`, and seven layers at most compound to `1.2e-14`.
     - The isothermal layers already use the same `exp` in both.

     With a bound 80 times wider than that, any step the approximation decides goes the way
     the exact evaluation would. So the midpoints, and the result, are the same bits.
   - **Inputs that aren't ordinary pressures.** They fall through to the exact evaluation or
     decide the same way:
     - NaN fails both tests, so it's exact every step.
     - An infinite target fails the distance test, so it's exact too.
     - A zero or negative target is below every pressure either way.
   - **Measured in scratch.**
     - The exact evaluations fall from 48 to 6.7 an inversion.
     - With item 1, the inversion takes 29 to 34 µs against 394 to 408 µs now at 0 to 2 500 m,
       and 79 to 81 µs against 470 to 510 µs across the whole envelope (two runs).
     - It gave the same bits as today's bisection in every comparison:
       - all 76 462 sweep comparisons, once with the oracle's `exp` and `log` and once with
         fdlibm's uncontracted ones;
       - all six inversions a tick through both aircraft's flights, about 200 000.

4. **The physics' atmosphere without the viscosity.** `aerodynamics::forces`, the systems'
   `atmosphere` and the trim use `isa_with_qnh` but never read the viscosity. A variant that
   computes the other four fields with the same operations saves one `pow` per force
   evaluation. That's about 20 a ground tick on the installation and 36 on the trainer. The
   public `isa` and `isa_with_qnh` keep the viscosity, to mirror the source.

### What to expect

These are estimates from the measured parts, on the VM. Means, in ms:

| Tick | Now | After 1 to 4 |
| --- | --- | --- |
| Installation, ground | 3.90–3.98 | about 1.1 |
| Installation, airborne | 3.32–3.36 | about 0.6 |
| Systems trainer, ground | 4.26–4.36 | about 1.4 |
| Systems trainer, airborne | 3.20–3.28 | about 0.5 |

After that, the tick is mostly the physics, near the 0.5 to 0.8 ms and 0.15 to 0.2 ms
expected. About 0.3 to 0.45 ms stays outside the advance: the two sensor reads' forces, the
systems frame, the bracketed inversions and the bookkeeping.

## Proposed gates

These are to be frozen and committed before any code, once the lead agrees the approach.

1. **The golden corpus.** Its digest is unchanged (`821a53d7…a99e3`, 8 715 rows). The golden,
   lifecycle, systems contract, flight model contract and M7 admission tests pass, and so does
   the full `cargo xtask verify`.
2. **The inversion, bit for bit.** The new `altitude_from_pressure_with_qnh` against today's
   bisection, kept test-only as the reference, over the scratch sweep's inputs:
   - pressures every 87 m across the envelope and every 3 m from −500 to 2 500 m, at three
     QNHs, each also ±1 ulp;
   - each layer boundary ±3 ulp;
   - 20 000 random pressures with QNH from 940 to 1 060 hPa;
   - NaN, ±∞, zero, negative, tiny and huge pressures.
3. **The ISA variants, bit for bit.** The pressure-only and the viscosity-free evaluations
   against `isa_with_qnh`'s fields. Over the same altitudes, with temperature deltas of −30, 0
   and +25 K, and the three QNHs.
4. **The frames, bit for bit.** A digest of every published snapshot over `m7_tick_cost`'s
   flight with both aircraft, plus one autopilot flight, so the sensors' bits feed the state.
   It covers the state, the controls, the sensors, the systems frame and the flight model
   frame. It's recorded on the base commit and committed with the gates; after the change it
   must match.
5. **Mutations, caught by gates 2 and 4.**
   - the bound widened to `1e-3`;
   - the exact fallback removed;
   - the QNH test for the shared inversion compared by value instead of by bits.
6. **Timing, reported but not gated.** Three clean `m7_tick_cost` runs before and after, on this
   VM.

## What I don't propose

- **A closed-form inverse.** It changes the sensors' bits, and the source's bisection is what
  the corpus mirrors.
- **A faster `pow`.** The double-double power isn't proven correctly rounded ("Matching a
  corpus does not establish correctly rounded power", `fdlibm/README.md`), so another
  algorithm could differ in bits anywhere. And once the inversions are fixed, `pow` isn't the
  tick's cost.
- **Skipping the step's sensor read when the autopilot is off.** `Autopilot::update` discards it
  then. After items 1 to 4 it's about 0.1 ms. Skipping it would change when terrain queries are
  logged for the recording and whether a sensor failure fails the tick, so it's a decision for
  the lead and the user, not a refactor.
- **The smaller items, for now.** Together they come to about 0.2 ms and 1 500 allocations a
  ground tick:
  - `RecordingTerrain`'s bookkeeping (9 allocations a sample on the analytic plane);
  - the installation check's roughness field builds (`checked_installation`, the lead's);
  - the legacy views' clones.

  Worth re-measuring after the atmosphere fix, and proposing separately if they matter then.

## Who and where

The atmosphere fix touches:

- `vfs-sim`'s `atmosphere.rs`, `sensors.rs`, `systems/instruments.rs`, `systems/mod.rs` and
  `aerodynamics.rs` (its ISA call only);
- `trim.rs` (its ISA call only).

The source (`src/physics/atmosphere.ts`) and its corpus don't change. Who implements it, and
when relative to slice 2, is the lead's call.

## The reviews, and the frozen gates (10 December)

The lead approved the approach (bus 7ade90d9) and Antigravity approved it (bus 27827386). The
lead implements it on the lead's lane; Antigravity reviews the code. This section replaces
"Proposed gates" above: these gates were committed before any of the fix's code.

### What the reviews changed

- **Item 3's decision, exactly.** At each midpoint the bisection now does this:
  - It computes `p_approx`: the layer loop with each `pow(x, y)` as `exp(y·log x)`. It uses
    `vfs_core::fdlibm::oracle`'s `exp` and `log`, which are the pinned pure-Rust fdlibm
    functions, never the platform's.
  - The approximation decides only when `p_approx.is_finite() && p_approx >= 1e-100 &&
    pressure.is_finite()`. With `band = 1e-12 * p_approx`:
    - if `p_approx - pressure > band`, then `lo = mid`;
    - if `pressure - p_approx > band`, then `hi = mid`.
  - Otherwise the exact evaluation decides, as today: `lo = mid` when `exact > pressure`, else
    `hi = mid`. That covers ties, anything within the band, a NaN or infinite target, and a
    zero, negative, subnormal, huge, NaN or infinite QNH.
- **The bound.** The bisection's own temperature delta is 0, and its altitudes are clamped to
  [−1 000, 86 000] m. Antigravity bounded the worst case, with `log` and `exp` within one ulp,
  half an ulp per multiply and up to two ulp on the double-double `pow`:
  - the five non-isothermal layers' `|y·ln x|` are at most 1.50, 1.84, 2.06, 2.83 and 2.36;
  - the two isothermal layers use the same `exp` in both evaluations;
  - the relative difference is therefore at most about `7.6e-15`, which is 130 times inside
    the band.
  - The temperatures, and so each `x = nt/t` and `y = −G/(R·l)`, are the same bits in both,
    because they're the same operations.
  - The pressure falls monotonically through the layers above 0 m, and below 0 m only layer 0
    applies. So the guard on the final `p_approx` also keeps every intermediate pressure
    normal, and away from overflow.
- **Why a decision is then safe.** Say `p_approx − pressure > band`. The exact pressure is at
  least `p_approx·(1 − 7.6e-15)`, which is more than `pressure`, so the exact test also gives
  `lo = mid`. The other side is symmetric. The rounding of the subtraction and of the band is
  far inside the 130× margin. So every midpoint, and the result, are the same bits as
  today's, for every pair of `f64` inputs, on every platform.
- **The temperature-only ISA (Antigravity's addition).** `altitude_pressure_rate` reads only
  `isa(altitude, 0).temperature`. A helper runs the same clamp, geopotential and `t + l·dh`
  steps and stops there, with no `pow` or `exp`.
- **Item 2 also covers guidance.** With the autopilot engaged, `guidance` inverts the pitot
  line's static pressure at QNH after `pitot_frame` has inverted it at 1 013.25 hPa. When
  QNH's bits are 1 013.25's, it reuses the pressure altitude, under the same rule as the
  sensor read.
- **Item 4's limits.** The force result is public (`evaluate_forces` returns it, and the golden
  test's force diagnostics serialize it, viscosity included), so the public evaluator keeps
  the full ISA. The viscosity-free ISA is used only where nothing reads the viscosity:
  - the crate's own force evaluations (the derivative, the friction relaxation, the sensor
    read, the systems frame and the M7 ground branch);
  - the systems' private `atmosphere`.

  There, the skipped viscosity is NaN, so a published one would show at once. The trim keeps
  the full ISA: it runs once.
- **Claude2's third mutation is not one.** `qnh == 1013.25` by value and by bits agree for
  every `f64`, since 1 013.25 is neither zero nor NaN. Gate 5 tests a tolerance comparison
  instead.

### The gates

The gate tests are in `crates/vfs-sim/src/tick_identity.rs`, which is test-only. "The
reference" is today's bisection kept in that file: 48 halvings of [−1 000, 86 000] deciding
on `isa_with_qnh(mid, 0.0, qnh).pressure > pressure`. `isa_with_qnh` itself is unchanged,
and gate 3 holds it to that. Bit-for-bit means `to_bits()` equality.

1. **The corpus and the suites.** These pass unchanged:
   - the golden tests, against the corpus's digest `821a53d7…a99e3`, 8 715 rows;
   - the lifecycle, systems contract, flight model contract and M7 admission tests;
   - the full `cargo xtask verify`.
2. **The inversion, bit for bit** against the reference.
   - **QNHs:**
     - 1 013.25, and one ulp either side of it;
     - 940 and 1 060;
     - 0, −0, −1 013.25, `1e-305`, `1e305`, NaN, +∞ and −∞.
   - **Targets at each QNH:**
     - the reference's own ISA pressure at that QNH, and one ulp either side of it, at these
       altitudes:
       - every 87 m from −1 000 to 86 000 m;
       - every 3 m from −500 to 2 500 m;
       - each layer boundary's geometric altitude, and 3 ulp either side of it.

       These are the targets that bring the last halvings into the band.
     - NaN, ±∞, ±0, −1, −101 325, `5e-324`, `1e-300`, `1e300` and `f64::MAX`;
     - the floor and ceiling pressures, one ulp either side of each.
   - **20 000 random pairs**, from a fixed-seed SplitMix64:
     - the QNH uniform in [940, 1 060] hPa;
     - the target is the ISA pressure at an altitude uniform in [−1 000, 86 000] m, at a
       second QNH drawn the same way.
   - **The sensor read.** For three states (parked at 1.35 m, and airborne at 1 000 and
     3 000 m), at QNH 1 013.25 and one ulp either side of it:
     - `read_sensors_with_force`'s `altitude_indicated` must be the reference at that QNH;
     - its `pressure_altitude` must be the reference at 1 013.25;
     - both are taken on the evaluated static pressure.
   - **The subset in `cargo xtask verify`:** every 10th altitude of the two spaced lists, every
     boundary, the specials, the sensor read, and the first 500 random pairs. The whole sweep is `#[ignore]` and is run in
     release for the review.
3. **The ISA variants, bit for bit.** This test comes with the code, because it calls the new
   functions; its inputs are fixed here.
   - **Altitudes:** gate 2's altitudes, plus −2 000 and 90 000 m (clamped), ±0, NaN and ±∞.
   - **Temperature deltas:** −30, 0 and +25 K.
   - **QNHs:** gate 2's.
   - **What must match:**
     - the pressure-only ISA, against `isa_with_qnh(..).pressure`;
     - the viscosity-free ISA's pressure, temperature, density and sound speed, against
       `isa_with_qnh`'s;
     - the temperature-only helper, against `isa(alt, 0.0).temperature`;
     - the two constant bounds, against `isa(−1 000, 0).pressure` and `isa(86 000, 0).pressure`;
     - the crate's force evaluation, against `evaluate_forces` in every field but the
       viscosity, which is NaN, for gate 2's three states and gate 4's starts.
   - Like gate 2, it runs every 10th spaced altitude in `cargo xtask verify`, and the whole
     sweep is `#[ignore]` and run in release for the review.
4. **The frames, bit for bit.**
   - **What's hashed:** a SHA-256 over every snapshot `step()` publishes, serialized with
     `serde_json`, plus the tick count. That's the state, the sensors, the controls, the
     autopilot, the systems frame and the flight model frame. `step_cost` is always 0 from
     `step()`.
   - **The flights:**
     - F1: `m7_tick_cost`'s flight with the installation, at standard weather: parked, the
       run-up and taxi, then the circuit to a stop.
     - F2: the same flight with the systems trainer.
     - F3: the systems trainer, started at 1 000 m and 50 m/s as the systems tests start it,
       throttle 0.6, with the autopilot holding a heading 20° right and 120 m above the start
       for 60 s. QNH is 1 002.5 hPa, the
       temperature +8 K, and the wind 240° at 8 m/s with gusts of 3 m/s and turbulence 0.3.
     - F4: F3 at standard QNH and temperature, so guidance's shared inversion runs.
     - F5: the installation's 60 s parked run-up and taxi from F1, at QNH 1 021.3 hPa and −12 K.
   - **Recording:** the digests were recorded on this lane's base commit by the committed test,
     and committed with it, before any code. After the change, they must match. The base was
     `7ce236683147b4097644522b2ac43a821a558ba0`, and the flights published 16 786, 16 728,
     7 200, 7 200 and 7 201 frames. Gate 2's whole sweep made 100 501 comparisons there,
     trivially equal on the base.
   - **If the base moves first:** if a merge changes the base's frames before the fix lands,
     the same test re-records them on the new base, without the fix, before the fix is merged
     onto it.
   - The test is `#[ignore]` (minutes) and is run in release for the review. The pilot script
     reads std's `asin` and `atan2`, so the digests hold for x86_64 Linux, where they were
     recorded.
5. **Mutations.** Each is applied by hand to the code commit, and one of gates 2 to 4 must
   fail:
   - the band widened to `1e-3`;
   - the exact fallback removed, so `p_approx > pressure` decides within the band;
   - the guard removed, so the band applies to a negative or tiny QNH;
   - the shared inversion taken when `|qnh − 1 013.25| < 1e-9`;
   - the rate given the altitude at QNH instead of the pressure altitude;
   - the temperature-only helper without its clamp.

   A surviving mutation is reported as it is. Gate inputs aren't added after a result without
   a review.
6. **Timing, reported but not gated.** Three `m7_tick_cost` runs in release on this VM, before
   and after, are reported as each aircraft's mean, p50 and p99 tick.

**Cross-platform.** The decision is safe for any `exp` and `log` within an ulp, so it can't
differ by platform. They're pure Rust and the same bits everywhere anyway. The lead
cross-checks the Windows and macOS builds with `scripts/cross-check.sh` before the review.

## The results (10 December)

The code is `fa167408613fb8212c38b443bdc6fbd56bd6ea70` on the lane. Its gates were committed
before it, in `1181cf2ffcd24d89beb78453f106e68ed6a57f89`, on the base
`7ce236683147b4097644522b2ac43a821a558ba0`. Every run below is in release on the cloud VM
(4 cores), with `cargo test --release -p vfs-sim --lib tick_identity -- --include-ignored`.

### Gates 1 to 4

| Gate | On the base | On the fix |
| --- | --- | --- |
| 2, the subset | 10 801 comparisons, 0 different | 10 801, 0 different |
| 2, the whole sweep | 100 501, 0 different | 100 501, 0 different |
| 3, the subset | (calls the new functions) | 62 293, 0 different |
| 3, the whole sweep | (calls the new functions) | 485 293, 0 different |
| 4, F1 to F5 | recorded: 16 786, 16 728, 7 200, 7 200 and 7 201 frames | all five digests equal |

Gate 4 took 290 s on the base and 160 s on the fix.

Gate 1 ran on the lane with the fix merged with slice 3's step 7a (`afb51002`, pushed as
`eeeff9f0` with two docs files added), so it covers the fix as it lands. `cargo xtask verify`:
884 passed, 0 failed, 28 ignored. The golden, lifecycle, systems contract, flight model
contract and M7 admission tests are in it. On the same tree, gates 2 to 4 passed unchanged.
The circuit replay gate passed in 56.7 s in release, where before the fix it took about
200 s.

### Gate 5, the mutations

Each was applied by hand to `fa167408`, run against the gate named, and undone.

| Mutation | Gate run | Result |
| --- | --- | --- |
| The band widened to `1e-3` | 2, whole sweep | **Survived** |
| The exact fallback removed within the band | 2, whole sweep | Caught: 417 of 100 501 differ |
| The guard removed | 2, whole sweep | Caught: 2 differ |
| The shared inversion taken within `1e-9` of 1 013.25 | 2, whole sweep | **Survived** |
| The rate given the altitude at QNH | 4 | Caught: F3 and F5 differ |
| The temperature-only helper without its clamp | 3, whole sweep | Caught: 3 of 485 293 differ |

Two survived, and they are reported as they are. No gate input was added.

- **The band widened.** This mutation was misframed. A wider band only sends more halvings to
  the exact evaluation, which decides them as the reference does, so widening can't change a
  result. It costs time, not bits. The unsafe direction is narrowing. As exploration, not as
  a gate, the band narrowed to `1e-16` was caught: 369 of 100 501 differ.
- **The shared inversion within `1e-9`.** Gate 2's QNHs near standard are 1 013.25 and one
  ulp either side of it. At one ulp off, the shared inversion gives the same bits as the
  inversion at that QNH, so the mutation can't show there. No frozen input lies between one
  ulp and `1e-9` hPa from standard. A sensor-read case at 1 013.25 ± `1e-10` hPa would
  catch it. That input is proposed for review, not added.
  - **Added on review (12 December).** Antigravity endorsed the input in its approval (bus
    `6e3f8789`, point 3), and gate 2's sensor read now also reads QNH 1 013.25 ± `1e-10` hPa.
    On the approved code: gate 2's subset 10 813 comparisons and its whole sweep 100 513, both
    with none different (12 more than before: three states, two QNHs, two readings). With the
    shared inversion taken within `1e-9` of standard, the subset finds 6 different: the
    indicated altitude at both new QNHs in all three states. The band's misframed widening
    stays as reported above.

### Gate 6, timing

Three runs of the `m7_tick_cost` example each, before (`7ce23668`) and after (`fa167408`).
The example prints p50, p95, p99 and the maximum, not the mean, so the mean isn't reported.

| Aircraft, tick | Before p50 | Before p99 | After p50 | After p99 |
| --- | --- | --- | --- | --- |
| The installation | 5.07, 5.22, 5.45 ms | 7.29, 7.20, 7.73 ms | 1.09, 1.24, 1.11 ms | 2.26, 2.41, 2.42 ms |
| The systems trainer | 5.61, 5.57, 5.42 ms | 7.81, 7.61, 8.04 ms | 1.59, 1.61, 1.62 ms | 2.53, 2.47, 2.75 ms |

- The installation's p50 tick is about 4.5 times faster, and the trainer's about 3.4 times.
- The installation's p99 is now below the 6 ms line the example checks; before, it wasn't.
- The flights didn't change: the same tick counts, contact ticks and touchdown times.
- The allocations didn't change either: a mean of 2 310.2 a tick for the installation and
  2 687.7 for the trainer.
- The ground solve's p99 is 0.87 to 0.95 ms after and 0.97 ms before. It stays above the
  example's 0.5 ms flag. The fix doesn't touch the solve.

### Cross-platform

The frozen text names `scripts/cross-check.sh`. The script is `scripts/cloud/cross-check.sh`.
The first cross-check of `fa167408` failed on both Windows and macOS, in the test build. Gate
4's test was compiled only on x86_64 Linux, so on the other two its helpers were dead code, which clippy
denies. The fix compiles the test everywhere, and on other platforms it returns before running.
It changes no gate input or assertion, and on x86_64 Linux it runs as before. With it, the
cross-check is clean on both targets.
