//! Step 2 verification suite for M7 slice 3:
//! - Deterministic counter-based noise tests
//! - Frozen profile & MIL-F-8785C regime tests
//! - Transcription test against primary sources (MIL-F-8785C, MathWorks, Madden 2018)
//! - Rotary gust sign & frozen-turbulence lag tests
//! - Gate 2: exact zero-intensity bit preservation
//! - Gate 3: all 27 `(h, V, severity)` cases verified against frozen bounds in
//!   `docs/design/m7-wind-profile.md` (committed in Step 1 before this file existed).
use super::{
    dryden::{DrydenRegimeParams, DrydenTickCoeffs, checked_dryden_definition, regime_params},
    noise::{gaussian_quad, hash_u64, uniform_half_open01, uniform_mid01, white_noise_quad},
    profile,
};
use crate::dynamics::PHYSICS_DT;
use std::f64::consts::PI;
use vfs_core::flight_model::WindDisturbanceState;

const FT_TO_M: f64 = 0.3048;
const KT_TO_MPS: f64 = 1852.0 / 3600.0;

// Frozen Gate 3 ensemble parameters (docs/design/m7-wind-profile.md, committed in Step 1).
const GATE3_SEEDS_PER_CASE: usize = 8;
const GATE3_SEGMENTS_PER_SEED: usize = 2;
const GATE3_MIN_SEG_TAUS: f64 = 40.0;
const GATE3_BURNIN_TAUS: f64 = 10.0;
const GATE3_Z_SIGMA: f64 = 5.0;

#[derive(Clone, Copy)]
struct Complex(f64, f64);

impl Complex {
    #[inline]
    fn new(re: f64, im: f64) -> Self {
        Self(re, im)
    }
    #[inline]
    fn add(self, o: Self) -> Self {
        Self(self.0 + o.0, self.1 + o.1)
    }
    #[inline]
    fn sub(self, o: Self) -> Self {
        Self(self.0 - o.0, self.1 - o.1)
    }
    #[inline]
    fn mul(self, o: Self) -> Self {
        Self(self.0 * o.0 - self.1 * o.1, self.0 * o.1 + self.1 * o.0)
    }
    #[inline]
    fn div(self, o: Self) -> Self {
        let d = o.0 * o.0 + o.1 * o.1;
        Self((self.0 * o.0 + self.1 * o.1) / d, (self.1 * o.0 - self.0 * o.1) / d)
    }
    #[inline]
    fn norm_sq(self) -> f64 {
        self.0 * self.0 + self.1 * self.1
    }
    #[inline]
    fn abs(self) -> f64 {
        self.norm_sq().sqrt()
    }
}

/// In-place radix-2 Cooley-Tukey FFT (`buf.len()` must be a power of two).
fn fft_in_place(buf: &mut [Complex]) {
    let n = buf.len();
    assert!(n.is_power_of_two());
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            buf.swap(i, j);
        }
    }
    let mut len = 2usize;
    while len <= n {
        let half = len >> 1;
        let ang = -2.0 * PI / (len as f64);
        let wlen = Complex::new(ang.cos(), ang.sin());
        for start in (0..n).step_by(len) {
            let mut w = Complex::new(1.0, 0.0);
            for k in 0..half {
                let u = buf[start + k];
                let v = buf[start + k + half].mul(w);
                buf[start + k] = u.add(v);
                buf[start + k + half] = u.sub(v);
                w = w.mul(wlen);
            }
        }
        len <<= 1;
    }
}

// ---------------------------------------------------------------------------
// 1. Noise & profile unit tests
// ---------------------------------------------------------------------------

#[test]
fn noise_is_deterministic_finite_and_standard_normal() {
    // Extreme bit patterns stay strictly inside (0, 1) for u1 and [0, 1) for u2.
    assert!(uniform_mid01(0) > 0.0 && uniform_mid01(0) < 1.0);
    assert!(uniform_mid01(u64::MAX) > 0.0 && uniform_mid01(u64::MAX) < 1.0);
    assert_eq!(uniform_half_open01(0), 0.0);
    assert!(uniform_half_open01(u64::MAX) < 1.0);

    // Repeatability and non-collision across nearby (seed, counter, index).
    let q0 = gaussian_quad(172, 0);
    let q0_again = gaussian_quad(172, 0);
    for (a, b) in q0.iter().zip(q0_again.iter()) {
        assert_eq!(a.to_bits(), b.to_bits());
        assert!(a.is_finite());
    }
    assert_ne!(hash_u64(1, 2, 0), hash_u64(2, 1, 0));
    assert_ne!(hash_u64(172, 0, 0), hash_u64(172, 0, 1));

    // Empirical mean, variance, kurtosis, and zero cross-correlation over 100,000 draws.
    let n = 100_000usize;
    let mut sum = [0.0f64; 4];
    let mut sum2 = [0.0f64; 4];
    let mut sum4 = [0.0f64; 4];
    let mut cross = [[0.0f64; 4]; 4];
    for c in 0..n {
        let g = gaussian_quad(0x1234_5678, c as u64);
        for i in 0..4 {
            assert!(g[i].is_finite());
            sum[i] += g[i];
            sum2[i] += g[i] * g[i];
            sum4[i] += g[i].powi(4);
            for j in (i + 1)..4 {
                cross[i][j] += g[i] * g[j];
            }
        }
    }
    let nf = n as f64;
    for i in 0..4 {
        let mean = sum[i] / nf;
        let var = sum2[i] / nf - mean * mean;
        let kurt = sum4[i] / nf;
        assert!(mean.abs() < 0.02, "ch {i} mean {mean}");
        assert!((var - 1.0).abs() < 0.025, "ch {i} var {var}");
        assert!((kurt - 3.0).abs() < 0.12, "ch {i} kurtosis {kurt}");
        for (j, &c) in cross[i].iter().enumerate().skip(i + 1) {
            let corr = c / nf;
            assert!(corr.abs() < 0.02, "pair ({i},{j}) corr {corr}");
        }
    }
}

