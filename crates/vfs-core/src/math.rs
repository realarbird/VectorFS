//! f64 algebra in the source model's operation order. Angles are radians.
//! hypot follows the V8 fast paths and compensated, maximum-scaled reduction:
//! https://chromium.googlesource.com/v8/v8/+/refs/heads/main/src/builtins/math.tq
use thiserror::Error;

pub type Vec3 = [f64; 3];
/// Hamilton scalar-first quaternion, body FRD to ECEF.
pub type Quat = [f64; 4];
pub type Mat3 = [f64; 9];
pub const DEG: f64 = std::f64::consts::PI / 180.0;
pub const KNOT: f64 = 0.5144444444444445;
pub const FOOT: f64 = 0.3048;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MathError {
    #[error("invalid zero or non-finite attitude quaternion")]
    InvalidQuaternion,
    #[error("singular or non-finite matrix")]
    SingularMatrix,
    #[error("invalid linear system dimensions")]
    InvalidLinearSystem,
    #[error("singular trim Jacobian")]
    SingularJacobian,
}
pub fn min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a < b || a == b && a.is_sign_negative() {
        a
    } else {
        b
    }
}
pub fn max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b || a == b && !a.is_sign_negative() {
        a
    } else {
        b
    }
}
pub fn clamp(x: f64, lo: f64, hi: f64) -> f64 {
    min(hi, max(lo, x))
}
pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
pub fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = clamp((x - a) / (b - a), 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
pub fn wrap_pi(x: f64) -> f64 {
    crate::fdlibm::atan2(crate::fdlibm::sin(x), crate::fdlibm::cos(x))
}
pub fn wrap360(x: f64) -> f64 {
    ((x % 360.0) + 360.0) % 360.0
}
pub fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn scale(a: Vec3, k: f64) -> Vec3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
pub fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
/// Matches Math.hypot's arity-specific arithmetic and infinity-before-NaN behavior.
pub fn hypot(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    if values.len() == 1 {
        return crate::fdlibm::fabs(values[0]);
    }
    if values.iter().any(|v| v.is_infinite()) {
        return f64::INFINITY;
    }
    if values.iter().any(|v| v.is_nan()) {
        return f64::NAN;
    }
    let maximum = values.iter().fold(0.0_f64, |m, v| max(m, crate::fdlibm::fabs(*v)));
    if maximum == 0.0 {
        return 0.0;
    }
    if values.len() == 2 {
        let a = crate::fdlibm::fabs(values[0]) / maximum;
        let b = crate::fdlibm::fabs(values[1]) / maximum;
        return crate::fdlibm::sqrt(a * a + b * b) * maximum;
    }
    if values.len() == 3 {
        let a = crate::fdlibm::fabs(values[0]) / maximum;
        let b = crate::fdlibm::fabs(values[1]) / maximum;
        let c = crate::fdlibm::fabs(values[2]) / maximum;
        let pa = a * a;
        let pb = b * b;
        let compensation = (pa + pb) - pa - pb;
        let pc = c * c - compensation;
        return crate::fdlibm::sqrt(pa + pb + pc) * maximum;
    }
    let mut sum = 0.0;
    let mut compensation = 0.0;
    for v in values {
        let n = crate::fdlibm::fabs(*v) / maximum;
        let summand = n * n - compensation;
        let preliminary = sum + summand;
        compensation = (preliminary - sum) - summand;
        sum = preliminary;
    }
    crate::fdlibm::sqrt(sum) * maximum
}
pub fn norm(a: Vec3) -> f64 {
    hypot(&a)
}
pub fn unit(a: Vec3) -> Vec3 {
    let n = norm(a);
    scale(a, 1.0 / if n == 0.0 { 1.0 } else { n })
}
pub fn qmul(a: Quat, b: Quat) -> Quat {
    [
        a[0] * b[0] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3],
        a[0] * b[1] + a[1] * b[0] + a[2] * b[3] - a[3] * b[2],
        a[0] * b[2] - a[1] * b[3] + a[2] * b[0] + a[3] * b[1],
        a[0] * b[3] + a[1] * b[2] - a[2] * b[1] + a[3] * b[0],
    ]
}
pub fn qconj(q: Quat) -> Quat {
    [q[0], -q[1], -q[2], -q[3]]
}
pub fn qnormalize(q: Quat) -> Result<Quat, MathError> {
    let n = hypot(&q);
    if !n.is_finite() || n < 1e-12 {
        return Err(MathError::InvalidQuaternion);
    }
    Ok(q.map(|v| v / n))
}
pub fn rotate(q: Quat, v: Vec3) -> Vec3 {
    let u = [q[1], q[2], q[3]];
    add(v, scale(add(scale(cross(u, v), q[0]), cross(u, cross(u, v))), 2.0))
}
pub fn unrotate(q: Quat, v: Vec3) -> Vec3 {
    rotate(qconj(q), v)
}
pub fn q_euler(roll: f64, pitch: f64, yaw: f64) -> Quat {
    let cr = crate::fdlibm::cos(roll / 2.0);
    let sr = crate::fdlibm::sin(roll / 2.0);
    let cp = crate::fdlibm::cos(pitch / 2.0);
    let sp = crate::fdlibm::sin(pitch / 2.0);
    let cy = crate::fdlibm::cos(yaw / 2.0);
    let sy = crate::fdlibm::sin(yaw / 2.0);
    [
        cr * cp * cy + sr * sp * sy,
        sr * cp * cy - cr * sp * sy,
        cr * sp * cy + sr * cp * sy,
        cr * cp * sy - sr * sp * cy,
    ]
}
pub fn euler(q: Quat) -> Vec3 {
    [
        crate::fdlibm::atan2(2.0 * (q[0] * q[1] + q[2] * q[3]), 1.0 - 2.0 * (q[1] * q[1] + q[2] * q[2])),
        crate::fdlibm::asin(clamp(2.0 * (q[0] * q[2] - q[3] * q[1]), -1.0, 1.0)),
        crate::fdlibm::atan2(2.0 * (q[0] * q[3] + q[1] * q[2]), 1.0 - 2.0 * (q[2] * q[2] + q[3] * q[3])),
    ]
}
pub fn q_from_matrix(m: Mat3) -> Result<Quat, MathError> {
    let tr = m[0] + m[4] + m[8];
    let q = if tr > 0.0 {
        let s = crate::fdlibm::sqrt(tr + 1.0) * 2.0;
        [s / 4.0, (m[7] - m[5]) / s, (m[2] - m[6]) / s, (m[3] - m[1]) / s]
    } else if m[0] > m[4] && m[0] > m[8] {
        let s = crate::fdlibm::sqrt(1.0 + m[0] - m[4] - m[8]) * 2.0;
        [(m[7] - m[5]) / s, s / 4.0, (m[1] + m[3]) / s, (m[2] + m[6]) / s]
    } else if m[4] > m[8] {
        let s = crate::fdlibm::sqrt(1.0 + m[4] - m[0] - m[8]) * 2.0;
        [(m[2] - m[6]) / s, (m[1] + m[3]) / s, s / 4.0, (m[5] + m[7]) / s]
    } else {
        let s = crate::fdlibm::sqrt(1.0 + m[8] - m[0] - m[4]) * 2.0;
        [(m[3] - m[1]) / s, (m[2] + m[6]) / s, (m[5] + m[7]) / s, s / 4.0]
    };
    qnormalize(q)
}
pub fn slerp(a: Quat, b: Quat, t: f64) -> Result<Quat, MathError> {
    let mut d = 0.0;
    for (x, y) in a.iter().zip(b) {
        d += x * y;
    }
    let bb = if d < 0.0 { b.map(|v| -v) } else { b };
    d = crate::fdlibm::fabs(d);
    if d > 0.9995 {
        return qnormalize(std::array::from_fn(|i| lerp(a[i], bb[i], t)));
    }
    let th = crate::fdlibm::acos(clamp(d, -1.0, 1.0));
    let s = crate::fdlibm::sin(th);
    Ok(std::array::from_fn(|i| {
        (crate::fdlibm::sin((1.0 - t) * th) * a[i] + crate::fdlibm::sin(t * th) * bb[i]) / s
    }))
}
pub fn mat_vec(m: Mat3, v: Vec3) -> Vec3 {
    [dot([m[0], m[1], m[2]], v), dot([m[3], m[4], m[5]], v), dot([m[6], m[7], m[8]], v)]
}
pub fn inverse(m: Mat3) -> Result<Mat3, MathError> {
    let [a, b, c, d, e, f, g, h, i] = m;
    let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    if !det.is_finite() || crate::fdlibm::fabs(det) < 1e-12 {
        return Err(MathError::SingularMatrix);
    }
    Ok([
        (e * i - f * h) / det,
        (c * h - b * i) / det,
        (b * f - c * e) / det,
        (f * g - d * i) / det,
        (a * i - c * g) / det,
        (c * d - a * f) / det,
        (d * h - e * g) / det,
        (b * g - a * h) / det,
        (a * e - b * d) / det,
    ])
}
/// Small dense pivoted solve used by the nonlinear trim solver.
#[allow(clippy::needless_range_loop)]
pub fn solve(a: &[Vec<f64>], b: &[f64]) -> Result<Vec<f64>, MathError> {
    let n = b.len();
    if n == 0 || a.len() != n || a.iter().any(|r| r.len() != n) {
        return Err(MathError::InvalidLinearSystem);
    }
    let mut m: Vec<Vec<f64>> = a
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let mut row = r.clone();
            row.push(b[i]);
            row
        })
        .collect();
    for k in 0..n {
        let mut p = k;
        for j in k + 1..n {
            if crate::fdlibm::fabs(m[j][k]) > crate::fdlibm::fabs(m[p][k]) {
                p = j;
            }
        }
        m.swap(k, p);
        if !m[k][k].is_finite() || crate::fdlibm::fabs(m[k][k]) < 1e-14 {
            return Err(MathError::SingularJacobian);
        }
        let div = m[k][k];
        for j in k..=n {
            m[k][j] /= div;
        }
        for i in 0..n {
            if i != k {
                let f = m[i][k];
                for j in k..=n {
                    m[i][j] -= f * m[k][j];
                }
            }
        }
    }
    Ok(m.into_iter().map(|r| r[n]).collect())
}
