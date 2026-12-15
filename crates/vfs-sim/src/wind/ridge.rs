//! M7 slice 3 step 4: deterministic terrain-slope ridge lift (`docs/design/m7-wind-ridge-thermals.md`).
//!
//! All terrain probes go through `TerrainSampler::ready` and `TerrainSampler::sample` so the
//! engine's recorded terrain sampler captures every stencil probe as a `TerrainReference` and
//! pauses cleanly if any stencil tile is not yet resident.
use crate::error::SimError;
#[cfg(test)]
use vfs_core::geodesy::ned_basis;
#[cfg(test)]
use vfs_core::math::DEG;
use vfs_core::{
    fdlibm::oracle as fdlibm,
    flight_model::RidgeLiftDefinition,
    geodesy::{from_ecef, to_ecef},
    math::{Vec3, add, clamp, scale, smoothstep, sub},
    types::TerrainSampler,
};

#[inline]
fn clean_zero(x: f64) -> f64 {
    if x == 0.0 { 0.0 } else { x }
}

/// Failure reason when ridge lift cannot be evaluated without silently altering the wind.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum RidgeUnavailable {
    /// At least one of the six downwind stencil probes is not resident in the terrain sampler.
    TerrainNotReady { lat: f64, lon: f64 },
}

/// Validate a [`RidgeLiftDefinition`] before use (fail closed).
pub(crate) fn checked_ridge_definition(def: &RidgeLiftDefinition) -> Result<(), SimError> {
    let positive = |v: f64| v.is_finite() && v > 0.0;
    let non_neg = |v: f64| v.is_finite() && v >= 0.0;
    if !non_neg(def.min_wind_fade_start_mps)
        || !positive(def.min_wind_fade_end_mps)
        || def.min_wind_fade_start_mps >= def.min_wind_fade_end_mps
        || !def.stencil_baselines_m.iter().all(|&d| positive(d))
        || !positive(def.max_effective_slope)
        || !positive(def.height_scale_m)
        || !positive(def.max_vertical_speed_mps)
    {
        return Err(SimError::InvalidInput("wind ridge definition"));
    }
    Ok(())
}

/// Compute the downwind horizontal unit vector in ECEF from meteorological `wind_direction_deg`
/// (degrees FROM which the wind blows), matching `aerodynamics::wind_at`.
#[cfg(test)]
#[inline]
pub(crate) fn downwind_unit_ecef(lat: f64, lon: f64, wind_direction_deg: f64) -> Vec3 {
    let [n, e, _d] = ned_basis(lat, lon);
    let dir = wind_direction_deg * DEG;
    add(scale(n, -fdlibm::cos(dir)), scale(e, -fdlibm::sin(dir)))
}

fn stencil_probes(def: &RidgeLiftDefinition, lat: f64, lon: f64, u_hat_ecef: Vec3) -> [[f64; 2]; 6] {
    let p0 = to_ecef(lat, lon, 0.0);
    let mut probes = [[0.0f64; 2]; 6];
    for (i, &d) in def.stencil_baselines_m.iter().enumerate() {
        let step = scale(u_hat_ecef, d);
        let g_plus = from_ecef(add(p0, step));
        let g_minus = from_ecef(sub(p0, step));
        probes[2 * i] = [g_plus.lat, g_plus.lon];
        probes[2 * i + 1] = [g_minus.lat, g_minus.lon];
    }
    probes
}

/// Pure readiness pre-check on an unwrapped `TerrainSampler`: returns `Some((lat, lon))` of the
/// first unready aircraft or ridge-stencil tile when ridge lift is active, without touching any
/// recording wrapper.
pub(crate) fn missing_stencil_tile(
    def: &RidgeLiftDefinition,
    geo: vfs_core::geodesy::Geodetic,
    ned: [Vec3; 3],
    wind_speed_mps: f64,
    wind_direction_deg: f64,
    terrain: &dyn TerrainSampler,
) -> Option<(f64, f64)> {
    if !wind_speed_mps.is_finite()
        || !wind_direction_deg.is_finite()
        || wind_speed_mps <= def.min_wind_fade_start_mps
    {
        return None;
    }
    let cg = terrain.sample(geo.lat, geo.lon);
    let agl = geo.altitude - cg.height_ellipsoid;
    let cutoff = 4.0 * def.height_scale_m;
    if !terrain.ready(geo.lat, geo.lon) {
        if cg.quality == vfs_core::types::TerrainQuality::Stale || agl < cutoff {
            return Some((geo.lat, geo.lon));
        }
        return None;
    }
    if agl.max(0.0) >= cutoff {
        return None;
    }
    let dir = wind_direction_deg * vfs_core::math::DEG;
    let u_hat = add(scale(ned[0], -fdlibm::cos(dir)), scale(ned[1], -fdlibm::sin(dir)));
    for [plat, plon] in stencil_probes(def, geo.lat, geo.lon, u_hat) {
        if !terrain.ready(plat, plon) {
            return Some((plat, plon));
        }
    }
    None
}

