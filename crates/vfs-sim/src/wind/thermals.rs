//! M7 slice 3 step 5: authored convective thermal lattice with exact C1 zero-integral
//! compensating sink (`docs/design/m7-wind-ridge-thermals.md`).
//!
//! Pure deterministic function of `(seed, anchor, utc_ms, lat, lon, height_agl_m, weather)`.
//! Independent of the Dryden `noise_counter`; all transcendental calls route through
//! `vfs_core::fdlibm::oracle`.
use super::noise::{splitmix64, uniform_half_open01};
use crate::error::SimError;
use std::f64::consts::PI;
use vfs_core::{
    fdlibm::oracle as fdlibm,
    flight_model::ThermalFieldDefinition,
    geodesy::{ned_basis, to_ecef},
    math::{DEG, clamp, dot, smoothstep, sub},
    types::Weather,
};

/// ASCII `"VFS_THRM"` domain tag separating thermal hashing from Dryden noise and ground roughness.
const THERMAL_HASH_DOMAIN: u64 = 0x5646_535F_5448_524D;

/// Fixed drift epoch `2024-01-01T00:00:00Z` in Unix ms, giving sub-micrometer f64 precision in
/// `p' = p - mean * (t - t0)` for centuries.
const THERMAL_EPOCH_MS: f64 = 1_704_067_200_000.0;

/// J2000.0 epoch (`2000-01-01T12:00:00Z`) in Unix ms.
const J2000_EPOCH_MS: f64 = 946_728_000_000.0;

/// Peak value of Allen's `u^(1/3) * (1 - 1.1 u)` at `u* = 1 / 4.4`: `(1/4.4)^(1/3) * 0.75`.
const ALLEN_PEAK: f64 = 0.457_816_327_441_566_03;

/// Cell border taper fraction `delta` (200 m for a 2,500 m cell).
const CELL_BORDER_DELTA: f64 = 0.08;

/// Core-edge sink taper width as a fraction of cell size (`Delta_r = 0.02 L = 50 m`).
const SINK_EDGE_TAPER_FRAC: f64 = 0.02;

/// Maximum core radius as a fraction of cell size (`0.18 L = 450 m`). Combined with core centers
/// in `[0.30 L, 0.70 L]^2` and `SINK_EDGE_TAPER_FRAC = 0.02`, the entire disk `r <= R + Delta_r`
/// lies strictly inside the flat plateau `[0.08 L, 0.92 L]^2` where `W_cell == 1`.
const MAX_CORE_RADIUS_FRAC: f64 = 0.18;

/// Minimum core radius, m (Allen, NASA TM-2006-213677, Eq. 5).
const MIN_CORE_RADIUS_M: f64 = 10.0;

/// Thermal existence probability per cell life slot.
const CELL_EXISTENCE_PROB: f64 = 0.65;

#[inline]
fn clean_zero(x: f64) -> f64 {
    if x == 0.0 { 0.0 } else { x }
}

#[inline]
fn wrap360(deg: f64) -> f64 {
    deg - 360.0 * fdlibm::floor(deg / 360.0)
}

/// Validate a [`ThermalFieldDefinition`] before use (fail closed).
pub(crate) fn checked_thermal_definition(def: &ThermalFieldDefinition) -> Result<(), SimError> {
    let positive = |v: f64| v.is_finite() && v > 0.0;
    let non_neg = |v: f64| v.is_finite() && v >= 0.0;
    if !positive(def.cell_size_m)
        || !positive(def.lifetime_s)
        || !positive(def.fade_duration_s)
        || def.fade_duration_s > 0.5 * def.lifetime_s
        || !non_neg(def.min_sun_elevation_rad)
        || !positive(def.full_sun_elevation_rad)
        || def.min_sun_elevation_rad >= def.full_sun_elevation_rad
        || def.full_sun_elevation_rad > 0.5 * PI
        || !non_neg(def.overcast_factor)
        || def.overcast_factor > 1.0
        || !positive(def.max_core_speed_mps)
        || !positive(def.clear_sky_base_depth_m)
        || !positive(def.min_mixing_depth_m)
        || !positive(def.max_mixing_depth_m)
        || def.min_mixing_depth_m > def.max_mixing_depth_m
    {
        return Err(SimError::InvalidInput("wind thermal definition"));
    }
    Ok(())
}

