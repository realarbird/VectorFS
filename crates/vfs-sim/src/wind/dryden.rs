//! MIL-F-8785C continuous Dryden turbulence realized as an exact 8-state bilinear (Tustin)
//! filter bank with states in output units (`m/s` for linear gusts, `rad/s` for rotary gusts).
//!
//! All equations match `docs/design/m7-wind-profile.md` (Step 1) and are verified against
//! `docs/design/m7-wind-reference.py`. All transcendental calls route through
//! `vfs_core::fdlibm::oracle`.
use crate::error::SimError;
use std::f64::consts::PI;
use vfs_core::{
    fdlibm::oracle as fdlibm,
    flight_model::{DrydenTurbulenceDefinition, HighAltitudeExceedanceRow, WindDisturbanceState},
};

const FT_TO_M: f64 = 0.3048;
const M_TO_FT: f64 = 1.0 / FT_TO_M;

/// Normalize IEEE-754 `-0.0` to `+0.0` so zero-intensity outputs and states stay `0x0`.
#[inline]
fn clean_zero(x: f64) -> f64 {
    if x == 0.0 { 0.0 } else { x }
}

/// Validate a [`DrydenTurbulenceDefinition`] before use (fail closed on non-finite or
/// out-of-range parameters).
pub(crate) fn checked_dryden_definition(def: &DrydenTurbulenceDefinition) -> Result<(), SimError> {
    let positive = |v: f64| v.is_finite() && v > 0.0;
    let non_neg = |v: f64| v.is_finite() && v >= 0.0;
    if !positive(def.wing_span_m)
        || !positive(def.min_convection_speed_mps)
        || !positive(def.severe_w20_mps)
        || !non_neg(def.gust_spread_to_w20_ratio)
        || !positive(def.low_altitude_floor_m)
        || !positive(def.low_altitude_ceiling_m)
        || !positive(def.high_altitude_floor_m)
        || !positive(def.high_altitude_scale_length_m)
        || def.low_altitude_floor_m >= def.low_altitude_ceiling_m
        || def.low_altitude_ceiling_m >= def.high_altitude_floor_m
        || def.high_altitude_exceedance.is_empty()
    {
        return Err(SimError::InvalidInput("wind dryden definition"));
    }
    let mut prev_alt = f64::NEG_INFINITY;
    for row in &def.high_altitude_exceedance {
        if !non_neg(row.altitude_m)
            || row.altitude_m <= prev_alt
            || !non_neg(row.light_sigma_mps)
            || !non_neg(row.moderate_sigma_mps)
            || !non_neg(row.severe_sigma_mps)
        {
            return Err(SimError::InvalidInput("wind exceedance table"));
        }
        prev_alt = row.altitude_m;
    }
    Ok(())
}

/// MIL-F-8785C scale lengths (m) and turbulence intensities (m/s) for a tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct DrydenRegimeParams {
    pub l_u: f64,
    pub l_v: f64,
    pub l_w: f64,
    pub sigma_u: f64,
    pub sigma_v: f64,
    pub sigma_w: f64,
    pub w20_mps: f64,
    pub severity: f64,
}

fn interp_exceedance(rows: &[HighAltitudeExceedanceRow], alt_m: f64) -> (f64, f64, f64) {
    let first = rows[0];
    if alt_m <= first.altitude_m {
        return (first.light_sigma_mps, first.moderate_sigma_mps, first.severe_sigma_mps);
    }
    let last = rows[rows.len() - 1];
    if alt_m >= last.altitude_m {
        return (last.light_sigma_mps, last.moderate_sigma_mps, last.severe_sigma_mps);
    }
    for pair in rows.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if alt_m <= b.altitude_m {
            let t = (alt_m - a.altitude_m) / (b.altitude_m - a.altitude_m);
            return (
                a.light_sigma_mps + t * (b.light_sigma_mps - a.light_sigma_mps),
                a.moderate_sigma_mps + t * (b.moderate_sigma_mps - a.moderate_sigma_mps),
                a.severe_sigma_mps + t * (b.severe_sigma_mps - a.severe_sigma_mps),
            );
        }
    }
    (last.light_sigma_mps, last.moderate_sigma_mps, last.severe_sigma_mps)
}

