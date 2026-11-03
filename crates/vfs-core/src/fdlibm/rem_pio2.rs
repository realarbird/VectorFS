const NPIO2_HW: [i32; 32] = [
    0x3FF921FB, 0x400921FB, 0x4012D97C, 0x401921FB, 0x401F6A7A, 0x4022D97C, 0x4025FDBB, 0x402921FB,
    0x402C463A, 0x402F6A7A, 0x4031475C, 0x4032D97C, 0x40346B9C, 0x4035FDBB, 0x40378FDB, 0x403921FB,
    0x403AB41B, 0x403C463A, 0x403DD85A, 0x403F6A7A, 0x40407E4C, 0x4041475C, 0x4042106C, 0x4042D97C,
    0x4043A28C, 0x40446B9C, 0x404534AC, 0x4045FDBB, 0x4046C6CB, 0x40478FDB, 0x404858EB, 0x404921FB,
];
// Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.
// Permission to use, copy, modify, and distribute this software is freely granted,
// provided that this notice is preserved. V8 modifications Copyright 2016.
const INVPIO2: f64 = 6.36619772367581382433e-1;
const P1: f64 = 1.57079632673412561417;
const P1T: f64 = 6.07710050650619224932e-11;
const P2: f64 = 6.07710050630396597660e-11;
const P2T: f64 = 2.02226624879595063154e-21;
const P3: f64 = 2.02226624871116645580e-21;
const P3T: f64 = 8.47842766036889956997e-32;
pub(crate) fn rem_pio2(x: f64) -> (i32, f64, f64) {
    let hx = super::get_high_word(x) as i32;
    let ix = hx & 0x7fff_ffff;
    if ix <= 0x3fe921fb {
        return (0, x, 0.0);
    }
    if ix < 0x4002d97c {
        if hx > 0 {
            let mut z = x - P1;
            let (y0, y1) = if ix != 0x3ff921fb {
                let a = z - P1T;
                (a, (z - a) - P1T)
            } else {
                z -= P2;
                let a = z - P2T;
                (a, (z - a) - P2T)
            };
            return (1, y0, y1);
        } else {
            let mut z = x + P1;
            let (y0, y1) = if ix != 0x3ff921fb {
                let a = z + P1T;
                (a, (z - a) + P1T)
            } else {
                z += P2;
                let a = z + P2T;
                (a, (z - a) + P2T)
            };
            return (-1, y0, y1);
        }
    }
    if ix <= 0x413921fb {
        let t = super::fabs(x);
        let n = (t * INVPIO2 + 0.5) as i32;
        let nf = f64::from(n);
        let mut r = t - nf * P1;
        let mut w = nf * P1T;
        let mut y0 = r - w;
        if n >= 32 || ix == NPIO2_HW[(n - 1) as usize] {
            let j = ix >> 20;
            let mut i = j - ((super::get_high_word(y0) >> 20) & 0x7ff) as i32;
            if i > 16 {
                let t = r;
                w = nf * P2;
                r = t - w;
                w = nf * P2T - ((t - r) - w);
                y0 = r - w;
                i = j - ((super::get_high_word(y0) >> 20) & 0x7ff) as i32;
                if i > 49 {
                    let t = r;
                    w = nf * P3;
                    r = t - w;
                    w = nf * P3T - ((t - r) - w);
                    y0 = r - w;
                }
            }
        }
        let y1 = (r - y0) - w;
        return if hx < 0 { (-n, -y0, -y1) } else { (n, y0, y1) };
    }
    if ix >= 0x7ff00000 {
        return (0, x - x, x - x);
    }
    let e0 = (ix >> 20) - 1046;
    let mut z = f64::from_bits((x.to_bits() & 0x000f_ffff_ffff_ffff) | ((1046_u64) << 52));
    let mut tx = [0.0; 3];
    for i in 0..2 {
        tx[i] = f64::from(z as i32);
        z = (z - tx[i]) * 16777216.0;
    }
    tx[2] = z;
    let mut nx = 3;
    while tx[nx - 1] == 0.0 {
        nx -= 1;
    }
    let mut y = [0.0; 2];
    let n = super::rem_pio2_large(&tx[..nx], &mut y, e0, 2);
    if hx < 0 { (-n, -y[0], -y[1]) } else { (n, y[0], y[1]) }
}