/// Evaluate ridge vertical updraft speed (m/s, positive upward) along an explicit downwind unit
/// vector `u_hat_ecef`. Returns `Ok(0.0)` without sampling terrain when `height_agl_m >= 4 H`
/// or `wind_speed_mps <= min_wind_fade_start_mps`.
pub(crate) fn evaluate_ridge_updraft_along(
    def: &RidgeLiftDefinition,
    lat: f64,
    lon: f64,
    height_agl_m: f64,
    wind_speed_mps: f64,
    u_hat_ecef: Vec3,
    terrain: &dyn TerrainSampler,
) -> Result<f64, RidgeUnavailable> {
    let h = height_agl_m.max(0.0);
    let cutoff = 4.0 * def.height_scale_m;
    if h >= cutoff {
        return Ok(0.0);
    }
    let u_speed = wind_speed_mps.max(0.0);
    if u_speed <= def.min_wind_fade_start_mps {
        return Ok(0.0);
    }

    let probes = stencil_probes(def, lat, lon, u_hat_ecef);

    // Fail closed if any stencil tile is missing; never fall back to a partial stencil.
    for &[plat, plon] in &probes {
        if !terrain.ready(plat, plon) {
            return Err(RidgeUnavailable::TerrainNotReady { lat: plat, lon: plon });
        }
    }

    let mut slopes = [0.0f64; 3];
    for i in 0..3 {
        let [p_lat, p_lon] = probes[2 * i];
        let [m_lat, m_lon] = probes[2 * i + 1];
        let h_plus = terrain.sample(p_lat, p_lon).height_msl;
        let h_minus = terrain.sample(m_lat, m_lon).height_msl;
        slopes[i] = (h_plus - h_minus) / (2.0 * def.stencil_baselines_m[i]);
    }
    let slope = ((slopes[0] + slopes[1]) + slopes[2]) / 3.0;
    if slope == 0.0 {
        return Ok(0.0);
    }

    let s_max = def.max_effective_slope;
    let s_bounded = s_max * fdlibm::tanh(slope / s_max);
    let wind_fade = smoothstep(def.min_wind_fade_start_mps, def.min_wind_fade_end_mps, u_speed);
    let u_eff = u_speed * wind_fade;
    let decay =
        fdlibm::exp(-h / def.height_scale_m) * (1.0 - smoothstep(3.0 * def.height_scale_m, cutoff, h));
    let raw = u_eff * s_bounded * decay;
    let capped = clamp(raw, -def.max_vertical_speed_mps, def.max_vertical_speed_mps);
    Ok(clean_zero(capped))
}