#[test]
fn frozen_wind_profile_validates_and_matches_mil_f_8785c_regimes() {
    let wp = profile::wind_profile();
    let prov = profile::wind_provenance();
    assert!(prov.contains_key("wind.dryden"));
    assert!(prov.contains_key("wind.ridge"));
    assert!(prov.contains_key("wind.thermals"));
    checked_dryden_definition(&wp.dryden).unwrap();

    // Convection speed floor bounds airspeed below V_min = 5 m/s.
    let c_parked = DrydenTickCoeffs::new(&wp.dryden, 10.0 * FT_TO_M, 0.0, 0.5, 0.0, 0.0, PHYSICS_DT);
    assert_eq!(c_parked.v_conv, 5.0);
    let c_fast = DrydenTickCoeffs::new(&wp.dryden, 10.0 * FT_TO_M, 42.0, 0.5, 0.0, 0.0, PHYSICS_DT);
    assert_eq!(c_fast.v_conv, 42.0);

    // Invalid definitions are refused.
    let mut bad = wp.dryden.clone();
    bad.wing_span_m = 0.0;
    assert!(checked_dryden_definition(&bad).is_err());
    let mut bad = wp.dryden.clone();
    bad.high_altitude_exceedance.clear();
    assert!(checked_dryden_definition(&bad).is_err());
    let mut bad = wp.dryden.clone();
    bad.high_altitude_exceedance[1].altitude_m = bad.high_altitude_exceedance[0].altitude_m;
    assert!(checked_dryden_definition(&bad).is_err());

    // Below 10 ft clamped to 10 ft.
    let p0 = regime_params(&wp.dryden, 0.0, 2.0 / 3.0, 0.0, 0.0);
    let p10 = regime_params(&wp.dryden, 10.0 * FT_TO_M, 2.0 / 3.0, 0.0, 0.0);
    assert_eq!(p0, p10);
    assert!((p10.l_w - 10.0 * FT_TO_M).abs() < 1e-12);
    assert!((p10.sigma_w - 3.0 * KT_TO_MPS).abs() < 1e-12);

    // Linear transition between 1,000 ft and 2,000 ft.
    let p1000 = regime_params(&wp.dryden, 1000.0 * FT_TO_M, 2.0 / 3.0, 0.0, 0.0);
    let p1500 = regime_params(&wp.dryden, 1500.0 * FT_TO_M, 2.0 / 3.0, 0.0, 0.0);
    let p2000 = regime_params(&wp.dryden, 2000.0 * FT_TO_M, 2.0 / 3.0, 0.0, 0.0);
    assert!((p1500.l_u - 0.5 * (p1000.l_u + p2000.l_u)).abs() < 1e-12);
    assert!((p1500.l_w - 0.5 * (p1000.l_w + p2000.l_w)).abs() < 1e-12);
    assert!((p1500.sigma_u - 0.5 * (p1000.sigma_u + p2000.sigma_u)).abs() < 1e-12);
    assert!((p1500.sigma_w - 0.5 * (p1000.sigma_w + p2000.sigma_w)).abs() < 1e-12);
    assert!((p2000.l_u - 1750.0 * FT_TO_M).abs() < 1e-12);
    assert_eq!(p2000.l_u, p2000.l_w);

    // METAR gust raises W20 even when turbulence = 0.
    let p_gust = regime_params(&wp.dryden, 20.0 * FT_TO_M, 0.0, 15.0 * KT_TO_MPS, 25.0 * KT_TO_MPS);
    assert!((p_gust.w20_mps - 1.73 * 10.0 * KT_TO_MPS).abs() < 1e-12);
    let p_calm = regime_params(&wp.dryden, 20.0 * FT_TO_M, 0.0, 15.0 * KT_TO_MPS, 15.0 * KT_TO_MPS);
    assert_eq!(p_calm.w20_mps, 0.0);
}

#[test]
fn ground_adapter_refuses_wind_payloads_even_when_ground_admitted() {
    use vfs_core::flight_model::{
        FLIGHT_MODEL_SCHEMA_VERSION, FlightModelDefinition, FlightModelState, GroundHandlingState,
        NoseSteeringState, WheelGroundState,
    };
    let _admit = crate::ground::live::Admit::new();
    let wp = profile::wind_profile();
    let mut aircraft = crate::aircraft::trainer_with_systems();
    let ground_def: vfs_core::flight_model::GroundHandlingDefinition = {
        mod gp {
            include!("../../../../docs/design/m7-ground-profile-revised.rs");
        }
        gp::ground_profile()
    };

    // Valid ground-only installation is accepted by ground::live::checked_installation.
    aircraft.flight_model = Some(FlightModelDefinition {
        schema_version: FLIGHT_MODEL_SCHEMA_VERSION,
        model_id: "vectorfs-native-m7-ground-v1".into(),
        revision: 1,
        ground: Some(ground_def.clone()),
        wind: None,
        strips: None,
        provenance: Default::default(),
    });
    assert!(crate::ground::live::checked_installation(&aircraft).is_ok());

    // Adding a wind definition makes ground::live::checked_installation fail closed.
    aircraft.flight_model.as_mut().unwrap().wind = Some(wp);
    assert!(crate::ground::live::checked_installation(&aircraft).is_err());

    // Valid ground memory is accepted, but adding wind memory fails closed.
    aircraft.flight_model.as_mut().unwrap().wind = None;
    let env = vfs_core::types::EnvironmentSnapshot {
        terrain: std::sync::Arc::new(crate::terrain::AnalyticTerrain::new(0.0, 0.0, 0.0)),
        weather: vfs_core::types::standard_weather(),
        utc: 1793545200000.0,
        turbulence_seed: 172,
    };
    let ic = crate::trim::InitialCondition { altitude_msl: 1000.0, airspeed: 50.0, ..Default::default() };
    let (mut state, _) = crate::trim::create_state_with_systems(
        &crate::aircraft::trainer_with_systems(),
        &env,
        &ic,
        0.0,
        crate::systems::SystemsInitialCondition::Running,
    )
    .unwrap();
    let steering = ground_def.steering.as_ref().unwrap();
    state.flight_model = Some(FlightModelState {
        ground: Some(GroundHandlingState {
            wheels: aircraft
                .gear
                .iter()
                .map(|g| WheelGroundState {
                    gear_id: g.id.clone(),
                    tire_sticking: false,
                    brake_holding: false,
                })
                .collect(),
            steering: Some(NoseSteeringState {
                gear_id: steering.gear_id.clone(),
                linkage_angle_rad: 0.0,
                caster_angle_rad: 0.0,
                caster_rate_rad_s: 0.0,
            }),
            roughness_chart: None,
        }),
        wind: None,
        strips: None,
    });
    assert!(crate::ground::live::checked_memory(&state, &aircraft, &ground_def).is_ok());
    state.flight_model.as_mut().unwrap().wind = Some(WindDisturbanceState::default());
    assert!(crate::ground::live::checked_memory(&state, &aircraft, &ground_def).is_err());
}

// ---------------------------------------------------------------------------
// 2. Primary-source transcription test (MIL-F-8785C / MathWorks / Madden 2018)
// ---------------------------------------------------------------------------

fn phi_u_cont(w: f64, p: &DrydenRegimeParams, v: f64) -> f64 {
    let tau = p.l_u / v;
    p.sigma_u * p.sigma_u * (2.0 * tau / PI) / (1.0 + (tau * w).powi(2))
}

fn phi_v_cont(w: f64, p: &DrydenRegimeParams, v: f64) -> f64 {
    let tau = p.l_v / v;
    let tw2 = (tau * w).powi(2);
    p.sigma_v * p.sigma_v * (tau / PI) * (1.0 + 3.0 * tw2) / (1.0 + tw2).powi(2)
}

fn phi_w_cont(w: f64, p: &DrydenRegimeParams, v: f64) -> f64 {
    let tau = p.l_w / v;
    let tw2 = (tau * w).powi(2);
    p.sigma_w * p.sigma_w * (tau / PI) * (1.0 + 3.0 * tw2) / (1.0 + tw2).powi(2)
}

fn phi_p_cont(w: f64, p: &DrydenRegimeParams, v: f64, b: f64) -> f64 {
    let tau_p = 4.0 * b / (PI * v);
    let num = p.sigma_w * p.sigma_w * (0.8 / (v * p.l_w)) * (PI * p.l_w / (4.0 * b)).cbrt();
    num / (1.0 + (tau_p * w).powi(2))
}

