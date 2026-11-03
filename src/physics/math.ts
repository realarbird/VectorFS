export type Vec3 = [number, number, number];
/** Hamilton scalar-first quaternion. Rotation maps body FRD into ECEF. */
export type Quat = [number, number, number, number];
export type Mat3 = [number, number, number, number, number, number, number, number, number];
export const DEG = Math.PI / 180;
export const KNOT = 0.5144444444444445;
export const FOOT = 0.3048;
export const clamp = (x: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, x));
export const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
export const smoothstep = (a: number, b: number, x: number) => {
  const t = clamp((x - a) / (b - a), 0, 1);
  return t * t * (3 - 2 * t);
};
export const wrapPi = (x: number) => Math.atan2(Math.sin(x), Math.cos(x));
export const wrap360 = (x: number) => ((x % 360) + 360) % 360;
export const add = (a: Vec3, b: Vec3): Vec3 => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
export const sub = (a: Vec3, b: Vec3): Vec3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
export const scale = (a: Vec3, k: number): Vec3 => [a[0] * k, a[1] * k, a[2] * k];
export const dot = (a: Vec3, b: Vec3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
export const cross = (a: Vec3, b: Vec3): Vec3 => [
  a[1] * b[2] - a[2] * b[1],
  a[2] * b[0] - a[0] * b[2],
  a[0] * b[1] - a[1] * b[0],
];
export const norm = (a: Vec3) => Math.hypot(...a);
export const unit = (a: Vec3): Vec3 => scale(a, 1 / (norm(a) || 1));
export function qmul(a: Quat, b: Quat): Quat {
  return [
    a[0] * b[0] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3],
    a[0] * b[1] + a[1] * b[0] + a[2] * b[3] - a[3] * b[2],
    a[0] * b[2] - a[1] * b[3] + a[2] * b[0] + a[3] * b[1],
    a[0] * b[3] + a[1] * b[2] - a[2] * b[1] + a[3] * b[0],
  ];
}
export const qconj = (q: Quat): Quat => [q[0], -q[1], -q[2], -q[3]];
export const qnormalize = (q: Quat): Quat => {
  const n = Math.hypot(...q);
  if (n < 1e-12) throw new Error('Invalid zero attitude quaternion');
  return q.map((x) => x / n) as Quat;
};
export function rotate(q: Quat, v: Vec3): Vec3 {
  const u: Vec3 = [q[1], q[2], q[3]];
  return add(v, scale(add(scale(cross(u, v), q[0]), cross(u, cross(u, v))), 2));
}
export const unrotate = (q: Quat, v: Vec3) => rotate(qconj(q), v);
export function qEuler(roll: number, pitch: number, yaw: number): Quat {
  const cr = Math.cos(roll / 2),
    sr = Math.sin(roll / 2),
    cp = Math.cos(pitch / 2),
    sp = Math.sin(pitch / 2),
    cy = Math.cos(yaw / 2),
    sy = Math.sin(yaw / 2);
  return [
    cr * cp * cy + sr * sp * sy,
    sr * cp * cy - cr * sp * sy,
    cr * sp * cy + sr * cp * sy,
    cr * cp * sy - sr * sp * cy,
  ];
}
export function euler(q: Quat): Vec3 {
  return [
    Math.atan2(2 * (q[0] * q[1] + q[2] * q[3]), 1 - 2 * (q[1] ** 2 + q[2] ** 2)),
    Math.asin(clamp(2 * (q[0] * q[2] - q[3] * q[1]), -1, 1)),
    Math.atan2(2 * (q[0] * q[3] + q[1] * q[2]), 1 - 2 * (q[2] ** 2 + q[3] ** 2)),
  ];
}
export function qFromMatrix(m: Mat3): Quat {
  const tr = m[0] + m[4] + m[8];
  let q: Quat;
  if (tr > 0) {
    const s = Math.sqrt(tr + 1) * 2;
    q = [s / 4, (m[7] - m[5]) / s, (m[2] - m[6]) / s, (m[3] - m[1]) / s];
  } else if (m[0] > m[4] && m[0] > m[8]) {
    const s = Math.sqrt(1 + m[0] - m[4] - m[8]) * 2;
    q = [(m[7] - m[5]) / s, s / 4, (m[1] + m[3]) / s, (m[2] + m[6]) / s];
  } else if (m[4] > m[8]) {
    const s = Math.sqrt(1 + m[4] - m[0] - m[8]) * 2;
    q = [(m[2] - m[6]) / s, (m[1] + m[3]) / s, s / 4, (m[5] + m[7]) / s];
  } else {
    const s = Math.sqrt(1 + m[8] - m[0] - m[4]) * 2;
    q = [(m[3] - m[1]) / s, (m[2] + m[6]) / s, (m[5] + m[7]) / s, s / 4];
  }
  return qnormalize(q);
}
export function slerp(a: Quat, b: Quat, t: number): Quat {
  let d = a.reduce((s, v, i) => s + v * b[i], 0);
  const bb = d < 0 ? (b.map((v) => -v) as Quat) : b;
  d = Math.abs(d);
  if (d > 0.9995) return qnormalize(a.map((v, i) => lerp(v, bb[i], t)) as Quat);
  const th = Math.acos(clamp(d, -1, 1)),
    s = Math.sin(th);
  return a.map((v, i) => (Math.sin((1 - t) * th) * v + Math.sin(t * th) * bb[i]) / s) as Quat;
}
export const matVec = (m: Mat3, v: Vec3): Vec3 => [
  dot([m[0], m[1], m[2]], v),
  dot([m[3], m[4], m[5]], v),
  dot([m[6], m[7], m[8]], v),
];
export function inverse(m: Mat3): Mat3 {
  const [a, b, c, d, e, f, g, h, i] = m;
  const det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
  if (Math.abs(det) < 1e-12) throw new Error('Singular matrix');
  return [
    (e * i - f * h) / det,
    (c * h - b * i) / det,
    (b * f - c * e) / det,
    (f * g - d * i) / det,
    (a * i - c * g) / det,
    (c * d - a * f) / det,
    (d * h - e * g) / det,
    (b * g - a * h) / det,
    (a * e - b * d) / det,
  ];
}
/** Small dense pivoted solve used by the nonlinear trim solver. */
export function solve(a: number[][], b: number[]): number[] {
  const n = b.length,
    m = a.map((r, i) => [...r, b[i]]);
  for (let k = 0; k < n; k++) {
    let p = k;
    for (let j = k + 1; j < n; j++) if (Math.abs(m[j][k]) > Math.abs(m[p][k])) p = j;
    [m[k], m[p]] = [m[p], m[k]];
    if (Math.abs(m[k][k]) < 1e-14) throw new Error('Singular trim Jacobian');
    const div = m[k][k];
    for (let j = k; j <= n; j++) m[k][j] /= div;
    for (let i = 0; i < n; i++)
      if (i !== k) {
        const f = m[i][k];
        for (let j = k; j <= n; j++) m[i][j] -= f * m[k][j];
      }
  }
  return m.map((r) => r[n]);
}