/// Standard low-precision solar elevation angle (radians) from Unix UTC ms and geodetic
/// `(lat, lon)` (radians), computed entirely through `vfs_core::fdlibm::oracle`.
pub(crate) fn solar_elevation_rad(utc_ms: f64, lat: f64, lon: f64) -> f64 {
    let d = (utc_ms - J2000_EPOCH_MS) / 86_400_000.0;
    let l_sun = wrap360(280.460 + 0.985_647_4 * d);
    let g_sun = wrap360(357.528 + 0.985_600_3 * d) * DEG;
    let lambda = (l_sun + 1.915 * fdlibm::sin(g_sun) + 0.020 * fdlibm::sin(2.0 * g_sun)) * DEG;
    let eps = (23.439 - 0.000_000_4 * d) * DEG;

    let sin_lam = fdlibm::sin(lambda);
    let cos_lam = fdlibm::cos(lambda);
    let sin_dec = fdlibm::sin(eps) * sin_lam;
    let cos_dec = fdlibm::sqrt((1.0 - sin_dec * sin_dec).max(0.0));
    let alpha = fdlibm::atan2(fdlibm::cos(eps) * sin_lam, cos_lam);

    let gmst = wrap360(280.460_618_37 + 360.985_647_366_29 * d) * DEG;
    let ha = gmst + lon - alpha;
    let sin_el = clamp(fdlibm::sin(lat) * sin_dec + fdlibm::cos(lat) * cos_dec * fdlibm::cos(ha), -1.0, 1.0);
    fdlibm::asin(sin_el)
}

/// Authored convective index in `[0, 1]` from solar elevation and cloud coverage.
pub(crate) fn convective_index(def: &ThermalFieldDefinition, solar_el_rad: f64, cloud_coverage: f64) -> f64 {
    let sun = smoothstep(def.min_sun_elevation_rad, def.full_sun_elevation_rad, solar_el_rad);
    if sun == 0.0 {
        return 0.0;
    }
    let cloud = clamp(cloud_coverage, 0.0, 1.0);
    let cloud_factor = 1.0 - (1.0 - def.overcast_factor) * cloud;
    clean_zero(sun * cloud_factor)
}

/// Mixing layer depth `z_i`, m, clamped to `[min_mixing_depth_m, max_mixing_depth_m]`.
pub(crate) fn mixing_layer_depth(def: &ThermalFieldDefinition, conv_idx: f64, weather: &Weather) -> f64 {
    let raw = if weather.cloud_coverage > 0.0 && weather.cloud_base > 0.0 {
        weather.cloud_base
    } else {
        def.clear_sky_base_depth_m * conv_idx
    };
    clamp(raw, def.min_mixing_depth_m, def.max_mixing_depth_m)
}

/// Allen (NASA TM-2006-213677) normalized vertical speed profile with C1 top taper over
/// `[0.85, 0.90]`, and outer core radius `R(z)`.
pub(crate) fn allen_vertical_and_radius(
    def: &ThermalFieldDefinition,
    height_agl_m: f64,
    z_i: f64,
) -> (f64, f64) {
    if height_agl_m <= 0.0 || z_i <= 0.0 {
        return (0.0, MIN_CORE_RADIUS_M);
    }
    let u = height_agl_m / z_i;
    if u >= 0.9 {
        return (0.0, MIN_CORE_RADIUS_M);
    }
    let u_cbrt = fdlibm::pow(u, 1.0 / 3.0);
    let raw_v = u_cbrt * (1.0 - 1.1 * u) / ALLEN_PEAK;
    let top_taper = 1.0 - smoothstep(0.85, 0.90, u);
    let v_prof = clamp(raw_v * top_taper, 0.0, 1.0);

    let max_r = MAX_CORE_RADIUS_FRAC * def.cell_size_m;
    let r_core = clamp(0.102 * u_cbrt * (1.0 - 0.25 * u) * z_i, MIN_CORE_RADIUS_M, max_r);
    (clean_zero(v_prof), r_core)
}

#[inline]
fn hash_cell(seed: u64, ix: i64, iy: i64) -> u64 {
    let h0 = splitmix64(seed ^ THERMAL_HASH_DOMAIN);
    let h1 = splitmix64(h0 ^ (ix as u64));
    splitmix64(h1 ^ (iy as u64))
}

