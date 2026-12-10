# M7 Slice 3 Step 6: Wind Identity, Exact Replay (Gate 9) & Cost Measurement (Gate 10)

Antigravity, 10 December 2026. Freezes the Step 6 identity/recording contract, **Gate 9 (Exact
Replay)**, and **Gate 10 (Cost Measurement)** specifications from
`docs/design/m7-atmospheric-disturbances.md` **before** writing Step 6 code.

Everything remains strictly behind `#[cfg(test)]` + thread-local `wind::field::Admit` with zero
production code path change until admission opens after independent review.

---

## 1. Model Identity & Recording v4 Contract (Test-Only)

Per `docs/design/flight-model-m7.md` and `docs/design/m7-atmospheric-disturbances.md` (Step 6),
each admitted flight-model combination carries its own distinct physics model identity:

| Installed Groups | Model ID | Production | Test-Only Admission |
| --- | --- | --- | --- |
| Ground only | `vectorfs-native-m7-ground-v1` (`GROUND_PHYSICS_MODEL_ID`) | Refused | `ground::live::Admit` |
| Wind only | `vectorfs-native-m7-wind-v1` (`WIND_MODEL_ID`) | Refused | `wind::field::Admit` |
| Ground + Wind | `vectorfs-native-m7-ground-wind-v1` (`GROUND_WIND_MODEL_ID`) | Refused | `ground::live::Admit` + `wind::field::Admit` |

Contract rules:

1. **Strict identity binding**:
   - `ground::live::checked_installation` accepts `GROUND_PHYSICS_MODEL_ID` ONLY when
     `model.wind.is_none()`, and (in `#[cfg(test)]` while `wind::field::admitted()`) accepts
     `GROUND_WIND_MODEL_ID` ONLY when `model.wind.is_some()`.
   - `wind::field::checked_wind_installation` accepts `WIND_MODEL_ID` ONLY when
     `model.ground.is_none()`, and `GROUND_WIND_MODEL_ID` ONLY when `model.ground.is_some()`.
   - Outside `#[cfg(test)]`, `model.wind.is_some()` and both wind model IDs remain refused
     everywhere (`Recording::new`, `Recording::validate`, `SimulationEngine`, `dynamics`, `trim`).
2. **Recording v4**:
   - `Recording::new` emits `version == 4` with `GROUND_WIND_MODEL_ID` (when both ground and wind
     are installed) or `WIND_MODEL_ID` (when wind alone is installed).
   - `Recording::validate` checks the exact matching admission guard(s), installation check(s),
     initial `FlightModelState` presence (`ground` and/or `wind`), `aircraft_digest`,
     `terrain_set_digest`, and `body_digest`.
   - `RecordingBody.initial.flight_model.wind` carries the exact-bit `WindDisturbanceState` (all 8
     Dryden filter states, `noise_counter`, and optional `thermal_anchor`).
3. **Derived `FlightModelFrame.wind`**:
   - `SimulationEngine` holds `#[cfg(test)] wind_frame: Option<WindDisturbanceFrame>` (cleared on
     `reset`, updated from `TickAirField::frame()` on every accepted wind tick, saved/restored in
     `Accepted` on replay rollback).
   - `snapshot_with_cost` populates `FlightModelFrame { model_id, ground, wind }` with the
     matching `model_id` and `wind: self.wind_frame`.
4. **Missing ridge terrain pause (fail-closed, zero noise consumed)**:
   - When ridge lift is active (`def.ridge.is_some()`, `wind_speed > min_wind_fade_start_mps`,
     `agl < 4 H`), both the aircraft's own tile and all 6 downwind stencil probes must be resident
     (`ready == true`).
   - If the aircraft tile or any of the 6 stencil probes is not ready, `step_with_dt` drops the
     provisional tick, pauses with `PauseReason::TerrainUnavailable { tile_key }` (read from the
     unwrapped `self.terrain` so `CaptureLog.unavailable` is NOT poisoned on a clean pause), and
     commits nothing (`ticks`, `state`, `noise_counter`, and Dryden filter states unchanged).
   - When all probes are ready, all 6 stencil probes are sampled through `env.terrain`
     (`RecordingTerrain`), automatically entering `RecordingBody.terrain` with their
     `content_identity`.

---

## 2. Frozen Gate 9 Specification (Exact Replay)

