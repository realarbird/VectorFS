import { describe, expect, it } from 'vitest';
import { DEG, isa, normalGravity } from './support/harness';

const EARTH_RADIUS_M = 6356766;
const geometric = (geopotential: number) => (EARTH_RADIUS_M * geopotential) / (EARTH_RADIUS_M - geopotential);

// U.S. Standard Atmosphere 1976 / ISO 2533 values at geopotential altitude.
const STANDARD = [
  { h: 0, temperature: 288.15, pressure: 101325, density: 1.225, soundSpeed: 340.294 },
  { h: 11000, temperature: 216.65, pressure: 22632.06, density: 0.36391, soundSpeed: 295.07 },
  { h: 20000, temperature: 216.65, pressure: 5474.89, density: 0.08803, soundSpeed: 295.07 },
];

describe('International Standard Atmosphere', () => {
  for (const row of STANDARD) {
    it(`matches the published table at ${row.h} m`, () => {
      const air = isa(geometric(row.h));
      expect(air.temperature).toBeCloseTo(row.temperature, 2);
      expect(Math.abs(air.pressure / row.pressure - 1)).toBeLessThan(2e-4);
      expect(Math.abs(air.density / row.density - 1)).toBeLessThan(2e-4);
      expect(Math.abs(air.soundSpeed / row.soundSpeed - 1)).toBeLessThan(2e-4);
    });
  }
});

describe('WGS84 normal gravity', () => {
  it('matches the defining values at the equator and pole', () => {
    expect(normalGravity(0, 0)).toBeCloseTo(9.7803253, 5);
    expect(normalGravity(90 * DEG, 0)).toBeCloseTo(9.8321849, 5);
  });

  it('falls by about 3.086e-6 per metre near the surface', () => {
    const gradient = (normalGravity(45 * DEG, 0) - normalGravity(45 * DEG, 1000)) / 1000;
    expect(gradient).toBeCloseTo(3.086e-6, 7);
  });
});