fn high_altitude_sigma(rows: &[HighAltitudeExceedanceRow], alt_m: f64, severity: f64) -> f64 {
    if severity <= 0.0 {
        return 0.0;
    }
    let s = severity.min(1.0);
    let (s_light, s_mod, s_sev) = interp_exceedance(rows, alt_m);
    let one_third = 1.0 / 3.0;
    let two_thirds = 2.0 / 3.0;
    if s <= one_third {
        s_light * (3.0 * s)
    } else if s <= two_thirds {
        let t = 3.0 * (s - one_third);
        s_light + t * (s_mod - s_light)
    } else {
        let t = 3.0 * (s - two_thirds);
        s_mod + t * (s_sev - s_mod)
    }
}

/// Evaluate MIL-F-8785C scale lengths and intensities at height above terrain `height_agl_m`.
pub(crate) fn regime_params(
    def: &DrydenTurbulenceDefinition,
    height_agl_m: f64,
    turbulence: f64,
    wind_speed_mps: f64,
    gust_mps: f64,
) -> DrydenRegimeParams {
    let turb = turbulence.clamp(0.0, 1.0);
    let spread = (gust_mps - wind_speed_mps).max(0.0);
    let w20_mps = (def.severe_w20_mps * turb).max(def.gust_spread_to_w20_ratio * spread);
    let severity = if w20_mps > 0.0 { (w20_mps / def.severe_w20_mps).min(1.0) } else { 0.0 };

    let low_regime = |h_m: f64| -> (f64, f64, f64, f64) {
        let h_clamped_m = h_m.clamp(def.low_altitude_floor_m, def.low_altitude_ceiling_m);
        let h_ft = h_clamped_m * M_TO_FT;
        let denom = 0.177 + 0.000823 * h_ft;
        let l_w = h_clamped_m;
        let l_u = (h_ft / fdlibm::pow(denom, 1.2)) * FT_TO_M;
        let sigma_w = 0.1 * w20_mps;
        let sigma_u = sigma_w / fdlibm::pow(denom, 0.4);
        (l_u, l_w, sigma_u, sigma_w)
    };

    let high_regime = |h_m: f64| -> (f64, f64, f64, f64) {
        let l = def.high_altitude_scale_length_m;
        let sig = high_altitude_sigma(&def.high_altitude_exceedance, h_m, severity);
        (l, l, sig, sig)
    };

    let (l_u, l_w, sigma_u, sigma_w) = if height_agl_m <= def.low_altitude_ceiling_m {
        low_regime(height_agl_m)
    } else if height_agl_m >= def.high_altitude_floor_m {
        high_regime(height_agl_m)
    } else {
        let t = (height_agl_m - def.low_altitude_ceiling_m)
            / (def.high_altitude_floor_m - def.low_altitude_ceiling_m);
        let (lu0, lw0, su0, sw0) = low_regime(def.low_altitude_ceiling_m);
        let (lu1, lw1, su1, sw1) = high_regime(def.high_altitude_floor_m);
        (lu0 + t * (lu1 - lu0), lw0 + t * (lw1 - lw0), su0 + t * (su1 - su0), sw0 + t * (sw1 - sw0))
    };

    DrydenRegimeParams { l_u, l_v: l_u, l_w, sigma_u, sigma_v: sigma_u, sigma_w, w20_mps, severity }
}

/// First-order Tustin filter coefficients (`H(s) = K / (1 + tau s)`).
#[derive(Debug, Clone, Copy)]
pub(crate) struct FirstOrderTustin {
    pub ad: f64,
    pub bd: f64,
    pub dd: f64,
}

impl FirstOrderTustin {
    pub(crate) fn new(tau: f64, k_gain: f64, dt: f64) -> Self {
        let g = dt / (2.0 * tau);
        let inv = 1.0 / (1.0 + g);
        let ad = (1.0 - g) * inv;
        let dd = k_gain * g * inv;
        let bd = 2.0 * dd * inv;
        Self { ad, bd, dd }
    }

    #[inline]
    pub(crate) fn step(&self, q: f64, eta: f64) -> (f64, f64) {
        let y = clean_zero(q + self.dd * eta);
        let q_next = clean_zero(self.ad * q + self.bd * eta);
        (y, q_next)
    }
}

/// Second-order Dryden Tustin filter coefficients
/// (`H(s) = K (1 + sqrt(3) tau s) / (1 + tau s)^2`), with both states in output units (`m/s`).
#[derive(Debug, Clone, Copy)]
pub(crate) struct SecondOrderTustin {
    pub a11: f64,
    pub a21: f64,
    pub a22: f64,
    pub b1: f64,
    pub b2: f64,
    pub d2: f64,
}

