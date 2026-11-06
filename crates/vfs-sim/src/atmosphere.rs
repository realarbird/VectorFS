//! U.S. Standard Atmosphere 1976 with source temperature and QNH adjustments.
use vfs_core::fdlibm::oracle as fdlibm;
use vfs_core::{
    math::{clamp, min},
    types::Atmosphere,
};
const R: f64 = 287.05287;
const G: f64 = 9.80665;
const GAMMA: f64 = 1.4;
const RE: f64 = 6356766.0;
const BASES: [f64; 8] = [0.0, 11000.0, 20000.0, 32000.0, 47000.0, 51000.0, 71000.0, 84852.0];
const LAPSES: [f64; 7] = [-0.0065, 0.0, 0.001, 0.0028, 0.0, -0.0028, -0.002];
pub fn isa(altitude_msl: f64, temperature_delta: f64) -> Atmosphere {
    isa_with_qnh(altitude_msl, temperature_delta, 1013.25)
}
pub fn isa_with_qnh(altitude_msl: f64, temperature_delta: f64, qnh_hpa: f64) -> Atmosphere {
    let geometric = clamp(altitude_msl, -1000.0, 86000.0);
    let h = (RE * geometric) / (RE + geometric);
    let mut t = 288.15 + temperature_delta;
    let mut p = qnh_hpa * 100.0;
    for i in 0..LAPSES.len() {
        let dh = min(h, BASES[i + 1]) - BASES[i];
        let l = LAPSES[i];
        let nt = t + l * dh;
        p *= if l == 0.0 { fdlibm::exp((-G * dh) / (R * t)) } else { fdlibm::pow(nt / t, -G / (R * l)) };
        t = nt;
        if h <= BASES[i + 1] {
            break;
        }
    }
    Atmosphere {
        temperature: t,
        pressure: p,
        density: p / (R * t),
        sound_speed: fdlibm::sqrt(GAMMA * R * t),
        viscosity: (1.458e-6 * fdlibm::pow(t, 1.5)) / (t + 110.4),
    }
}
pub fn altitude_from_pressure(pressure: f64) -> f64 {
    altitude_from_pressure_with_qnh(pressure, 1013.25)
}
pub fn altitude_from_pressure_with_qnh(pressure: f64, qnh_hpa: f64) -> f64 {
    let mut lo = -1000.0;
    let mut hi = 86000.0;
    for _ in 0..48 {
        let mid = (lo + hi) / 2.0;
        if isa_with_qnh(mid, 0.0, qnh_hpa).pressure > pressure {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo + hi) / 2.0
}
pub fn calibrated_airspeed(tas: f64, atmosphere: &Atmosphere) -> f64 {
    let m = fdlibm::fabs(tas) / atmosphere.sound_speed;
    let qc = atmosphere.pressure * (fdlibm::pow(1.0 + 0.2 * m * m, 3.5) - 1.0);
    fdlibm::sqrt(5.0 * GAMMA * R * 288.15 * (fdlibm::pow(qc / 101325.0 + 1.0, 2.0 / 7.0) - 1.0))
}
pub fn true_airspeed(cas: f64, atmosphere: &Atmosphere) -> f64 {
    let qc = 101325.0 * (fdlibm::pow(1.0 + (cas * cas) / (5.0 * GAMMA * R * 288.15), 3.5) - 1.0);
    atmosphere.sound_speed
        * fdlibm::sqrt(5.0 * (fdlibm::pow(qc / atmosphere.pressure + 1.0, 2.0 / 7.0) - 1.0))
}

/// Geometric standard-pressure altitude rate from the local hydrostatic pressure gradient.
/// Uses the complete ISA layer model, including the geometric/geopotential conversion.
pub(crate) fn altitude_pressure_rate(pressure: f64, pressure_rate: f64) -> f64 {
    let altitude = altitude_from_pressure(pressure);
    if pressure >= isa(-1000.0, 0.0).pressure || pressure <= isa(86000.0, 0.0).pressure {
        return 0.0;
    }
    let geometric_gain = (RE + altitude) / RE;
    -(R * isa(altitude, 0.0).temperature / (G * pressure)) * geometric_gain * geometric_gain * pressure_rate
}
