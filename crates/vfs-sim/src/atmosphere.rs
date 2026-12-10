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
    isa_with_qnh(altitude_msl, temperature_delta, STANDARD_QNH_HPA)
}
pub fn isa_with_qnh(altitude_msl: f64, temperature_delta: f64, qnh_hpa: f64) -> Atmosphere {
    let (t, p) = layers(altitude_msl, temperature_delta, qnh_hpa, fdlibm::pow);
    Atmosphere {
        temperature: t,
        pressure: p,
        density: p / (R * t),
        sound_speed: fdlibm::sqrt(GAMMA * R * t),
        viscosity: (1.458e-6 * fdlibm::pow(t, 1.5)) / (t + 110.4),
    }
}
/// [`isa_with_qnh`] without its viscosity, which is NaN here: for the crate's own evaluations,
/// none of which reads it, and never published (docs/design/m7-tick-cost-proposal.md, item 4).
/// It saves the viscosity's double-double `pow`.
pub(crate) fn isa_without_viscosity(altitude_msl: f64, temperature_delta: f64, qnh_hpa: f64) -> Atmosphere {
    let (t, p) = layers(altitude_msl, temperature_delta, qnh_hpa, fdlibm::pow);
    Atmosphere {
        temperature: t,
        pressure: p,
        density: p / (R * t),
        sound_speed: fdlibm::sqrt(GAMMA * R * t),
        viscosity: f64::NAN,
    }
}
/// [`isa_with_qnh`]'s pressure alone, by the same operations (the proposal's item 1).
pub(crate) fn isa_pressure(altitude_msl: f64, temperature_delta: f64, qnh_hpa: f64) -> f64 {
    layers(altitude_msl, temperature_delta, qnh_hpa, fdlibm::pow).1
}
/// `isa(altitude_msl, 0.0).temperature` alone, by the same operations: the clamp, the
/// geopotential and the lapses, with no power or exponential.
pub(crate) fn isa_temperature(altitude_msl: f64) -> f64 {
    let h = geopotential(altitude_msl);
    let mut t = 288.15 + 0.0;
    for i in 0..LAPSES.len() {
        let dh = min(h, BASES[i + 1]) - BASES[i];
        t += LAPSES[i] * dh;
        if h <= BASES[i + 1] {
            break;
        }
    }
    t
}
/// The clamped geometric altitude's geopotential altitude, m.
fn geopotential(altitude_msl: f64) -> f64 {
    let geometric = clamp(altitude_msl, -1000.0, 86000.0);
    (RE * geometric) / (RE + geometric)
}
/// The ISA's temperature and pressure at `altitude_msl`, with `power` for each lapse layer's
/// pressure ratio and the pinned `exp` for each isothermal layer's: the layer walk every
/// evaluation shares, operation for operation.
#[inline(always)]
fn layers(
    altitude_msl: f64,
    temperature_delta: f64,
    qnh_hpa: f64,
    power: impl Fn(f64, f64) -> f64,
) -> (f64, f64) {
    let h = geopotential(altitude_msl);
    let mut t = 288.15 + temperature_delta;
    let mut p = qnh_hpa * 100.0;
    for i in 0..LAPSES.len() {
        let dh = min(h, BASES[i + 1]) - BASES[i];
        let l = LAPSES[i];
        let nt = t + l * dh;
        p *= if l == 0.0 { fdlibm::exp((-G * dh) / (R * t)) } else { power(nt / t, -G / (R * l)) };
        t = nt;
        if h <= BASES[i + 1] {
            break;
        }
    }
    (t, p)
}
/// Standard QNH, hPa.
pub(crate) const STANDARD_QNH_HPA: f64 = 1013.25;
pub fn altitude_from_pressure(pressure: f64) -> f64 {
    altitude_from_pressure_with_qnh(pressure, STANDARD_QNH_HPA)
}
/// The source's bisection: 48 halvings of [-1 000, 86 000] m on whether the ISA pressure at the
/// midpoint exceeds `pressure`. Each halving is decided by [`above`], which gives the full
/// evaluation's answer, so every midpoint and the result are the source's bits.
pub fn altitude_from_pressure_with_qnh(pressure: f64, qnh_hpa: f64) -> f64 {
    let mut lo = -1000.0;
    let mut hi = 86000.0;
    for _ in 0..48 {
        let mid = (lo + hi) / 2.0;
        if above(mid, pressure, qnh_hpa) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo + hi) / 2.0
}
/// The relative band, around the approximation, inside which the full evaluation decides.
const BAND: f64 = 1e-12;
/// Whether `isa_with_qnh(mid, 0.0, qnh_hpa).pressure > pressure`, decided first by an
/// approximation of that pressure: the same layer walk with each `pow(x, y)` as the pinned
/// `exp(y * log(x))` (docs/design/m7-tick-cost-proposal.md, item 3, and its frozen gates).
/// - The approximation is within about 7.6e-15 of the full pressure, relative, for every
///   midpoint the bisection takes, so where it lies farther than `BAND` from `pressure` the full
///   evaluation would answer the same.
/// - Within the band, on a tie, and for any target or QNH that leaves the approximation
///   non-finite, tiny or negative (where a relative bound means nothing), the full evaluation
///   decides, as the source does.
fn above(mid: f64, pressure: f64, qnh_hpa: f64) -> bool {
    let approximate = layers(mid, 0.0, qnh_hpa, |x, y| fdlibm::exp(y * fdlibm::log(x))).1;
    if approximate.is_finite() && approximate >= 1e-100 && pressure.is_finite() {
        let band = BAND * approximate;
        if approximate - pressure > band {
            return true;
        }
        if pressure - approximate > band {
            return false;
        }
    }
    isa_pressure(mid, 0.0, qnh_hpa) > pressure
}
/// The altitude at `qnh_hpa` from `pressure`, given `pressure_altitude`, the same pressure's
/// altitude at standard QNH: that altitude itself when QNH's bits are standard's, since it is
/// then the same inversion (the proposal's item 2).
pub(crate) fn altitude_at_qnh(pressure: f64, qnh_hpa: f64, pressure_altitude: f64) -> f64 {
    if qnh_hpa.to_bits() == STANDARD_QNH_HPA.to_bits() {
        pressure_altitude
    } else {
        altitude_from_pressure_with_qnh(pressure, qnh_hpa)
    }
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

/// `isa(-1000.0, 0.0).pressure` and `isa(86000.0, 0.0).pressure`, the inversion's floor and
/// ceiling, Pa; gate 3 (`tick_identity`) holds them to `isa`.
pub(crate) const FLOOR_PRESSURE_PA: f64 = f64::from_bits(0x40fb_d0b2_bbc6_02cd);
pub(crate) const CEILING_PRESSURE_PA: f64 = f64::from_bits(0x3fd7_e576_7e63_7bfc);
/// Geometric standard-pressure altitude rate from the local hydrostatic pressure gradient, given
/// `altitude`, the pressure's standard-pressure altitude (`altitude_from_pressure(pressure)`).
/// Uses the complete ISA layer model, including the geometric/geopotential conversion.
pub(crate) fn altitude_pressure_rate(pressure: f64, altitude: f64, pressure_rate: f64) -> f64 {
    if pressure >= FLOOR_PRESSURE_PA || pressure <= CEILING_PRESSURE_PA {
        return 0.0;
    }
    let geometric_gain = (RE + altitude) / RE;
    -(R * isa_temperature(altitude) / (G * pressure)) * geometric_gain * geometric_gain * pressure_rate
}
