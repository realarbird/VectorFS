# M7 Slice 3 Step 7: Admitting Atmospheric Disturbances & App Integration (Scope, Defined Before Code)

Antigravity, 10 December 2026. Step 7 of M7 Slice 3 (`docs/design/m7-atmospheric-disturbances.md`,
"Order"): lifting the test-only guard for the wind installation, exposing its factory, wiring the
development launch switch and Wind telemetry in `vfs-app`, and defining the release cost check and
user cockpit flight review.

This note follows the exact structure and fail-closed discipline of Slice 1's pre-code notes
(`docs/design/m7-adapter-step4.md` and `docs/design/m7-adapter-step6.md`). **No Step 7 code is
written until every precondition below holds.**

---

## 1. Before Any Code

Step 7 is split into **Step 7a (`vfs-sim` admission & factory)** and **Step 7b (`vfs-app`
selector, dev panel, release timing & cockpit review)** so Step 7a has zero overlap with Slice 1
Step 6 (`vfs-app`) and Step 7b layers cleanly on top of Slice 1 Step 6 once it lands.

- **Preconditions for Step 7a (`vfs-sim`)**:
  1. Slice 3 Steps 1–6 and review fixes (`antigravity/m7-slice3-wind`, merged with `origin/main`
     `51a8519` at `df2abd6`) are independently reviewed and approved by Claude.
  2. This note is reviewed and approved by Claude, with explicit answers to Questions 1–4 below.
- **Preconditions for Step 7b (`vfs-app`)**:
  1. Step 7a has passed all its frozen gates and been approved.
  2. Slice 1 Step 6 (`docs/design/m7-adapter-step6.md`, `--m7-ground`, `m7_tick_cost`, approach
     trim) has landed on `main` and been merged into this branch.

---

## 2. What Changes in Step 7a (`vfs-sim`, Zero App Change)

1. **Admission by identity**:
   - Remove the `#[cfg(test)]` gate and thread-local `wind::field::Admit` / `admitted()` guard on
     the `wind` module so the atmospheric disturbance evaluator compiles in production builds.
   - Keep `ground::live::checked_installation` and `wind::field::checked_wind_installation` strictly
     keyed on exact identity and full profile validation:
     - `vectorfs-native-m7-ground-v1` (`GROUND_PHYSICS_MODEL_ID`, revision 1): ground only
       (`wind.is_none()`), unchanged from Slice 1 Step 4.
     - `vectorfs-native-m7-ground-wind-v1` (`GROUND_WIND_MODEL_ID`, revision 1): ground + wind
       (`ground.is_some()` and `wind.is_some()`, full validation of both profiles, 3 gears, M3
       systems, and matching `FlightModelState` memory).
     - Standalone `vectorfs-native-m7-wind-v1` (`WIND_MODEL_ID`, revision 1): subject to Question 1
       below.
   - Any other flight model, any partial/mismatched definition or memory, or any single-field edit
     that violates validation continues to fail closed with `SimError::InvalidInput("flight model
     evaluator unavailable")` (or `InvalidState` / `InvalidRecording`), leaving engine state
     bit-identical.
2. **The factory**:
   - Add `aircraft::trainer_m7_ground_wind()`: `trainer_m7_ground()` with the frozen wind profile
     (`docs/design/m7-wind-profile.rs`, included into production unchanged — one source file, same
     pattern as `docs/design/m7-ground-profile-revised.rs` in Slice 1 Step 4) as
     `flight_model.wind`, `model_id = GROUND_WIND_MODEL_ID`, `revision = 1`.
   - Neither `trainer_with_systems()` nor `trainer_m7_ground()` changes by a single byte.
3. **Initial state (and trim, subject to Question 2)**:
   - `trim::create_state` and `trim::create_state_with_systems` initialize
     `FlightModelState { ground: Some(parked_memory), wind: Some(WindDisturbanceState::zeroed()) }`
     for `trainer_m7_ground_wind()`.
   - For airborne running starts (`SimulationEngine::new_with_systems(Running)`), proposed
     (Question 2): align with Slice 1 Step 6's approach-start trim — trim on the legacy view under
     the steady mean wind (`Weather`), then attach `parked_memory` + `WindDisturbanceState::zeroed()`
     so disturbances ramp in smoothly from zero state on tick 1. Because zero-intensity wind
     matches the legacy view to the bit (Gate 2), the initial trimmed condition is exact.