fn phi_q_cont(w: f64, p: &DrydenRegimeParams, v: f64, b: f64) -> f64 {
    let tau_q = 4.0 * b / (PI * v);
    ((w / v).powi(2) / (1.0 + (tau_q * w).powi(2))) * phi_w_cont(w, p, v)
}

fn phi_r_cont(w: f64, p: &DrydenRegimeParams, v: f64, b: f64) -> f64 {
    let tau_r = 3.0 * b / (PI * v);
    ((w / v).powi(2) / (1.0 + (tau_r * w).powi(2))) * phi_v_cont(w, p, v)
}

#[test]
fn dryden_transfer_functions_transcribe_mil_f_8785c_and_madden_exactly() {
    let wp = profile::wind_profile();
    let b = wp.dryden.wing_span_m;
    let dt = PHYSICS_DT;

    for &h_ft in &[10.0, 300.0, 1500.0, 3000.0] {
        for &v in &[5.0, 30.0, 60.0] {
            let coeffs = DrydenTickCoeffs::new(&wp.dryden, h_ft * FT_TO_M, v, 2.0 / 3.0, 0.0, 0.0, dt);
            let p = &coeffs.params;

            // Evaluate discrete transfer functions H_d(z) at 60 log-spaced discrete frequencies
            // z = exp(j w dt) and verify exact Tustin identity H_d(exp(j w dt)) == H_cont(j Omega)
            // where Omega = (2/dt) * tan(w dt / 2), for all 6 channels.
            let w_min = 1e-3f64;
            let w_max = 0.45 * PI / dt;
            for idx in 0..60 {
                let frac = (idx as f64) / 59.0;
                let wd = w_min * (w_max / w_min).powf(frac);
                let z = Complex::new((wd * dt).cos(), (wd * dt).sin());
                let omega = (2.0 / dt) * (0.5 * wd * dt).tan();
                let s = Complex::new(0.0, omega);

                // First-order discrete transfer function: H(z) = d + b / (z - a)
                let hu = Complex::new(coeffs.u.dd, 0.0)
                    .add(Complex::new(coeffs.u.bd, 0.0).div(z.sub(Complex::new(coeffs.u.ad, 0.0))));
                let hp = Complex::new(coeffs.p.dd, 0.0)
                    .add(Complex::new(coeffs.p.bd, 0.0).div(z.sub(Complex::new(coeffs.p.ad, 0.0))));

                // Second-order lower-triangular discrete transfer function:
                // Q1(z) = b1 / (z - a11)
                // Q2(z) = (a21 * Q1(z) + b2) / (z - a22)
                // H(z)  = d2 + Q2(z)
                let eval_2nd = |f: &super::dryden::SecondOrderTustin| -> Complex {
                    let q1 = Complex::new(f.b1, 0.0).div(z.sub(Complex::new(f.a11, 0.0)));
                    let q2 = Complex::new(f.a21, 0.0)
                        .mul(q1)
                        .add(Complex::new(f.b2, 0.0))
                        .div(z.sub(Complex::new(f.a22, 0.0)));
                    Complex::new(f.d2, 0.0).add(q2)
                };
                let hv = eval_2nd(&coeffs.v);
                let hw = eval_2nd(&coeffs.w);

                // Span derivative cascade: G(z) = sign * (c_w - b_w / (z - a_s))
                let eval_span = |f: &super::dryden::SpanDerivTustin| -> Complex {
                    let s_tf = Complex::new(f.b_w, 0.0).div(z.sub(Complex::new(f.a_s, 0.0)));
                    Complex::new(f.sign, 0.0).mul(Complex::new(f.c_w, 0.0).sub(s_tf))
                };
                let hq = eval_span(&coeffs.q).mul(hw);
                let hr = eval_span(&coeffs.r).mul(hv);

                let check_psd = |name: &str, h: Complex, phi_expected: f64| {
                    let got = h.norm_sq();
                    let rel = (got - phi_expected).abs() / phi_expected.max(1e-30);
                    assert!(
                        rel < 1e-11,
                        "h={h_ft}ft V={v} {name} at wd={wd}: got={got:.12e} expected={phi_expected:.12e} rel={rel:.3e}"
                    );
                };
                check_psd("H_u", hu, phi_u_cont(omega, p, v));
                check_psd("H_v", hv, phi_v_cont(omega, p, v));
                check_psd("H_w", hw, phi_w_cont(omega, p, v));
                check_psd("H_p", hp, phi_p_cont(omega, p, v, b));
                check_psd("H_q", hq, phi_q_cont(omega, p, v, b));
                check_psd("H_r", hr, phi_r_cont(omega, p, v, b));

                // Explicit complex-response check of H_p against Madden (NASA, 2018) Eq. (10):
                // H_p(s) = sigma_w * sqrt(4 V / 5) * (pi / (4 b))^(7/6) / (L_w^(1/3) * (s + pi V / (4 b)))
                let hp_madden = Complex::new(
                    p.sigma_w * (0.8 * v).sqrt() * (PI / (4.0 * b)).powf(7.0 / 6.0) / p.l_w.cbrt(),
                    0.0,
                )
                .div(s.add(Complex::new(PI * v / (4.0 * b), 0.0)));
                let rel_madden = hp.sub(hp_madden).abs() / hp_madden.abs();
                assert!(rel_madden < 1e-11, "H_p Madden Eq. 10 mismatch: {rel_madden:.3e}");

                // Explicit phase/sign check of H_q = +(s/V)/(1 + tau_q s) * H_w and H_r = -(s/V)/(1 + tau_r s) * H_v
                let gq_expected = s
                    .div(Complex::new(v, 0.0))
                    .div(Complex::new(1.0, 0.0).add(Complex::new(4.0 * b / (PI * v), 0.0).mul(s)));
                let gr_expected = Complex::new(-1.0, 0.0)
                    .mul(s.div(Complex::new(v, 0.0)))
                    .div(Complex::new(1.0, 0.0).add(Complex::new(3.0 * b / (PI * v), 0.0).mul(s)));
                let rel_q = eval_span(&coeffs.q).sub(gq_expected).abs() / gq_expected.abs().max(1e-12);
                let rel_r = eval_span(&coeffs.r).sub(gr_expected).abs() / gr_expected.abs().max(1e-12);
                assert!(
                    rel_q < 1e-9,
                    "h={h_ft}ft V={v} wd={wd}: G_q complex rel={rel_q:.3e} got=({:.6e},{:.6e}) exp=({:.6e},{:.6e})",
                    eval_span(&coeffs.q).0,
                    eval_span(&coeffs.q).1,
                    gq_expected.0,
                    gq_expected.1
                );
                assert!(
                    rel_r < 1e-9,
                    "h={h_ft}ft V={v} wd={wd}: G_r complex rel={rel_r:.3e} got=({:.6e},{:.6e}) exp=({:.6e},{:.6e})",
                    eval_span(&coeffs.r).0,
                    eval_span(&coeffs.r).1,
                    gr_expected.0,
                    gr_expected.1
                );
            }
        }
    }

    // Unit-preserving continuity across parameter change (no step jump when eta = 0).
    let state = WindDisturbanceState {
        u_state: 1.5,
        v_state: [0.4, -0.8],
        w_state: [-0.3, 0.9],
        p_state: 0.05,
        q_state: 0.02,
        r_state: -0.01,
        noise_counter: 10,
        thermal_anchor: None,
        thermal_air_offset_m: [0.0, 0.0],
    };
    let c1 = DrydenTickCoeffs::new(&wp.dryden, 100.0 * FT_TO_M, 30.0, 0.0, 0.0, 0.0, dt);
    let c2 = DrydenTickCoeffs::new(&wp.dryden, 3000.0 * FT_TO_M, 60.0, 0.0, 0.0, 0.0, dt);
    let (out1, _) = c1.step(&state, [0.0; 4]);
    let (out2, _) = c2.step(&state, [0.0; 4]);
    assert_eq!(out1.linear_body_mps, out2.linear_body_mps);
    assert_eq!(out1.rotary_body_rad_s[0], out2.rotary_body_rad_s[0]);
}

