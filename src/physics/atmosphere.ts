import { clamp } from './math';
const R = 287.05287,
  G = 9.80665,
  GAMMA = 1.4,
  RE = 6356766;
const BASES = [0, 11000, 20000, 32000, 47000, 51000, 71000, 84852];
const LAPSES = [-0.0065, 0, 0.001, 0.0028, 0, -0.0028, -0.002];
export interface Atmosphere {
  temperature: number;
  pressure: number;
  density: number;
  soundSpeed: number;
  viscosity: number;
}
export function isa(altitudeMsl: number, temperatureDelta = 0, qnhHpa = 1013.25): Atmosphere {
  const geometric = clamp(altitudeMsl, -1000, 86000),
    h = (RE * geometric) / (RE + geometric);
  let t = 288.15 + temperatureDelta,
    p = qnhHpa * 100;
  for (let i = 0; i < LAPSES.length; i++) {
    const dh = Math.min(h, BASES[i + 1]) - BASES[i],
      l = LAPSES[i];
    const nt = t + l * dh;
    p *= l === 0 ? Math.exp((-G * dh) / (R * t)) : (nt / t) ** (-G / (R * l));
    t = nt;
    if (h <= BASES[i + 1]) break;
  }
  return {
    temperature: t,
    pressure: p,
    density: p / (R * t),
    soundSpeed: Math.sqrt(GAMMA * R * t),
    viscosity: (1.458e-6 * t ** 1.5) / (t + 110.4),
  };
}
export function altitudeFromPressure(pressure: number, qnhHpa = 1013.25): number {
  let lo = -1000,
    hi = 86000;
  for (let i = 0; i < 48; i++) {
    const mid = (lo + hi) / 2;
    if (isa(mid, 0, qnhHpa).pressure > pressure) lo = mid;
    else hi = mid;
  }
  return (lo + hi) / 2;
}
/** Ideal calibrated/indicated airspeed from subsonic impact pressure. */
export function calibratedAirspeed(
  tas: number,
  atmosphere: Pick<Atmosphere, 'pressure' | 'soundSpeed'>,
): number {
  const m = Math.abs(tas) / atmosphere.soundSpeed;
  const qc = atmosphere.pressure * ((1 + 0.2 * m * m) ** 3.5 - 1);
  return Math.sqrt(5 * GAMMA * R * 288.15 * ((qc / 101325 + 1) ** (2 / 7) - 1));
}
export function trueAirspeed(cas: number, atmosphere: Atmosphere): number {
  const qc = 101325 * ((1 + (cas * cas) / (5 * GAMMA * R * 288.15)) ** 3.5 - 1);
  return atmosphere.soundSpeed * Math.sqrt(5 * ((qc / atmosphere.pressure + 1) ** (2 / 7) - 1));
}