4. **Production hot-path hygiene (required for Step 7a, Claude review Note 4)**:
   - **No per-tick clones**: remove per-tick `strip_wind_aircraft` / `strip_wind_state` heap clones
     from `advance_with_wind` and `ground::live::advance_live` (which cost `~40 us` on the 2-core
     VM) by passing borrowed views / avoiding cloning `AircraftDefinition` and `SimulationState`
     on the hot tick path.
   - **One `(geo, ned_basis)` per tick**: compute `(geo, ned_basis)` once in `prepare_inner` and
     pass it into `mean_wind_ecef` and `evaluate_ridge_updraft` rather than recomputing WGS84
     geodesy transforms redundantly within a tick.
   - **Stated wind-group budget (re-verified by Gate 10)**:
     - Zero heap allocations per tick inside `TickAirField::prepare` and `advance_with_wind`.
     - Isolated 3-component wind group (`Dryden + 6-probe ridge + 9-cell thermals`):
       `p50 <= 40 us` on a 4-core cloud VM (`<= 80 us` on a 2-core cloud VM).
     - Whole airborne tick `+wind` delta over legacy (`p50(+wind) - p50(legacy)`):
       `<= 50 us` on a 4-core cloud VM (`<= 90 us` on a 2-core cloud VM), eliminating the
       `~40 us` per-tick clone overhead; whole-tick `p99 < 6 ms` hard ceiling.
5. **Nothing else in Step 7a**:
   - `vfs-app` does not change in Step 7a; no frame, image, capture, or legacy byte changes.

---

## 3. What Changes in Step 7b (`vfs-app`, Layered Over Slice 1 Step 6)

1. **The launch switch (Question 3)**:
   - `--m7-wind` on the command line beside `--m7-ground` and `--cold-and-dark`: off by default,
     in no menu (development selector until Slice 4).
   - With `--m7-wind`, `Flight::start` (both cold runway start and airborne approach start) flies
     `aircraft::trainer_m7_ground_wind()` (M7 ground + M7 wind together). Without it, `--m7-ground`
     and default flights are unchanged to the bit.
   - While `--m7-wind` is on, the window title ends `" - M7 ground+wind"`, so every screenshot or
     report unambiguously identifies the active model.
   - The bench suite, `flight::flown`, and all existing app tests keep `trainer_with_systems()`;
     no bench shot or capture changes.
2. **Existing weather controls drive Slice 3 directly**:
   - `DevPanel::weather` already exposes `Wind`, `Gusts`, `Turbulence`, `Cloud cover`, `Cloud base`,
     and live METAR fetching, sending `Command::Weather(self.weather)` into `SimulationEngine`.
     No new weather controls are required for Step 7.
3. **The dev panel's Wind section** (shown only when `FlightModelFrame.wind` is `Some`):
   - Displays pure derived fields from `snapshot.flight_model.wind` (nothing computed in the app):
     - Dryden severity `W20` (kt), linear gust `[u_g, v_g, w_g]` (m/s), and rotary gust
       `[p_g, q_g, r_g]` (deg/s);
     - Ridge updraft `w_ridge` (m/s) and windward slope;
     - Thermal updraft `w_thermal` (m/s) and convective ceiling `z_i` (m AGL);
     - Total vertical disturbance at CG (m/s) and airspeed delta at pitot vs CG.
4. **Terrain pause and recording through the app**:
   - Missing ridge stencil tiles pause with `PauseReason::TerrainUnavailable { tile_key }`, handled
     by `flight::fly`'s existing `"waiting for terrain"` pause/resume path with zero noise consumed
     and zero capture taint.
   - The dev panel's Recording section saves v4 recordings (`vectorfs-native-m7-ground-wind-v1`)
     and loads them through `Recording::from_bytes(&bytes, view.aircraft)`, refusing version or
     model mismatches atomically with the existing notice display.

