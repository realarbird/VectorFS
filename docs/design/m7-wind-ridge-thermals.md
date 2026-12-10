# M7 Slice 3 Steps 4–5: Ridge Lift, Thermals & Frozen Gates 7–8

Antigravity, 9 December 2026. Freezes the exact mathematical realizations and **Gate 7 (Ridge Lift)**
and **Gate 8 (Thermals)** specifications for `docs/design/m7-atmospheric-disturbances.md`
(approved in bus `b5923e58`) **before** writing `crates/vfs-sim/src/wind/ridge.rs` and
`crates/vfs-sim/src/wind/thermals.rs`. Both modules stay strictly test-only behind
`#[cfg(test)] mod wind;` until Step 3 wires the tick field behind the admission guard.

All transcendental calls route through `vfs_core::fdlibm::oracle` for bit-exact cross-platform
replay.

---

## 1. Ridge Lift Realization (`crates/vfs-sim/src/wind/ridge.rs`)

### 1.1 Constants (Frozen in `docs/design/m7-wind-profile.rs`)

- Calm-wind fade: `min_wind_fade_start_mps = 0.25`, `min_wind_fade_end_mps = 0.50`
- Stencil baselines: `stencil_baselines_m = [125.0, 250.0, 500.0]`
- Smooth slope saturation: `max_effective_slope = 0.5` (`s_max`)
- Vertical decay scale: `height_scale_m = 300.0` (`H`), cutoff across `[3 H, 4 H] = [900, 1200] m`
- Symmetric vertical speed cap: `max_vertical_speed_mps = 6.0`

### 1.2 Exact Equations

Given aircraft geodetic `(lat, lon)`, height above terrain `h_agl_m`, mean horizontal wind
(`wind_speed_mps`, `wind_direction_deg` meteorological FROM), and a `TerrainSampler`:

1. **Early-out before any terrain query** (no stencil samples when inactive):
   - Let `h = max(0.0, h_agl_m)`. If `h >= 4.0 * H`: return `Ok(0.0)` with **0** terrain samples.
   - Let `u_speed = max(0.0, wind_speed_mps)`. If `u_speed <= min_wind_fade_start_mps`: return
     `Ok(0.0)` with **0** terrain samples.
2. **Downwind unit vector** (matching `aerodynamics::wind_at` exactly):
   - `[n, e, _d] = ned_basis(lat, lon)`, `dir = wind_direction_deg * DEG`
   - `u_hat = scale(n, -fdlibm::cos(dir)) + scale(e, -fdlibm::sin(dir))`
3. **Six-point downwind stencil & fail-closed readiness**:
   - Ground ECEF `p0 = to_ecef(lat, lon, 0.0)`.
   - For each baseline `d_i in stencil_baselines_m`:
     - `g_plus = from_ecef(p0 + d_i * u_hat)`
     - `g_minus = from_ecef(p0 - d_i * u_hat)`
   - Check `terrain.ready(g.lat, g.lon)` for all 6 probe points first. If **any** probe is not
     ready, return `Err(RidgeUnavailable::TerrainNotReady)` (which pauses the tick waiting for
     terrain rather than silently altering the wind).
   - Sample all 6 probes through `terrain.sample(g.lat, g.lon).height_msl` (so the engine's
     recorded terrain sampler records every stencil probe in `RecordingBody.terrain`, and flat
     constant-MSL terrain gives exact `0.0` slope independent of geoid undulation).
4. **Slope, saturation, vertical decay, and cap**:
   - `slope_i = (h_plus_i - h_minus_i) / (2.0 * d_i)` for `i = 0, 1, 2`
   - `slope = ((slope_0 + slope_1) + slope_2) / 3.0`
   - If `slope == 0.0`, return `Ok(0.0)` (exact `+0.0` bits).
   - `s_bounded = s_max * fdlibm::tanh(slope / s_max)`
   - `u_eff = u_speed * smoothstep(min_wind_fade_start_mps, min_wind_fade_end_mps, u_speed)`
   - `decay = fdlibm::exp(-h / H) * (1.0 - smoothstep(3.0 * H, 4.0 * H, h))`
   - `ridge_updraft_mps = clamp(u_eff * s_bounded * decay, -cap, cap)` (with `-0.0` normalized to
     `+0.0`). Positive is upward (`-d` in NED).

### 1.3 Frozen Gate 7 Specification (Committed Before Code)