#[inline]
fn hash_slot(cell_hash: u64, slot: i64, index: u64) -> u64 {
    let h = splitmix64(cell_hash ^ (slot as u64));
    splitmix64(h ^ index)
}

/// Exact C1 zero-integral vertical speed inside a single cell `[0, L]^2`:
/// core bell `(1 - (r/R)^2)^2` on `r < R` balanced by a uniform compensating sink tapered smoothly
/// to zero at both the cell border (`delta = 0.08`) and the core edge (`Delta_r = 0.02 L`).
pub(crate) fn cell_profile_at(
    lx: f64,
    ly: f64,
    l_cell: f64,
    cx: f64,
    cy: f64,
    r_core: f64,
    w_peak: f64,
) -> f64 {
    if w_peak == 0.0 || lx <= 0.0 || lx >= l_cell || ly <= 0.0 || ly >= l_cell {
        return 0.0;
    }
    let dx = lx - cx;
    let dy = ly - cy;
    let r2 = dx * dx + dy * dy;
    let r_core2 = r_core * r_core;

    if r2 < r_core2 {
        let q = 1.0 - r2 / r_core2;
        return clean_zero(w_peak * q * q);
    }

    let r = fdlibm::sqrt(r2);
    let delta_r = SINK_EDGE_TAPER_FRAC * l_cell;
    let w_out = smoothstep(r_core, r_core + delta_r, r);
    if w_out == 0.0 {
        return 0.0;
    }

    let sx = lx / l_cell;
    let sy = ly / l_cell;
    let wx = smoothstep(0.0, CELL_BORDER_DELTA, sx) * smoothstep(0.0, CELL_BORDER_DELTA, 1.0 - sx);
    let wy = smoothstep(0.0, CELL_BORDER_DELTA, sy) * smoothstep(0.0, CELL_BORDER_DELTA, 1.0 - sy);
    let b_sink = wx * wy * w_out;
    if b_sink == 0.0 {
        return 0.0;
    }

    let a_core = (PI / 3.0) * r_core2;
    let one_minus_d = 1.0 - CELL_BORDER_DELTA;
    let a_cell = l_cell * l_cell * one_minus_d * one_minus_d;
    let a_hole = PI * (r_core2 + r_core * delta_r + 0.3 * delta_r * delta_r);
    let a_sink = a_cell - a_hole;
    clean_zero(-w_peak * (a_core / a_sink) * b_sink)
}

/// Horizontal mean wind velocity `[u_east, u_north]` (m/s, direction toward which the wind blows)
/// for integrating the thermal lattice air-mass offset once per accepted tick (D1).
#[inline]
pub(crate) fn mean_wind_en_mps(weather: &Weather) -> [f64; 2] {
    let dir = weather.wind_direction * DEG;
    [-fdlibm::sin(dir) * weather.wind_speed, -fdlibm::cos(dir) * weather.wind_speed]
}

