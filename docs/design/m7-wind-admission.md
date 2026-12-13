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

Step 7 is split into **Step 7a (`vfs-sim` admission, factory & hot-path cleanup)** and **Step 7b
(`vfs-app` selector, dev panel, approach trim, release timing & cockpit review)** so Step 7a has
zero overlap with Slice 1 Step 6 (`vfs-app` + `new_with_systems(Running)` trim) and Step 7b layers
cleanly on top of Slice 1 Step 6 once it lands.

- **Preconditions for Step 7a (`vfs-sim`)**:
  1. Slice 3 Steps 1–6 and review fixes (`antigravity/m7-slice3-wind`, merged with `origin/main`
     `51a8519` at `df2abd6`) are independently reviewed and approved by Claude (done, `b9ae62c6`).
  2. This revised note is reviewed and approved by Claude.
- **Preconditions for Step 7b (`vfs-app`)**:
  1. Step 7a has passed all its frozen gates and been approved.
  2. Slice 1 Step 6 (`docs/design/m7-adapter-step6.md`, `--m7-ground`, `m7_tick_cost`, approach
     trim) has landed on `main` and been merged into this branch.
- **Landing order** (approved by Claude, `5de37aca`):
  - Write and review Step 7a once this note is approved.
  - Step 7a lands on `main` with or right after Slice 3 Steps 1–6 (which wait for Slice 1 Step 6).
  - Step 7b follows once Slice 1 Step 6 has landed and been merged into this branch.

---

## 2. What Changes in Step 7a (`vfs-sim`, Zero App Change)

1. **Admission by identity (ground+wind only in production)**:
   - Remove the `#[cfg(test)]` gate and thread-local `wind::field::Admit` / `admitted()` guard on
     the `wind` module so the atmospheric disturbance evaluator compiles in production builds.
   - Keep `ground::live::checked_installation` and `wind::field::checked_wind_installation` strictly
     keyed on exact identity and full profile validation:
     - `vectorfs-native-m7-ground-v1` (`GROUND_PHYSICS_MODEL_ID`, revision 1): ground only
       (`wind.is_none()`), unchanged from Slice 1 Step 4.
     - `vectorfs-native-m7-ground-wind-v1` (`GROUND_WIND_MODEL_ID`, revision 1): ground + wind
       (`ground.is_some()` and `wind.is_some()`, full validation of both profiles, 3 gears, M3
       systems, and matching `FlightModelState` memory).
     - Standalone `vectorfs-native-m7-wind-v1` (`WIND_MODEL_ID`, revision 1): **stays strictly
       `#[cfg(test)]`** in `checked_wind_installation`'s wind-only arm (as Step 6 binds it today)
       and is refused in production. Nothing in the app flies wind without M7 ground, and wind-only
       would put turbulence on the legacy spring ground whose parked slide M7 ground exists to fix.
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
3. **Initial state (and airborne trim deferred to Step 7b)**:
   - `trim::create_state` and `trim::create_state_with_systems` initialize
     `FlightModelState { ground: Some(parked_memory), wind: Some(WindDisturbanceState::zeroed()) }`
     for `trainer_m7_ground_wind()`.
   - **Step 7a keeps `SimulationEngine::new_with_systems(Running)` refused** for
     `GROUND_WIND_MODEL_ID` (same as Slice 1 Step 4 did for `GROUND_PHYSICS_MODEL_ID`) so Step 7a
     does not collide with Claude2's Slice 1 Step 6 trim path.
   - Airborne approach trim is added in **Step 7b** once Slice 1 Step 6 lands, extending Step 6's
     legacy-view trim by exactly one ID (`GROUND_WIND_MODEL_ID`), never reaching any model with
     strip aerodynamics.
   - **Initial trim accuracy**: the legacy-view trim is exact **only at zero intensity**. With wind
     active:
     - the trim is the legacy trim under the steady mean wind;
     - the ridge and thermal updrafts at the start position enter at tick 1 as a step;
     - Dryden starts from zero filter state and takes a few $L/V$ time constants to build to its
       stationary variance (at circuit height $L/V \approx 6\text{ s}$, so roughly `10–20 s`).