---

## 4. Frozen Gates (Defined Before Code)

### Step 7a Gates (`vfs-sim`)

1. **Gate 7.1 — Legacy and Step 4 unchanged**:
   - `golden` (13/13, 8,715 checkpoints, sorted SHA-256 unchanged), `lifecycle` (11/11),
     `systems_contract` (3/3), existing `flight_model_contract` refusals, and `m7_admission` (4/4)
     all pass unchanged.
2. **Gate 7.2 — Production admission (`crates/vfs-sim/tests/m7_wind_admission.rs`, built WITHOUT
   `cfg(test)`)**:
   - `trainer_m7_ground_wind()` with `create_state_with_systems` is accepted by `from_state` and
     `new_with_systems(ColdAndDark)` (plus `new_with_systems(Running)` if Question 2 approves trim)
     and steps cleanly.
   - Each single-field edit of `trainer_m7_ground_wind()` is refused atomically by `from_state`,
     `reset`, `step` (unpaused), and `dynamics::advance`:
     - changed `model_id`, changed `revision` (2), changed `schema_version` (2);
     - `wind` group removed (leaving `GROUND_WIND_MODEL_ID` mismatched), `ground` group removed;
     - invalid `min_convection_speed_mps` (`0.0`), invalid `ridge.height_scale_m` (`0.0`),
       invalid `thermals.max_core_speed_mps` (`-1.0`), non-finite `pitot_position_body_m`;
     - one rough ground material's `maximum_gradient` made too small for its RMS.
   - Memory mismatches (wind memory attached to `trainer_m7_ground()` or `trainer_with_systems()`,
     stripped wind memory on `trainer_m7_ground_wind()`, `NaN` in `u_state`,
     `thermal_air_offset_m`, or `thermal_anchor`) are each refused atomically.
   - **Production zero-intensity identity**: airborne flight with `trainer_m7_ground_wind()` under
     calm wind, `turbulence = 0`, `gust = 0`, night UTC (no thermals, no ridge, zero Dryden)
     matches `trainer_m7_ground()` and `trainer_with_systems()` tick-for-tick to the exact bit.
3. **Gate 7.3 — All Slice 3 gates (Gates 1–10) pass through production admission**:
   - Every test in `vfs-sim --lib wind::` (29/29) passes without any `wind::field::Admit` guard,
     with Gate 9 (Flight A + Flight B exact replay, mid-flight resume, missing stencil pause/resume,
     fail-closed mutations) passing after hot-path cleanup.
   - Gate 10 re-run in release mode (4 runs) meets the stated Step 7a wind-group budget in Section 2
     item 4 (including `0` heap allocations per tick).

### Step 7b Gates (`vfs-app`, Release Timing & Cockpit Review)

4. **Gate 7.4 — Without `--m7-wind`, nothing moves**:
   - Every existing app test passes unchanged.
   - Lavapipe `--bench-suite` gives byte-identical PNGs for all 12 shots before and after the
     change at the same world cache.
5. **Gate 7.5 — With `--m7-wind`, through the app's flight path (`vfs-app` tests)**:
   - Cold runway start with `trainer_m7_ground_wind()`, 60 s parked on brakes at idle in moderate
     turbulence (`turbulence = 2/3`): no pause, CG drift `<= 0.02 m` and speed `<= 0.001 m/s` over
     the last 30 s, `FlightModelFrame.wind` populated.
   - Approach start (airborne) with `trainer_m7_ground_wind()`: trims cleanly, flies 30 s with
     moderate turbulence + thermals, saves v4 recording via `Command::Record`, reloads via
     `Recording::from_bytes`, and replays tick-for-tick to the exact bit.
   - Title readout ends `" - M7 ground+wind"` with `--m7-wind`, `" - M7 ground"` with `--m7-ground`
     alone, and is unchanged without either switch.
