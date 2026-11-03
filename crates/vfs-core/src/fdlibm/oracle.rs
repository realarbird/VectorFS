//! Explicit V8 polynomial contractions from the pinned arm64 Node oracle.
//! Each mul_add specifies one rounding on every supported CPU; fast-math remains disabled.
//! The original non-contracted fdlibm entry points remain available for independent checks.
//!
//! Pow deliberately retains portable correctly rounded double-double arithmetic. Pinned Node
//! v26.7.0 calls host std::pow by default: src/numbers/ieee754.cc lines 11-45, especially line 43:
//! <https://github.com/nodejs/node/blob/v26.7.0/deps/v8/src/numbers/ieee754.cc#L11-L45>.
//! These audit inputs at y=1.5 (3ff8000000000000) differ by one ULP from that arm64 Node host:
//! x=3fe3eb3333333333: portable=3fdf6e26400d1e00, Node=3fdf6e26400d1dff;
//! x=3ff461999999999a: portable=3ff700cab1d4daae, Node=3ff700cab1d4daad;
//! x=3ff5f9999999999a: portable=3ff9c0da01d7d9d0, Node=3ff9c0da01d7d9cf;
//! x=3ff819999999999a: portable=3ffd93e961cf77b6, Node=3ffd93e961cf77b5.
//! Decimal precision120 independently confirms the portable results. Golden comparisons touching
//! pow retain this operation-level divergence; every frozen tolerance remains unchanged. There
//! are no host-powf calls or patches for particular inputs in the implementation.
// Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.
// Developed at SunSoft, a Sun Microsystems, Inc. business.
// Permission to use, copy, modify, and distribute this software is freely granted,
// provided that this notice is preserved.
// V8 modifications Copyright 2016 the V8 project authors.
pub use super::{
    acos, asin, ceil, exp, expm1, fabs, floor, log, log1p, pow, round, scalbn, sqrt, tanh, trunc,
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

// V8/Node 26.7 kernels. Polynomial contractions are explicit IEEE fused operations.
// Tangent kernel Copyright 2004 Sun Microsystems, Inc. All Rights Reserved.
// The permission notice at the top of this file applies and is preserved.
const TAN_COEFFICIENTS: [f64; 13] = [
    3.33333333333334091986e-01,  /* 3FD55555, 55555563 */
    1.33333333333201242699e-01,  /* 3FC11111, 1110FE7A */
    5.39682539762260521377e-02,  /* 3FABA1BA, 1BB341FE */
    2.18694882948595424599e-02,  /* 3F9664F4, 8406D637 */
    8.86323982359930005737e-03,  /* 3F8226E3, E96E8493 */
    3.59207910759131235356e-03,  /* 3F6D6D22, C9560328 */
    1.45620945432529025516e-03,  /* 3F57DBC8, FEE08315 */
    5.88041240820264096874e-04,  /* 3F4344D8, F2F26501 */
    2.46463134818469906812e-04,  /* 3F3026F7, 1A8D1068 */
    7.81794442939557092300e-05,  /* 3F147E88, A03792A6 */
    7.14072491382608190305e-05,  /* 3F12B80F, 32F0A7E9 */
    -1.85586374855275456654e-05, /* BEF375CB, DB605373 */
    2.59073051863633712884e-05,  /* 3EFB2A70, 74BF7AD4 */
];

fn kernel_tan(mut x: f64, mut y: f64, iy: i32) -> f64 {
    let hx = super::get_high_word(x);
    let ix = hx & 0x7fff_ffff;
    if ix < 0x3e30_0000 {
        if x == 0.0 && iy == -1 {
            return 1.0 / fabs(x);
        }
        return if iy == 1 { x } else { -1.0 / x };
    }
    let big = ix >= 0x3fe5_9428;
    if big {
        if hx & 0x8000_0000 != 0 {
            x = -x;
            y = -y;
        }
        x = (7.85398163397448278999e-1 - x) + (3.06161699786838301793e-17 - y);
        y = 0.0;
    }
    let z = x * x;
    let w = z * z;
    let t = TAN_COEFFICIENTS;
    let r = w.mul_add(w.mul_add(w.mul_add(w.mul_add(w.mul_add(t[11], t[9]), t[7]), t[5]), t[3]), t[1]);
    let v = z * w.mul_add(w.mul_add(w.mul_add(w.mul_add(w.mul_add(t[12], t[10]), t[8]), t[6]), t[4]), t[2]);
    let s = z * x;
    let r = z.mul_add(s.mul_add(r + v, y), y);
    let r = s.mul_add(t[0], r);
    let w = x + r;
    if big {
        let v = f64::from(iy);
        let result = v - 2.0 * (x - (w * w / (w + v) - r));
        return if hx & 0x8000_0000 != 0 { -result } else { result };
    }
    if iy == 1 {
        return w;
    }
    let z = super::with_set_low_word(w, 0);
    let v = r - (z - x);
    let a = -1.0 / w;
    let t = super::with_set_low_word(a, 0);
    let s = t.mul_add(z, 1.0);
    a.mul_add(t.mul_add(v, s), t)
}

pub fn tan(x: f64) -> f64 {
    let ix = super::get_high_word(x) & 0x7fff_ffff;
    if ix <= 0x3fe9_21fb {
        return kernel_tan(x, 0.0, 1);
    }
    if ix >= 0x7ff0_0000 {
        return x - x;
    }
    let (n, y0, y1) = super::rem_pio2(x);
    kernel_tan(y0, y1, 1 - ((n & 1) << 1))
}

pub fn asinh(x: f64) -> f64 {
    let hx = super::get_high_word(x);
    let ix = hx & 0x7fff_ffff;
    if ix >= 0x7ff0_0000 {
        return x + x;
    }
    if ix < 0x3e30_0000 {
        return x;
    }
    let ax = fabs(x);
    let w = if ix > 0x41b0_0000 {
        asinh_log(ax) + 6.93147180559945286227e-1
    } else if ix > 0x4000_0000 {
        asinh_log(2.0 * ax + 1.0 / (sqrt(x.mul_add(x, 1.0)) + ax))
    } else {
        let t = x * x;
        asinh_log1p(ax + t / (1.0 + sqrt(1.0 + t)))
    };
    if hx & 0x8000_0000 != 0 { -w } else { w }
}

pub fn sinh(x: f64) -> f64 {
    let h = if x < 0.0 { -0.5 } else { 0.5 };
    let ax = fabs(x);
    if ax < 22.0 {
        if ax < 3.725290298461914e-9 {
            return x;
        }
        let t = expm1(ax);
        return if ax < 1.0 { h * (2.0 * t - t * t / (t + 1.0)) } else { h * (t + t / (t + 1.0)) };
    }
    if ax < 709.7822265625 {
        return h * exp(ax);
    }
    if ax <= 710.4758600739439 {
        let w = exp(0.5 * ax);
        let t = h * w;
        return t * w;
    }
    x * 1.0e307
}

// Private V8 log helpers for asinh; the public non-oracle entry points are unchanged.
const ASINH_LN2_HI: f64 = 6.93147180369123816490e-1;
const ASINH_LN2_LO: f64 = 1.90821492927058770002e-10;
fn asinh_log(mut x: f64) -> f64 {
    let mut hx = super::get_high_word(x) as i32;
    let lx = x.to_bits() as u32;
    let mut k = 0;
    if hx < 0x00100000 {
        if (hx & 0x7fffffff) as u32 | lx == 0 {
            return f64::NEG_INFINITY;
        }
        if hx < 0 {
            return f64::NAN;
        }
        k -= 54;
        x *= 1.80143985094819840000e16;
        hx = super::get_high_word(x) as i32;
    }
    if hx >= 0x7ff00000 {
        return x + x;
    }
    k += (hx >> 20) - 1023;
    hx &= 0x000fffff;
    let mut i = (hx + 0x95f64) & 0x100000;
    x = super::with_set_high_word(x, (hx | (i ^ 0x3ff00000)) as u32);
    k += i >> 20;
    let f = x - 1.0;
    if 0x000fffff & (2 + hx) < 3 {
        if f == 0.0 {
            return if k == 0 { 0.0 } else { f64::from(k) * ASINH_LN2_HI + f64::from(k) * ASINH_LN2_LO };
        }
        let r = f * f * ((-0.33333333333333333_f64).mul_add(f, 0.5));
        return if k == 0 {
            f - r
        } else {
            f64::from(k) * ASINH_LN2_HI - ((r - f64::from(k) * ASINH_LN2_LO) - f)
        };
    }
    let s = f / (2.0 + f);
    let dk = f64::from(k);
    let z = s * s;
    i = hx - 0x6147a;
    let w = z * z;
    let j = 0x6b851 - hx;
    let t1 =
        w * w.mul_add(w.mul_add(1.531383769920937332e-1, 2.222219843214978396e-1), 3.999999999940941908e-1);
    let t2 = z * w.mul_add(
        w.mul_add(w.mul_add(1.479819860511658591e-1, 1.818357216161805012e-1), 2.857142874366239149e-1),
        6.666666666666735130e-1,
    );
    i |= j;
    let r = t2 + t1;
    if i > 0 {
        let hfsq = 0.5 * f * f;
        if k == 0 {
            f - (-s).mul_add(hfsq + r, hfsq)
        } else {
            dk * ASINH_LN2_HI - ((hfsq - (s.mul_add(hfsq + r, dk * ASINH_LN2_LO))) - f)
        }
    } else if k == 0 {
        (-s).mul_add(f - r, f)
    } else {
        dk * ASINH_LN2_HI - ((s.mul_add(f - r, -(dk * ASINH_LN2_LO))) - f)
    }
}

fn asinh_log1p(x: f64) -> f64 {
    let hx = super::get_high_word(x) as i32;
    let ax = hx & 0x7fff_ffff;
    let mut k = 1;
    let mut f = 0.0;
    let mut c = 0.0;
    let mut hu = 0;
    if hx < 0x3fda_827a {
        if ax >= 0x3ff0_0000 {
            return if x == -1.0 { f64::NEG_INFINITY } else { f64::NAN };
        }
        if ax < 0x3e20_0000 {
            return if ax < 0x3c90_0000 { x } else { (-x).mul_add(x * 0.5, x) };
        }
        if hx > 0 || hx <= 0xbfd2_bec4_u32 as i32 {
            k = 0;
            f = x;
            hu = 1;
        }
    }
    if hx >= 0x7ff0_0000 {
        return x + x;
    }
    if k != 0 {
        let mut u;
        if hx < 0x4340_0000 {
            u = 1.0 + x;
            hu = super::get_high_word(u) as i32;
            k = (hu >> 20) - 1023;
            c = if k > 0 { 1.0 - (u - x) } else { x - (u - 1.0) };
            c /= u;
        } else {
            u = x;
            hu = super::get_high_word(u) as i32;
            k = (hu >> 20) - 1023;
        }
        hu &= 0x000f_ffff;
        if hu < 0x6a09e {
            u = super::with_set_high_word(u, (hu | 0x3ff0_0000) as u32);
        } else {
            k += 1;
            u = super::with_set_high_word(u, (hu | 0x3fe0_0000) as u32);
            hu = (0x0010_0000 - hu) >> 2;
        }
        f = u - 1.0;
    }
    let hfsq = 0.5 * f * f;
    let dk = f64::from(k);
    if hu == 0 {
        if f == 0.0 {
            return if k == 0 { 0.0 } else { dk * ASINH_LN2_HI + dk.mul_add(ASINH_LN2_LO, c) };
        }
        let r = hfsq * (-0.66666666666666666_f64).mul_add(f, 1.0);
        return if k == 0 { f - r } else { dk * ASINH_LN2_HI - ((r - dk.mul_add(ASINH_LN2_LO, c)) - f) };
    }
    let t = f / (2.0 + f);
    let z = t * t;
    let r = z * z.mul_add(
        z.mul_add(
            z.mul_add(
                z.mul_add(
                    z.mul_add(
                        z.mul_add(1.479819860511658591e-1, 1.531383769920937332e-1),
                        1.818357216161805012e-1,
                    ),
                    2.222219843214978396e-1,
                ),
                2.857142874366239149e-1,
            ),
            3.999999999940941908e-1,
        ),
        6.666666666666735130e-1,
    );
    if k == 0 {
        f - (-t).mul_add(hfsq + r, hfsq)
    } else {
        dk * ASINH_LN2_HI - ((hfsq - t.mul_add(hfsq + r, dk.mul_add(ASINH_LN2_LO, c))) - f)
    }
}
