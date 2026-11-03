import { describe, it, expect } from 'vitest';
import { parseMetar } from '../src/world/metar';
import { SimulationEngine } from '../src/simulation/engine';
import { PID } from '../src/simulation/autopilot';
import { AnalyticTerrain } from '../src/physics/terrain';
import { standardWeather } from '../src/physics/types';
import { DEG, FOOT, KNOT } from '../src/physics/math';
const env = () => ({
  terrain: new AnalyticTerrain(42 * DEG, -71 * DEG),
  weather: standardWeather(),
  utc: Date.UTC(2026, 10, 1, 15),
  turbulenceSeed: 172,
});
const initial = { lat: 42 * DEG, lon: -71 * DEG, altitudeMsl: 1000, heading: 0, airspeed: 100 * KNOT };
describe('weather decoding', () => {
  it('decodes units, gusts, clouds, pressure and observation time', () => {
    const w = parseMetar(
      'METAR KBOS 011455Z 27012G20KT 10SM FEW020 BKN060 18/10 A2992',
      standardWeather(),
      new Date('2026-11-01T15:00:00Z'),
    );
    expect(w.station).toBe('KBOS');
    expect(w.weather.windSpeed).toBeCloseTo(12 * KNOT, 4);
    expect(w.weather.gust).toBeCloseTo(20 * KNOT, 4);
    expect(w.weather.visibility).toBeCloseTo(16093.44, 2);
    expect(w.weather.qnh).toBeCloseTo(1013.2, 1);
    expect(w.weather.cloudBase).toBeCloseTo(2000 * FOOT);
    expect(w.weather.cloudCoverage).toBe(0.75);
    expect(w.observedAt).toBe('2026-11-01T14:55:00.000Z');
    expect(w.stale).toBe(false);
  });
  it('handles mixed-mile fractions, negative temperatures and month rollover', () => {
    const w = parseMetar(
      'KBOS 312355Z VRB03KT 1 1/2SM OVC005 M02/M05 Q1000',
      standardWeather(),
      new Date('2026-11-01T00:20:00Z'),
    );
    expect(w.weather.visibility).toBeCloseTo(1.5 * 1609.344);
    expect(w.weather.temperatureDelta).toBe(-17);
    expect(w.dewpoint).toBe(-5);
    expect(w.observedAt).toBe('2026-10-31T23:55:00.000Z');
  });
  it('handles CAVOK and rejects text with no observation', () => {
    const w = parseMetar(
      'EGLL 011450Z 22004MPS CAVOK 10/04 Q1020',
      standardWeather(),
      new Date('2026-11-01T15:00:00Z'),
    );
    expect(w.weather.windSpeed).toBe(4);
    expect(w.weather.cloudCoverage).toBe(0);
    expect(w.weather.visibility).toBe(50000);
    expect(() => parseMetar('invalid')).toThrow();
  });
  it('converts high-field observed temperature against local ISA', () => {
    const w = parseMetar(
      'KJAC 011450Z 22004KT 10SM CLR 10/04 Q1020',
      standardWeather(),
      new Date('2026-11-01T15:00:00Z'),
      1966,
    );
    expect(w.weather.temperatureDelta).toBeGreaterThan(7);
    expect(w.weather.temperatureDelta).toBeLessThan(9);
  });
});
describe('simulation lifecycle and replay', () => {
  it('pauses without advancing and resets actual control telemetry', () => {
    const engine = new SimulationEngine(env(), initial),
      t = engine.state.time;
    engine.step();
    expect(engine.state.time).toBe(t);
    engine.paused = false;
    engine.step();
    expect(engine.state.time).toBeGreaterThan(t);
    engine.reset(engine.state, { ...engine.controls, throttle: 0.2 });
    expect(engine.snapshot().controls.throttle).toBe(0.2);
    expect(() => engine.step(0.01)).toThrow();
  });
  it('reproduces a recording with changing controls and weather', () => {
    const engine = new SimulationEngine(env(), initial);
    engine.paused = false;
    for (let tick = 0; tick < 600; tick++) {
      if (tick === 180) engine.controls.elevator += 0.03;
      if (tick === 300) engine.environment.weather.windSpeed = 2;
      engine.step();
    }
    const end = structuredClone(engine.state),
      recording = engine.recording(),
      replay = new SimulationEngine(env(), initial);
    replay.replay(recording);
    expect(replay.state).toEqual(end);
    expect(replay.paused).toBe(true);
  });
  it('rejects incompatible definitions, invalid controls and corrupt recordings', () => {
    const e = new SimulationEngine(env(), initial),
      r = e.recording();
    expect(() => e.replay({ ...r, aircraftHash: 'invalid' })).toThrow();
    expect(() => e.setControls({ ...e.controls, elevator: NaN })).toThrow();
    expect(() => e.replay({ ...r, initial: { ...r.initial, attitude: [0, 0, NaN, 1] } })).toThrow();
  });
  it('rejects incomplete or unphysical imports before changing the running state', () => {
    const e = new SimulationEngine(env(), initial),
      r = e.recording(),
      before = structuredClone(e.state);
    for (const bad of [
      { ...r, initial: { ...r.initial, attitude: [0, 0, 0, 0] } },
      { ...r, events: [{ ...r.events[0], weather: { qnh: 1013.25 } }] },
      { ...r, events: [{ ...r.events[0], weather: { ...r.events[0].weather, qnh: 0 } }] },
      { ...r, events: [{ ...r.events[0], controls: { throttle: 1 } }] },
    ]) {
      expect(() => e.replay(bad as typeof r)).toThrow();
      expect(e.state).toEqual(before);
    }
  });
});
describe('autopilot control', () => {
  it('does not wind up into a saturated actuator', () => {
    const pid = new PID(5, 2, 0, 1);
    for (let i = 0; i < 1200; i++) expect(pid.update(10, 1 / 120)).toBe(1);
    expect(pid.integral).toBe(0);
    expect(pid.update(-0.05, 1 / 120)).toBeLessThan(0);
  });
  it('holds altitude and captures a selected heading using aircraft forces', () => {
    const e = new SimulationEngine(env(), initial);
    e.ap = {
      enabled: true,
      headingHold: true,
      verticalMode: 'altitude',
      throttleHold: true,
      heading: 20,
      altitude: 1000,
      verticalSpeed: 0,
      airspeed: 100 * KNOT,
    };
    e.paused = false;
    for (let i = 0; i < 120 * 100; i++) e.step();
    const s = e.snapshot().sensors;
    expect(e.ap.enabled).toBe(true);
    expect(Math.abs(s.heading - 20)).toBeLessThan(4);
    expect(Math.abs(s.altitudeIndicated - 1000)).toBeLessThan(30);
    expect(Math.abs(s.ias / KNOT - 100)).toBeLessThan(5);
  });
  it('can command full throttle from an approach and capture a higher altitude', () => {
    const e = new SimulationEngine(env(), { ...initial, airspeed: 85 * KNOT, flightPath: -3 * DEG });
    e.ap = {
      enabled: true,
      headingHold: true,
      verticalMode: 'altitude',
      throttleHold: true,
      heading: 20,
      altitude: 1200,
      verticalSpeed: 0,
      airspeed: 85 * KNOT,
    };
    e.paused = false;
    let maxThrottle = 0;
    for (let i = 0; i < 120 * 180; i++) {
      e.step();
      maxThrottle = Math.max(maxThrottle, e.snapshot().controls.throttle);
    }
    const s = e.snapshot().sensors;
    expect(e.ap.enabled).toBe(true);
    expect(maxThrottle).toBeGreaterThan(0.9);
    expect(Math.abs(s.heading - 20)).toBeLessThan(4);
    expect(Math.abs(s.altitudeIndicated - 1200)).toBeLessThan(30);
    expect(s.ias / KNOT).toBeGreaterThan(80);
  });
});