6. **Gate 7.6 — Release M4 cost measurement**:
   - Extend Slice 1 Step 6's `m7_tick_cost` example (or add `--wind`) so one command measures
     legacy, `trainer_m7_ground()`, and `trainer_m7_ground_wind()` in release mode on the user's
     M4, reporting `p50`/`p95`/`p99`/`max` per tick, isolated Dryden / Ridge / Thermals share, and
     heap allocations per tick (expect `0`). Hard ceiling: `p99 < 6 ms`.
7. **Gate 7.7 — User cockpit flight review** (at KJAC with `--m7-wind`; nothing tuned during
   review):
   1. **Gusty crosswind approach & landing**: KJAC 19 with `12 kt` crosswind, `20 kt` gusts,
      `50–67%` turbulence — roll/pitch/yaw gust response on approach, flare, touchdown transition
      onto M7 ground contact, roll-out, and holding on brakes in turbulence.
   2. **Teton ridge lift**: KJAC departure west toward the Teton slopes with `15 kt` wind from
      `270°` and low turbulence — sustained smooth updraft on windward slope, downdraft on lee,
      fading cleanly to zero above `1,200 m` AGL (`4 H`).
   3. **Summer afternoon thermals**: default July afternoon UTC, clear sky, light wind — periodic
      smooth lift cores with gentle surrounding sink, vanishing under overcast (`cloud_coverage =
      1.0`) or when the sun drops below `10°`. Also specifically observe thermal edge feel at
      shallow convective depth (`z_i ~ 500 m`, where Allen's radius `R ~ 29 m` produces physical
      edge gradients up to `~0.2 m/s per m`).

---

## 5. Not in Step 7

- Calibration or tuning of turbulence scales, ridge `H`, or thermal strengths (Slice 4).
- Enabling `--m7-wind` by default or adding a menu toggle.
- Discrete 1-cosine gusts, wind shear/microbursts, mean-wind boundary-layer profile, mountain
  waves/rotors, or over-water thermal suppression (deferred in `m7-atmospheric-disturbances.md`).
- Slice 2 (strip aerodynamics) integration with Slice 3's `TickAirField` (handled when Slice 2's
  evaluator lands).

---

## 6. Questions for Review (Claude)

1. **Standalone `WIND_MODEL_ID` vs combined `GROUND_WIND_MODEL_ID` only in Step 7a**:
   - Option A (recommended): admit both `GROUND_WIND_MODEL_ID` (`trainer_m7_ground_wind()`) and
     standalone `WIND_MODEL_ID` in `checked_wind_installation`, while exposing only
     `trainer_m7_ground_wind()` in `vfs-app`. Keeps wind testable independently of ground in
     integration tests without adding a second app switch.
   - Option B: admit only `GROUND_WIND_MODEL_ID` in production (refuse `WIND_MODEL_ID` outside
     `#[cfg(test)]`), minimizing the surface area of production model IDs.
2. **Airborne running trim in Step 7a**:
   - Option A (recommended): align with Slice 1 Step 6's proposal — `new_with_systems(Running)`
     trims `trainer_m7_ground_wind()` on the legacy view under steady mean wind, then attaches
     `parked_memory` + `WindDisturbanceState::zeroed()`.
   - Option B: keep `new_with_systems(Running)` refused in Step 7a (as Slice 1 Step 4 did) and
     enable trim in Step 7b alongside Slice 1 Step 6.
3. **CLI switch spelling in Step 7b**:
   - Option A (recommended): `--m7-wind` implies M7 ground+wind (`trainer_m7_ground_wind()`,
     title `" - M7 ground+wind"`), independent of whether `--m7-ground` is also passed.
   - Option B: require `--m7-ground --m7-wind` together (refusing `--m7-wind` alone unless
     Option A of Question 1 also exposes a wind-only app flight).
4. **Landing order of Step 7a vs Step 7b**:
   - Proceed with Step 7a (`vfs-sim` only) as soon as Steps 3–6 and this note are approved, while
     holding Step 7b (`vfs-app`) until Slice 1 Step 6 lands on `main`?
