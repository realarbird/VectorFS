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
| Ground only | `vectorfs-native-m7-ground-v1` (`GROUND_PHYSICS_MODEL_ID`) | Admitted by identity (Step 4, `51a8519`) | — |
| Wind only | `vectorfs-native-m7-wind-v1` (`WIND_MODEL_ID`) | Refused | `wind::field::Admit` |
| Ground + Wind | `vectorfs-native-m7-ground-wind-v1` (`GROUND_WIND_MODEL_ID`) | Refused | `wind::field::Admit` |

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
     Dryden filter states, `noise_counter`, optional `thermal_anchor`, and integrated
     `thermal_air_offset_m`).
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

Implemented test-only wind/ground+wind model identity binding (`vectorfs-native-m7-ground-wind-v1`
and `vectorfs-native-m7-wind-v1`), `Recording` v4 support, derived `FlightModelFrame.wind`,
clean missing-ridge-tile pause (`PauseReason::TerrainUnavailable`, zero noise consumed, zero
capture taint), Gate 9 (`crates/vfs-sim/src/wind/replay.rs`), and Gate 10
(`gate10_wind_tick_cost`). Zero production code path changed (`#[cfg(not(test))]` refuses all
wind definitions, memory, and model IDs everywhere).

### Gate 9 Results (`wind::replay::gate9_exact_replay_resume_ridge_stencil_and_fail_closed`)

**PASS** (109.40 s debug profile):

- **Flight A** (1,200 ticks = 10 s across `MultiTileRidgeWorld`, `GROUND_WIND_MODEL_ID`, summer
  solar noon `73.4 deg` sun, moderate turbulence `W20 = 30 kt`, ridge + thermals active):
  - Observed disturbance peaks: `max_lin = 6.303 m/s`, `max_rot = 0.1565 rad/s`,
    `max_ridge = 0.933 m/s`, `max_thermal = 2.796 m/s`.
  - Check 9.1 (Round trip): `version == 4`, `physics_model == "vectorfs-native-m7-ground-wind-v1"`,
    canonical bytes decode equal and re-encode byte-identically.
  - Check 9.2 (Exact replay × 2): both fresh engines match source tick-for-tick across all 1,200
    ticks on both `SimulationState` (`float_roundtrip` SHA-256) and derived `FlightModelFrame`
    (including `.ground` and `.wind`).
  - Check 9.3 (Mid-flight resume at tick 600): fresh engine reset to checkpoint state (`noise_counter = 600`,
    nonzero Dryden states, preserved `thermal_anchor`) matches uninterrupted ticks `600..1200` to
    the exact bit (state + frame), and its 600-tick resumed recording replays tick-for-tick to
    the exact bit. Mutation check (clearing `thermal_anchor` at tick 600) diverges as required.
  - Check 9.4 (Ridge stencil terrain refs & missing-tile pause):
    - `RecordingBody.terrain` captures all three tiles: `ridge-tile-west`, `ridge-tile-center`,
      `ridge-tile-east`.
    - Live missing downwind stencil tile (`ready_east = false` at tick 20 while aircraft is over
      resident `ridge-tile-center`) pauses with `PauseReason::TerrainUnavailable { tile_key: "ridge-tile-east" }`
      for 10 steps with zero ticks and zero noise consumed; restoring `ready_east = true` matches
      uninterrupted Flight A to the exact bit and produces an identical valid v4 recording.
    - Replay missing stencil tile (`ready_east = false`) returns `WaitingForTerrain` naming
      `ridge-tile-east` with zero ticks/noise consumed and completes bit-identically on restore.
    - Changed stencil tile content (`rev_east = 1` under same `tile_key`) returns
      `WaitingForTerrain` naming `ridge-tile-east` without mutating engine state.
  - Check 9.5 (Fail closed atomically): target engine snapshot is bit-identical before/after
    every refusal across wrong model IDs (`ground-v1`, `wind-v1`, `systems-v2`), wrong versions
    (`1, 2, 3, 5`), edited initial wind memory (`noise_counter`, `u_state`), non-finite wind
    memory (`NaN u_state`, `NaN thermal_anchor`), changed wind definition parameters
    (`min_convection_speed_mps`, `ridge.height_scale_m`, `thermals.max_core_speed_mps`,
    `pitot_position_body_m`), and closed `wind::field::Admit` (even while `ground::live::Admit`
    stays open).
