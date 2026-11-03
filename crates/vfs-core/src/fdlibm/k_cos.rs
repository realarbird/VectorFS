// Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.
// Permission to use, copy, modify, and distribute this software is freely granted,
// provided that this notice is preserved. V8 modifications Copyright 2016.
pub(crate) fn k_cos(x: f64, y: f64) -> f64 {
    let ix = super::get_high_word(x) & 0x7fff_ffff;
    if ix < 0x3e400000 {
        return 1.0;
    }
    let z = x * x;
    let r = z
        * (4.16666666666666019037e-2
            + z * (-1.38888888888741095749e-3
                + z * (2.48015872894767294178e-5
                    + z * (-2.75573143513906633035e-7
                        + z * (2.08757232129817482790e-9 + z * -1.13596475577881948265e-11)))));
    if ix < 0x3fd33333 {
        1.0 - (0.5 * z - (z * r - x * y))
    } else {
        let qx = if ix > 0x3fe90000 { 0.28125 } else { f64::from_bits(u64::from(ix - 0x00200000) << 32) };
        let iz = 0.5 * z - qx;
        let a = 1.0 - qx;
        a - (iz - (z * r - x * y))
    }
}