4. **Production hot-path hygiene & stated budget (required for Step 7a)**:
   - **No per-tick clones**: remove per-tick `strip_wind_aircraft` and `strip_wind_state` heap
     clones from `advance_with_wind` and `advance_sensed_with_wind` (which accounted for `~54 us` of
     the `~130 us` airborne delta on the 2-core VM). The production path borrows
     `&AircraftDefinition` and `&SimulationState`.
   - **One `(geo, ned_basis)` per tick at tick start, shared by ground and wind**: compute
     `(geo, ned_basis)` once at the tick-start position (`s.position`) and share it across
     `mean_wind_ecef`, ridge evaluation, `TickAirField`, and `ground::live`'s tick-start
     contact-mode check rather than recomputing WGS84 geodesy transforms redundantly. This applies
     **only where both sides use the tick-start position**: every geodesy conversion inside
     `ground::live`'s 480 Hz substeps (where the pose advances within the tick) stays untouched so
     ground physics remain bit-identical (Gate 7.1).
   - **Single prepare path**: `TickAirField::prepare_for_sensors`'s terrain-unavailable fallback is
     already folded into `prepare_inner(..., allow_ridge: bool)` (landed at `5d7f3fa`) so there is
     one prepare path before admission.
   - **Cache $(\pi / (4 b))^{1/6}$ at installation**: `wing_span_m` is constant per aircraft;
     computing `fdlibm::pow(PI / (4.0 * wing_span_m), 1.0 / 6.0)` once from the exact same input is
     bit-identical to computing it per tick and eliminates one `ddpow` call (`~12 us/tick` on the
     2-core VM). Do **not** replace `denom^1.2` with `(denom^0.4)^3`, as that is not bit-identical to
     `fdlibm::pow` and would move Gate 9's numbers (reserved for a spec revision only if the budget
     requires it).
   - **Zero heap allocations per steady-state tick (hard Step 7a gate)**: verified by a counting
     global allocator on any machine (see Gate 7.3 below).
   - **Stated wind-group budget & cloud VM timing statistic**:
     - On the user's M4 (Step 7b `m7_tick_cost`): wind-group **`p99 <= 0.25 ms`** (`250 us`) as the
       investigation trigger (beside Slice 1 Step 6's `0.5 ms` for the contact solve), under the
       `6 ms` hard ceiling for the whole tick.
     - On cloud VMs (Step 7a Gate 10 on the admitted production path, 4 runs on an uncontended
       machine under its lease where shared):
       - Each run measures the isolated 3-component wind group `p50` and the **paired airborne
         delta** (`p50(+wind) - p50(legacy)` measured in the same process and run).
       - The gate is the **median over the 4 runs**: isolated wind group `<= 35 us` on 4-core
         (`<= 70 us` on 2-core); paired airborne delta `<= 45 us` on 4-core (`<= 80 us` on 2-core);
         whole-tick `p99 < 6 ms`.
       - Each machine is compared against its own `df2abd67` baseline, and the recorded table in
         `docs/design/m7-wind-replay-cost.md` names the machine.
5. **Nothing else in Step 7a**:
   - `vfs-core` and `vfs-app` do not change in Step 7a; no frame schema, image, capture, or legacy
     byte changes.

---

## 3. What Changes in Step 7b (`vfs-app` + Approach Trim, Layered Over Slice 1 Step 6)

1. **Approach trim extension (`vfs-sim`)**:
   - Extend Slice 1 Step 6's `new_with_systems(Running)` legacy-view trim by exactly one model ID
     (`GROUND_WIND_MODEL_ID`), attaching `parked_memory` + `WindDisturbanceState::zeroed()`. Never
     admits strip-aerodynamics models.
2. **The launch switch**:
   - `--m7-wind` on the command line beside `--m7-ground` and `--cold-and-dark`: off by default,
     in no menu (development selector until Slice 4).
   - `--m7-wind` selects `aircraft::trainer_m7_ground_wind()` (M7 ground + M7 wind together) with or
     without `--m7-ground`, for both cold runway start and airborne approach start. Without
     `--m7-wind`, `--m7-ground` and default flights are unchanged to the bit.
   - While `--m7-wind` is on, the window title ends `" - M7 ground+wind"`, so every screenshot or
     report unambiguously identifies the active model.
   - The bench suite, `flight::flown`, and all existing app tests keep `trainer_with_systems()`;
     no bench shot or capture changes.
3. **Existing weather controls drive Slice 3 directly**:
   - `DevPanel::weather` already exposes `Wind`, `Gusts`, `Turbulence`, `Cloud cover`, `Cloud base`,
     and live METAR fetching, sending `Command::Weather(self.weather)` into `SimulationEngine`.
     No new weather controls are required for Step 7.
4. **The dev panel's Wind section** (shown only when `FlightModelFrame.wind` is `Some`):
   - Trimmed strictly to the five fields `WindDisturbanceFrame` (`vfs-core/src/flight_model.rs:330`)
     already carries — nothing computed in `vfs-app` and no `vfs-core` frame schema extension:
     - Linear gust `linear_gust_body_mps` (`[u_g, v_g, w_g]`, m/s);
     - Rotary gust `rotary_gust_body_rad_s` (`[p_g, q_g, r_g]`, rad/s);
     - Ridge updraft `ridge_updraft_mps` (m/s);
     - Thermal updraft `thermal_updraft_mps` (m/s);
     - Noise counter `noise_counter`.
5. **Terrain pause and recording through the app**:
   - Missing ridge stencil tiles pause with `PauseReason::TerrainUnavailable { tile_key }`, handled
     by `flight::fly`'s existing `"waiting for terrain"` pause/resume path with zero noise consumed
     and zero capture taint.
   - The dev panel's Recording section saves v4 recordings (`vectorfs-native-m7-ground-wind-v1`)
     and loads them through `Recording::from_bytes(&bytes, view.aircraft)`, refusing version or
     model mismatches atomically with the existing notice display.

---

## 4. Frozen Gates (Defined Before Code)

### Step 7a Gates (`vfs-sim`)

1. **Gate 7.1 — Legacy, Step 4 ground gates, and v4 replay gate unchanged**:
   - `golden` (13/13, 8,715 checkpoints, sorted SHA-256 unchanged), `lifecycle` (11/11),
     `systems_contract` (3/3), existing `flight_model_contract` refusals, and `m7_admission` (4/4)
     all pass unchanged.
   - `vfs-sim`'s `ground::` gates pass identically to `main` (`51a8519`), verifying that shared
     tick-start geodesy and borrow-only views leave ground physics unchanged to the bit.
   - The v4 replay gate (`docs/design/m7-replay-gate.md`) passes with its printed numbers identical.
2. **Gate 7.2 — Production admission (`crates/vfs-sim/tests/m7_wind_admission.rs`, compiled WITHOUT
   `cfg(test)` on `vfs-sim`)**:
   - `trainer_m7_ground_wind()` with `create_state_with_systems` is accepted by `from_state` and
     `new_with_systems(ColdAndDark)` and steps cleanly; `new_with_systems(Running)` stays refused in
     Step 7a.
   - Standalone `WIND_MODEL_ID` (`vectorfs-native-m7-wind-v1`) is refused in production by
     `from_state`, `new_with_systems`, `reset`, and `dynamics::advance`.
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
     calm wind, `turbulence = 0`, `gust = 0`, night UTC (no thermals, no ridge, zero Dryden) matches
     `trainer_m7_ground()` and `trainer_with_systems()` tick-for-tick to the exact bit on:
     - body state & systems (`SimulationState` apart from `flight_model`, plus `flight_model.ground`
       matching `trainer_m7_ground()` to the bit);
     - `SensorFrame` (every field to the bit);
     - `FlightModelFrame` apart from `wind` and `model_id` (i.e., `ground` wheel contact frame
       matches `trainer_m7_ground()` to the bit, while `wind` reports all-zero linear/rotary gusts
       and updrafts and `model_id` is `GROUND_WIND_MODEL_ID`).
3. **Gate 7.3 — All Slice 3 gates (Gates 1–10) & zero-allocation gate on production admission**:
   - Every test in `vfs-sim --lib wind::` (29/29) passes with `wind::field::Admit` removed; Gate 9
     (Flight A + Flight B exact replay, mid-flight resume, missing stencil pause/resume, fail-closed
     mutations) passes identically after hot-path cleanup and $(\pi/(4b))^{1/6}$ caching.
   - **Hard zero-allocation gate (counting global allocator, runnable on any machine)**:
     - Steady-state wind evaluation (`TickAirField::prepare_checked`, `air_at_cg`, `air_at_pitot`,
       `gust_gradient_body`, `frame`): `0` heap allocations per tick.
     - Steady-state `advance_with_wind` (airborne, zero-clone path): `0` heap allocations per tick.
     - Steady-state production `SimulationEngine::step` on `trainer_m7_ground_wind()` adds `0` heap
       allocations over `trainer_m7_ground()` (`allocs(ground+wind) == allocs(ground)`).
   - **Gate 10 release re-run (production path, no `Admit` guards, 4 runs on an uncontended machine)**:
     each run reports isolated wind `p50` and paired airborne delta `p50(+wind) - p50(legacy)` from
     the same process and run; the 4-run medians meet Section 2 item 4's targets, recorded beside
     the same machine's `df2abd67` baseline in `docs/design/m7-wind-replay-cost.md` with the machine
     explicitly named.

### Step 7b Gates (`vfs-app`, Release Timing & Cockpit Review)

4. **Gate 7.4 — Without `--m7-wind`, nothing moves (warm-cache A/B/A protocol)**:
   - Every existing app test passes unchanged.
   - Lavapipe `--bench-suite` is run `before`, `after`, then `before` again on one warm world cache:
     - every shot whose two `before` runs are byte-identical must be byte-identical `after`;
     - any shot whose two `before` runs differ (such as shot 06 cache-fill variance) is reported with
       all three pairwise diffs, and `after` may differ from each `before` run by no more than the
       two `before` runs differ from each other.
5. **Gate 7.5 — With `--m7-wind`, through the app's flight path (`vfs-app` tests)**:
   - Cold runway start with `trainer_m7_ground_wind()`, 60 s parked on brakes at idle in moderate
     turbulence (`turbulence = 2/3`): no pause, CG drift `<= 0.02 m` and speed `<= 0.001 m/s` over
     the last 30 s, `FlightModelFrame.wind` populated.
     - *Restated 12 December 2026 (after the run; approved by Claude, bus `155a4be1`)*: the run
       found that the `speed <= 0.001 m/s` clause was copied from Step 6's calm-air static hold; a
       parked aircraft in moderate turbulence rocks on its struts (peak `0.0311 m/s`). Gate 7.5a is
       the clauses above less that one, plus approved Gate 6's slip counts: no pause; CG drift
       `<= 0.02 m` over the last 30 s; `tire_slid == 0` and `brake_slid == 0`; peak speed reported,
       not gated. No replacement speed bound is set (one chosen after the result would tune the
       gate to it).
   - Approach start (airborne) with `trainer_m7_ground_wind()`: trims cleanly via Step 6's extended
     legacy-view trim, flies 30 s with moderate turbulence + thermals, saves v4 recording via
     `Command::Record`, reloads via `Recording::from_bytes`, and replays tick-for-tick to the exact
     bit.
   - **App-path terrain pause**: through `flight::fly`, a missing ridge stencil tile pauses with
     `PauseReason::TerrainUnavailable { tile_key }` (`"waiting for terrain"`), resumes cleanly once
     the tile arrives, leaves `noise_counter` unchanged across the pause, and keeps the capture log
     clean.
   - Title readout ends `" - M7 ground+wind"` with `--m7-wind` (whether or not `--m7-ground` is also
     passed), `" - M7 ground"` with `--m7-ground` alone, and is unchanged without either switch.
6. **Gate 7.6 — Release M4 cost measurement**:
   - Extend Slice 1 Step 6's `m7_tick_cost` example (or add `--wind`) so one command measures
     legacy, `trainer_m7_ground()`, and `trainer_m7_ground_wind()` in release mode on the user's
     M4, reporting `p50`/`p95`/`p99`/`max` per tick, isolated Dryden / Ridge / Thermals share, and
     heap allocations per tick. Investigation trigger: wind group `p99 <= 0.25 ms` (beside Step 6's
     `0.5 ms` contact solve); hard ceiling: whole-tick `p99 < 6 ms`.
7. **Gate 7.7 — User cockpit flight review** (at KJAC with `--m7-wind`; nothing tuned during
   review):
   1. **Gusty crosswind approach & landing**: KJAC 19 with `12 kt` crosswind, `20 kt` gusts,
      `50–67%` turbulence. Start the airborne approach far enough out (`>= 20 s` before final) for
      Dryden turbulence to build from zero state to stationary variance (`L/V ~ 6 s` at circuit
      height -> `10–20 s` build-up). Evaluate roll/pitch/yaw gust response on approach, flare,
      touchdown transition onto M7 ground contact, roll-out, and holding on brakes in turbulence.
   2. **Valley ridge lift & lee**: KJAC departure ESE toward the west-facing slopes east of the
      valley (**Sheep Mountain and the Gros Ventre**, ESE of KJAC) with `15 kt` wind from `270°`
      and low turbulence:
      - **Expected sign on west-facing slopes (Sheep Mountain / Gros Ventre, windward)**: sustained
        smooth **updraft** (`w_ridge > 0`).
      - **Expected sign on east-facing slopes (lee of Sheep Mountain, or the Teton east face west of
        KJAC)**: smooth **downdraft** (`w_ridge < 0`).
      - **Height fade**: fades cleanly to zero above `1,200 m` AGL (`4 H`).
   3. **Summer afternoon thermals**: default July afternoon UTC, clear sky, light wind:
      - Normal convective depth: periodic smooth lift cores with gentle surrounding sink.
      - Under full overcast (`cloud_coverage = 1.0`): thermals are **scaled to `0.3×`**
        (`overcast_factor = 0.3`, reduced — not zero).
      - When sun elevation drops below `10°`: thermals drop to **exact zero** (`0.0`).
      - **Shallow convective depth leg**: low cloud base (`z_i` near `500 m`, where Allen's radius
        `R ~ 29 m` produces physical edge gradients up to `~0.2 m/s per m`) to specifically judge
        how Allen's narrower cores feel in the cockpit.

---

## 5. Not in Step 7

- Calibration or tuning of turbulence scales, ridge `H`, or thermal strengths (Slice 4).
- Enabling `--m7-wind` by default or adding a menu toggle.
- Discrete 1-cosine gusts, wind shear/microbursts, mean-wind boundary-layer profile, mountain
  waves/rotors, or over-water thermal suppression (deferred in `m7-atmospheric-disturbances.md`).
- Slice 2 (strip aerodynamics) integration with Slice 3's `TickAirField` (handled when Slice 2's
  evaluator lands).