// ---------------------------------------------------------------------------
// 3. Rotary gust signs & frozen-turbulence tail/fin ramp lag
// ---------------------------------------------------------------------------

#[test]
fn rotary_gust_signs_match_frozen_turbulence_at_wing_tail_and_fin() {
    // 1) Positive p_g alone gives right wing (+y) a downward gust (+z) and left wing (-y) upward (-z).
    let out_p =
        super::dryden::DrydenOutput { linear_body_mps: [0.0, 0.0, 0.0], rotary_body_rad_s: [0.25, 0.0, 0.0] };
    let right_wing = out_p.velocity_at([0.12, 2.65, -0.75]);
    let left_wing = out_p.velocity_at([0.12, -2.65, -0.75]);
    assert_eq!(right_wing[0], 0.0);
    assert_eq!(right_wing[1], 0.0);
    assert!((right_wing[2] - 0.25 * 2.65).abs() < 1e-15, "right wing downward gust +z");
    assert!((left_wing[2] + 0.25 * 2.65).abs() < 1e-15, "left wing upward gust -z");

    // 2) Ramp w_g(t) = alpha * t through H_q: tail at x = -l trails CG by l / V.
    let wp = profile::wind_profile();
    let v = 40.0;
    let dt = PHYSICS_DT;
    let coeffs = DrydenTickCoeffs::new(&wp.dryden, 300.0 * FT_TO_M, v, 0.5, 0.0, 0.0, dt);
    let alpha = 2.0; // m/s^2 vertical gust ramp
    let l_tail = 4.25; // Trainer 180 horizontal tail arm
    let l_fin = 4.0; // Trainer 180 vertical fin arm
    let mut sq = 0.0;
    let mut sr = 0.0;
    let mut qg = 0.0;
    let mut rg = 0.0;
    let n_steps = 600; // 5 s >> tau_q = 0.35 s
    for k in 0..n_steps {
        let t = (k as f64) * dt;
        let ramp = alpha * t;
        (qg, sq) = coeffs.q.step(sq, ramp);
        (rg, sr) = coeffs.r.step(sr, ramp);
    }
    let t_end = ((n_steps - 1) as f64) * dt;
    let ramp_end = alpha * t_end;
    let expected_q = alpha / v;
    let expected_r = -alpha / v;
    assert!((qg - expected_q).abs() / expected_q < 1e-3, "qg={qg} expected={expected_q}");
    assert!((rg - expected_r).abs() / expected_r.abs() < 1e-3, "rg={rg} expected={expected_r}");

    let field = super::dryden::DrydenOutput {
        linear_body_mps: [0.0, ramp_end, ramp_end],
        rotary_body_rad_s: [0.0, qg, rg],
    };
    let w_tail = field.velocity_at([-l_tail, 0.0, 0.05])[2];
    let w_expected_delayed = alpha * (t_end - l_tail / v);
    assert!(
        (w_tail - w_expected_delayed).abs() < 1e-3,
        "tail vertical gust should lag by l/V: got {w_tail}, expected {w_expected_delayed}"
    );
    let v_fin = field.velocity_at([-l_fin, 0.0, -0.8])[1];
    let v_expected_delayed = alpha * (t_end - l_fin / v);
    assert!(
        (v_fin - v_expected_delayed).abs() < 1e-3,
        "fin lateral gust should lag by l/V: got {v_fin}, expected {v_expected_delayed}"
    );
}

// ---------------------------------------------------------------------------
// 4. Gate 2: Zero intensity stays exact 0.0 bits
// ---------------------------------------------------------------------------