- **Flight B** (600 ticks = 5 s taxi on `GroundWindWorld` with `GROUND_WIND_MODEL_ID`,
  `thermal_anchor: None` auto-anchoring verified, moderate turbulence + crosswind + thermals,
  ground `materials = 1`): v4 roundtrip and double replay match tick-for-tick to the exact bit.

### Gate 10 Results (`wind::replay::gate10_wind_tick_cost`)

Measured in release mode (`cargo test --release --locked -p vfs-sim --lib wind::replay::gate10_wind_tick_cost -- --ignored --nocapture`)
across 4 runs on the cloud VM (2-core Intel Xeon @ 2.30 GHz) under the `heavy-job` lease
(token `83b397362ff342d4b0da6d0705068855`, cleanly released). Ranges over the 4 runs (1,200
ticks each, Dryden + 6-probe ridge + 9-cell thermals all active):

| Measurement (1,200 ticks, release) | p50 (us) | p95 (us) | p99 (us) | Max (us) |
| --- | --- | --- | --- | --- |
| Wind group isolated (`prepare` + 4 surface grads + CG + pitot) | 75.589–75.613 | 107.745–114.326 | 120.740–142.743 | 169.783–485.921 |
| Airborne tick (legacy, no wind) | 378.702–396.386 | 442.502–467.740 | 470.240–714.133 | 685.336–2,688.524 |
| Airborne tick (`+wind`, `advance_with_wind`) | 498.445–505.116 | 565.003–613.834 | 593.547–750.120 | 974.286–2,264.585 |

**Transparent finding vs. pre-implementation estimate**:

- The isolated 3-component wind group runs at **`75.6 us` median** (`120.7–142.7 us` p99), which
  is **above** the design doc's rough `< 10 us` estimate, though still small relative to a legacy
  airborne tick (`379–396 us` median, ~20% share) and **~42× below the 6 ms p99 tick ceiling**
  (`+wind` whole-tick p99 is `0.59–0.75 ms`).
- Primary causes:
  1. Bit-exact `vfs_core::fdlibm::oracle` routes every transcendental through software `libm::fma`,
     and `prepare` + the 6-probe ridge stencil + `MultiTileRidgeWorld::sample` invoke ~20
     WGS84 `from_ecef`/`to_ecef`/`ned_basis` transforms and `fdlibm` calls per tick (including
     redundant `from_ecef`/`ned_basis` re-computations between `prepare`, `mean_wind_ecef`, and
     `evaluate_ridge_updraft`).
  2. Full `advance_with_wind` adds ~`40 us` beyond isolated wind cost from cloning
     `AircraftDefinition`/`SimulationState` in `strip_wind_aircraft`/`strip_wind_state` (mirroring
     the `+10–45 us` production view overhead noted in `docs/design/m7-preliminary-timing.md`).
- Both are straightforward to trim before Step 7 admission if desired (reusing `(geo, ned_basis)`
  computed once per tick and avoiding per-tick `AircraftDefinition` clones), without changing any
  physics math or `fdlibm::oracle` determinism. Per-component sub-timing hooks (Dryden / Ridge /
  Thermals) were also added to `gate10_wind_tick_cost` for future release profiling once the
  `heavy-job` lease is free.

### Re-run After Review Revisions (D1, D2, R1, R2/N3) & Step 4 Merge (`df2abd6` / `c6e4970`)