- Replacing `denom^1.2` with `(denom^0.4)^3` in Dryden (not bit-identical to `fdlibm::pow`; reserved
  for a spec revision only if M4 timing triggers investigation).
- Extending `WindDisturbanceFrame` in `vfs-core` beyond its existing 5 fields.

---

## 6. Decisions Recorded (Claude Review `5de37aca`, 10 December 2026)

1. **Q1 -> Option B**: Admit only `GROUND_WIND_MODEL_ID` in production; `WIND_MODEL_ID` stays
   `#[cfg(test)]` in `checked_wind_installation`.
2. **Q2 -> Option B**: Keep `new_with_systems(Running)` refused for `GROUND_WIND_MODEL_ID` in Step
   7a; extend Slice 1 Step 6's legacy-view trim by exactly one ID in Step 7b.
3. **Q3 -> Option A**: `--m7-wind` means ground+wind (`trainer_m7_ground_wind()`), with or without
   `--m7-ground`; window title ends `" - M7 ground+wind"`.
4. **Q4 -> Approved order**: Step 7a once this note is approved; lands with or right after Slice 3
   Steps 1–6 (after Slice 1 Step 6 lands); Step 7b layered over merged Slice 1 Step 6.

---

## 7. Step 7b Results (11 December 2026)

Implemented on `antigravity/m7-slice3-wind-step7b`, merged with Claude's lane at
`4c6e8e58995e668467e4c46a4b801afabaf02c13` (Step 7a + tick atmosphere fix + note (f) fail-closed
fix) and folding in Claude's non-blocking Step 7a notes `(a)`, `(c)`, `(d)`, and `(e)` at
`05e97c7`.

