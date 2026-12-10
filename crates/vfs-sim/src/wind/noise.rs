//! Stateless counter-based Gaussian white noise for M7 slice 3 (MIL-F-8785C Dryden filters).
//!
//! Each tick's four independent inputs (`u`, `v`, `w`, `p`) are a pure function of
//! `(turbulence_seed, noise_counter)`. All transcendental calls route through
//! `vfs_core::fdlibm::oracle` so replay bits match across platforms.
use std::f64::consts::PI;
use vfs_core::fdlibm::oracle as fdlibm;

/// ASCII `"VFS_WIND"` domain tag separating wind noise from ground roughness (`"M7_bumps"`).
const WIND_NOISE_DOMAIN: u64 = 0x5646_535F_5749_4E44;

/// Exact IEEE-754 `2^-52` and `2^-53` scalers for bit-exact uniform conversion.
const INV_2_POW_52: f64 = f64::from_bits(0x3cb0_0000_0000_0000);
const INV_2_POW_53: f64 = f64::from_bits(0x3ca0_0000_0000_0000);

/// Published SplitMix64 finalizer (Steele, Lea & Flood, OOPSLA 2014).
#[inline]
pub(crate) fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// Chained domain-separated 64-bit hash of `(seed, counter, draw_index)`.
#[inline]
pub(crate) fn hash_u64(seed: u64, counter: u64, index: u64) -> u64 {
    let h0 = splitmix64(seed ^ WIND_NOISE_DOMAIN);
    let h1 = splitmix64(h0 ^ counter);
    splitmix64(h1 ^ index)
}

/// Exact symmetric open-interval `(0, 1)` uniform in `[2^-53, 1 - 2^-53]` with zero rounding:
/// `bits >> 12` is in `[0, 2^52 - 1]`, so adding `0.5` yields an exact odd 53-bit significand
/// and multiplying by `2^-52` only shifts the IEEE-754 exponent.
#[inline]
pub(crate) fn uniform_mid01(bits: u64) -> f64 {
    (((bits >> 12) as f64) + 0.5) * INV_2_POW_52
}

/// Exact half-open `[0, 1)` uniform using the top 53 bits.
#[inline]
pub(crate) fn uniform_half_open01(bits: u64) -> f64 {
    ((bits >> 11) as f64) * INV_2_POW_53
}

/// Box-Muller transform producing two independent standard normals `N(0, 1)` via `fdlibm::oracle`.
#[inline]
fn box_muller_pair(seed: u64, counter: u64, base_index: u64) -> [f64; 2] {
    let u1 = uniform_mid01(hash_u64(seed, counter, base_index));
    let u2 = uniform_half_open01(hash_u64(seed, counter, base_index + 1));
    let r = fdlibm::sqrt(-2.0 * fdlibm::log(u1));
    let theta = 2.0 * PI * u2;
    [r * fdlibm::cos(theta), r * fdlibm::sin(theta)]
}

/// Four independent standard normals `[z_u, z_v, z_w, z_p]` for `(seed, counter)`.
#[inline]
pub(crate) fn gaussian_quad(seed: u64, counter: u64) -> [f64; 4] {
    let [zu, zv] = box_muller_pair(seed, counter, 0);
    let [zw, zp] = box_muller_pair(seed, counter, 2);
    [zu, zv, zw, zp]
}

/// Four independent discrete white-noise draws `[eta_u, eta_v, eta_w, eta_p]` of variance
/// `pi / dt` (unit one-sided spectral density in rad/s over `[0, pi / dt]`).
#[inline]
pub(crate) fn white_noise_quad(seed: u64, counter: u64, dt: f64) -> [f64; 4] {
    let scale = fdlibm::sqrt(PI / dt);
    let [zu, zv, zw, zp] = gaussian_quad(seed, counter);
    [zu * scale, zv * scale, zw * scale, zp * scale]
}
