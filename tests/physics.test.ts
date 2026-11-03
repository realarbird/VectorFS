import { describe, it, expect } from 'vitest';
import { isa, calibratedAirspeed, trueAirspeed, altitudeFromPressure } from '../src/physics/atmosphere';
import { cross, DEG, dot, matVec, norm, qEuler, rotate, sub, unrotate } from '../src/physics/math';
import { fromECEF, toECEF, normalGravity, EARTH_RATE } from '../src/physics/geodesy';
import { rk4 } from '../src/physics/integrator';
import { TRAINER } from '../src/physics/aircraft';
import { AnalyticTerrain } from '../src/physics/terrain';
import { advance, derivatives } from '../src/physics/dynamics';
import { massProperties, liftPolar } from '../src/physics/aerodynamics';
import { trimAircraft, rotationalAcceleration } from '../src/physics/trim';
import { readSensors } from '../src/physics/sensors';
import { standardWeather, type EnvironmentSnapshot } from '../src/physics/types';
export const environment = (): EnvironmentSnapshot => ({
  terrain: new AnalyticTerrain(42 * DEG, -71 * DEG),
  weather: { ...standardWeather(), cloudCoverage: 0 },
  utc: Date.UTC(2026, 10, 1, 15),
  turbulenceSeed: 172,
});
describe('independent numerical framework', () => {
  it('matches ISA reference values and pressure inversion', () => {
    const sl = isa(0),
      t = isa((11000 * 6356766) / (6356766 - 11000));
    expect(sl.density).toBeCloseTo(1.225, 5);
    expect(sl.pressure).toBe(101325);
    expect(sl.soundSpeed).toBeCloseTo(340.294, 2);
    expect(t.temperature).toBeCloseTo(216.65, 5);
    expect(t.pressure).toBeCloseTo(22632.04, 0);
    for (const h of [-400, 2000, 10000, 20000])
      expect(altitudeFromPressure(isa(h).pressure)).toBeCloseTo(h, 5);
  });
  it('round-trips WGS84 including the poles and dateline', () => {
    for (const lat of [-90, -72, 0, 42, 89.9, 90])
      for (const lon of [-180, -71, 0, 150]) {
        const p = toECEF(lat * DEG, lon * DEG, 1200),
          g = fromECEF(p);
        expect(g.lat / DEG).toBeCloseTo(lat, 8);
        expect(g.altitude).toBeCloseTo(1200, 5);
        expect(norm(sub(toECEF(g.lat, g.lon, g.altitude), p))).toBeLessThan(1e-5);
      }
  });
  it('matches WGS84 equator/pole gravity and eastbound Coriolis sign', () => {
    expect(normalGravity(0, 0)).toBeCloseTo(9.7803253359, 9);
    expect(normalGravity(Math.PI / 2, 0)).toBeCloseTo(9.8321849378, 8);
    expect(cross(EARTH_RATE, [0, 100, 0])[0] * -2).toBeCloseTo(0.01458423, 8);
  });
  it('preserves vector rotations', () => {
    const q = qEuler(0.4, -0.3, 2.1),
      v: [number, number, number] = [10, -3, 7];
    expect(norm(sub(unrotate(q, rotate(q, v)), v))).toBeLessThan(1e-12);
  });
  it('has fourth-order convergence on a smooth analytic ODE', () => {
    const run = (dt: number) => {
      let x: Float64Array = new Float64Array([1]);
      for (let t = 0; t < 1 - 1e-9; t += dt) x = rk4(x, t, dt, (_, s) => s);
      return Math.abs(x[0] - Math.E);
    };
    expect(run(0.1) / run(0.05)).toBeGreaterThan(15);
    expect(run(0.1) / run(0.05)).toBeLessThan(17);
  });
  it('conserves torque-free body energy and angular momentum magnitude', () => {
    const I = TRAINER.emptyInertia;
    let w: Float64Array = new Float64Array([0.15, 0.27, -0.12]);
    const e0 = dot([...w] as [number, number, number], matVec(I, [...w] as [number, number, number])),
      h0 = norm(matVec(I, [...w] as [number, number, number]));
    for (let i = 0; i < 12000; i++)
      w = rk4(
        w,
        i / 120,
        1 / 120,
        (_, x) => new Float64Array(rotationalAcceleration(I, [...x] as [number, number, number], [0, 0, 0])),
      );
    const ww = [...w] as [number, number, number];
    expect(Math.abs(dot(ww, matVec(I, ww)) / e0 - 1)).toBeLessThan(1e-8);
    expect(Math.abs(norm(matVec(I, ww)) / h0 - 1)).toBeLessThan(1e-8);
  });
  it('uses a continuous post-stall lift loss and positive mass/inertia', () => {
    expect(liftPolar(35 * DEG, 0.12, 4.65, 1.55).cl).toBeLessThan(liftPolar(15 * DEG, 0.12, 4.65, 1.55).cl);
    for (const fuel of [0, 72, 144]) {
      const p = massProperties(TRAINER, fuel);
      expect(p.mass).toBeGreaterThan(900);
      expect(dot([1, 2, 3], matVec(p.inertia, [1, 2, 3]))).toBeGreaterThan(0);
    }
  });
});
describe('trainer model', () => {
  it('numerically trims all six axes with an equilibrium engine', () => {
    const env = environment(),
      trim = trimAircraft(TRAINER, env, {
        lat: 42 * DEG,
        lon: -71 * DEG,
        altitudeMsl: 1000,
        heading: 90 * DEG,
        airspeed: 100 * 0.514444,
      });
    expect(trim.residual).toBeLessThan(1e-3);
    const d = derivatives(trim.state, trim.controls, env, TRAINER);
    expect(Math.hypot(...d.slice(3, 6))).toBeLessThan(1e-3);
    expect(Math.hypot(...d.slice(10, 13))).toBeLessThan(1e-3);
  });
  it('runs a minute with finite states and a unit quaternion', () => {
    const env = environment(),
      trim = trimAircraft(TRAINER, env, {
        lat: 42 * DEG,
        lon: -71 * DEG,
        altitudeMsl: 1000,
        heading: 0,
        airspeed: 100 * 0.514444,
      });
    let s = trim.state;
    for (let i = 0; i < 7200; i++) s = advance(s, trim.controls, env, TRAINER);
    expect(s.crashed).toBe(false);
    expect(Math.hypot(...s.attitude)).toBeCloseTo(1, 12);
    expect(readSensors(s, trim.controls, env, TRAINER).ias).toBeGreaterThan(30);
  });
  it('replays identical controls bit-for-bit', () => {
    const env = environment(),
      trim = trimAircraft(TRAINER, env, {
        lat: 42 * DEG,
        lon: -71 * DEG,
        altitudeMsl: 1000,
        heading: 0,
        airspeed: 50,
      });
    let a = trim.state,
      b = structuredClone(a);
    for (let i = 0; i < 240; i++) {
      const c = { ...trim.controls, elevator: trim.controls.elevator + 0.02 * Math.sin(i * 0.01) };
      a = advance(a, c, env, TRAINER);
      b = advance(b, c, env, TRAINER);
    }
    expect(a).toEqual(b);
  });
  it('computes airspeed from pressure rather than ground speed', () => {
    const air = isa(6000);
    expect(calibratedAirspeed(50, isa(0))).toBeCloseTo(50, 9);
    expect(calibratedAirspeed(trueAirspeed(50, air), air)).toBeCloseTo(50, 9);
  });
});