impl SecondOrderTustin {
    pub(crate) fn new(tau: f64, k_gain: f64, dt: f64) -> Self {
        let s3 = fdlibm::sqrt(3.0);
        let g = dt / (2.0 * tau);
        let inv = 1.0 / (1.0 + g);
        let inv2 = inv * inv;
        let m11 = inv;
        let m21 = g * (1.0 - s3) * inv2;
        let m22 = inv;

        let a11 = (1.0 - g) * inv;
        let a21 = 2.0 * m21;
        let a22 = a11;

        let hb1 = g * k_gain;
        let hb2 = g * k_gain * s3;
        let dx1 = m11 * hb1;
        let dx2 = m21 * hb1 + m22 * hb2;
        let b1 = 2.0 * (m11 * dx1);
        let b2 = 2.0 * (m21 * dx1 + m22 * dx2);

        Self { a11, a21, a22, b1, b2, d2: dx2 }
    }

    #[inline]
    pub(crate) fn step(&self, q: [f64; 2], eta: f64) -> (f64, [f64; 2]) {
        let y = clean_zero(q[1] + self.d2 * eta);
        let q1_next = clean_zero(self.a11 * q[0] + self.b1 * eta);
        let q2_next = clean_zero(self.a21 * q[0] + self.a22 * q[1] + self.b2 * eta);
        (y, [q1_next, q2_next])
    }
}

/// First-order span-filtered derivative cascade
/// (`G(s) = sign * k_b * (tau_span s) / (1 + tau_span s)`), state in `rad/s`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SpanDerivTustin {
    pub a_s: f64,
    pub b_w: f64,
    pub c_w: f64,
    pub sign: f64,
}

impl SpanDerivTustin {
    pub(crate) fn new(tau_span: f64, k_b: f64, sign: f64, dt: f64) -> Self {
        let g = dt / (2.0 * tau_span);
        let inv = 1.0 / (1.0 + g);
        let a_s = (1.0 - g) * inv;
        let c_w = k_b * inv;
        let b_w = 2.0 * g * k_b * inv * inv;
        Self { a_s, b_w, c_w, sign }
    }

    #[inline]
    pub(crate) fn step(&self, s: f64, input: f64) -> (f64, f64) {
        let y = clean_zero(self.sign * (self.c_w * input - s));
        let s_next = clean_zero(self.a_s * s + self.b_w * input);
        (y, s_next)
    }
}

/// Frozen tick-level Dryden output: body-axis linear gust `g` and rotary gradient rates `[p_g, q_g, r_g]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct DrydenOutput {
    pub linear_body_mps: [f64; 3],
    pub rotary_body_rad_s: [f64; 3],
}

impl DrydenOutput {
    /// Local body-axis gust velocity `g + J r` at body offset `r_body_m` from CG.
    ///
    /// Gradient entries: `J_zy = p_g = dw_g/dy`, `J_zx = q_g = dw_g/dx`,
    /// `J_yx = -r_g = dv_g/dx`; all other entries are zero.
    #[inline]
    pub(crate) fn velocity_at(&self, r_body_m: [f64; 3]) -> [f64; 3] {
        let [ug, vg, wg] = self.linear_body_mps;
        let [pg, qg, rg] = self.rotary_body_rad_s;
        let [rx, ry, _rz] = r_body_m;
        [clean_zero(ug), clean_zero(vg - rg * rx), clean_zero(wg + qg * rx + pg * ry)]
    }
}

/// Complete frozen bilinear (Tustin) coefficients for one 120 Hz tick.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DrydenTickCoeffs {
    pub v_conv: f64,
    #[cfg_attr(not(test), allow(dead_code))]
    pub params: DrydenRegimeParams,
    pub u: FirstOrderTustin,
    pub v: SecondOrderTustin,
    pub w: SecondOrderTustin,
    pub p: FirstOrderTustin,
    pub q: SpanDerivTustin,
    pub r: SpanDerivTustin,
}

/// Precompute the constant roll-gust span factor `(pi / (4 * wing_span_m))^(1/6)` once from
/// `fdlibm::pow` (bit-identical to per-tick evaluation).
#[inline]
pub(crate) fn compute_span_factor(wing_span_m: f64) -> f64 {
    fdlibm::pow(PI / (4.0 * wing_span_m), 1.0 / 6.0)
}

