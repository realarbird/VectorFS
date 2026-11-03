/**
 * Model-behaviour checks. No independent published C172 mode data was found, so
 * these bound the modes to physically expected ranges and do not claim validation.
 */
import { describe, expect, it } from 'vitest';
import { DEG, Flight } from './support/harness';
import { peaks } from './support/pilot';
import { KNOT } from './support/reference-c172s';

describe('longitudinal modes', () => {
  it('phugoid has a long, stable period', () => {
    const flight = Flight.trimmed({ kcas: 100, altitudeM: 1500 });
    const trim = flight.controls.elevator;
    flight.controls.elevator = trim + 0.12;
    flight.fly(1.5);
    flight.controls.elevator = trim;

    const speeds: number[] = [];
    for (let i = 0; i < 240; i++) {
      flight.fly(0.5);
      speeds.push(flight.sensors.ias);
    }
    const crests = peaks(speeds).filter((index) => index > 8);
    expect(crests.length).toBeGreaterThanOrEqual(2);
    const period = (crests[1]! - crests[0]!) * 0.5;
    expect(period).toBeGreaterThan(18);
    expect(period).toBeLessThan(45);
    expect(speeds[crests[1]!]!).toBeLessThanOrEqual(speeds[crests[0]!]! * 1.01);
  });

  it('short period settles within 5 s of an elevator doublet', () => {
    const flight = Flight.trimmed({ kcas: 100, altitudeM: 1500 });
    const trim = flight.controls.elevator;
    flight.controls.elevator = trim + 0.2;
    flight.fly(0.5);
    flight.controls.elevator = trim - 0.2;
    flight.fly(0.5);
    flight.controls.elevator = trim;
    const peak = Math.abs(flight.pitchRate);
    flight.fly(5);
    expect(peak).toBeGreaterThan(1 * DEG);
    expect(Math.abs(flight.pitchRate)).toBeLessThan(Math.max(0.15 * peak, 0.5 * DEG));
  });
});

describe('lateral-directional modes', () => {
  it('dutch roll damps after a rudder doublet', () => {
    const flight = Flight.trimmed({ kcas: 100, altitudeM: 1500 });
    const trim = flight.controls.rudder;
    flight.controls.rudder = trim + 0.3;
    flight.fly(1);
    flight.controls.rudder = trim - 0.3;
    flight.fly(1);
    flight.controls.rudder = trim;
    flight.fly(1);

    let early = 0;
    flight.fly(4, (f) => {
      early = Math.max(early, Math.abs(f.sensors.beta));
    });
    flight.fly(6);
    let late = 0;
    flight.fly(4, (f) => {
      late = Math.max(late, Math.abs(f.sensors.beta));
    });
    expect(early).toBeGreaterThan(0.2 * DEG);
    expect(late).toBeLessThan(0.5 * early);
  });

  it('rolls toward the aileron input', () => {
    const flight = Flight.trimmed({ kcas: 100, altitudeM: 1500 });
    flight.controls.aileron += 0.3;
    flight.fly(3);
    expect(flight.sensors.roll).toBeGreaterThan(5 * DEG);
  });
});

describe('propulsion', () => {
  it('RPM follows a throttle step with a finite lag', () => {
    const flight = Flight.trimmed({ kcas: 80, altitudeM: 500 });
    flight.controls.throttle = 0.15;
    flight.fly(12);
    const low = flight.state.rpm;
    flight.controls.throttle = 1;
    flight.fly(0.05);
    const immediate = flight.state.rpm;
    flight.fly(12);
    const high = flight.state.rpm;
    expect(high).toBeGreaterThan(low + 200);
    expect((immediate - low) / (high - low)).toBeLessThan(0.5);
  });
});

describe('integration accuracy', () => {
  function maneuver(stepHz: 120 | 240) {
    const flight = Flight.trimmed({ kcas: 100, altitudeM: 1500, stepHz });
    const trim = flight.controls.elevator;
    flight.controls.elevator = trim + 0.15;
    flight.controls.aileron += 0.2;
    flight.fly(4);
    flight.controls.elevator = trim;
    flight.fly(26);
    return flight;
  }

  it('halving the timestep moves the 30 s endpoint by under 0.5 m', () => {
    const coarse = maneuver(120);
    const fine = maneuver(240);
    const gap = Math.hypot(...coarse.state.position.map((v, i) => v - fine.state.position[i]!));
    expect(gap).toBeLessThan(0.5);
  });
});

describe('rotating Earth', () => {
  it('holds level flight heading east at 60 degrees latitude', () => {
    const flight = Flight.trimmed({ kcas: 100, altitudeM: 1500, headingDeg: 90, lat: 60 * DEG });
    const start = flight.sensors;
    flight.fly(60);
    expect(Math.abs(flight.sensors.msl - start.msl)).toBeLessThan(20);
    expect(Math.abs(flight.sensors.ias - start.ias)).toBeLessThan(1.5 * KNOT);
  });
});

describe('energy', () => {
  it('never gains mechanical energy in a power-off glide', () => {
    const flight = Flight.trimmed({ kcas: 70, altitudeM: 2000 });
    flight.controls.throttle = 0;
    flight.fly(20);
    let previous = flight.energyJ;
    for (let i = 0; i < 40; i++) {
      flight.fly(1);
      const energy = flight.energyJ;
      expect(energy).toBeLessThanOrEqual(previous + 1);
      previous = energy;
    }
  });
});
