# Native port reference traces

The oracle imports the unmodified TypeScript model at the `web-final` source baseline. It is parity evidence, not flight-test validation. Each file header contains Node/V8 versions, baseline identity, source hashes and the frozen tolerance hash.

The recorder, `tools/golden-ts/record.ts`, was removed with the web build in M8 part 8
(docs/design/m8-web-retire.md). It runs from a checkout of `a30c6a97`, the removal's parent and the
last commit with both the generators and the TypeScript, which is the `web-final` tag's byte for
byte. There, from the Codex lane after `source scripts/env.sh codex`:

```sh
node --import tsx tools/golden-ts/record.ts
```

This is offline. `--fetch` is an explicit fixture acquisition step; normal recording never fetches a remote tile. No npm install is needed. The terrain manifest lists every PNG and decoded f32 hash. See the terrain fixture README for attribution.

`tolerances.json` was committed at c6db946 before any Rust comparison. Claude approved the physical channel tolerances and threshold-adjacent truncation rule on mesh. A truncated case is reported explicitly and never counted as a complete pass. Never update the reference or its limits to hide a port error.

Each `cases/*.jsonl.gz` expands to ordered JSON lines:

- `header`: provenance, units/encoding, timestep context, profile and case identity.
- `initial`: exact initial state, controls, environment, aircraft and simulation rate.
- `input`: controls/weather/AP supplied before the indicated advancing tick.
- `step` / `final`: state after that tick, with periodic sensor/force diagnostics.
- `derivative`: inputs, all 25 derivatives, force breakdown and one accepted advance.
- `metrics`, `math`, `rk4`, `pid`, `validation`, `replay` and `terrain`: explicitly typed scalar/API oracle cases.

Physical numbers use 16 lowercase hex digits representing the exact IEEE754 f64 bits, most significant byte first. Integers (ticks, RNG, versions and sequence) and booleans remain typed. Non-finite bits occur only in explicitly invalid validation/math inputs or unavailable terrain samples; they are never changed to null. Quaternion order is [w,x,y,z], body FRD to ECEF. Vectors and matrices follow the TypeScript field order; the derivative packed order is position3, velocity3, attitude4, omega3, fuel, RPM, surfaces4, wheels3, bristles3.

Trajectories record every tick for the first second, every tenth tick thereafter, every discrete transition and the final tick. Changed pilot controls retain their original tick even between output samples. Replay must apply recorded pilot controls; acceptance pilots remain independent. AP cases instead exercise the real AP every tick.

World cases use real KJAC/KBOS surfaces and explicitly relocate the source acceptance pilots: free-flight altitude is max(local surface MSL + 100 m, requested source MSL); ground cases start on the actual patched airport. They do not claim the source handbook conditions. Tile availability is finite and frozen; parent/stale quality and the original engine's all-altitude terrain pause remain visible. Native terrain-pause policy changes require separate tests.
