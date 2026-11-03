import { DEG, type Vec3 } from '../physics/math';

/** Low-precision solar ephemeris (Astronomical Almanac), about 0.01 degrees 1950-2050. Returns a unit ECEF vector. */
export function sunDirectionEcef(utcMs: number): Vec3 {
  const d = utcMs / 86400000 + 2440587.5 - 2451545;
  const g = (357.529 + 0.98560028 * d) * DEG,
    q = 280.459 + 0.98564736 * d;
  const lambda = (q + 1.915 * Math.sin(g) + 0.02 * Math.sin(2 * g)) * DEG,
    obliquity = (23.439 - 3.6e-7 * d) * DEG;
  const rightAscension = Math.atan2(Math.cos(obliquity) * Math.sin(lambda), Math.cos(lambda));
  const declination = Math.asin(Math.sin(obliquity) * Math.sin(lambda));
  const hour = rightAscension - (18.697374558 + 24.06570982441908 * d) * 15 * DEG;
  const c = Math.cos(declination);
  return [c * Math.cos(hour), c * Math.sin(hour), Math.sin(declination)];
}