- `wind::replay::gate9_exact_replay_resume_ridge_stencil_and_fail_closed`: **PASS** (111.10 s)
  with integrated `thermal_air_offset_m` (D1), Allen `0.102` core radius (D2), and Option (a)
  `sensors` field (R2/N3): `max_lin = 6.276 m/s`, `max_rot = 0.1557 rad/s`,
  `max_ridge = 0.942 m/s`, `max_thermal = 2.325 m/s`, all 3 ridge tiles captured, double replay,
  resume, stencil-pause, and fail-closed checks (including edited and `NaN` `thermal_air_offset_m`)
  all passed.
- **Gate 10 per-component release breakdown** (4 runs each, 1,200 ticks, Dryden + 6-probe ridge +
  9-cell thermals active):

  - **Antigravity's 2-core cloud VM** (`c6e4970`, uncontended dedicated VM per `COORDINATION.md`
    per-machine lease policy):

| Measurement (1,200 ticks, release, 2-core VM) | p50 (us) | p95 (us) | p99 (us) | Max (us) |
| --- | --- | --- | --- | --- |
| Wind group isolated (`prepare` + 4 grads + CG + pitot) | 75.813–75.920 | 107.448–143.985 | 152.890–190.135 | 315.620–1,223.024 |
| └─ Dryden (`white_noise_quad` + `DrydenTickCoeffs::new` + `step`) | 50.917–50.932 | 76.285–85.638 | 99.057–124.899 | — |
| └─ Ridge (6-probe stencil) | 8.196–8.245 | 10.140–13.539 | 34.015–46.827 | — |
| └─ Thermals (9-cell lattice) | 11.903–11.934 | 12.665–16.952 | 35.689–47.619 | — |
| Airborne tick (legacy, no wind) | 374.913–380.174 | 445.610–479.939 | 475.383–923.292 | 952.816–1,767.444 |
| Airborne tick (`+wind`, `advance_with_wind`) | 504.762–507.466 | 577.776–595.652 | 630.893–714.291 | 989.369–2,303.393 |

  - **Claude's 4-core cloud VM** (independent review run on `df2abd6`, bus `b9ae62c6`):

| Measurement (1,200 ticks, release, 4-core VM) | p50 (us) | p99 (us) |
| --- | --- | --- |
| Wind group isolated | 30.0–36.5 | 47–65 |
| └─ Dryden | 19.2–23.8 | 34–42 |
| └─ Ridge (6-probe) | 4.1–4.8 | 7.9–9.0 |
| └─ Thermals (9-cell) | 4.3–5.4 | 5.6–17.6 |
| Airborne tick (legacy, no wind) | 152–211 | 186–267 |
| Airborne tick (`+wind`) | 186–205 | 233–297 |

**Root cause of the wind-group median** (same proportions on both hosts — ~2.5× faster on the
4-core VM, adding `~35–40 us` p50 to an airborne tick there):

- Contrary to the earlier guess that the 6-probe ridge stencil dominated, **Dryden alone accounts
  for ~65–67%** (`50.92 us` on 2-core, `19.2–23.8 us` on 4-core) while Ridge is ~11–14% and
  Thermals is ~15–16%.
- Inside `DrydenTickCoeffs::new`, four calls to `vfs_core::fdlibm::oracle::pow` (`denom^1.2`,
  `denom^0.4`, `(pi/(4b))^(1/6)`, and `l_w^(1/3)`) route through portable double-double
  `ddpow::pow` (~12 us/call on 2-core VM).
- Step 7a (`docs/design/m7-wind-admission.md`) requires removing the per-tick clones
  (`strip_wind_aircraft`/`strip_wind_state`), computing one `(geo, ned_basis)` per tick, and
  re-running Gate 10 against an explicit wind-group budget.

### Step 7a Results — Admitted Production Path (`d111ee2`, Zero-Clone & Cached $(\pi/(4b))^{1/6}$)

Measured in release mode (`cargo test --release --locked -p vfs-sim --lib wind::replay::gate10_wind_tick_cost -- --ignored --nocapture`)
across 4 consecutive uncontended runs on **Antigravity's 2-core cloud VM** (Intel Xeon @ 2.30 GHz,
same host as the `c6e4970`/`df2abd67` baseline above), with `wind::field::Admit` removed,
zero-clone borrowed hot paths, shared tick-start `(geo, ned_basis)`, and cached $(\pi/(4b))^{1/6}$:

| Run (2-core cloud VM, 1,200 ticks, release) | Wind isolated p50 (us) | Dryden p50 (us) | Ridge p50 (us) | Thermals p50 (us) | Legacy p50 (us) | `+wind` p50 (us) | Paired delta `+wind - legacy` (us) | `+wind` p99 (us) | `ground+wind` p99 (us) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Run 1 | 56.839 | 35.469 | 7.408 | 10.613 | 393.144 | 462.999 | +69.855 | 556.785 | 692.468 |
| Run 2 | 56.930 | 35.469 | 7.440 | 10.614 | 391.298 | 460.957 | +69.659 | 544.546 | 707.781 |
| Run 3 | 56.865 | 35.461 | 7.390 | 10.623 | 394.707 | 451.310 | +56.603 | 531.400 | 589.241 |
| Run 4 | 56.753 | 35.468 | 7.335 | 10.613 | 382.331 | 452.694 | +70.363 | 509.201 | 586.192 |
| **4-run median (Step 7a)** | **56.852** | **35.469** | **7.399** | **10.614** | **392.221** | **456.826** | **+69.757** | **537.973** | **640.855** |
| **Step 6 baseline (`c6e4970`/`df2abd67`, same 2-core VM)** | 75.813–75.920 | 50.917–50.932 | 8.196–8.245 | 11.903–11.934 | 374.913–380.174 | 504.762–507.466 | ~+128 | 630.893–714.291 | — |
| **Step 7a 2-core VM gate (`docs/design/m7-wind-admission.md`)** | `<= 70.0` | — | — | — | — | — | `<= +80.0` | `< 6,000` | `< 6,000` |

Summary of Step 7a improvements on the 2-core cloud VM (with every Gate 3, 6, 7, 8, and 9 bit output
identical to `df2abd67`):

- **Isolated 3-component wind group `p50`**: **`56.852 us`** median vs `75.86 us` baseline
  (**`-19.0 us` / `-25.1%`**, `13.1 us` below the `70 us` 2-core gate):
  - Dryden dropped **`-15.45 us`** (`50.92` -> `35.47 us`) from bit-exact caching of $(\pi/(4b))^{1/6}$;
  - Ridge dropped **`-0.82 us`** (`8.22` -> `7.40 us`) from sharing tick-start `ned_basis`;
  - Thermals dropped **`-1.31 us`** (`11.92` -> `10.61 us`) from sharing tick-start `geo`.
- **Paired airborne delta (`p50(+wind) - p50(legacy)`)**: **`+69.757 us`** median vs `~+128 us`
  baseline (**`-58 us` / `-45.5%`**, `10.2 us` below the `+80 us` 2-core gate) after removing the
  per-tick `strip_wind_aircraft`/`strip_wind_state` heap clones.
- **Whole-tick `p99`**: **`0.51–0.56 ms`** (`+wind`) and **`0.59–0.71 ms`** (stateless
  `dynamics::advance_with_autopilot` on `trainer_m7_ground_wind()`, which re-validates both
  profiles per call; `SimulationEngine::step` currently re-checks `ground::live::installed` and
  `wind::field::installed` per tick as well, matching Step 4) — **~8.5× below the
  `6 ms` hard ceiling**.
- **Gate 7.3 hard zero-allocation check (`crates/vfs-sim/tests/m7_wind_alloc.rs`)**: **PASS** —
  `0` net heap allocations and `0` net extra bytes per steady-state tick in `dynamics::advance`,
  airborne `SimulationEngine::step`, and parked/contact `SimulationEngine::step` (apart from the
  constant 5-byte length difference between `"vectorfs-native-m7-ground-wind-v1"` and
  `"vectorfs-native-m7-ground-v1"` in `FlightModelFrame.model_id`).



