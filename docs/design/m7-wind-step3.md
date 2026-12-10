# M7 Slice 3 Step 3: Tick Air Field, Guarded Readers & Frozen Gates 4–6

Antigravity, 9 December 2026. Freezes the Step 3 architecture and **Gates 2 (full-flight), 4, 5,
and 6** specifications from `docs/design/m7-atmospheric-disturbances.md` **before** implementing
`crates/vfs-sim/src/wind/field.rs` and its `#[cfg(test)]`-guarded reader hooks.

Production builds remain 100% unchanged and fail-closed (`wind::field::admitted()` is `false`
outside `#[cfg(test)]` and `active_field()` compiles away to `None`).

---

## 1. Immutable Tick Air Field (`crates/vfs-sim/src/wind/field.rs`)

Once per accepted 120 Hz tick — before the first RK4 stage, contact substep, or solver probe —
`TickAirField::prepare` prepares an immutable field from the accepted tick-start state `s_0`,
weather, terrain, `WindDisturbanceDefinition`, and `WindDisturbanceState`:

1. **Accepted tick-start inputs**:
   - `geo_0 = from_ecef(s_0.position)`
   - `terrain_0 = env.terrain.sample(geo_0.lat, geo_0.lon)`
   - `agl_0 = geo_0.altitude - terrain_0.height_ellipsoid`
   - `mean_0 = mean_wind_ecef(s_0.position, &env.weather)` (legacy mean wind without legacy gust
     swell or sinusoidal turbulence)
   - `tas_0 = norm(sub(s_0.velocity, mean_0))`
2. **Dryden filter advance (provisional until tick commits)**:
   - Draws `eta = noise::white_noise_quad(u64::from(env.turbulence_seed), wind_state.noise_counter, dt)`.
   - Evaluates `DrydenTickCoeffs::new(&def.dryden, agl_0, tas_0, weather.turbulence, weather.wind_speed, weather.gust, dt)`
     and `coeffs.step(wind_state, eta)` producing `(dryden_out, next_wind_state)` with
     `next_wind_state.noise_counter == wind_state.noise_counter + 1`.
3. **Optional ridge lift & thermals**:
   - If `def.ridge` is `Some(ridge_def)`: evaluates `ridge::evaluate_ridge_updraft`; if
     `Err(RidgeUnavailable::TerrainNotReady)`, fails the tick before advancing physics (engine
     pauses waiting for terrain; nothing committed, `noise_counter` unchanged).
   - If `def.thermals` is `Some(thermal_def)`: anchors `next_wind_state.thermal_anchor` to
     `[geo_0.lat, geo_0.lon]` if absent, and evaluates `thermals::evaluate_thermal_updraft`.
4. **Pitot offset**:
   - `pitot_offset_body = sub(def.pitot_position_body_m, mass_properties(a, s_0.fuel).cg)`.
   - For Trainer 180 (`docs/design/m7-wind-profile.rs`), `pitot_position_body_m = [0.12, -2.65, -0.75]`
     (left wing pitot station).
5. **Velocity evaluation**:
   - `air_at_cg(pos) = mean_wind_ecef(pos, weather) + R_0 * g + R_n0 * (ridge + thermal)`
   - `gradient_body_at(att, r) = R(att)^T * R_0 * (J * r)` (equals `J * r` directly when
     `att == att_0`), where `J_zy = p_g`, `J_zx = q_g`, `J_yx = -r_g`.
   - `air_at_pitot(pos) = mean_wind_ecef(pos, weather) + R_0 * (g + J * r_pitot) + R_n0 * (ridge + thermal)`
   - **Zero-disturbance fast path**: when `g == 0`, `rotary == 0`, `ridge == 0`, `thermal == 0`,
     `air_at_cg` and `air_at_pitot` return `mean_wind_ecef(pos, weather)` directly and
     `gradient_body_at` returns `[0.0; 3]`, matching legacy `wind_at` to the exact bit!
6. **Commit discipline**:
   - Every RK4 stage, contact substep, and solver probe reads the SAME immutable `TickAirField`
     via scoped thread-local `with_active_field(&field, ...)`.
   - `next_wind_state` is attached to the returned `SimulationState` **only** when the tick
     returns `Ok(...)`. A rejected or failed tick commits nothing and leaves `noise_counter`
     unchanged.

## 2. Reader Wiring (No Double Counting)

All readers consult `active_field()` (which compiles away to `None` outside `#[cfg(test)]`):

- `crates/vfs-sim/src/aerodynamics.rs`: replaces `wind_at` with `field.air_at_cg(s.position)`, and
  subtracts `field.gradient_body_at(s.attitude, r)` from each surface's local velocity
  `v + omega x r`. **No rate perturbation is added to `omega` anywhere.**
- `crates/vfs-sim/src/systems/instruments.rs`: reads `field.air_at_pitot(out.position)` for pitot
  impact pressure (`PitotStaticState.pitot_pressure_pa` and `indicated_airspeed_mps`).
- `crates/vfs-sim/src/systems/mod.rs`: reads `field.air_at_cg(out.position)` for engine cooling
  airspeed.

## 3. Frozen Gate 2 (Full-Flight), Gate 4, Gate 5 & Gate 6 Specifications