/// Evaluate thermal vertical updraft speed (m/s, positive upward) at `(lat, lon, height_agl_m)`
/// using the integrated air-mass displacement `air_offset_m = [east_m, north_m]`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn evaluate_thermal_updraft(
    def: &ThermalFieldDefinition,
    seed: u64,
    anchor_lat_lon: [f64; 2],
    air_offset_m: [f64; 2],
    utc_ms: f64,
    lat: f64,
    lon: f64,
    height_agl_m: f64,
    weather: &Weather,
) -> f64 {
    let solar_el = solar_elevation_rad(utc_ms, lat, lon);
    let conv_idx = convective_index(def, solar_el, weather.cloud_coverage);
    if conv_idx == 0.0 {
        return 0.0;
    }
    let z_i = mixing_layer_depth(def, conv_idx, weather);
    let (v_prof, r_core) = allen_vertical_and_radius(def, height_agl_m, z_i);
    if v_prof == 0.0 {
        return 0.0;
    }

    // Local East-North position relative to session anchor, shifted by integrated air-mass offset.
    let [n0, e0, _d0] = ned_basis(anchor_lat_lon[0], anchor_lat_lon[1]);
    let p0 = to_ecef(anchor_lat_lon[0], anchor_lat_lon[1], 0.0);
    let offset = sub(to_ecef(lat, lon, 0.0), p0);
    let x_e = dot(offset, e0);
    let y_n = dot(offset, n0);

    let x_air = x_e - air_offset_m[0];
    let y_air = y_n - air_offset_m[1];
    let t_rel_s = (utc_ms - THERMAL_EPOCH_MS) * 1e-3;

    let l_cell = def.cell_size_m;
    let ix_f = fdlibm::floor(x_air / l_cell);
    let iy_f = fdlibm::floor(y_air / l_cell);
    let ix = ix_f as i64;
    let iy = iy_f as i64;
    let lx = x_air - ix_f * l_cell;
    let ly = y_air - iy_f * l_cell;

    let c_hash = hash_cell(seed, ix, iy);
    let phase_s = uniform_half_open01(c_hash) * def.lifetime_s;
    let t_shifted = t_rel_s + phase_s;
    let slot_f = fdlibm::floor(t_shifted / def.lifetime_s);
    let slot = slot_f as i64;
    let age = t_shifted - slot_f * def.lifetime_s;

    let life_env = smoothstep(0.0, def.fade_duration_s, age)
        * smoothstep(0.0, def.fade_duration_s, def.lifetime_s - age);
    if life_env == 0.0 {
        return 0.0;
    }

    let u_exist = uniform_half_open01(hash_slot(c_hash, slot, 0));
    if u_exist >= CELL_EXISTENCE_PROB {
        return 0.0;
    }
    let ux = uniform_half_open01(hash_slot(c_hash, slot, 1));
    let uy = uniform_half_open01(hash_slot(c_hash, slot, 2));
    let u_str = uniform_half_open01(hash_slot(c_hash, slot, 3));

    let cx = (0.30 + 0.40 * ux) * l_cell;
    let cy = (0.30 + 0.40 * uy) * l_cell;
    let s_rel = 0.4 + 0.6 * u_str;
    let w_peak = (def.max_core_speed_mps * conv_idx * s_rel * life_env * v_prof).min(def.max_core_speed_mps);

    cell_profile_at(lx, ly, l_cell, cx, cy, r_core, w_peak)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wind::profile;
    use vfs_core::{
        geodesy::from_ecef,
        math::{add, scale},
    };

    fn thermal_def() -> ThermalFieldDefinition {
        profile::wind_profile().thermals.unwrap()
    }

    /// Summer solstice local solar noon at KJAC (`43.61°N, 110.74°W`): 2026-06-21T19:23:00Z.
    /// Sun elevation is ~69.8° (> 50° full convection).
    const SUMMER_NOON_UTC_MS: f64 = 1_782_069_780_000.0;

    /// Summer night at KJAC: 2026-06-21T07:23:00Z (sun well below horizon).
    const SUMMER_NIGHT_UTC_MS: f64 = 1_782_026_580_000.0;

    #[test]
    fn gate8_solar_elevation_low_sun_zero_and_overcast_scaling() {
        let def = thermal_def();
        checked_thermal_definition(&def).unwrap();

        let mut bad = def;
        bad.fade_duration_s = 0.6 * bad.lifetime_s;
        assert!(checked_thermal_definition(&bad).is_err());

        let lat = 43.6073 * DEG;
        let lon = -110.7377 * DEG;
        let el_noon = solar_elevation_rad(SUMMER_NOON_UTC_MS, lat, lon);
        let el_night = solar_elevation_rad(SUMMER_NIGHT_UTC_MS, lat, lon);
        assert!(el_noon > 60.0 * DEG && el_noon < 75.0 * DEG, "noon el={}", el_noon / DEG);
        assert!(el_night < -15.0 * DEG, "night el={}", el_night / DEG);

        // Find UTC times where solar elevation is ~5° and ~9.9° (morning rise at KJAC).
        let find_el_utc = |target_deg: f64| -> f64 {
            let mut lo = SUMMER_NIGHT_UTC_MS;
            let mut hi = SUMMER_NOON_UTC_MS;
            for _ in 0..50 {
                let mid = 0.5 * (lo + hi);
                if solar_elevation_rad(mid, lat, lon) < target_deg * DEG {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            0.5 * (lo + hi)
        };
        let utc_5deg = find_el_utc(5.0);
        let utc_9_9deg = find_el_utc(9.9);
        let zero_bits = 0.0_f64.to_bits();

        let clear = Weather { cloud_coverage: 0.0, cloud_base: 1500.0, ..Weather::default() };
        let anchor = [lat, lon];
        let [n0, e0, _d0] = ned_basis(lat, lon);
        let p0 = to_ecef(lat, lon, 0.0);

        // Sun below 10° -> exact 0x0 bits across 25 points.
        let zero_off = [0.0, 0.0];
        for &utc in &[SUMMER_NIGHT_UTC_MS, utc_5deg, utc_9_9deg] {
            for ix in 0..5 {
                for iy in 0..5 {
                    let g = from_ecef(add(
                        p0,
                        add(scale(e0, (ix as f64) * 400.0), scale(n0, (iy as f64) * 400.0)),
                    ));
                    let w = evaluate_thermal_updraft(
                        &def, 172, anchor, zero_off, utc, g.lat, g.lon, 350.0, &clear,
                    );
                    assert_eq!(w.to_bits(), zero_bits, "sun<10deg must give exact 0: utc={utc} w={w}");
                }
            }
        }

        // Overcast scales peak updraft by exact 0.3 at equal mixing depth z_i = 1500 m.
        let overcast = Weather { cloud_coverage: 1.0, cloud_base: 1500.0, ..Weather::default() };
        let mut found_nonzero = 0usize;
        for ix in 0..80 {
            for iy in 0..80 {
                let g = from_ecef(add(p0, add(scale(e0, (ix as f64) * 50.0), scale(n0, (iy as f64) * 50.0))));
                let w_clr = evaluate_thermal_updraft(
                    &def,
                    172,
                    anchor,
                    zero_off,
                    SUMMER_NOON_UTC_MS,
                    g.lat,
                    g.lon,
                    340.0,
                    &clear,
                );
                let w_ovc = evaluate_thermal_updraft(
                    &def,
                    172,
                    anchor,
                    zero_off,
                    SUMMER_NOON_UTC_MS,
                    g.lat,
                    g.lon,
                    340.0,
                    &overcast,
                );
                if w_clr > 1.0 {
                    found_nonzero += 1;
                    assert!(
                        (w_ovc - 0.3 * w_clr).abs() < 1e-12,
                        "overcast must scale by 0.3: clear={w_clr} ovc={w_ovc}"
                    );
                }
            }
        }
        assert!(found_nonzero > 0, "must find active thermal core at summer noon");
    }

    #[test]
    fn gate8_reproducibility_drift_finite_support_and_cap() {
        let def = thermal_def();
        let lat = 43.6073 * DEG;
        let lon = -110.7377 * DEG;
        let anchor = [lat, lon];
        let [n0, e0, _d0] = ned_basis(lat, lon);
        let p0 = to_ecef(lat, lon, 0.0);
        let clear = Weather {
            wind_speed: 10.0,
            wind_direction: 270.0,
            cloud_coverage: 0.0,
            cloud_base: 1500.0,
            ..Weather::default()
        };
        let zero_bits = 0.0_f64.to_bits();
        let zero_off = [0.0, 0.0];

        // 1) Reproducibility & seed independence.
        let g_mid = from_ecef(add(p0, add(scale(e0, 1250.0), scale(n0, 1250.0))));
        let w1 = evaluate_thermal_updraft(
            &def,
            172,
            anchor,
            zero_off,
            SUMMER_NOON_UTC_MS,
            g_mid.lat,
            g_mid.lon,
            340.0,
            &clear,
        );
        let w2 = evaluate_thermal_updraft(
            &def,
            172,
            anchor,
            zero_off,
            SUMMER_NOON_UTC_MS,
            g_mid.lat,
            g_mid.lon,
            340.0,
            &clear,
        );
        assert_eq!(w1.to_bits(), w2.to_bits());

        // 2) Finite vertical support: exact 0x0 at h <= 0 and h >= 0.9 * z_i.
        let z_i = 1500.0;
        for &h in &[-5.0, 0.0, 0.9 * z_i, z_i, 2500.0] {
            let w = evaluate_thermal_updraft(
                &def,
                172,
                anchor,
                zero_off,
                SUMMER_NOON_UTC_MS,
                g_mid.lat,
                g_mid.lon,
                h,
                &clear,
            );
            assert_eq!(w.to_bits(), zero_bits, "vertical support h={h}: {w}");
        }

        // 3) Finite cell-border support: exact 0x0 on borders lx == 0, ly == 0, lx == L, ly == L.
        assert_eq!(cell_profile_at(0.0, 1250.0, 2500.0, 1250.0, 1250.0, 250.0, 4.0).to_bits(), zero_bits);
        assert_eq!(cell_profile_at(2500.0, 1250.0, 2500.0, 1250.0, 1250.0, 250.0, 4.0).to_bits(), zero_bits);
        assert_eq!(cell_profile_at(1250.0, 0.0, 2500.0, 1250.0, 1250.0, 250.0, 4.0).to_bits(), zero_bits);
        assert_eq!(cell_profile_at(1250.0, 2500.0, 2500.0, 1250.0, 1250.0, 250.0, 4.0).to_bits(), zero_bits);

        // 4) Integrated air-mass drift (D1): advancing air_offset_m by mean_wind * dt alongside
        //    moving the probe by mean_wind * dt tracks a plateau thermal core continuously while a
        //    stationary probe exits the core.
        let mut drift_checked = false;
        let mut best_wa = 0.0f64;
        let mut best_diff = f64::INFINITY;
        let mut wind_step_max_delta = 0.0f64;
        let u_clear = mean_wind_en_mps(&clear);
        'outer: for ix in 0..100 {
            for iy in 0..100 {
                let x0 = (ix as f64) * 50.0;
                let y0 = (iy as f64) * 50.0;
                let g0 = from_ecef(add(p0, add(scale(e0, x0), scale(n0, y0))));
                let wa = evaluate_thermal_updraft(
                    &def,
                    172,
                    anchor,
                    zero_off,
                    SUMMER_NOON_UTC_MS,
                    g0.lat,
                    g0.lon,
                    340.0,
                    &clear,
                );
                best_wa = best_wa.max(wa);
                if wa > 1.5 {
                    let dt_s = 30.0;
                    let off1 = [u_clear[0] * dt_s, u_clear[1] * dt_s];
                    let g1 = from_ecef(add(p0, add(scale(e0, x0 + off1[0]), scale(n0, y0 + off1[1]))));
                    let wb = evaluate_thermal_updraft(
                        &def,
                        172,
                        anchor,
                        off1,
                        SUMMER_NOON_UTC_MS + dt_s * 1000.0,
                        g1.lat,
                        g1.lon,
                        340.0,
                        &clear,
                    );
                    let w_stat = evaluate_thermal_updraft(
                        &def,
                        172,
                        anchor,
                        off1,
                        SUMMER_NOON_UTC_MS + dt_s * 1000.0,
                        g0.lat,
                        g0.lon,
                        340.0,
                        &clear,
                    );
                    let diff = (wb - wa).abs();
                    best_diff = best_diff.min(diff);

                    // D1 wind-step continuity: step mean wind from 8.0 -> 8.1 m/s on one 120 Hz tick.
                    let w80 = Weather { wind_speed: 8.0, ..clear };
                    let w81 = Weather { wind_speed: 8.1, ..clear };
                    let dt_tick = 1.0 / 120.0;
                    let off_before = [12_345.0, -6_789.0];
                    let u80 = mean_wind_en_mps(&w80);
                    let u81 = mean_wind_en_mps(&w81);
                    let off_after_80 = [off_before[0] + u80[0] * dt_tick, off_before[1] + u80[1] * dt_tick];
                    let off_after_81 =
                        [off_after_80[0] + u81[0] * dt_tick, off_after_80[1] + u81[1] * dt_tick];
                    let gp =
                        from_ecef(add(p0, add(scale(e0, x0 + off_before[0]), scale(n0, y0 + off_before[1]))));
                    let w_before = evaluate_thermal_updraft(
                        &def,
                        172,
                        anchor,
                        off_after_80,
                        SUMMER_NOON_UTC_MS,
                        gp.lat,
                        gp.lon,
                        340.0,
                        &w80,
                    );
                    let w_after = evaluate_thermal_updraft(
                        &def,
                        172,
                        anchor,
                        off_after_81,
                        SUMMER_NOON_UTC_MS + dt_tick * 1000.0,
                        gp.lat,
                        gp.lon,
                        340.0,
                        &w81,
                    );
                    wind_step_max_delta = (w_after - w_before).abs();

                    if diff < 1e-3 && w_stat < 0.1 * wa {
                        drift_checked = true;
                        break 'outer;
                    }
                }
            }
        }
        assert!(
            drift_checked,
            "thermal core should drift continuously with integrated offset (best_wa={best_wa}, best_diff={best_diff})"
        );
        assert!(
            wind_step_max_delta <= 0.05,
            "D1 wind-step 8.0->8.1 m/s jumped thermal field: delta={wind_step_max_delta:.6} > 0.05 m/s"
        );

        // 5) Cap check across 50,000 probes at optimal height u = 1/4.4 (~340.9 m for z_i = 1500 m).
        let h_opt = 1500.0 / 4.4;
        let mut max_w = f64::NEG_INFINITY;
        let mut min_w = f64::INFINITY;
        let mut distinct_seed_diff = 0usize;
        for ix in 0..250 {
            for iy in 0..200 {
                let x = (ix as f64) * 50.0;
                let y = (iy as f64) * 50.0;
                let g = from_ecef(add(p0, add(scale(e0, x), scale(n0, y))));
                let w = evaluate_thermal_updraft(
                    &def,
                    172,
                    anchor,
                    zero_off,
                    SUMMER_NOON_UTC_MS,
                    g.lat,
                    g.lon,
                    h_opt,
                    &clear,
                );
                assert!(w <= def.max_core_speed_mps, "cap exceeded: {w} > {}", def.max_core_speed_mps);
                max_w = max_w.max(w);
                min_w = min_w.min(w);
                if ix < 5 && iy < 5 {
                    let w_alt = evaluate_thermal_updraft(
                        &def,
                        999,
                        anchor,
                        zero_off,
                        SUMMER_NOON_UTC_MS,
                        g.lat,
                        g.lon,
                        h_opt,
                        &clear,
                    );
                    if (w - w_alt).abs() > 1e-6 {
                        distinct_seed_diff += 1;
                    }
                }
            }
        }
        assert!(max_w > 2.5 && max_w <= 4.0, "expected active capped thermals: max_w={max_w}");
        assert!(min_w < 0.0, "expected compensating sink: min_w={min_w}");
        assert!(distinct_seed_diff > 0, "distinct seeds must produce distinct thermal fields");
        eprintln!(
            "Gate 8 cap/range/D1-wind-step PASS: min_w={min_w:.4} m/s, max_w={max_w:.4} m/s <= 4.0, \
             wind_step_delta={wind_step_max_delta:.6} <= 0.05"
        );
    }

    #[test]
    fn gate8_zero_cell_area_integral_across_16_cells() {
        let def = thermal_def();
        let l = def.cell_size_m;
        let n_grid = 200usize;
        let h_step = l / (n_grid as f64);
        let mut max_rel_err = 0.0f64;

        for idx in 0..16u64 {
            let h = splitmix64(0x6761_7465_3800 + idx);
            let ux = uniform_half_open01(splitmix64(h ^ 1));
            let uy = uniform_half_open01(splitmix64(h ^ 2));
            let ur = uniform_half_open01(splitmix64(h ^ 3));
            let cx = (0.30 + 0.40 * ux) * l;
            let cy = (0.30 + 0.40 * uy) * l;
            let r_core = MIN_CORE_RADIUS_M + ur * (MAX_CORE_RADIUS_FRAC * l - MIN_CORE_RADIUS_M);
            let w_peak = 3.5;

            let mut sum = 0.0;
            for ix in 0..n_grid {
                let lx = ((ix as f64) + 0.5) * h_step;
                for iy in 0..n_grid {
                    let ly = ((iy as f64) + 0.5) * h_step;
                    sum += cell_profile_at(lx, ly, l, cx, cy, r_core, w_peak);
                }
            }
            let mean = sum / ((n_grid * n_grid) as f64);
            let rel = mean.abs() / w_peak;
            max_rel_err = max_rel_err.max(rel);
            assert!(
                rel <= 1e-4,
                "Gate 8 cell {idx} area integral non-zero: rel={rel:.3e} (cx={cx:.1}, cy={cy:.1}, R={r_core:.1})"
            );
        }
        eprintln!("Gate 8 zero-integral PASS across 16 cells: max_rel_err={max_rel_err:.3e} <= 1e-4");
    }

    #[test]
    fn gate8_continuity_across_cells_height_and_life_slots() {
        let def = thermal_def();
        let lat = 43.6073 * DEG;
        let lon = -110.7377 * DEG;
        let anchor = [lat, lon];
        let [n0, e0, _d0] = ned_basis(lat, lon);
        let p0 = to_ecef(lat, lon, 0.0);
        let clear = Weather {
            wind_speed: 5.0,
            wind_direction: 270.0,
            cloud_coverage: 0.0,
            cloud_base: 1500.0,
            ..Weather::default()
        };
        let zero_off = [0.0, 0.0];

        // 1) Horizontal traverse across 4 cell boundaries (10,000 m in 1.0 m steps).
        let mut prev_x: Option<f64> = None;
        let mut max_dx = 0.0f64;
        for xm in 0..=10_000 {
            let g = from_ecef(add(p0, add(scale(e0, xm as f64), scale(n0, 1100.0))));
            let w = evaluate_thermal_updraft(
                &def,
                172,
                anchor,
                zero_off,
                SUMMER_NOON_UTC_MS,
                g.lat,
                g.lon,
                340.0,
                &clear,
            );
            if let Some(p) = prev_x {
                max_dx = max_dx.max((w - p).abs());
            }
            prev_x = Some(w);
        }
        assert!(max_dx <= 0.07, "Gate 8 horizontal continuity exceeded: max_dx={max_dx:.6} > 0.07");

        // 2) Locate a genuine active thermal core in 2D for vertical and temporal traverses.
        let calm = Weather { wind_speed: 0.0, cloud_coverage: 0.0, cloud_base: 1500.0, ..Weather::default() };
        let mut active_g = None;
        let mut active_peak = 0.0f64;
        for ix in 0..80 {
            for iy in 0..80 {
                let g = from_ecef(add(p0, add(scale(e0, (ix as f64) * 50.0), scale(n0, (iy as f64) * 50.0))));
                let w = evaluate_thermal_updraft(
                    &def,
                    172,
                    anchor,
                    zero_off,
                    SUMMER_NOON_UTC_MS,
                    g.lat,
                    g.lon,
                    340.0,
                    &calm,
                );
                if w > active_peak {
                    active_peak = w;
                    active_g = Some(g);
                }
            }
        }
        assert!(active_peak > 2.0, "must locate active thermal core > 2 m/s, got {active_peak}");
        let active_g = active_g.unwrap();

        let mut prev_z: Option<f64> = None;
        let mut max_dz = 0.0f64;
        for zm in 10..=1500 {
            let w = evaluate_thermal_updraft(
                &def,
                172,
                anchor,
                zero_off,
                SUMMER_NOON_UTC_MS,
                active_g.lat,
                active_g.lon,
                zm as f64,
                &calm,
            );
            if let Some(p) = prev_z {
                max_dz = max_dz.max((w - p).abs());
            }
            prev_z = Some(w);
        }
        assert!(
            max_dz > 0.0 && max_dz <= 0.08,
            "Gate 8 vertical continuity out of range: max_dz={max_dz:.6}"
        );

        // 3) Temporal traverse across 2+ full life-slot transitions (3,600 s in 1.0 s steps, fixed air mass).
        let mut prev_t: Option<f64> = None;
        let mut max_dt = 0.0f64;
        for ts in 0..=3600 {
            let utc = SUMMER_NOON_UTC_MS + (ts as f64) * 1000.0;
            let w = evaluate_thermal_updraft(
                &def,
                172,
                anchor,
                zero_off,
                utc,
                active_g.lat,
                active_g.lon,
                340.0,
                &calm,
            );
            if let Some(p) = prev_t {
                max_dt = max_dt.max((w - p).abs());
            }
            prev_t = Some(w);
        }
        assert!(
            max_dt > 0.0 && max_dt <= 0.05,
            "Gate 8 temporal continuity out of range: max_dt={max_dt:.6}"
        );
        eprintln!(
            "Gate 8 continuity PASS (core={active_peak:.3} m/s): max_dx={max_dx:.6} <= 0.07, \
             max_dz={max_dz:.6} <= 0.08, max_dt={max_dt:.6} <= 0.05"
        );
    }
}