#[test]
fn gate2_zero_intensity_stays_exact_zero_bits() {
    let wp = profile::wind_profile();
    let zero_bits = 0.0_f64.to_bits();
    for &h_ft in &[10.0, 300.0, 3000.0] {
        for &v in &[5.0, 30.0, 60.0] {
            let coeffs = DrydenTickCoeffs::new(&wp.dryden, h_ft * FT_TO_M, v, 0.0, 10.0, 10.0, PHYSICS_DT);
            let mut state = WindDisturbanceState::default();
            for tick in 0..1_200u64 {
                let eta = white_noise_quad(0x6761_7465_3200, state.noise_counter, PHYSICS_DT);
                let (out, next) = coeffs.step(&state, eta);
                for x in out.linear_body_mps.into_iter().chain(out.rotary_body_rad_s) {
                    assert_eq!(x.to_bits(), zero_bits, "h={h_ft} V={v} tick={tick} non-zero output {x}");
                }
                for s in [
                    next.u_state,
                    next.v_state[0],
                    next.v_state[1],
                    next.w_state[0],
                    next.w_state[1],
                    next.p_state,
                    next.q_state,
                    next.r_state,
                ] {
                    assert_eq!(s.to_bits(), zero_bits, "h={h_ft} V={v} tick={tick} non-zero state {s}");
                }
                assert_eq!(next.noise_counter, tick + 1);
                state = next;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 5. Gate 3: Statistics, 4-lag ACF, 3-band Welch-Hann PSD & 15 cross-covariances
//    across all 27 (h, V, severity) cases against frozen bounds
// ---------------------------------------------------------------------------

fn simpson<F: Fn(f64) -> f64>(f: F, a: f64, b: f64, n: usize) -> f64 {
    if b <= a {
        return 0.0;
    }
    let n = if n % 2 == 1 { n + 1 } else { n };
    let h = (b - a) / (n as f64);
    let mut s = f(a) + f(b);
    for i in 1..n {
        let w = if i % 2 == 1 { 4.0 } else { 2.0 };
        s += w * f(a + (i as f64) * h);
    }
    s * h / 3.0
}

fn simpson_corner_adapted<F: Fn(f64) -> f64>(f: F, wc: f64, w_nyq: f64, n: usize) -> f64 {
    let th_max = (w_nyq / wc).atan();
    simpson(|th| f(wc * th.tan()) * wc / th.cos().powi(2), 0.0, th_max, n)
}

fn discrete_psd_tustin<F: Fn(f64) -> f64>(phi_cont: &F, wd: f64, dt: f64) -> f64 {
    let half = 0.5 * wd * dt;
    if half >= 0.5 * PI - 1e-12 {
        return 0.0;
    }
    let omega_c = (2.0 / dt) * half.tan();
    phi_cont(omega_c)
}

fn analytic_qr_var_and_acf(
    sigma: f64,
    l_scale: f64,
    v: f64,
    tau_span: f64,
    lags_t: &[f64],
) -> (f64, Vec<f64>) {
    let tau_l = l_scale / v;
    let a = 1.0 / tau_span;
    let c = 1.0 / tau_l;
    let pref = (sigma * sigma) * (tau_l / (PI * v * v)) * (a * a) * (c * c);
    let diff = c * c - a * a;
    let eval = |t: f64| -> f64 {
        let t = t.abs();
        if diff.abs() > 1e-8 * (c * c + a * a) {
            let ca = (-a * a) * (c * c - 3.0 * a * a) / (diff * diff);
            let cc = -2.0 * c.powi(4) / diff;
            let cb = 3.0 - ca;
            let ta = ca * (PI / (2.0 * a)) * (-a * t).exp();
            let tb = cb * (PI / (2.0 * c)) * (-c * t).exp();
            let tc = cc * (PI / (4.0 * c.powi(3))) * (1.0 + c * t) * (-c * t).exp();
            pref * (ta + tb + tc)
        } else {
            let ec = (-c * t).exp();
            let t1 = 3.0 * (PI / (2.0 * c)) * ec;
            let t2 = -5.0 * (c * c) * (PI / (4.0 * c.powi(3))) * (1.0 + c * t) * ec;
            let t3 = 2.0 * c.powi(4) * (PI / (16.0 * c.powi(5))) * (3.0 + 3.0 * c * t + (c * t).powi(2)) * ec;
            pref * (t1 + t2 + t3)
        }
    };
    (eval(0.0), lags_t.iter().map(|&t| eval(t)).collect())
}

fn mat_mul_3(a: &[[f64; 3]; 3], b: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut out = [[0.0; 3]; 3];
    for i in 0..3 {
        for p in 0..3 {
            let aip = a[i][p];
            if aip != 0.0 {
                for j in 0..3 {
                    out[i][j] += aip * b[p][j];
                }
            }
        }
    }
    out
}

fn mat_t_3(a: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    [[a[0][0], a[1][0], a[2][0]], [a[0][1], a[1][1], a[2][1]], [a[0][2], a[1][2], a[2][2]]]
}

fn mat_add_3(a: &[[f64; 3]; 3], b: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut out = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            out[i][j] = a[i][j] + b[i][j];
        }
    }
    out
}

fn solve_lyapunov_3(ad: [[f64; 3]; 3], q: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut ak = ad;
    let mut pk = q;
    for _ in 0..45 {
        let term = mat_mul_3(&mat_mul_3(&ak, &pk), &mat_t_3(&ak));
        let pk_next = mat_add_3(&pk, &term);
        let ak_next = mat_mul_3(&ak, &ak);
        let mut diff = 0.0f64;
        for i in 0..3 {
            for j in 0..3 {
                diff = diff.max((pk_next[i][j] - pk[i][j]).abs());
            }
        }
        pk = pk_next;
        ak = ak_next;
        if diff < 1e-18 {
            break;
        }
    }
    pk
}

struct CoupledDiscreteTheory {
    r0: [[f64; 2]; 2],
    ad: [[f64; 3]; 3],
    cd: [[f64; 3]; 2],
    m0: [[f64; 2]; 3],
}

impl CoupledDiscreteTheory {
    fn new(lin: &super::dryden::SecondOrderTustin, rot: &super::dryden::SpanDerivTustin, nu: f64) -> Self {
        let ad = [[lin.a11, 0.0, 0.0], [lin.a21, lin.a22, 0.0], [0.0, rot.b_w, rot.a_s]];
        let bd = [lin.b1, lin.b2, rot.b_w * lin.d2];
        let cd = [[0.0, 1.0, 0.0], [0.0, rot.sign * rot.c_w, -rot.sign]];
        let dd = [lin.d2, rot.sign * rot.c_w * lin.d2];

        let mut q = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                q[i][j] = bd[i] * bd[j] * nu;
            }
        }
        let p = solve_lyapunov_3(ad, q);

        // R0 = Cd P Cd^T + Dd nu Dd^T
        let mut r0 = [[0.0; 2]; 2];
        for i in 0..2 {
            for j in 0..2 {
                let mut s = dd[i] * dd[j] * nu;
                for a in 0..3 {
                    for b in 0..3 {
                        s += cd[i][a] * p[a][b] * cd[j][b];
                    }
                }
                r0[i][j] = s;
            }
        }

        // M0 = Ad P Cd^T + Bd nu Dd^T (3 x 2)
        let ap = mat_mul_3(&ad, &p);
        let mut m0 = [[0.0; 2]; 3];
        for i in 0..3 {
            for j in 0..2 {
                let mut s = bd[i] * dd[j] * nu;
                for a in 0..3 {
                    s += ap[i][a] * cd[j][a];
                }
                m0[i][j] = s;
            }
        }
        Self { r0, ad, cd, m0 }
    }

    /// Lag-k autocovariance of output index `out_idx` (0 = linear, 1 = rotary), `k >= 1`.
    fn cov_at_lag(&self, out_idx: usize, lag_k: usize) -> f64 {
        let mut apow = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let mut base = self.ad;
        let mut exp = lag_k - 1;
        while exp > 0 {
            if exp & 1 == 1 {
                apow = mat_mul_3(&apow, &base);
            }
            base = mat_mul_3(&base, &base);
            exp >>= 1;
        }
        let mut sum = 0.0;
        for (&ca, apow_row) in self.cd[out_idx].iter().zip(&apow) {
            if ca != 0.0 {
                for (&ap, m0_row) in apow_row.iter().zip(&self.m0) {
                    sum += ca * ap * m0_row[out_idx];
                }
            }
        }
        sum
    }
}

fn first_order_discrete_theory(f: &super::dryden::FirstOrderTustin, nu: f64) -> (f64, f64) {
    let p = (f.bd * f.bd * nu) / (1.0 - f.ad * f.ad);
    let r0 = p + f.dd * f.dd * nu;
    let m0 = f.ad * p + f.bd * f.dd * nu;
    (r0, m0)
}