### Gate 2 (Full-Flight Zero Intensity)
- Fly Trainer 180 airborne in cruise (120 ticks = 1 s) with `turbulence = 0.0`,
  `gust = wind_speed = 8.0 m/s`, flat terrain, and no thermals (`ridge: Some`, `thermals: None`),
  once with the wind group installed and once without it:
  - Every field of `SimulationState` (packed 25 f64s, `time`, `contact_mode`, `crashed`,
    `systems`) matches **to the exact bit** (`to_bits()`).
  - All 8 Dryden filter states remain `0.0_f64.to_bits()` (`0x0`).
  - `noise_counter == 120`.

### Gate 4 (When the Noise Advances)
1. **Failed tick & retry**: run a 60-tick flight with `ground::live::Admit` + `wind::field::Admit`
   on M7 ground contact in moderate turbulence (`turbulence = 2/3`). On a second engine, inject a
   contact solver fault (`fault_at_substep(Some(2))`) on tick 15, verify the engine pauses with
   `PauseReason::GroundSolveFailed`, verify `state` and `noise_counter` did NOT advance, clear the
   fault, unpause, and finish to 60 accepted ticks:
   - Final `SimulationState` (including all 8 Dryden states and `noise_counter == 60`) matches the
     uninterrupted flight **to the exact bit**.
2. **Pause & resume**: on a third engine, pause for 20 `step()` calls after tick 20, verify
   `noise_counter` stays `20` during pause, then unpause and finish to 60 accepted ticks:
   - Final `SimulationState` (including all 8 Dryden states and `noise_counter == 60`) matches the
     uninterrupted flight **to the exact bit**.
3. **4 vs 8 contact substeps**: run 30 contact ticks in moderate turbulence with 4 substeps and
   again with 8 substeps (same seed, initial state, and controls):
   - Every tick `0..30` draws the exact same `noise_counter` (`0..30`) and identical white-noise
     quad (`to_bits()`), and at end `noise_counter == 30` in both runs.
4. **Counter invariant**: `noise_counter == engine.ticks() as u64` after every accepted tick.

### Gate 5 (No Double Counting & Pitot Airspeed)
1. **Roll gradient `p_g` alone**: evaluate `aerodynamics::evaluate_forces` in trimmed cruise
   (`50 m/s`) under a `TickAirField` with ONLY `p_g = 0.15 rad/s` nonzero (`g = 0, q_g = r_g = 0`).
   Compare `f.moment[0]` (rolling moment) against directly computing each surface's force with
   vertical air velocity `w_air(r) = +p_g * r_y` (and `omega` unchanged):
   - Exact match to `< 1e-11` relative error (and positive `p_g` produces positive right-wing-down
     rolling moment `f.moment[0] > 0`).
2. **Pitch gradient `q_g` alone**: ONLY `q_g = 0.10 rad/s` nonzero -> `f.moment[1]` matches
   equivalent `w_air(r) = +q_g * r_x` at each surface to `< 1e-11` relative error, with no other
   path.
3. **Yaw gradient `r_g` alone**: ONLY `r_g = 0.10 rad/s` nonzero -> `f.moment[2]` matches
   equivalent `v_air(r) = -r_g * r_x` at each surface to `< 1e-11` relative error, with no other
   path.
4. **Pitot airspeed**: advance 1 tick of M3 systems with `PitotStaticState` under a `TickAirField`
   having `g = [3.0, 0.0, 0.0]`, `rotary = [0.2, -0.1, 0.15]` at `pitot_position_body_m = [0.12, -2.65, -0.75]`:
   - `PitotStaticState.pitot_pressure_pa` matches the exact compressible impact pressure lag target
     computed from `norm(v - air_at_pitot)` to `< 1e-12` relative error, and differs measurably
     from `norm(v - air_at_cg)` (proving the pitot reads at `r_pitot`, not CG).

### Gate 6 (The Convection Floor `V_min = 5 m/s`)
1. **Parked calm-air convection floor**: with `airspeed = 0 m/s`, `wind_speed = 0 m/s`,
   `turbulence = 2/3`, `TickAirField::prepare` clamps convection speed to `V_min = 5.0 m/s`
   (matching Gate 3's `V = 5 m/s` statistics verified in Step 2).
2. **Parked on brakes at idle for 60 s in moderate turbulence**: Trainer 180 on flat asphalt with
   M7 ground contact (`ground::live::Admit`) + wind (`wind::field::Admit`), parking brakes full
   (`brake_left = brake_right = 1.0`), throttle idle (`0.0`), calm mean wind (`wind_speed = 0`),
   moderate turbulence (`turbulence = 2/3`), 60 s (`7,200` ticks at 120 Hz):
   - Every contact solve converges (`Ok`, zero `GroundSolve` failures, zero crashes, `ticks == 7200`,
     `noise_counter == 7200`).
   - No braked main tire slides: after initial settle (`t >= 0.5 s`), `left-main` and `right-main`
     keep `tire_sticking == true` and `brake_holding == true` on every tick.
   - Measure and report total CG horizontal drift (m) and maximum CG speed (m/s) in Section 4.

---

## 4. Step 3 Results

*(To be populated after Step 3 runs against the frozen bounds above, without modifying any bound.)*
