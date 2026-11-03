import { describe, expect, it } from 'vitest';
import { Flight, kcasToKtas } from './support/harness';
import { SpeedPilot, WingLeveler } from './support/pilot';
import { FOOT, FPM, GPH, KNOT, NM, POH, TOLERANCE } from './support/reference-c172s';
import { fullThrottleClimb } from './support/scenarios';

describe('climb performance, POH figure 5-6', () => {
  it(`sea level, ${POH.climb.seaLevelKias} KIAS, full throttle, ${POH.climb.seaLevelFpm} fpm`, () => {
    const fpm = fullThrottleClimb(POH.climb.seaLevelKias, -120, 20) / FPM;
    expect(Math.abs(fpm / POH.climb.seaLevelFpm - 1)).toBeLessThan(TOLERANCE.climbFraction);
  });

  it(`8000 ft, ${POH.climb.at8000FtKias} KIAS, full throttle, ${POH.climb.at8000FtFpm} fpm`, () => {
    const fpm = fullThrottleClimb(POH.climb.at8000FtKias, 8000 * FOOT - 60, 20) / FPM;
    expect(Math.abs(fpm / POH.climb.at8000FtFpm - 1)).toBeLessThan(TOLERANCE.climbFraction);
  });

  it(`still climbs 100 fpm at the ${POH.climb.serviceCeilingFt} ft service ceiling`, () => {
    const altitudeM = POH.climb.serviceCeilingFt * FOOT;
    const ktas = kcasToKtas(72, altitudeM);
    const flightPathDeg = Math.asin((100 * FPM) / (ktas * KNOT)) / (Math.PI / 180);
    const flight = Flight.trimmed({ kcas: 72, altitudeM, flightPathDeg });
    expect(flight.controls.throttle).toBeLessThanOrEqual(1);
  });
});

describe('cruise performance, POH figure 5-8, 8000 ft', () => {
  for (const point of POH.cruise8000Ft) {
    it(`${point.ktas} KTAS needs ${point.rpm} RPM and burns ${point.gph} GPH`, () => {
      const altitudeM = 8000 * FOOT;
      const casPerTas = 100 / kcasToKtas(100, altitudeM);
      const flight = Flight.trimmed({ kcas: point.ktas * casPerTas, altitudeM });
      expect(Math.abs(flight.sensors.tas / KNOT - point.ktas)).toBeLessThan(0.5);
      expect(Math.abs(flight.state.rpm - point.rpm)).toBeLessThan(TOLERANCE.cruiseRpm);
      expect(Math.abs(flight.sensors.fuelFlow / (point.gph * GPH) - 1)).toBeLessThan(
        TOLERANCE.cruiseFuelFraction,
      );
    });
  }

  it('sustains the trimmed cruise for two minutes without a throttle or elevator input', () => {
    const flight = Flight.trimmed({ kcas: 100, altitudeM: 8000 * FOOT });
    const start = flight.sensors;
    flight.fly(120);
    expect(Math.abs(flight.sensors.msl - start.msl)).toBeLessThan(15);
    expect(Math.abs(flight.sensors.ias - start.ias)).toBeLessThan(1);
  });
});

describe('glide, POH figure 3-1', () => {
  it(`${POH.glide.kias} KIAS with the propeller windmilling`, () => {
    const flight = Flight.trimmed({ kcas: POH.glide.kias, altitudeM: 2000 });
    const pilot = new SpeedPilot(POH.glide.kias * KNOT, flight.sensors.pitch - 0.1, flight.controls.elevator);
    const wings = new WingLeveler(flight.controls.aileron, flight.controls.rudder);
    flight.controls.throttle = 0;
    const hold = (f: Flight) => {
      f.controls.elevator = pilot.elevator(f);
      wings.apply(f);
    };
    flight.fly(30, hold);
    const distanceBefore = flight.distanceM;
    const mslBefore = flight.sensors.msl;
    flight.fly(60, hold);
    const ratio = (flight.distanceM - distanceBefore) / (mslBefore - flight.sensors.msl);
    const expected = (POH.glide.groundNmFrom12000Ft * NM) / (12000 * FOOT);
    expect(Math.abs(ratio / expected - 1)).toBeLessThan(TOLERANCE.glideRatioFraction);
  });
});