fn welch_hann_band_theory<F: Fn(f64) -> f64>(
    phi_d: &F,
    wa: f64,
    wb: f64,
    n_fft: usize,
    n_seeds: usize,
    dt: f64,
) -> (f64, f64) {
    let dw = 2.0 * PI / ((n_fft as f64) * dt);
    let w_nyq = PI / dt;
    let k_lo = ((wa / dw - 0.5).floor() as isize).max(0) as usize;
    let k_hi = ((wb / dw + 0.5).ceil() as usize).min(n_fft / 2);

    let mut bins = Vec::new();
    let mut vals = Vec::new();
    let mut weights = Vec::new();
    for k in k_lo..=k_hi {
        let cell_lo = if k == 0 { 0.0 } else { ((k as f64) - 0.5) * dw };
        let cell_hi = if k == n_fft / 2 { w_nyq } else { ((k as f64) + 0.5) * dw };
        let ov = wb.min(cell_hi) - wa.max(cell_lo);
        if ov <= 0.0 {
            continue;
        }
        let s_m1 = phi_d(((k as isize - 1).unsigned_abs() as f64) * dw);
        let s_0 = phi_d((k as f64) * dw);
        let s_p1 = phi_d((((k + 1) as f64) * dw).min(w_nyq));
        let e_s = (1.0 / 6.0) * s_m1 + (2.0 / 3.0) * s_0 + (1.0 / 6.0) * s_p1;
        bins.push(k);
        vals.push(e_s);
        weights.push(ov);
    }
    let total: f64 = vals.iter().zip(&weights).map(|(v, w)| v * w).sum();
    let rho_bin = [1.0, 4.0 / 9.0, 1.0 / 36.0];
    let mut var1 = 0.0;
    let n_bins = bins.len();
    for i in 0..n_bins {
        let ki = bins[i];
        let vi = vals[i];
        let wi = weights[i];
        let j_lo = i.saturating_sub(2);
        let j_hi = (i + 2).min(n_bins - 1);
        for j in j_lo..=j_hi {
            let d = i.abs_diff(j);
            let mut cov = rho_bin[d] * vi * vals[j];
            if ki == 0 && bins[j] == 0 {
                cov *= 2.0;
            }
            var1 += wi * weights[j] * cov;
        }
    }
    let seg_factor = (28.0 / 81.0) / (n_seeds as f64);
    let se_rel = (var1 * seg_factor).sqrt() / total;
    (total, se_rel)
}

fn integrate_welch_band(psd: &[f64], wa: f64, wb: f64, n_fft: usize, dt: f64) -> f64 {
    let dw = 2.0 * PI / ((n_fft as f64) * dt);
    let w_nyq = PI / dt;
    let k_lo = ((wa / dw - 0.5).floor() as isize).max(0) as usize;
    let k_hi = ((wb / dw + 0.5).ceil() as usize).min(n_fft / 2);
    let mut total = 0.0;
    for (k, &pk) in psd.iter().enumerate().take(k_hi + 1).skip(k_lo) {
        let cell_lo = if k == 0 { 0.0 } else { ((k as f64) - 0.5) * dw };
        let cell_hi = if k == n_fft / 2 { w_nyq } else { ((k as f64) + 0.5) * dw };
        let ov = wb.min(cell_hi) - wa.max(cell_lo);
        if ov > 0.0 {
            total += pk * ov;
        }
    }
    total
}

