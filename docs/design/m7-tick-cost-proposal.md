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
   `exp(y * log(x))`, with the oracle's pinned `exp` and `log` from `vfs_core::fdlibm::oracle`
   (never the platform's). If it's far from the target, it decides the step. Otherwise the
   exact evaluation decides, as now.
   - **The comparisons, exactly.** With `target` the function's input pressure, `approx` the
     approximation at the midpoint and `b` = `1e-12`:
     - today's step, kept for the exact path: `isa_with_qnh(mid, 0.0, qnh).pressure > target`,
       strict, true moving `lo` up to `mid`;
     - the new test: `(approx - target).abs() > b * target`, strict, relative to the target
       (the input), not to either computed pressure. When it holds, the step is
       `approx > target`; when it doesn't, the step is today's.
   - **Why the bits can't change.** Both evaluations start from the same `qnh * 100.0` and
     compute each layer's `x = nt / t` and `y = -G / (R * l)` with the same operations, so they
     differ only in each layer's factor and in rounding the running product.
     - **No temperature term.** The inversion always evaluates at `temperature_delta` 0.0, and
       `288.15 + 0.0` is `288.15`'s bits, which the approximation starts from.
     - **QNH scales both alike.** `qnh * 100.0` is the same bits in both, and every later step
       is a product, so the relative bound below holds at any QNH. Validation holds QNH to
       800 to 1 100 hPa, far from overflow.
     - **The isothermal layers** (11 to 20 km, 47 to 51 km) use the same `exp` of the same
       argument in both: the same bits.
     - **Each power-law layer's factor** is within z(2u + u) + 2u + 2u of the exact one,
       relative, with u = 2⁻⁵³ and z = |y ln x| the largest over the layer (including −1 000 m
       for the first). The terms:
       - `log` within one ulp (2u) and `exp` within one ulp: fdlibm's documented bounds, which
         I assume the oracle's variants keep;
       - the product `y * log(x)` rounded (u);
       - the exact `pow` within one ulp, assumed. vfs-core's fdlibm README says matching a
         corpus doesn't establish correctly rounded power, so I don't claim more. The sweep is
         the evidence.

       | Layer | y | Largest z | Factor bound |
       | --- | --- | --- | --- |
       | 0 to 11 km | +5.2559 | 1.4990 | 9.4e-16 |
       | 20 to 32 km | −34.1632 | 1.8417 | 1.06e-15 |
       | 32 to 47 km | −12.2011 | 2.0575 | 1.13e-15 |
       | 51 to 71 km | +12.2011 | 2.8284 | 1.39e-15 |
       | 71 to 84.852 km | +17.0816 | 2.3605 | 1.23e-15 |

     - **Summed**, with the running product's seven roundings in each evaluation (14u), the
       approximation is within ε = 7.3e-15 of the exact pressure, relative, at any midpoint.
     - **The decision.** If the test holds with approx above, exact ≥ approx / (1 + ε) >
       target (1 + b) / (1 + ε) > target, since b > ε. Likewise below: exact ≤ approx /
       (1 − ε) < target. Rounding in the test's own subtraction and product moves the
       threshold by a few ulps of `b * target`, far inside the 137-fold margin between b and ε.
       So every step the approximation decides goes the way the exact one would, and the
       midpoints and the result are the same bits.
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