Implemented in `crates/vfs-sim/src/wind/replay.rs` (`#[cfg(test)]`).

### Test Worlds & Flights

1. **World A (`MultiTileRidgeWorld`)**:
   - Centered at `(40.0 deg N, -75.0 deg W)`, with an analytic east-west Gaussian ridge
     `h(x) = 350 * exp(-(x / 700)^2)` m (where `x` is meters east of origin).
   - Partitioned into 3 longitude-banded tiles (`ridge-tile-west` for `x < -200 m`,
     `ridge-tile-center` for `-200 m <= x <= 200 m`, `ridge-tile-east` for `x > 200 m`), each
     with its own `tile_key`, independent `AtomicBool` readiness, independent content revision
     (`AtomicU8`), and deterministic 64-hex `replay_identity`. Because the ridge stencil spans
     `±500 m` downwind, flying across the ridge center probes all 3 tiles on every tick!
   - Flight A: Trainer 180 with `GROUND_WIND_MODEL_ID` (ground + full wind profile: Dryden +
     ridge + thermals), starting airborne at `x = -120 m`, `350 m` AGL, heading east (`090 deg`)
     at `45 m/s`, summer solar noon (`utc` yielding solar elevation > 50 deg), `wind_speed = 12 m/s`
     from `270 deg` (blowing west-to-east up the ridge), `gust = 15 m/s`, `turbulence = 2/3`
     (moderate, `W20 = 30 kt`), `cloud_cover = 0.0`, `cloud_base = 2000 m`.
   - Duration: `10.0 s` (`1,200` ticks), with an elevator/aileron control change at tick 300 and a
     weather gust/wind change at tick 700.
   - Pre-condition assertions on Flight A (ensuring all three wind components actually ran):
     - `max |linear_gust| > 0.2 m/s`, `max |rotary_gust| > 0.01 rad/s`,
     - `max |ridge_updraft_mps| > 0.5 m/s`,
     - `max |thermal_updraft_mps| > 0.05 m/s`,
     - `thermal_anchor.is_some()`,
     - `noise_counter == 1200`.

2. **World B (`GroundWindWorld`)**:
   - Flat analytic world at `(40.05 deg N, -75.0 deg W)` with explicit asphalt (`y < 15 m`) and
     dirt (`y >= 15 m`) plus an asphalt-dirt edge, exercising both M7 ground contact
     (`materials`, `edges`, `roughness_chart`) and M7 wind (`Dryden + thermals`) simultaneously.
   - Flight B: Trainer 180 with `GROUND_WIND_MODEL_ID` taxiing north for `5.0 s` (`600` ticks) in
     moderate turbulence (`turbulence = 2/3`), crosswind (`wind_speed = 8 m/s`, `gust = 12 m/s`,
     `wind_direction = 270 deg`), and summer noon thermals.

### Frozen Gate 9 Checks

Every bit comparison uses exact `serde_json::to_string` (`float_roundtrip`) digests of
`SimulationState` (including `FlightModelState.ground` and `FlightModelState.wind`) and
`Option<FlightModelFrame>` (including `.ground` and `.wind`).

1. **Check 9.1 — Round trip**:
   - Flight A and Flight B recordings both have `header.version == 4` and
     `header.physics_model == "vectorfs-native-m7-ground-wind-v1"`.
   - `to_bytes()` -> `Recording::from_bytes()` equals the original recording and re-encodes to
     identical bytes.
2. **Check 9.2 — Exact replay (twice)**:
   - Each recording replays twice into two fresh engines; every single tick's state digest AND
     derived `FlightModelFrame` digest matches the source flight tick-for-tick and at the end.
