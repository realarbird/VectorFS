import { DEG, qFromMatrix, type Vec3, type Quat } from './math';
export const WGS84_A = 6378137;
export const WGS84_F = 1 / 298.257223563;
export const WGS84_E2 = WGS84_F * (2 - WGS84_F);
export const EARTH_RATE: Vec3 = [0, 0, 7.292115e-5];
export interface Geodetic {
  lat: number;
  lon: number;
  altitude: number;
}
/** All angles in radians; altitude is WGS84 ellipsoidal metres. */
export function toECEF(lat: number, lon: number, altitude: number): Vec3 {
  const s = Math.sin(lat),
    c = Math.cos(lat),
    n = WGS84_A / Math.sqrt(1 - WGS84_E2 * s * s);
  return [
    (n + altitude) * c * Math.cos(lon),
    (n + altitude) * c * Math.sin(lon),
    (n * (1 - WGS84_E2) + altitude) * s,
  ];
}
export function fromECEF(r: Vec3): Geodetic {
  const p = Math.hypot(r[0], r[1]),
    lon = Math.atan2(r[1], r[0]);
  if (p < 1e-8)
    return {
      lat: (Math.sign(r[2]) * Math.PI) / 2,
      lon: 0,
      altitude: Math.abs(r[2]) - WGS84_A * (1 - WGS84_F),
    };
  let lat = Math.atan2(r[2], p * (1 - WGS84_E2));
  for (let i = 0; i < 8; i++) {
    const n = WGS84_A / Math.sqrt(1 - WGS84_E2 * Math.sin(lat) ** 2);
    lat = Math.atan2(r[2] + WGS84_E2 * n * Math.sin(lat), p);
  }
  const n = WGS84_A / Math.sqrt(1 - WGS84_E2 * Math.sin(lat) ** 2);
  return { lat, lon, altitude: p / Math.cos(lat) - n };
}
export function nedBasis(lat: number, lon: number): [Vec3, Vec3, Vec3] {
  const s = Math.sin(lat),
    c = Math.cos(lat),
    sl = Math.sin(lon),
    cl = Math.cos(lon);
  return [
    [-s * cl, -s * sl, c],
    [-sl, cl, 0],
    [-c * cl, -c * sl, -s],
  ];
}
export function nedQuaternion(lat: number, lon: number): Quat {
  const [n, e, d] = nedBasis(lat, lon);
  return qFromMatrix([n[0], e[0], d[0], n[1], e[1], d[1], n[2], e[2], d[2]]);
}
export function normalGravity(lat: number, h: number): number {
  const s2 = Math.sin(lat) ** 2,
    g = (9.7803253359 * (1 + 0.00193185265241 * s2)) / Math.sqrt(1 - WGS84_E2 * s2);
  return (
    g *
    (1 -
      ((2 * h) / WGS84_A) * (1 + WGS84_F + 0.0034497865 - 2 * WGS84_F * s2) +
      (3 * h * h) / (WGS84_A * WGS84_A))
  );
}
export function destination(lat: number, lon: number, bearing: number, distance: number): [number, number] {
  const d = distance / WGS84_A;
  const la = Math.asin(Math.sin(lat) * Math.cos(d) + Math.cos(lat) * Math.sin(d) * Math.cos(bearing));
  return [
    la,
    lon +
      Math.atan2(Math.sin(bearing) * Math.sin(d) * Math.cos(lat), Math.cos(d) - Math.sin(lat) * Math.sin(la)),
  ];
}
export function distanceBearing(a: Geodetic, b: Geodetic): [number, number] {
  const dl = b.lon - a.lon,
    da = b.lat - a.lat,
    h = Math.sin(da / 2) ** 2 + Math.cos(a.lat) * Math.cos(b.lat) * Math.sin(dl / 2) ** 2;
  return [
    2 * WGS84_A * Math.asin(Math.sqrt(Math.min(1, h))),
    Math.atan2(
      Math.sin(dl) * Math.cos(b.lat),
      Math.cos(a.lat) * Math.sin(b.lat) - Math.sin(a.lat) * Math.cos(b.lat) * Math.cos(dl),
    ),
  ];
}
export const geographicDegrees = (g: Geodetic) => ({
  lat: g.lat / DEG,
  lon: g.lon / DEG,
  altitude: g.altitude,
});