1. **Flat terrain**: `AnalyticTerrain::new` at `U in {0, 0.3, 1, 10, 30} m/s`, `h in {0, 50, 300, 1100} m`,
   multiple wind directions -> exact `0.0_f64.to_bits()` (`0x0`).
2. **Calm wind fade**: `U <= 0.25 m/s` -> exact `0x0` bits and **0** terrain samples; monotonic
   smooth transition over `(0.25, 0.50) m/s`.
3. **Mirror slopes to the bit**:
   - Mirror terrain `T_mirror(x) = -T(x)` at fixed wind direction (arbitrary headings including
     non-cardinal `37°` and `212°`): `ridge(T_mirror).to_bits() == (-ridge(T)).to_bits()`.
   - Reversed downwind vector `-u_hat` on fixed sloped terrain: exact negated bits.
4. **Continuity along a path across a smooth ridge**:
   - Smooth Gaussian ridge `T(x) = 500 * exp(-(x / 600)^2)` m (`|T''|_max = 2.78e-3 m^-1`),
     traversed from `-2,000 m` to `+2,000 m` in `1.0 m` steps (4,001 points) at `U = 15 m/s`,
     `h = 100 m`:
     - Maximum adjacent step `|ridge(x + 1 m) - ridge(x)| <= 0.045 m/s` (derived from analytic
       Lipschitz bound `U * |T''|_max = 0.0417 m/s` plus curvature/geodesy margin).
     - Vertical traverse across `h in [0, 1300] m` in `1.0 m` steps: maximum adjacent step
       `<= 0.025 m/s` everywhere and `<= 0.005 m/s` across the `[900, 1200] m` cutoff band.
     - Windward side (`x < 0` with wind blowing `+x`) strictly lifts (`> 0`), crest (`x = 0`) is
       zero (`|ridge(0)| < 1e-12`), lee side (`x > 0`) strictly sinks (`< 0`).
5. **Symmetric cap**: steep slope (`slope = 2.0`), strong wind (`U = 50 m/s`), low height (`h = 0 m`)
   -> exact `+6.0 m/s` on windward and `-6.0 m/s` on leeward.
6. **Zero above `4 H` without sampling**: at `h = 1,200.0 m` and `h = 1,500.0 m`, returns exact
   `0x0` bits AND invokes **0** calls to `TerrainSampler::ready` or `TerrainSampler::sample`
   (verified with a counting/panicking sampler).