fn run_gate3_case(case_idx: usize, h_ft: f64, v: f64, sev_name: &str, turbulence: f64) {
    let wp = profile::wind_profile();
    let b = wp.dryden.wing_span_m;
    let dt = PHYSICS_DT;
    let w_nyq = PI / dt;
    let nu = PI / dt;

    let coeffs = DrydenTickCoeffs::new(&wp.dryden, h_ft * FT_TO_M, v, turbulence, 0.0, 0.0, dt);
    let p = &coeffs.params;

    let tau_max = p.l_u.max(p.l_w).max(4.0 * b / PI) / v;
    let burnin = (GATE3_BURNIN_TAUS * tau_max / dt).ceil() as usize;
    let n_fft = ((GATE3_MIN_SEG_TAUS * tau_max / dt).ceil() as usize).next_power_of_two();
    let n_rec = GATE3_SEGMENTS_PER_SEED * n_fft;
    let n_tot = GATE3_SEEDS_PER_CASE * n_rec;
    let n_tot_f = n_tot as f64;

    // Corner frequencies and 4 lags per channel
    let wcs = [v / p.l_u, v / p.l_v, v / p.l_w, PI * v / (4.0 * b), PI * v / (4.0 * b), PI * v / (3.0 * b)];
    let lags: [[usize; 4]; 6] = std::array::from_fn(|ch| {
        let tau_c = 1.0 / wcs[ch];
        [0.25, 0.5, 1.0, 2.0].map(|m| ((m * tau_c / dt).round() as usize).max(1))
    });

    // Exact continuous & discrete theoretical targets
    let (r0_u_d, m0_u_d) = first_order_discrete_theory(&coeffs.u, nu);
    let (r0_p_d, m0_p_d) = first_order_discrete_theory(&coeffs.p, nu);
    let vr_th = CoupledDiscreteTheory::new(&coeffs.v, &coeffs.r, nu);
    let wq_th = CoupledDiscreteTheory::new(&coeffs.w, &coeffs.q, nu);

    let var_d = [r0_u_d, vr_th.r0[0][0], wq_th.r0[0][0], r0_p_d, wq_th.r0[1][1], vr_th.r0[1][1]];
    let (var_q_c, acf_q_c) =
        analytic_qr_var_and_acf(p.sigma_w, p.l_w, v, 4.0 * b / (PI * v), &lags[4].map(|k| (k as f64) * dt));
    let (var_r_c, acf_r_c) =
        analytic_qr_var_and_acf(p.sigma_v, p.l_v, v, 3.0 * b / (PI * v), &lags[5].map(|k| (k as f64) * dt));
    let var_p_c = p.sigma_w
        * p.sigma_w
        * (0.8 / (v * p.l_w))
        * (PI * p.l_w / (4.0 * b)).cbrt()
        * (PI / (2.0 * (4.0 * b / (PI * v))));
    let var_c =
        [p.sigma_u * p.sigma_u, p.sigma_v * p.sigma_v, p.sigma_w * p.sigma_w, var_p_c, var_q_c, var_r_c];

    // Precompute Hann window
    let mut hann = vec![0.0f64; n_fft];
    let mut hann_energy = 0.0f64;
    for (n, h) in hann.iter_mut().enumerate() {
        let w = 0.5 * (1.0 - (2.0 * PI * (n as f64) / (n_fft as f64)).cos());
        *h = w;
        hann_energy += w * w;
    }

    // Accumulators across all 8 independent seeds
    let mut sum_sq = [0.0f64; 6];
    let mut sum_lag = [[0.0f64; 4]; 6];
    let mut lag_counts = [[0usize; 4]; 6];
    let mut sum_cross = [[0.0f64; 6]; 6];
    let mut psd_acc = vec![vec![0.0f64; n_fft / 2 + 1]; 6];
    let mut rec = vec![vec![0.0f64; n_rec]; 6];
    let mut fft_buf = vec![Complex::new(0.0, 0.0); n_fft];

    let n_welch_total = (GATE3_SEEDS_PER_CASE * 3) as f64;
    let psd_scale = dt / (PI * hann_energy * n_welch_total);

    for m in 0..GATE3_SEEDS_PER_CASE {
        let seed = 0x736c_3367_3300_0000u64 | ((case_idx as u64) << 8) | (m as u64);
        let mut state = WindDisturbanceState::default();
        for _ in 0..burnin {
            let eta = white_noise_quad(seed, state.noise_counter, dt);
            (_, state) = coeffs.step(&state, eta);
        }
        for t in 0..n_rec {
            let eta = white_noise_quad(seed, state.noise_counter, dt);
            let (out, next) = coeffs.step(&state, eta);
            state = next;
            let vals = [
                out.linear_body_mps[0],
                out.linear_body_mps[1],
                out.linear_body_mps[2],
                out.rotary_body_rad_s[0],
                out.rotary_body_rad_s[1],
                out.rotary_body_rad_s[2],
            ];
            for (ch, rec_ch) in rec.iter_mut().enumerate() {
                let vch = vals[ch];
                rec_ch[t] = vch;
                sum_sq[ch] += vch * vch;
                for j in (ch + 1)..6 {
                    sum_cross[ch][j] += vch * vals[j];
                }
            }
        }
        // Lag autocovariances & 3 half-overlapped Hann Welch segments per seed
        for ch in 0..6 {
            let series = &rec[ch];
            for li in 0..4 {
                let k = lags[ch][li];
                let mut acc = 0.0;
                for t in 0..(n_rec - k) {
                    acc += series[t] * series[t + k];
                }
                sum_lag[ch][li] += acc;
                lag_counts[ch][li] += n_rec - k;
            }
            for seg in 0..3 {
                let offset = seg * (n_fft / 2);
                for n in 0..n_fft {
                    fft_buf[n] = Complex::new(series[offset + n] * hann[n], 0.0);
                }
                fft_in_place(&mut fft_buf);
                let out_psd = &mut psd_acc[ch];
                for k in 0..=(n_fft / 2) {
                    out_psd[k] += fft_buf[k].norm_sq() * psd_scale;
                }
            }
        }
    }

    let names = ["u", "v", "w", "p", "q", "r"];
    let phi_c = |ch: usize, w: f64| -> f64 {
        match ch {
            0 => phi_u_cont(w, p, v),
            1 => phi_v_cont(w, p, v),
            2 => phi_w_cont(w, p, v),
            3 => phi_p_cont(w, p, v, b),
            4 => phi_q_cont(w, p, v, b),
            5 => phi_r_cont(w, p, v, b),
            _ => unreachable!(),
        }
    };

    let mut max_z_var = 0.0f64;
    let mut max_z_acf = 0.0f64;
    let mut max_z_band = 0.0f64;
    let mut max_z_cc = 0.0f64;

    // 1) Variance check (discrete 5-sigma AND continuous |bias| + 5-sigma)
    for ch in 0..6 {
        let var_hat = sum_sq[ch] / n_tot_f;
        let phi_d = |w: f64| discrete_psd_tustin(&|om| phi_c(ch, om), w, dt);
        let se_var = {
            let int = simpson_corner_adapted(|w| phi_d(w).powi(2), wcs[ch], w_nyq, 2000);
            ((2.0 * PI / (n_tot_f * dt)) * int).sqrt() / var_d[ch]
        };
        let err_d = (var_hat - var_d[ch]).abs() / var_d[ch];
        let bound_d = GATE3_Z_SIGMA * se_var;
        max_z_var = max_z_var.max(err_d / se_var);
        assert!(
            err_d <= bound_d,
            "Gate 3 var (discrete) FAIL h={h_ft}ft V={v} {sev_name} ch={}: hat={var_hat:.6e} target={:.6e} rel={:.4} bound={:.4}",
            names[ch],
            var_d[ch],
            err_d,
            bound_d
        );
        let bias_c = (var_d[ch] - var_c[ch]).abs() / var_c[ch];
        let err_c = (var_hat - var_c[ch]).abs() / var_c[ch];
        let bound_c = bias_c + bound_d * (var_d[ch] / var_c[ch]);
        assert!(
            err_c <= bound_c,
            "Gate 3 var (continuous) FAIL h={h_ft}ft V={v} {sev_name} ch={}: hat={var_hat:.6e} target={:.6e} rel={:.4} bound={:.4}",
            names[ch],
            var_c[ch],
            err_c,
            bound_c
        );
    }

    // 2) Autocorrelation at 4 lags (discrete 5-sigma AND continuous |bias| + 5-sigma)
    for ch in 0..6 {
        let var_hat = sum_sq[ch] / n_tot_f;
        let phi_d = |w: f64| discrete_psd_tustin(&|om| phi_c(ch, om), w, dt);
        let tau_c = 1.0 / wcs[ch];
        for li in 0..4 {
            let k = lags[ch][li];
            let t = (k as f64) * dt;
            let rho_hat = (sum_lag[ch][li] / (lag_counts[ch][li] as f64)) / var_hat;
            let rk_d = match ch {
                0 => coeffs.u.ad.powi((k - 1) as i32) * m0_u_d,
                1 => vr_th.cov_at_lag(0, k),
                2 => wq_th.cov_at_lag(0, k),
                3 => coeffs.p.ad.powi((k - 1) as i32) * m0_p_d,
                4 => wq_th.cov_at_lag(1, k),
                5 => vr_th.cov_at_lag(1, k),
                _ => unreachable!(),
            };
            let rho_d = rk_d / var_d[ch];
            let rho_c = match ch {
                0 | 3 => (-t / tau_c).exp(),
                1 | 2 => (1.0 - 0.5 * t / tau_c) * (-t / tau_c).exp(),
                4 => acf_q_c[li] / var_q_c,
                5 => acf_r_c[li] / var_r_c,
                _ => unreachable!(),
            };
            let se_acf = {
                let int = simpson_corner_adapted(
                    |w| {
                        let pw = phi_d(w);
                        let c1 = (w * (k as f64) * dt).cos();
                        let c2 = (2.0 * w * (k as f64) * dt).cos();
                        pw * pw * (1.0 + c2 - 4.0 * rho_d * c1 + 2.0 * rho_d * rho_d).max(0.0)
                    },
                    wcs[ch],
                    w_nyq,
                    2000,
                );
                ((PI / (n_tot_f * dt)) * int / (var_d[ch] * var_d[ch])).max(0.0).sqrt()
            };
            let err_d = (rho_hat - rho_d).abs();
            let bound_d = GATE3_Z_SIGMA * se_acf;
            max_z_acf = max_z_acf.max(err_d / se_acf.max(1e-12));
            assert!(
                err_d <= bound_d,
                "Gate 3 ACF (discrete) FAIL h={h_ft}ft V={v} {sev_name} ch={} lag={k}: hat={rho_hat:.5} target={rho_d:.5} err={err_d:.5} bound={bound_d:.5}",
                names[ch]
            );
            let err_c = (rho_hat - rho_c).abs();
            let bound_c = (rho_d - rho_c).abs() + bound_d;
            assert!(
                err_c <= bound_c,
                "Gate 3 ACF (continuous) FAIL h={h_ft}ft V={v} {sev_name} ch={} lag={k}: hat={rho_hat:.5} target={rho_c:.5} err={err_c:.5} bound={bound_c:.5}",
                names[ch]
            );
        }
    }

    // 3) 3-band integrated PSD (below, at, above corner)
    for ch in 0..6 {
        let wc = wcs[ch];
        let w_hi = (8.0 * wc).min(0.8 * w_nyq);
        let bands = [(0.0, 0.5 * wc), (0.5 * wc, 2.0 * wc), (2.0 * wc, w_hi)];
        let phi_d = |w: f64| discrete_psd_tustin(&|om| phi_c(ch, om), w, dt);
        for (bi, &(wa, wb)) in bands.iter().enumerate() {
            let i_hat = integrate_welch_band(&psd_acc[ch], wa, wb, n_fft, dt);
            let (i_hann_d, se_rel) = welch_hann_band_theory(&phi_d, wa, wb, n_fft, GATE3_SEEDS_PER_CASE, dt);
            let i_c = simpson(|w| phi_c(ch, w), wa, wb, 1000);
            let err_d = (i_hat - i_hann_d).abs() / i_hann_d;
            let bound_d = GATE3_Z_SIGMA * se_rel;
            max_z_band = max_z_band.max(err_d / se_rel);
            assert!(
                err_d <= bound_d,
                "Gate 3 PSD (discrete) FAIL h={h_ft}ft V={v} {sev_name} ch={} band={bi}: hat={i_hat:.6e} target={i_hann_d:.6e} rel={err_d:.4} bound={bound_d:.4}",
                names[ch]
            );
            let err_c = (i_hat - i_c).abs() / i_c;
            let bound_c = (i_hann_d - i_c).abs() / i_c + bound_d * (i_hann_d / i_c);
            assert!(
                err_c <= bound_c,
                "Gate 3 PSD (continuous) FAIL h={h_ft}ft V={v} {sev_name} ch={} band={bi}: hat={i_hat:.6e} target={i_c:.6e} rel={err_c:.4} bound={bound_c:.4}",
                names[ch]
            );
        }
    }

    // 4) All 15 lag-0 cross-covariances (normalized by theoretical discrete stds)
    let t_seed = (n_rec as f64) * dt;
    for i in 0..6 {
        for j in (i + 1)..6 {
            let c_hat = (sum_cross[i][j] / n_tot_f) / (var_d[i] * var_d[j]).sqrt();
            if (i == 2 && j == 4) || (i == 1 && j == 5) {
                // Coupled pairs: (w=2, q=4) positive; (v=1, r=5) negative.
                let (k_span, rho_d, rho_c, rot_ch, lin_ch, expect_pos) = if i == 2 && j == 4 {
                    (
                        4.0 * b / PI,
                        wq_th.r0[0][1] / (var_d[2] * var_d[4]).sqrt(),
                        ((4.0 * b / PI) * var_c[4]) / (var_c[2] * var_c[4]).sqrt(),
                        4usize,
                        2usize,
                        true,
                    )
                } else {
                    (
                        3.0 * b / PI,
                        vr_th.r0[0][1] / (var_d[1] * var_d[5]).sqrt(),
                        (-(3.0 * b / PI) * var_c[5]) / (var_c[1] * var_c[5]).sqrt(),
                        5usize,
                        1usize,
                        false,
                    )
                };
                if expect_pos {
                    assert!(c_hat > 0.0, "Gate 3 coupled (q,w) must be positive: got {c_hat}");
                } else {
                    assert!(c_hat < 0.0, "Gate 3 coupled (r,v) must be negative: got {c_hat}");
                }
                let phi_rot = |w: f64| discrete_psd_tustin(&|om| phi_c(rot_ch, om), w, dt);
                let int =
                    simpson_corner_adapted(|w| 2.0 * (k_span * phi_rot(w)).powi(2), wcs[rot_ch], w_nyq, 2000);
                let se_asymp = ((PI / (n_tot_f * dt)) * int / (var_d[lin_ch] * var_d[rot_ch])).sqrt();
                let se_bnd = (var_d[lin_ch] / var_d[rot_ch]).sqrt()
                    / (v * t_seed * (GATE3_SEEDS_PER_CASE as f64).sqrt());
                let se_tot = (se_asymp * se_asymp + se_bnd * se_bnd).sqrt();
                let err_d = (c_hat - rho_d).abs();
                let bound_d = GATE3_Z_SIGMA * se_tot;
                max_z_cc = max_z_cc.max(err_d / se_tot);
                assert!(
                    err_d <= bound_d,
                    "Gate 3 coupled CC (discrete) FAIL h={h_ft}ft V={v} {sev_name} ({},{}): hat={c_hat:.5} target={rho_d:.5} err={err_d:.5} bound={bound_d:.5}",
                    names[i],
                    names[j]
                );
                let err_c = (c_hat - rho_c).abs();
                let bound_c = (rho_d - rho_c).abs() + bound_d;
                assert!(
                    err_c <= bound_c,
                    "Gate 3 coupled CC (continuous) FAIL h={h_ft}ft V={v} {sev_name} ({},{}): hat={c_hat:.5} target={rho_c:.5} err={err_c:.5} bound={bound_c:.5}",
                    names[i],
                    names[j]
                );
            } else {
                // 13 independent pairs: true cross-covariance is 0.
                let phi1 = |w: f64| discrete_psd_tustin(&|om| phi_c(i, om), w, dt);
                let phi2 = |w: f64| discrete_psd_tustin(&|om| phi_c(j, om), w, dt);
                let int = simpson_corner_adapted(|w| phi1(w) * phi2(w), wcs[i].min(wcs[j]), w_nyq, 2000);
                let se_indep = ((PI / (n_tot_f * dt)) * int / (var_d[i] * var_d[j])).sqrt();
                let bound = GATE3_Z_SIGMA * se_indep;
                max_z_cc = max_z_cc.max(c_hat.abs() / se_indep);
                assert!(
                    c_hat.abs() <= bound,
                    "Gate 3 indep CC FAIL h={h_ft}ft V={v} {sev_name} ({},{}): hat={c_hat:.5} bound={bound:.5}",
                    names[i],
                    names[j]
                );
            }
        }
    }

    eprintln!(
        "Gate 3 PASS [case {case_idx:2}] h={h_ft:4.0}ft V={v:4.1}m/s {sev_name:8}: \
         max_z(var={max_z_var:.2}, acf={max_z_acf:.2}, band={max_z_band:.2}, cc={max_z_cc:.2}) <= {GATE3_Z_SIGMA:.1}"
    );
}

