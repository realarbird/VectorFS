//! Pinned V8/fdlibm arithmetic used by the source oracle, implemented in safe Rust.
//! Coefficients and operation order are intentionally retained; lint rewrites can change low bits.
#![allow(clippy::all)]
macro_rules! force_eval {
    ($e:expr) => {{ std::hint::black_box($e) }};
}
macro_rules! i {
    ($a:expr,$n:expr) => { $a[$n] };
    ($a:expr,$n:expr,$op:tt,$rhs:expr) => { $a[$n] $op $rhs };
}
macro_rules! div {
    ($a:expr,$b:expr) => {
        $a / $b
    };
}
pub use libm::{asinh, ceil, expm1, fabs, floor, log1p, round, scalbn, sinh, sqrt, tanh, trunc};
pub(crate) fn get_high_word(x: f64) -> u32 {
    (x.to_bits() >> 32) as u32
}
pub(crate) fn with_set_high_word(x: f64, high: u32) -> f64 {
    f64::from_bits((u64::from(high) << 32) | (x.to_bits() & 0xffff_ffff))
}
pub(crate) fn with_set_low_word(x: f64, low: u32) -> f64 {
    f64::from_bits((x.to_bits() & 0xffff_ffff_0000_0000) | u64::from(low))
}
mod acos;
mod asin;
mod atan;
mod atan2;
mod cos;
mod exp;
mod k_cos;
mod k_sin;
mod k_tan;
mod log;
mod pow;
mod rem_pio2;
mod rem_pio2_large;
mod sin;
mod tan;
pub use acos::acos;
pub use asin::asin;
pub use atan::atan;
pub use atan2::atan2;
pub use cos::cos;
pub use exp::exp;
use k_cos::k_cos;
use k_sin::k_sin;
use k_tan::k_tan;
pub use log::log;
pub use pow::pow as legacy_pow;
mod ddpow;
pub use ddpow::pow;
use rem_pio2::rem_pio2;
use rem_pio2_large::rem_pio2_large;
pub use sin::sin;
pub use tan::tan;

pub(crate) fn get_low_word(x: f64) -> u32 {
    x.to_bits() as u32
}

pub mod oracle;