/// Evaluate ridge vertical updraft speed (m/s, positive upward) from meteorological
/// `wind_direction_deg` (degrees FROM) and `wind_speed_mps`.
#[cfg(test)]
pub(crate) fn evaluate_ridge_updraft(
    def: &RidgeLiftDefinition,
    lat: f64,
    lon: f64,
    height_agl_m: f64,
    wind_speed_mps: f64,
    wind_direction_deg: f64,
    terrain: &dyn TerrainSampler,
) -> Result<f64, RidgeUnavailable> {
    let h = height_agl_m.max(0.0);
    if h >= 4.0 * def.height_scale_m || wind_speed_mps <= def.min_wind_fade_start_mps {
        return Ok(0.0);
    }
    let u_hat = downwind_unit_ecef(lat, lon, wind_direction_deg);
    evaluate_ridge_updraft_along(def, lat, lon, height_agl_m, wind_speed_mps, u_hat, terrain)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{terrain::AnalyticTerrain, wind::profile};
    use std::sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    };
    use vfs_core::{
        math::dot,
        types::{TerrainQuality, TerrainSample, TerrainSurface},
    };

    fn ridge_def() -> RidgeLiftDefinition {
        profile::wind_profile().ridge.unwrap()
    }

    #[derive(Debug)]
    struct GaussianRidgeTerrain {
        origin_lat: f64,
        origin_lon: f64,
        origin_ecef: Vec3,
        amplitude_m: f64,
        half_width_m: f64,
        sign: f64,
    }

    impl GaussianRidgeTerrain {
        fn new(lat: f64, lon: f64, amplitude_m: f64, half_width_m: f64, sign: f64) -> Self {
            Self {
                origin_lat: lat,
                origin_lon: lon,
                origin_ecef: to_ecef(lat, lon, 0.0),
                amplitude_m,
                half_width_m,
                sign,
            }
        }
    }

    impl TerrainSampler for GaussianRidgeTerrain {
        fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
            let [_n, e, _d] = ned_basis(self.origin_lat, self.origin_lon);
            let x = dot(sub(to_ecef(lat, lon, 0.0), self.origin_ecef), e);
            let u = x / self.half_width_m;
            let h = self.sign * self.amplitude_m * fdlibm::exp(-(u * u));
            TerrainSample {
                height_ellipsoid: h,
                height_msl: h,
                normal: [0.0, 0.0, 1.0],
                friction: 0.8,
                surface: TerrainSurface::Grass,
                quality: TerrainQuality::Dem,
                tile_key: "gaussian-ridge-v1".into(),
                patch_hash: "gaussian".into(),
            }
        }
        fn geoid(&self, _lat: f64, _lon: f64) -> f64 {
            0.0
        }
        fn ready(&self, _lat: f64, _lon: f64) -> bool {
            true
        }
    }

    #[derive(Debug)]
    struct SpyTerrain<T> {
        inner: T,
        ready_calls: AtomicUsize,
        sample_calls: AtomicUsize,
        fail_ready_on_index: Option<usize>,
        recorded_samples: Mutex<Vec<[f64; 2]>>,
    }

    impl<T> SpyTerrain<T> {
        fn new(inner: T, fail_ready_on_index: Option<usize>) -> Self {
            Self {
                inner,
                ready_calls: AtomicUsize::new(0),
                sample_calls: AtomicUsize::new(0),
                fail_ready_on_index,
                recorded_samples: Mutex::new(Vec::new()),
            }
        }
    }

    impl<T: TerrainSampler> TerrainSampler for SpyTerrain<T> {
        fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
            self.sample_calls.fetch_add(1, Ordering::Relaxed);
            self.recorded_samples.lock().unwrap().push([lat, lon]);
            self.inner.sample(lat, lon)
        }
        fn geoid(&self, lat: f64, lon: f64) -> f64 {
            self.inner.geoid(lat, lon)
        }
        fn ready(&self, lat: f64, lon: f64) -> bool {
            let idx = self.ready_calls.fetch_add(1, Ordering::Relaxed);
            if self.fail_ready_on_index == Some(idx) {
                return false;
            }
            self.inner.ready(lat, lon)
        }
    }

    #[test]
    fn gate7_ridge_validation_flat_terrain_calm_fade_and_zero_above_4h() {
        let def = ridge_def();
        checked_ridge_definition(&def).unwrap();

        let mut bad = def;
        bad.min_wind_fade_start_mps = bad.min_wind_fade_end_mps;
        assert!(checked_ridge_definition(&bad).is_err());

        let lat = 43.6073 * DEG;
        let lon = -110.7377 * DEG;
        let flat = AnalyticTerrain::new(lat, lon, 1966.0);
        let zero_bits = 0.0_f64.to_bits();

        // 1) Flat terrain gives exact 0x0 bits everywhere.
        for &u in &[0.0, 0.3, 1.0, 10.0, 30.0] {
            for &h in &[0.0, 50.0, 300.0, 1100.0] {
                for &dir in &[0.0, 37.0, 180.0, 270.0] {
                    let w = evaluate_ridge_updraft(&def, lat, lon, h, u, dir, &flat).unwrap();
                    assert_eq!(w.to_bits(), zero_bits, "flat terrain u={u} h={h} dir={dir}: {w}");
                }
            }
        }

        // 2) Calm wind <= 0.25 m/s gives exact 0x0 and ZERO terrain probes; monotonic over (0.25, 0.50).
        let sloped = AnalyticTerrain::sloped(lat, lon, 0.0, 0.0, 0.25);
        let spy_calm = SpyTerrain::new(sloped.clone(), None);
        for &u in &[0.0, 0.1, 0.25] {
            let w = evaluate_ridge_updraft(&def, lat, lon, 50.0, u, 270.0, &spy_calm).unwrap();
            assert_eq!(w.to_bits(), zero_bits);
        }
        assert_eq!(spy_calm.ready_calls.load(Ordering::Relaxed), 0);
        assert_eq!(spy_calm.sample_calls.load(Ordering::Relaxed), 0);

        let mut prev = 0.0;
        for step in 1..=10 {
            let u = 0.25 + 0.025 * (step as f64);
            let w = evaluate_ridge_updraft(&def, lat, lon, 50.0, u, 270.0, &sloped).unwrap();
            assert!(w > prev, "calm fade should rise monotonically at u={u}: {w} <= {prev}");
            prev = w;
        }

        // 3) Above 4 H (1,200 m): exact 0x0 and ZERO terrain probes.
        let spy_high = SpyTerrain::new(sloped, None);
        for &h in &[1200.0, 1200.001, 1500.0, 5000.0] {
            let w = evaluate_ridge_updraft(&def, lat, lon, h, 20.0, 270.0, &spy_high).unwrap();
            assert_eq!(w.to_bits(), zero_bits);
        }
        assert_eq!(spy_high.ready_calls.load(Ordering::Relaxed), 0);
        assert_eq!(spy_high.sample_calls.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn gate7_ridge_mirror_slopes_cap_stencil_recording_and_missing_tile_pause() {
        let def = ridge_def();
        let lat = 43.6073 * DEG;
        let lon = -110.7377 * DEG;

        // 1) Mirror terrain T_mirror = -T gives exact negated bits at arbitrary wind directions.
        let pos_ridge = GaussianRidgeTerrain::new(lat, lon, 500.0, 600.0, 1.0);
        let neg_ridge = GaussianRidgeTerrain::new(lat, lon, 500.0, 600.0, -1.0);
        let [_n, e, _d] = ned_basis(lat, lon);
        let probe_g = from_ecef(add(to_ecef(lat, lon, 0.0), scale(e, -350.0)));
        for &dir in &[37.0, 212.0, 270.0] {
            let w_pos =
                evaluate_ridge_updraft(&def, probe_g.lat, probe_g.lon, 80.0, 15.0, dir, &pos_ridge).unwrap();
            let w_neg =
                evaluate_ridge_updraft(&def, probe_g.lat, probe_g.lon, 80.0, 15.0, dir, &neg_ridge).unwrap();
            assert!(w_pos.abs() > 0.1, "non-trivial slope at dir={dir}");
            assert_eq!(w_neg.to_bits(), (-w_pos).to_bits(), "mirror terrain bit-exact negation at dir={dir}");
        }

        // 2) Reversed downwind vector -u_hat on fixed terrain gives exact negated bits.
        let u_hat = downwind_unit_ecef(probe_g.lat, probe_g.lon, 255.0);
        let u_rev = [-u_hat[0], -u_hat[1], -u_hat[2]];
        let w_fwd =
            evaluate_ridge_updraft_along(&def, probe_g.lat, probe_g.lon, 80.0, 15.0, u_hat, &pos_ridge)
                .unwrap();
        let w_rev =
            evaluate_ridge_updraft_along(&def, probe_g.lat, probe_g.lon, 80.0, 15.0, u_rev, &pos_ridge)
                .unwrap();
        assert_eq!(w_rev.to_bits(), (-w_fwd).to_bits(), "reversed wind bit-exact negation");

        // 3) Symmetric 6 m/s cap on steep windward and leeward slopes.
        let steep_up = AnalyticTerrain::sloped(lat, lon, 0.0, 0.0, 2.0);
        let steep_dn = AnalyticTerrain::sloped(lat, lon, 0.0, 0.0, -2.0);
        let w_up = evaluate_ridge_updraft(&def, lat, lon, 0.0, 50.0, 270.0, &steep_up).unwrap();
        let w_dn = evaluate_ridge_updraft(&def, lat, lon, 0.0, 50.0, 270.0, &steep_dn).unwrap();
        assert_eq!(w_up, 6.0);
        assert_eq!(w_dn, -6.0);

        // 4) All 6 stencil probes recorded through TerrainSampler.
        let spy = SpyTerrain::new(pos_ridge, None);
        let _ = evaluate_ridge_updraft(&def, probe_g.lat, probe_g.lon, 80.0, 15.0, 270.0, &spy).unwrap();
        assert_eq!(spy.ready_calls.load(Ordering::Relaxed), 6);
        assert_eq!(spy.sample_calls.load(Ordering::Relaxed), 6);
        assert_eq!(spy.recorded_samples.lock().unwrap().len(), 6);

        // 5) Missing any single stencil probe 0..6 pauses (TerrainNotReady) with zero samples taken.
        for missing_idx in 0..6 {
            let spy_miss =
                SpyTerrain::new(AnalyticTerrain::sloped(lat, lon, 0.0, 0.0, 0.2), Some(missing_idx));
            let res = evaluate_ridge_updraft(&def, lat, lon, 80.0, 15.0, 270.0, &spy_miss);
            assert!(
                matches!(res, Err(RidgeUnavailable::TerrainNotReady { .. })),
                "missing probe {missing_idx} must pause: {res:?}"
            );
            assert_eq!(
                spy_miss.sample_calls.load(Ordering::Relaxed),
                0,
                "must not sample when ready() fails on probe {missing_idx}"
            );
        }
    }

    #[test]
    fn gate7_ridge_continuity_horizontal_and_vertical() {
        let def = ridge_def();
        let lat = 43.6073 * DEG;
        let lon = -110.7377 * DEG;
        let ridge = GaussianRidgeTerrain::new(lat, lon, 500.0, 600.0, 1.0);
        let [_n, e, _d] = ned_basis(lat, lon);
        let p0 = to_ecef(lat, lon, 0.0);

        // Horizontal traverse across ridge: -2000..=+2000 m in 1.0 m steps, wind from West (270 deg -> +E).
        let mut prev_w: Option<f64> = None;
        let mut max_dx_step = 0.0f64;
        for xm in -2000..=2000 {
            let g = from_ecef(add(p0, scale(e, xm as f64)));
            let w = evaluate_ridge_updraft(&def, g.lat, g.lon, 100.0, 15.0, 270.0, &ridge).unwrap();
            if xm == 0 {
                assert!(w.abs() < 1e-10, "crest must have near-zero lift (1-ULP ECEF): {w}");
            } else if xm < 0 && xm > -1800 {
                assert!(w > 0.0, "windward side x={xm} must lift: {w}");
            } else if xm > 0 && xm < 1800 {
                assert!(w < 0.0, "leeward side x={xm} must sink: {w}");
            }
            if let Some(pw) = prev_w {
                max_dx_step = max_dx_step.max((w - pw).abs());
            }
            prev_w = Some(w);
        }
        assert!(
            max_dx_step <= 0.045,
            "Gate 7 horizontal continuity bound exceeded: max_step={max_dx_step:.6} > 0.045 m/s"
        );

        // Vertical traverse 0..=1300 m in 1.0 m steps on windward slope x = -400 m.
        let g_windward = from_ecef(add(p0, scale(e, -400.0)));
        let mut prev_v: Option<f64> = None;
        let mut max_dh_step = 0.0f64;
        let mut max_cutoff_step = 0.0f64;
        for hm in 0..=1300 {
            let w =
                evaluate_ridge_updraft(&def, g_windward.lat, g_windward.lon, hm as f64, 15.0, 270.0, &ridge)
                    .unwrap();
            if let Some(pv) = prev_v {
                let diff = (w - pv).abs();
                max_dh_step = max_dh_step.max(diff);
                if (900..=1200).contains(&hm) {
                    max_cutoff_step = max_cutoff_step.max(diff);
                }
            }
            prev_v = Some(w);
        }
        assert!(max_dh_step <= 0.025, "Gate 7 vertical continuity bound exceeded: {max_dh_step:.6}");
        assert!(
            max_cutoff_step <= 0.005,
            "Gate 7 cutoff-band continuity bound exceeded: {max_cutoff_step:.6}"
        );
        eprintln!(
            "Gate 7 PASS: max_dx_step={max_dx_step:.6} <= 0.045, max_dh_step={max_dh_step:.6} <= 0.025, \
             max_cutoff_step={max_cutoff_step:.6} <= 0.005"
        );
    }
}