### Gate 7.4 — Without `--m7-wind`, nothing moves (warm-cache A/B/A Lavapipe bench)

- Release binaries built at `before` (`4c6e8e58`) and `after` (`05e97c7`), run on one warmed
  `VFS_CACHE` (12-shot warmup followed by `before1` -> `after` -> `before2`, each `--frames 1` at
  canonical default `1600x900`, single Lavapipe process at a time, all 12 shots settled in every
  pass):
  - **`before1` vs `before2`**: **12/12 byte-identical** (identical SHA-256 on every shot).
  - **`before1` vs `after`** and **`before2` vs `after`**: **12/12 byte-identical** (`01-kjac-final`
    through `12-kbos-sunset-over-deck`, including `06-kjac-rain-final`, `09-kjac-cockpit-day`, and
    `10-kjac-cockpit-night`).
- Release `tick_identity` (Gates 2–4): **5/5 PASS** (`gate_2_inversion_whole_sweep`,
  `gate_3_isa_variants_whole_sweep`, and all five `gate_4_published_frames_are_unchanged` flight
  digests bit-identical on `05e97c7`).
- Release circuit replay gate (`replay_gate_circuit_round_trips_replays_and_resumes`): **PASS**
  (107.49 s on 2-core cloud VM).

### Gate 7.5 — With `--m7-wind`, through the app's flight path (`vfs-app` 78/78 PASS)