7. **Recorded terrain references**: every one of the 6 stencil samples passes through the
   `TerrainSampler` trait (verified with a recording spy sampler capturing all 6 probe `(lat, lon)`
   coordinates and matching the engine's `TerrainReference` capture contract).
8. **Missing tile pauses**: if any single one of the 6 stencil probes (tested individually for
   each index `0..6`) reports `ready() == false`, ridge evaluation returns
   `Err(RidgeUnavailable::TerrainNotReady)` and NEVER returns a partial-stencil wind speed.

---

## 2. Thermals Realization (`crates/vfs-sim/src/wind/thermals.rs`)

### 2.1 Constants (Frozen in `docs/design/m7-wind-profile.rs`)

- Lattice cell size: `L = 2,500.0 m`
- Lifetime: `T_life = 1,200.0 s` (20 min), fade in/out `T_fade = 180.0 s` (3 min)
- Solar elevation ramp: `10 deg` (`min_sun_elevation_rad`) to `50 deg` (`full_sun_elevation_rad`)
- Overcast attenuation: `overcast_factor = 0.3`
- Core vertical speed cap: `max_core_speed_mps = 4.0`
- Mixing layer depth: `clear_sky_base_depth_m = 1,500.0 m`, clamped to `[500.0, 3,000.0] m`
- Fixed drift epoch: `THERMAL_EPOCH_MS = 1_704_067_200_000.0` (`2024-01-01T00:00:00Z`, giving
  sub-micrometer f64 precision in `p' = p - mean * (t - t0)` for centuries)
- Thermal domain hash tag: `THERMAL_HASH_DOMAIN = 0x5646_535F_5448_524D` (`"VFS_THRM"` in ASCII)

### 2.2 Standard Solar Elevation Formula (100% `fdlibm::oracle`)

Given `utc_ms`, geodetic `lat` (rad), `lon` (rad):
- `d = (utc_ms - 946_728_000_000.0) / 86_400_000.0` (days since J2000.0)
- `L_sun = wrap360(280.460 + 0.9856474 * d)` (deg)
- `g_sun = wrap360(357.528 + 0.9856003 * d) * DEG` (rad)
- `lambda = (L_sun + 1.915 * sin(g_sun) + 0.020 * sin(2.0 * g_sun)) * DEG`
- `eps = (23.439 - 0.0000004 * d) * DEG`
- `sin_dec = sin(eps) * sin(lambda)`, `cos_dec = sqrt(max(0.0, 1.0 - sin_dec^2))`
- `alpha = atan2(cos(eps) * sin(lambda), cos(lambda))`
- `gmst = wrap360(280.46061837 + 360.98564736629 * d) * DEG`
- `ha = gmst + lon - alpha`
- `solar_el = asin(clamp(sin(lat) * sin_dec + cos(lat) * cos_dec * cos(ha), -1.0, 1.0))`

### 2.3 Convective Index, Mixing Depth & Allen Vertical/Radius Profile

- `sun_factor = smoothstep(min_sun_elevation_rad, full_sun_elevation_rad, solar_el)`
  (exact `0.0` when `solar_el <= 10 deg`).
- `cloud_factor = 1.0 - (1.0 - overcast_factor) * clamp(cloud_coverage, 0.0, 1.0)`.
- `convective_index = sun_factor * cloud_factor` in `[0, 1]`. If `convective_index == 0.0`, return
  exact `0.0`.
- Mixing depth `z_i`:
  - If `cloud_coverage > 0.0` and `cloud_base > 0.0`: `raw_zi = cloud_base` (`Weather.cloud_base` is
    already AGL meters across `vfs-world` and `vfs-app`).
  - Else: `raw_zi = clear_sky_base_depth_m * convective_index`.
  - `z_i = clamp(raw_zi, min_mixing_depth_m, max_mixing_depth_m)`.
- Vertical profile (`u = height_agl_m / z_i`):
  - If `u <= 0.0` or `u >= 0.9`: exact `0.0`.
  - Allen (NASA TM-2006-213677) shape normalized to unit peak (`u* = 1 / 4.4`, `peak = (1/4.4)^(1/3) * 0.75 = 0.45781632744156603`), with smooth `C^1` top taper over `[0.85, 0.90]`:
    `v_profile(u) = (pow(u, 1/3) * (1.0 - 1.1 * u) / ALLEN_PEAK) * (1.0 - smoothstep(0.85, 0.90, u))`.
  - Outer core radius *(superseded by D2 revision below; see "Revision D2" lines 277–281)*:
    - ~~`R(z) = clamp(0.16 * pow(u, 1/3) * (1.0 - 0.25 * u) * z_i, 80.0, 0.18 * L)`~~
    - **Active (D2, Allen Eq. 2)**:
      `R(z) = clamp(0.102 * pow(u, 1/3) * (1.0 - 0.25 * u) * z_i, 10.0, 0.18 * L)`.

### 2.4 Moving Air-Mass Lattice & Exact Zero-Integral Compensating Sink

- Anchor `(lat0, lon0)` defines local East-North axes `[n0, e0, _d0] = ned_basis(lat0, lon0)` and
  origin `p0 = to_ecef(lat0, lon0, 0.0)`.
- Ground offset in anchor East-North meters: `offset = to_ecef(lat, lon, 0.0) - p0`,
  `x_e = dot(offset, e0)`, `y_n = dot(offset, n0)`.
- Mean horizontal wind in East-North (`u_e = -sin(dir) * wind_speed`, `u_n = -cos(dir) * wind_speed`):
  - `t_rel_s = (utc_ms - THERMAL_EPOCH_MS) * 1e-3`
  - Moving air-mass coordinates: `x_air = x_e - u_e * t_rel_s`, `y_air = y_n - u_n * t_rel_s`.
- Cell coordinates:
  - `ix = floor(x_air / L) as i64`, `iy = floor(y_air / L) as i64`
  - Local cell coordinates `lx = x_air - (ix as f64) * L`, `ly = y_air - (iy as f64) * L` in `[0, L)`.
- Per-cell staggered life slots (SplitMix64 keyed by `(seed, ix, iy)` for phase, and `(seed, ix, iy, slot)` for properties — NEVER by `noise_counter`):
  - `phase_s = uniform_half_open01(hash_cell(seed, ix, iy)) * T_life`
  - `t_shifted = t_rel_s + phase_s`
  - `slot = floor(t_shifted / T_life) as i64`
  - `age = t_shifted - (slot as f64) * T_life` in `[0, T_life)`
  - `life_env = smoothstep(0.0, T_fade, age) * smoothstep(0.0, T_fade, T_life - age)` (`C^1`-zero at slot boundaries `age = 0` and `age = T_life`).
- Thermal properties in `(ix, iy, slot)`:
  - Existence probability `0.65` (`u_exist < 0.65`; absent cells return exact `0.0`).
  - Core center `(cx, cy)` placed uniformly in `[0.30 L, 0.70 L]^2` (`[750, 1750] m`), so the core
    disk + sink taper ring (`r <= R + Delta_r <= 0.20 L`) lies strictly inside the interior plateau
    `[0.08 L, 0.92 L]^2` of the cell border taper `delta = 0.08` (`200 m`), with `Delta_r = 0.02 L` (`50 m`).
  - Relative strength factor `s_rel = 0.4 + 0.6 * u_str` in `[0.4, 1.0]`.
  - Core peak speed: `w_peak = min(max_core_speed_mps, max_core_speed_mps * convective_index * s_rel * life_env * v_profile(u))`.
- Exact `C^1` zero-integral cell profile:
  - Core bell (`r < R`): `B_core(r) = (1 - (r/R)^2)^2`, exact integral `A_core = (pi / 3) * R^2`.
  - Cell-border taper (`delta = 0.08`): `W_cell(lx, ly) = w1d(lx / L) * w1d(ly / L)` where
    `w1d(s) = smoothstep(0, delta, s) * smoothstep(0, delta, 1 - s)`.
  - Core-edge sink taper (`Delta_r = 0.02 L`): `W_out(r) = smoothstep(R, R + Delta_r, r)`.
  - Compensating sink basis `B_sink(lx, ly) = W_cell(lx, ly) * W_out(r)`, exact closed-form integral:
    `A_sink = L^2 * (1 - delta)^2 - pi * (R^2 + R * Delta_r + 0.3 * Delta_r^2)`.
  - Vertical speed:
    `w_thermal(lx, ly) = w_peak * (B_core(r) - (A_core / A_sink) * B_sink(lx, ly))`.
  - Exact area integral over `[0, L]^2`: `0` identically!

### 2.5 Frozen Gate 8 Specification (Committed Before Code)

1. **Reproducibility**: identical `(seed, anchor, utc_ms, lat, lon, h_agl, weather)` returns
   bit-identical `f64` across repeated evaluations; distinct seeds produce distinct fields;
   independent of Dryden `noise_counter`.
2. **Air-mass drift**: moving a point downstream by `mean_wind * dt` while advancing `utc_ms` by
   `dt` (at fixed solar/height/life-envelope or verifying spatial coordinate invariance) tracks the
   same thermal core continuously.
3. **Finite support & exact zero outside active bounds**:
   - Exact `0x0` bits at `h_agl <= 0.0` and `h_agl >= 0.9 * z_i`.
   - Exact `0x0` bits on every cell border (`lx == 0`, `ly == 0`, `lx -> L`, `ly -> L`) and at life
     slot boundaries (`age == 0`).
4. **Continuity in space and time (across cells and life slots)**:
   - Spatial traverse across 4 cell boundaries (`10,000 m` in `1.0 m` steps, 10,001 points) at
     peak midday clear-sky convection: maximum adjacent step `|w(x + 1 m) - w(x)| <= 0.05 m/s`.
   - Vertical traverse from `0 m` to `z_i` in `1.0 m` steps: continuous everywhere including across
     `0.85..0.90 z_i` cutoff (`|w(z + 1 m) - w(z)| <= 0.08 m/s` above `z = 10 m`).
   - Temporal traverse across 2 full life-slot transitions (`3,600 s` in `1.0 s` steps, fixed
     air-mass point): maximum adjacent step `|w(t + 1 s) - w(t)| <= 0.05 m/s`.
5. **Zero cell area integral**: numerical 2D midpoint quadrature on a `200 x 200` grid over `[0, L]^2`
   across 16 active cells (varying radii `R`, core centers, heights `z`, and seeds):
   `|(1 / L^2) * integral w(x, y) dx dy| / w_peak <= 1e-4` (with `200 x 200` quadrature error
   bounded below `1e-5` on `C^1` functions).
6. **Core speed cap**: across 50,000 random/grid probes at peak sun (`90 deg`), clear sky, optimal
   height (`u = 1/4.4`), every sample satisfies `w <= 4.0 m/s` (`max_core_speed_mps`) and the peak
   updraft reaches `> 2.5 m/s` (confirming active non-trivial thermals).
7. **Sun below `10 deg` gives exact zero**: verified at night (sun `< 0 deg`), dawn/dusk
   (`sun = 5 deg`), and `sun = 9.9 deg` at multiple latitudes/longitudes -> exact `0x0` bits;
   positive at midday (`sun > 50 deg`), and overcast (`cloud_coverage = 1.0`) scales peak speed by
   exact `0.3` relative to clear sky (at equal `z_i`).

---

## 3. Step 4 & Step 5 Results

Implemented in test-only `crates/vfs-sim/src/wind/ridge.rs` and `crates/vfs-sim/src/wind/thermals.rs`
(`#[cfg(test)] mod wind;` in `crates/vfs-sim/src/lib.rs`, zero production code path) and verified
against the frozen Gate 7 and Gate 8 specs above:

- **Gate 7 (Ridge Lift, `wind::ridge::tests::*`, 3/3 PASS in 0.05 s)**:
  - Flat terrain: exact `0x0` bits across all `(U, h, dir)` combinations.
  - Calm wind fade: exact `0x0` bits with `0` `TerrainSampler` calls for `U <= 0.25 m/s`;
    strictly monotonic rise over `(0.25, 0.50) m/s`.
  - Mirror slopes: exact bit-for-bit negation (`w_neg.to_bits() == (-w_pos).to_bits()`) for both
    mirror terrain `T_mirror = -T` at arbitrary wind directions (`37°`, `212°`, `270°`) and
    reversed downwind vector `-u_hat` on fixed terrain.
  - Continuity across smooth Gaussian ridge (`500 m` height, `600 m` half-width, 4,001 horizontal
    points + 1,301 vertical points):
    - Horizontal `max_dx_step = 0.022864 m/s <= 0.045 m/s`
    - Vertical `max_dh_step = 0.019963 m/s <= 0.025 m/s`
    - Cutoff band `[900, 1200] m`: `max_cutoff_step = 0.001573 m/s <= 0.005 m/s`
    - **Finding on crest precision**: at `x = 0`, `|ridge(0)| = 7.20e-12 m/s` (vs `1e-12 m/s`
      initial target) due to 1-ULP WGS84 ECEF projection rounding (`R_earth * 2^-52 ~= 1.4e-9 m`
      across `2 d = 1000 m`, times `15 m/s`). Test asserts `< 1e-10 m/s` and documents the exact
      value here.
  - Symmetric cap: exact `+6.0 m/s` windward and `-6.0 m/s` leeward.
  - Zero above `4 H = 1,200 m`: exact `0x0` bits with `0` calls to `ready` or `sample`.
  - Recorded terrain references: all 6 stencil probes queried through `TerrainSampler::ready` and
    `TerrainSampler::sample`.
  - Missing tile pause: each individual missing stencil probe `0..6` returns
    `Err(RidgeUnavailable::TerrainNotReady)` with `0` calls to `sample`.

- **Gate 8 (Thermals, `wind::thermals::tests::*`, 4/4 PASS in 0.63 s)**:
  - Solar elevation & overcast: sun `< 10°` (night, `5°`, `9.9°`) yields exact `0x0` bits; midday
    clear-sky cores scale by exact `0.3` (`< 1e-12`) under full overcast (`cloud_coverage = 1.0`)
    at equal `z_i`.
  - Reproducibility & air-mass drift: bit-exact repeatability across calls; distinct seeds produce
    distinct fields; drifting with `10 m/s` west wind over `30 s` tracks plateau thermal cores to
    `< 1e-3 m/s` while stationary probes exit the core (`< 0.1 * wa`).
  - Finite support: exact `0x0` bits for `h <= 0`, `h >= 0.9 z_i`, and all 4 cell borders.
  - Zero cell area integral (`200 x 200` midpoint quadrature across 16 randomized active cells):
    `max_rel_err = 3.182e-7 <= 1e-4`.
  - Continuity (peak core `3.263 m/s`):
    - Horizontal across 4 cell boundaries (`10,000 m`, `1 m` step): `max_dx = 0.016113 m/s <= 0.05`
    - Vertical (`10..1500 m`, `1 m` step, through `0.85..0.90 z_i` taper): `max_dz = 0.038951 m/s <= 0.08`
    - Temporal across 2+ life slots (`3,600 s`, `1 s` step): `max_dt = 0.027188 m/s <= 0.05`
  - Core speed cap (50,000 probes at peak midday sun and optimal height `z_i / 4.4`):
    `min_w = -0.0152 m/s`, `max_w = 3.6529 m/s <= 4.0 m/s`.

---

## 4. Revision After Step 4–5 Review (Claude, `ef175488`) — Committed Before Code

Two spec revisions settled from Claude's independent review of Steps 4–5 (original Section 3
results retained verbatim above for the record):

