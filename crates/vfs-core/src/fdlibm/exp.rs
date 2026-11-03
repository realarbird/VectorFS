// Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.
// Developed at SunSoft, a Sun Microsystems, Inc. business.
// Permission to use, copy, modify, and distribute this software is freely granted,
// provided that this notice is preserved.
// Modified by the V8 project authors, Copyright 2016. See LICENSE-V8.
const LN2HI: [f64; 2] = [6.93147180369123816490e-1, -6.93147180369123816490e-1];
const LN2LO: [f64; 2] = [1.90821492927058770002e-10, -1.90821492927058770002e-10];
pub fn exp(mut x: f64) -> f64 {
    let sign = (x.to_bits() >> 63) as usize;
    let hx = super::get_high_word(x) & 0x7fff_ffff;
    if hx >= 0x40862e42 {
        if hx >= 0x7ff00000 {
            return if x.is_nan() {
                x + x
            } else if sign == 0 {
                x
            } else {
                0.0
            };
        }
        if x > 7.09782712893383973096e2 {
            return f64::INFINITY;
        }
        if x < -7.45133219101941108420e2 {
            return 0.0;
        }
    }
    let mut hi = 0.0;
    let mut lo = 0.0;
    let mut k = 0;
    if hx > 0x3fd62e42 {
        if hx < 0x3ff0a2b2 {
            if x == 1.0 {
                return 2.718281828459045;
            }
            hi = x - LN2HI[sign];
            lo = LN2LO[sign];
            k = 1 - 2 * sign as i32;
        } else {
            k = (1.44269504088896338700 * x + [0.5, -0.5][sign]) as i32;
            let t = f64::from(k);
            hi = x - t * LN2HI[0];
            lo = t * LN2LO[0];
        }
        x = hi - lo;
    } else if hx < 0x3e300000 {
        return 1.0 + x;
    }
    let t = x * x;
    let high = if k >= -1021 {
        0x3ff00000_u32.wrapping_add((k as u32).wrapping_shl(20))
    } else {
        0x3ff00000_u32.wrapping_add(((k + 1000) as u32).wrapping_shl(20))
    };
    let twopk = f64::from_bits(u64::from(high) << 32);
    let c = x - t
        * (1.66666666666666019037e-1
            + t * (-2.77777777770155933842e-3
                + t * (6.61375632143793436117e-5
                    + t * (-1.65339022054652515390e-6 + t * 4.13813679705723846039e-8))));
    if k == 0 {
        return 1.0 - ((x * c) / (c - 2.0) - x);
    }
    let y = 1.0 - ((lo - (x * c) / (2.0 - c)) - hi);
    if k >= -1021 {
        if k == 1024 {
            return y * 2.0 * 8.988465674311579539e307;
        }
        y * twopk
    } else {
        y * twopk * 9.33263618503218878990e-302
    }
}