1. **Gate 7.5a (`m7_wind_cold_runway_start_idles_a_minute_on_brakes_in_moderate_turbulence`)**:
   - 7,800 ticks (5 s cranking + 60 s idle on full brakes under `turbulence = 2/3`), zero pauses,
     `FlightModelFrame.wind` and dev panel `Wind` (5 lines) + `Ground` sections populated.
   - Last 30 s: CG drift **`6.706 mm <= 0.02 m` (PASS)**, **`tire_slid = 0`**, **`brake_slid = 0`**
     across all 3,600 wheel-ticks (matching approved Gate 6).
   - **Peak speed, reported, not gated**: instantaneous CG speed reaches **`0.0311 m/s`** as
     moderate-turbulence gusts rock the aircraft ±6.7 mm on its oleo struts. The `speed <= 0.001
     m/s` clause in Section 4 item 5 was copied from Step 6's calm-air static hold; it is struck
     under the restatement below. The test asserts exactly the restated clauses: no pause,
     `drift <= 0.02 m`, `tire_slid == 0`, `brake_slid == 0`. (The `speed <= 0.05 m/s` bound in
     `e9d503fe` was chosen after seeing `0.0311` and is removed: that would tune a gate to its
     result.)
   - **Restatement (12 December 2026, approved by Claude, bus `155a4be1`)**: Gate 7.5a is the
     frozen clauses less the speed clause: no pause; CG drift `<= 0.02 m` over the last 30 s;
     `tire_slid == 0` and `brake_slid == 0`; peak speed reported. That is approved Gate 6's
     criterion for the same scenario (`field.rs`
     `gate6_..._parked_on_brakes_in_moderate_turbulence` asserts only the two slip counts and
     reports drift and speed), plus the drift bound the frozen text carried.