fn run_all_severities(hv_idx: usize, h_ft: f64, v: f64) {
    let severities = [("Light", 1.0 / 3.0), ("Moderate", 2.0 / 3.0), ("Severe", 1.0)];
    for (si, &(name, turb)) in severities.iter().enumerate() {
        run_gate3_case(hv_idx * 3 + si, h_ft, v, name, turb);
    }
}

#[test]
fn gate3_h10_v5_all_severities() {
    run_all_severities(0, 10.0, 5.0);
}

#[test]
fn gate3_h10_v30_all_severities() {
    run_all_severities(1, 10.0, 30.0);
}

#[test]
fn gate3_h10_v60_all_severities() {
    run_all_severities(2, 10.0, 60.0);
}

#[test]
fn gate3_h300_v5_all_severities() {
    run_all_severities(3, 300.0, 5.0);
}

#[test]
fn gate3_h300_v30_all_severities() {
    run_all_severities(4, 300.0, 30.0);
}

#[test]
fn gate3_h300_v60_all_severities() {
    run_all_severities(5, 300.0, 60.0);
}

#[test]
fn gate3_h3000_v5_all_severities() {
    run_all_severities(6, 3000.0, 5.0);
}

#[test]
fn gate3_h3000_v30_all_severities() {
    run_all_severities(7, 3000.0, 30.0);
}

#[test]
fn gate3_h3000_v60_all_severities() {
    run_all_severities(8, 3000.0, 60.0);
}