/// Bit-identical cached span factor for the trainer's `11.0 m` wing span, falling back to
/// [`compute_span_factor`] for any other span.
#[inline]
pub(crate) fn cached_span_factor(wing_span_m: f64) -> f64 {
    static TRAINER_SPAN_FACTOR: std::sync::LazyLock<f64> =
        std::sync::LazyLock::new(|| compute_span_factor(11.0));
    if wing_span_m.to_bits() == 11.0_f64.to_bits() {
        *TRAINER_SPAN_FACTOR
    } else {
        compute_span_factor(wing_span_m)
    }
}

impl DrydenTickCoeffs {
    /// Prepare frozen tick coefficients from the accepted tick-start state and weather.
    #[cfg(test)]
    pub(crate) fn new(
        def: &DrydenTurbulenceDefinition,
        height_agl_m: f64,
        airspeed_mps: f64,
        turbulence: f64,
        wind_speed_mps: f64,
        gust_mps: f64,
        dt: f64,
    ) -> Self {
        Self::new_with_span_factor(
            def,
            height_agl_m,
            airspeed_mps,
            turbulence,
            wind_speed_mps,
            gust_mps,
            dt,
            cached_span_factor(def.wing_span_m),
        )
    }

    /// Prepare frozen tick coefficients using a precomputed `(pi / (4 * wing_span_m))^(1/6)`
    /// span factor (bit-identical to [`Self::new`], saving one `ddpow` call per tick).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new_with_span_factor(
        def: &DrydenTurbulenceDefinition,
        height_agl_m: f64,
        airspeed_mps: f64,
        turbulence: f64,
        wind_speed_mps: f64,
        gust_mps: f64,
        dt: f64,
        span_factor: f64,
    ) -> Self {
        let v_conv = airspeed_mps.max(def.min_convection_speed_mps);
        let params = regime_params(def, height_agl_m, turbulence, wind_speed_mps, gust_mps);
        let b = def.wing_span_m;

        let tau_u = params.l_u / v_conv;
        let k_u = params.sigma_u * fdlibm::sqrt(2.0 * tau_u / PI);
        let u = FirstOrderTustin::new(tau_u, k_u, dt);

        let tau_v = params.l_v / v_conv;
        let k_v = params.sigma_v * fdlibm::sqrt(tau_v / PI);
        let v = SecondOrderTustin::new(tau_v, k_v, dt);

        let tau_w = params.l_w / v_conv;
        let k_w = params.sigma_w * fdlibm::sqrt(tau_w / PI);
        let w = SecondOrderTustin::new(tau_w, k_w, dt);

        let tau_p = (4.0 * b) / (PI * v_conv);
        let k_p =
            params.sigma_w * fdlibm::sqrt(0.8 / v_conv) * span_factor / fdlibm::pow(params.l_w, 1.0 / 3.0);
        let p = FirstOrderTustin::new(tau_p, k_p, dt);

        let tau_q = (4.0 * b) / (PI * v_conv);
        let q = SpanDerivTustin::new(tau_q, PI / (4.0 * b), 1.0, dt);

        let tau_r = (3.0 * b) / (PI * v_conv);
        let r = SpanDerivTustin::new(tau_r, PI / (3.0 * b), -1.0, dt);

        Self { v_conv, params, u, v, w, p, q, r }
    }

    /// Evaluate the tick's Dryden gust output and advance the 8 filter states + counter by one tick.
    #[inline]
    pub(crate) fn step(
        &self,
        state: &WindDisturbanceState,
        eta: [f64; 4],
    ) -> (DrydenOutput, WindDisturbanceState) {
        let [eta_u, eta_v, eta_w, eta_p] = eta;
        let (ug, u_state) = self.u.step(state.u_state, eta_u);
        let (vg, v_state) = self.v.step(state.v_state, eta_v);
        let (wg, w_state) = self.w.step(state.w_state, eta_w);
        let (pg, p_state) = self.p.step(state.p_state, eta_p);
        let (qg, q_state) = self.q.step(state.q_state, wg);
        let (rg, r_state) = self.r.step(state.r_state, vg);

        let output = DrydenOutput { linear_body_mps: [ug, vg, wg], rotary_body_rad_s: [pg, qg, rg] };
        let next = WindDisturbanceState {
            u_state,
            v_state,
            w_state,
            p_state,
            q_state,
            r_state,
            noise_counter: state.noise_counter.wrapping_add(1),
            thermal_anchor: state.thermal_anchor,
            thermal_air_offset_m: state.thermal_air_offset_m,
        };
        (output, next)
    }
}
