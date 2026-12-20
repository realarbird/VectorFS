# Native simulation

This crate contains the source-compatible flight model, trim, sensors, autopilot,
fixed-step engine and native recording v2. It has no GPU, filesystem or network
dependency. Terrain lookup services are supplied through
`vfs_core::types::TerrainSampler`; sampling and readiness must be pure reads of
a published surface.

The original Trainer 180 coefficients are generated from the frozen TypeScript
definition by `tools/golden-ts/aircraft.ts`, which was removed with the web
build in M8 part 8 (docs/design/m8-web-retire.md). It runs from a checkout of
`a30c6a97`, the removal's parent and the last commit with both the generators
and the TypeScript, which is the `web-final` tag's byte for byte. This is the M1
model. The later fuel-injected cockpit/systems revision has separate capacity
and control contracts; it must not silently alter this parity baseline.

## Entry points

- `aircraft::trainer()` returns an owned definition; `TRAINER` is a lazy shared
  baseline. Vectors and quaternions use the plain core types.
- `aerodynamics::{mass_properties, evaluate_forces}`, `dynamics::{derivatives,
  advance, pack, unpack}`, `sensors::read_sensors` and
  `trim::{create_state, trim_aircraft}` take explicit state and environment.
  Fallible operations return `Result<_, SimError>`.
- `SimulationEngine::new(environment, &initial_condition, aircraft)` trims a
  paused aircraft. `from_state` starts from a supplied validated state and pilot
  controls. `step()` advances at 120 Hz; `step_with_dt` rejects any other outer
  timestep before modifying state.
- Controls are normalized inputs. State surfaces are actual radians. Autopilot
  heading is degrees in [0,360); other core angles use radians. QNH is hPa and
  UTC is Unix milliseconds, preserving the original contract.
- `snapshot()` copies plain state, controls and sensors. It never embeds the
  terrain service, locks or renderer resources.

When contact-resolution data is missing but a known ancestor surface remains, native
readiness pauses inside a contact band: current contact mode, or terrain-relative
altitude at most 100 m plus two seconds of descent speed plus one second of total
speed. A `Stale` sample has no resident coverage; its sea-level or held display
fallback cannot establish clearance, so it pauses at every altitude. This
conservative gate works with external flight-path tile prefetch. The explicit
`golden-compat` feature exposes `enable_golden_compat_all_altitude_pause()` only
for source comparison; it is not enabled by the application.

Terrain must be published through the existing sampler. Replacing the sampler
on a running engine is rejected before a tick advances. Publish a complete immutable surface with `publish_terrain_snapshot()` only between
ticks. Direct replacement of the sampler is rejected. Start a new engine for a
different aircraft definition.

## Recording v2

`recording()` returns a validated recording. Its small first JSON line after
`VECTORFS-RECORDING\n` contains version, tick rate, exact timestep/UTC hex bits,
seed, duration, physics-model identifier, and SHA-256 aircraft, terrain-set and body identifiers. These
detect incompatibility and corruption; they do not authenticate the file.

The body is a compact canonical typed tree: sorted UTF-8 object keys, bounded
lengths, tagged integers, booleans, strings, arrays and binary64 values stored
as their exact little-endian bits. The decoder rejects unsupported web v1 files,
nonfinite numbers, excessive nesting/size, duplicate or unsorted keys, trailing
data, invalid controls/weather/AP/state, malformed event order, and digest
mismatches before replacing running state. Maximum duration is one hour.

A recording stores changed pilot/weather/AP events and a distinct, sorted set
of (tile key, patch hash, quality) identities with representative lookup probes
and explicit SHA-256 surface content identities.
Every lookup, including intermediate contact evaluations, contributes to this
set. Cruise may continue over a known ancestor when contact-resolution data is
unavailable, but finalization returns `RecordingTerrainUnavailable { tick, tile_key }`. UTC,
seed and aircraft remain fixed during a capture; changing one invalidates that
capture rather than claiming an exact replay. A missing complete content identity
or changed content under the same source tuple also invalidates capture with
a typed first-tick/tile reason.

`begin_replay(recording)` validates the entire input, resets the engine and
returns a `ReplaySession`. Call `advance(&mut engine, tick_budget)` from the
application loop. `WaitingForTerrain` lists missing identities without consuming
an input event or advancing state. The caller requests/pins the corresponding
surface publications and retries. Completion pauses the engine. Replay never
loads terrain or waits on IO inside the simulation.

## Verification

The TypeScript fixtures and numerical tolerances were frozen before Rust
comparison at c6db946. Do not regenerate them to accept a Rust result.
`tests/golden.rs` compares the analytic derivative envelope, all recorded
takeoff/landing/climb/cruise/glide/stall/AP checkpoints, trim initialization,
source validation, PID anti-windup and RK4 stages. Force/moment differences are
reported as diagnostics; derivative channels are the force acceptance gate.
The tests do not shift time or silently discard low-speed angles.

`tests/lifecycle.rs` verifies exact-bit replay, signed-zero serialization,
residency waits/resume, near-contact readiness, typed unavailable-terrain
failures, fixed-timestep rejection and atomic rejection of malformed files.
KJAC/KBOS parity follows with the native world port. Handbook acceptance is
owned independently by Antigravity; passing source parity is not aircraft
certification or flight-test validation.