2. **Gate 7.5b (`m7_wind_approach_start_trims_flies_and_replays_v4_recording_to_the_bit`)**:
   - Airborne approach trims cleanly via Step 7b's extended `trim_installed`, flies 30 s at KJAC
     summer solar noon (`19:30 UTC`) with active Dryden gusts (`max_gust = 5.773 m/s`) and thermals
     (`max_thermal > 0`), records via `Command::Record`, reloads via `Recording::from_bytes`, and
     replays tick-for-tick to the exact bit.
   - The thermal updraft peaked at only **`0.0003 m/s`**. With clear skies the mixing layer is deep
     enough, but the cells are sparse and 30 s at 85 kt crosses only a core's edge. The thermal
     path runs and replays to the bit, so the gate holds as written; the seed and start position
     are not re-picked after the result.
3. **Gate 7.5c (`m7_wind_missing_ridge_stencil_tile_pauses_and_resumes_through_flight_tick`)**:
   - Caught a real production bug on `vfs-world`'s `SurfaceSnapshot`: when the aircraft's own tile
     was resident while a downwind ridge stencil neighbor was missing, `sensors_at` and paused
     `snapshot_with_cost` sampled the incomplete own tile through `RecordingTerrain`, poisoning
     `CaptureLog.unidentified_terrain`.
   - Fixed via `ridge::missing_stencil_tile` pre-check on raw `self.terrain` before `sensors_at`,
     plus sampling unwrapped `self.terrain` inside read-only paused `snapshot_with_cost`. Now
     pauses with `PauseReason::TerrainUnavailable`, keeps `noise_counter` unchanged across the
     pause, resumes cleanly when the neighbor arrives, and keeps `CaptureLog` clean.
   - The unwrapped paused snapshot applies to **every model**, not only wind: before it, a paused
     snapshot under the ground-only installation (or legacy) could equally add a terrain reference
     and flag `unavailable` at a sample no tick used. Unpaused snapshots still go through the
     recording wrapper.
