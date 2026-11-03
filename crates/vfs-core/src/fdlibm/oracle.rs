//! Explicit V8 polynomial contractions from the pinned arm64 Node oracle.
//! Each mul_add specifies one rounding on every supported CPU; fast-math remains disabled.
//! The original non-contracted fdlibm entry points remain available for independent checks.
// Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.
// Developed at SunSoft, a Sun Microsystems, Inc. business.
// Permission to use, copy, modify, and distribute this software is freely granted,
// provided that this notice is preserved.
// V8 modifications Copyright 2016 the V8 project authors.
pub use super::{
    acos, asin, asinh, ceil, exp, expm1, fabs, floor, log, log1p, pow, round, scalbn, sinh, sqrt, tan, tanh,
    trunc,
};
fn k_sin(x: f64, y: f64, iy: i32) -> f64 {
    const S1: f64 = -1.66666666666666324348e-1;
    const S2: f64 = 8.33333333332248946124e-3;
    const S3: f64 = -1.98412698298579493134e-4;
    const S4: f64 = 2.75573137070700676789e-6;
    const S5: f64 = -2.50507602534068634195e-8;
    const S6: f64 = 1.58969099521155010221e-10;
    let z = x * x;
    let v = z * x;
    let r = z.mul_add(z.mul_add(z.mul_add(z.mul_add(S6, S5), S4), S3), S2);
    if iy == 0 {
        v.mul_add(z.mul_add(r, S1), x)
    } else {
        let inner = y.mul_add(0.5, -(v * r));
        let outer = z.mul_add(inner, -y);
        x - v.mul_add(-S1, outer)
    }
}
fn k_cos(x: f64, y: f64) -> f64 {
    let ix = super::get_high_word(x) & 0x7fff_ffff;
    if ix < 0x3e400000 {
        return 1.0;
    }
    let z = x * x;
    let p = z.mul_add(
        z.mul_add(
            z.mul_add(
                z.mul_add(
                    z.mul_add(-1.13596475577881948265e-11, 2.08757232129817482790e-9),
                    -2.75573143513906633035e-7,
                ),
                2.48015872894767294178e-5,
            ),
            -1.38888888888741095749e-3,
        ),
        4.16666666666666019037e-2,
    );
    let r = z * p;
    let inner = z.mul_add(r, -(x * y));
    if ix < 0x3fd33333 {
        (-0.5_f64).mul_add(z, inner) + 1.0
    } else {
        let qx = if ix > 0x3fe90000 { 0.28125 } else { f64::from_bits(u64::from(ix - 0x00200000) << 32) };
        let iz = z.mul_add(0.5, -qx);
        (1.0 - qx) + (inner - iz)
    }
}
pub fn sin(x: f64) -> f64 {
    super::sin::sin_with(x, k_sin, k_cos)
}
pub fn cos(x: f64) -> f64 {
    super::cos::cos_with(x, k_sin, k_cos)
}
pub fn atan(x: f64) -> f64 {
    use super::atan::{AT, ATANHI, ATANLO};
    let mut x = x;
    let mut ix = (x.to_bits() >> 32) as u32;
    let sign = ix >> 31;
    ix &= 0x7fff_ffff;
    if ix >= 0x4410_0000 {
        if x.is_nan() {
            return x;
        }
        let z = ATANHI[3] + f64::from_bits(0x0380_0000);
        return if sign != 0 { -z } else { z };
    }
    let id = if ix < 0x3fdc_0000 {
        if ix < 0x3e40_0000 {
            return x;
        }
        -1
    } else {
        x = fabs(x);
        if ix < 0x3ff30000 {
            if ix < 0x3fe60000 {
                x = x.mul_add(2.0, -1.0) / (2.0 + x);
                0
            } else {
                x = (x - 1.0) / (x + 1.0);
                1
            }
        } else if ix < 0x40038000 {
            x = (x - 1.5) / x.mul_add(1.5, 1.0);
            2
        } else {
            x = -1.0 / x;
            3
        }
    };
    let z = x * x;
    let w = z * z;
    let s1 =
        z * w.mul_add(w.mul_add(w.mul_add(w.mul_add(w.mul_add(AT[10], AT[8]), AT[6]), AT[4]), AT[2]), AT[0]);
    let s2 = w * w.mul_add(w.mul_add(w.mul_add(w.mul_add(AT[9], AT[7]), AT[5]), AT[3]), AT[1]);
    if id < 0 {
        return (-x).mul_add(s1 + s2, x);
    }
    let z = ATANHI[id as usize] - (x.mul_add(s1 + s2, -ATANLO[id as usize]) - x);
    if sign != 0 { -z } else { z }
}
pub fn atan2(y: f64, x: f64) -> f64 {
    super::atan2::atan2_with(y, x, atan)
}