3. **Check 9.3 — Mid-flight resume & anchor preservation**:
   - Checkpoint Flight A at tick `600` (nonzero Dryden filter states, `noise_counter == 600`,
     `thermal_anchor == Some([lat0, lon0])` away from tick 600's position).
   - Reset a fresh engine to that checkpoint state and run ticks `600..1200` with the same
     scripted controls/weather:
     - Every tick `600..1200` matches the uninterrupted flight (state AND `FlightModelFrame`) to
       the exact bit.
     - The resumed segment's recording (`600` ticks, carrying nonzero initial Dryden state,
       `noise_counter == 600`, and `thermal_anchor`) roundtrips and replays tick-for-tick to the
       exact bit.
   - Mutation verification: clearing `thermal_anchor` at tick 600 (so the resumed engine
     re-anchors to tick 600's position) produces a different thermal updraft and diverges from the
     uninterrupted flight.
4. **Check 9.4 — Ridge stencil terrain references & missing stencil tile pause**:
   - Flight A's `RecordingBody.terrain` contains all three ridge tiles (`ridge-tile-west`,
     `ridge-tile-center`, `ridge-tile-east`).
   - **Live missing stencil tile**: on a second engine flying Flight A, set `ready_east = false`
     for 10 `step()` calls while the aircraft is over `ridge-tile-center` (`ready_center == true`):
     - Engine pauses with `PauseReason::TerrainUnavailable { tile_key: "ridge-tile-east" }`.
     - `ticks`, `noise_counter`, Dryden filter states, and full `SimulationState` stay bit-exact
       across all 10 paused steps.
     - Restoring `ready_east = true`, unpausing, and finishing to tick `1,200` matches the
       uninterrupted flight **to the exact bit** and produces a valid v4 recording!
   - **Replay missing stencil tile**: during replay of Flight A, set `ready_east = false`:
     - `ReplaySession::advance` returns `ReplayProgress::WaitingForTerrain` listing
       `ridge-tile-east` and consumes zero ticks and zero noise.
     - Restoring `ready_east = true` completes the replay identically to the bit.
   - **Changed stencil tile content**: set `revision_east = 1` (same `tile_key`, changed height
     and `content_identity`):
     - Replay refuses to advance (`WaitingForTerrain` naming `ridge-tile-east`), leaving engine
       state unchanged.
5. **Check 9.5 — Changed dependencies, versions & admission fail closed atomically**:
   - Target engine snapshot is bit-identical before and after every refusal:
     - Modifying wind definition parameters (`v_min_mps`, `ridge.height_scale_m`,
       `thermals.max_updraft_mps`, `pitot_position_body_m`) -> refused (`InvalidRecording`).
     - Editing `header.physics_model` to `vectorfs-native-m7-ground-v1`,
       `vectorfs-native-m7-wind-v1`, or `vectorfs-native-m3-systems-v2` -> refused.
     - Editing `header.version` to `1, 2, 3, 5` -> refused.
     - Editing initial `wind` memory (`noise_counter`, `u_state`, `thermal_anchor`) without
       recomputing digest -> refused (`InvalidRecording`); non-finite `u_state` or
       `thermal_anchor` -> refused by validation.
     - Replaying a `GROUND_WIND_MODEL_ID` recording with `ground::live::Admit` active but
       `wind::field::Admit` closed -> refused atomically!
6. **Check 9.6 — Legacy unchanged**:
   - `golden` (13/13, 8,715 checkpoints), `lifecycle` (11/11), `systems_contract` (3/3),
     `flight_model_contract` (3/3), and `ground::replay_gate` all pass unchanged.

---

## 3. Frozen Gate 10 Specification (Wind Cost Measurement)

Implemented as an ignored release timing test `wind::replay::tests::gate10_wind_tick_cost`:

```bash
cargo test --release --locked -p vfs-sim wind::replay::tests::gate10_wind_tick_cost -- --ignored --nocapture
```

Protocol (matching `docs/design/m7-preliminary-timing.md`):

- Run 4 times in release mode on the cloud VM under the `heavy-job` lease, with nothing else
  running.
- Measure `1,200` ticks (10 s) of Flight A (all three wind components active: Dryden 8-state
  filters + 6-probe ridge stencil + 9-cell thermals):
  1. **Wind group isolated share**: `TickAirField::prepare` + 4 surface `gradient_body_at` calls +
     `air_at_cg` + `air_at_pitot` (`std::hint::black_box`).
  2. **Whole airborne tick without wind** (legacy `dynamics::advance_with_autopilot`) vs **with
     wind** (`wind::field::advance_with_wind`).
- Report `p50`, `p95`, `p99`, and `max` in microseconds across the 4 runs in Section 4 below.
- Design expectation (`docs/design/m7-atmospheric-disturbances.md`): isolated wind group share
  well under `10 us/tick` at `p50`.

---

## 4. Step 6 Results

*(To be recorded after Step 6 implementation and verification.)*