4. **Gate 7.5d (`m7_wind_switch_title_readout_and_dev_panel_visibility`)**:
   - Title ends `" - M7 ground+wind"` with `--m7-wind` (with or without `--m7-ground`),
     `" - M7 ground"` with `--m7-ground` alone, and is unchanged without either switch; `Wind` dev
     section appears only with `--m7-wind`.

### Gate 7.6 — Release `m7_tick_cost` dry run (2-core cloud VM, not the user's M4)

Command: `cargo run --release --locked -p vfs-sim --features timing,m7-harness --example m7_tick_cost`

| Installation | Tick p50 / p95 / p99 / max | Group p50 / p99 | Allocations/tick (mean / p99 / max) |
| --- | --- | --- | --- |
| `trainer_m7_ground()` (16,786 ticks) | 2.251 / 3.308 / 3.850 / 9.110 ms | solve 0.098 / 1.347 ms | **1,745.9** / 1,907 / 1,908 (`-6` via note e) |
| `trainer_m7_ground_wind()` (1,200 active wind ticks) | **1.326 / 1.428 / 1.770 / 1.938 ms** | **wind 0.170 / 0.240 ms** (Dryden 0.107/0.156, Ridge 0.024/0.055, Thermals 0.033/0.063) | **989.0** / 989 / 992 |
| `trainer_with_systems()` (16,728 ticks, baseline) | 3.136 / 3.334 / 3.613 / 10.143 ms | none | **2,687.7** / 3,081 / 3,082 (all `+6` from note e recovered) |

- Whole-tick `p99 < 6 ms`: **yes** across all three legs (`1.770 ms` active wind).
- Wind group `p99 <= 0.25 ms` trigger: **PASS (`0.240 ms`)** on the 2-core cloud VM, within 4% of
  the trigger. The M4 run (`docs/m4-bench.md`) must report the wind group's p99 beside the
  `0.25 ms` trigger, not only pass/fail.