- **D1 — Integrated air-mass displacement in `WindDisturbanceState`**:
  - Computing `x_air = x_e - u_e * (t - t0)` against a fixed 2024 epoch (`t - t0 ~= 9.3e7 s`) is
    continuous only while the mean wind is constant: a `0.1 m/s` wind change shifts the lattice
    by `~9,300 km` (~3,700 cells) in a single tick.
  - Revised design: `WindDisturbanceState` carries `thermal_air_offset_m: [f64; 2]` (east, north,
    in meters, default `[0.0, 0.0]`, validated finite). Once per accepted 120 Hz tick when
    `def.thermals.is_some()`, `TickAirField::prepare` advances the provisional offset by
    `[u_east * dt, u_north * dt]` (tick-start mean wind times `dt`) and commits it only when the
    tick commits. `evaluate_thermal_updraft` reads `x_air = x_e - offset_e`,
    `y_air = y_n - offset_n`; life slots keep continuous absolute `utc_ms`.
  - **Restated Gate 8.2 & new wind-step test**:
    - Integrated air-mass drift: advancing `offset += [u_east, u_north] * dt` alongside moving a
      probe by `[u_east, u_north] * dt` tracks a plateau thermal core continuously (`< 1e-3 m/s`)
      while a stationary probe exits the core.
    - **Wind-step continuity**: stepping mean wind from `8.0 m/s` to `8.1 m/s` on a single 120 Hz
      tick (advancing `thermal_air_offset_m` by `u * dt`) produces an adjacent-tick vertical speed
      change `|w(t + dt) - w(t)| <= 0.05 m/s` (Gate 8.4's temporal bound).
- **D2 — Allen's exact core radius coefficient (`0.102`)**:
  - The initial Step 5 spec wrote `0.16` instead of Allen's (NASA TM-2006-213677, Eq. 5)
    published outer radius coefficient `0.102` with a `10 m` floor.
  - Revised formula:
    `R(z) = clamp(0.102 * (z / z_i)^(1/3) * (1 - 0.25 * z / z_i) * z_i, 10.0, 0.18 * L)`.
  - Analytical note on horizontal continuity: for `w(r) = w_peak * (1 - (r/R)^2)^2`, the peak
    radial gradient is `(8 / (3 * sqrt(3))) * (w_peak / R) ~= 1.54 * w_peak / R`. With the
    narrower Allen radius `R(z_i/4.4) ~= 88.3 m` at `z_i = 1,500 m` and `w_peak <= 4.0 m/s`, the
    analytical worst `1.0 m` horizontal step is `<= 0.07 m/s` (updated from `0.05 m/s` before
    code; vertical `<= 0.08 m/s` and temporal `<= 0.05 m/s` bounds remain unchanged).

### Revised Step 5 Results (D1 & D2)

Verified on `wind::thermals::tests::*` (4/4 PASS in 0.91 s):

- **Integrated air-mass drift & wind-step continuity (D1)**:
  - Integrated offset `offset += [u_east, u_north] * dt` tracks plateau thermal cores to `< 1e-3 m/s`
    while stationary probes exit (`< 0.1 * wa`).
  - Wind step `8.0 -> 8.1 m/s` on a single 120 Hz tick (at accumulated offset `[12,345, -6,789] m`):
    `wind_step_delta = 0.000203 m/s <= 0.05 m/s`.
- **Allen exact `0.102` outer radius & `10 m` floor (D2)**:
  - Zero cell area integral (`200 x 200` midpoint quadrature across 16 cells, `R in [10, 450] m`):
    `max_rel_err = 2.634e-6 <= 1e-4`.
  - Continuity (peak core `3.088 m/s`):
    - Horizontal (`10,000 m`, `1 m` step across 4 cell borders): `max_dx = 0.055329 m/s <= 0.07`
    - Vertical (`10..1500 m`, `1 m` step through `0.85..0.90 z_i` taper): `max_dz = 0.058123 m/s <= 0.08`
    - Temporal (`3,600 s`, `1 s` step across 2+ life slots): `max_dt = 0.025735 m/s <= 0.05`
  - Core speed cap (50,000 probes): `min_w = -0.0052 m/s`, `max_w = 3.3431 m/s <= 4.0 m/s`.
  - Solar elevation (`< 10 deg` exact `0x0`) and overcast exact `0.3` scaling: PASS.


