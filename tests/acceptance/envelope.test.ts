/** Envelope regression cases, originally selected without fitting. The induction model
 * was revised after the high-altitude misses were examined; these are now calibration
 * regressions and must not be described as an independent held-out validation set.
 */
import { describe, expect, it } from 'vitest';
import { Flight, isa, kcasToKtas, mslForPressureAltitude } from './support/harness';
import { FOOT, FPM, GPH, HELD_OUT, KNOT, POH, TOLERANCE } from './support/reference-c172s';
import {
  fullThrottleClimb,
  maximumLevelFlight,
  shortFieldLandingRollFt,
  shortFieldTakeoff,
} from './support/scenarios';

const CELSIUS_TO_KELVIN = 273.15;
const deviation = (altitudeFt: number, oatC: number) =>
  oatC + CELSIUS_TO_KELVIN - isa(altitudeFt * FOOT).temperature;

describe('envelope climb, POH figure 5-6', () => {
  for (const row of HELD_OUT.climb) {
    it(`${row.altitudeFt} ft, ${row.oatC} C, ${row.kias} KIAS, ${row.fpm} fpm`, () => {
      const delta = deviation(row.altitudeFt, row.oatC);
      const startM = mslForPressureAltitude(row.altitudeFt * FOOT, delta) - 100;
      const fpm = fullThrottleClimb(row.kias, startM, 20, delta) / FPM;
      expect(Math.abs(fpm / row.fpm - 1)).toBeLessThan(TOLERANCE.climbFraction);
    });
  }
});

describe('envelope cruise, POH figure 5-8', () => {
  for (const row of HELD_OUT.cruise) {
    const name = `${row.altitudeFt} ft, ${row.deltaC} C from standard, ${row.ktas} KTAS`;
    const altitudeM = mslForPressureAltitude(row.altitudeFt * FOOT, row.deltaC);

    // 2700 RPM rows are full throttle, so the handbook figure is the maximum level speed.
    if (row.rpm === POH.geometry.redlineRpm) {
      it(`${name} is the full-throttle maximum at ${row.rpm} RPM, ${row.gph} GPH`, () => {
        const flight = maximumLevelFlight(altitudeM, row.deltaC);
        expect(Math.abs(flight.sensors.tas / KNOT - row.ktas)).toBeLessThan(TOLERANCE.fullThrottleKtas);
        expect(Math.abs(flight.state.rpm - row.rpm)).toBeLessThan(TOLERANCE.cruiseRpm);
        expect(Math.abs(flight.sensors.fuelFlow / (row.gph * GPH) - 1)).toBeLessThan(
          TOLERANCE.cruiseFuelFraction,
        );
      });
      continue;
    }

    it(`${name} needs ${row.rpm} RPM and burns ${row.gph} GPH`, () => {
      const casPerTas = 100 / kcasToKtas(100, altitudeM, row.deltaC);
      const flight = Flight.trimmed({
        kcas: row.ktas * casPerTas,
        altitudeM,
        weather: { temperatureDelta: row.deltaC },
      });
      expect(Math.abs(flight.sensors.tas / KNOT - row.ktas)).toBeLessThan(0.5);
      expect(Math.abs(flight.state.rpm - row.rpm)).toBeLessThan(TOLERANCE.cruiseRpm);
      expect(Math.abs(flight.sensors.fuelFlow / (row.gph * GPH) - 1)).toBeLessThan(
        TOLERANCE.cruiseFuelFraction,
      );
    });
  }
});

describe('envelope take-off, POH figure 5-4', () => {
  for (const row of HELD_OUT.takeoff) {
    it(`${row.altitudeFt} ft, ${row.oatC} C, ${row.groundRollFt} ft roll, ${row.over50FtFt} ft over 50 ft`, () => {
      const result = shortFieldTakeoff({
        pressureAltitudeFt: row.altitudeFt,
        temperatureDelta: deviation(row.altitudeFt, row.oatC),
      });
      expect(Math.abs(result.groundRollFt / row.groundRollFt - 1)).toBeLessThan(
        TOLERANCE.takeoffRollFraction,
      );
      expect(Math.abs(result.over50FtFt / row.over50FtFt - 1)).toBeLessThan(
        TOLERANCE.takeoffOver50FtFraction,
      );
    });
  }
});

describe('envelope landing, POH short field table', () => {
  for (const row of HELD_OUT.landing) {
    it(`${row.altitudeFt} ft, ${row.oatC} C, ${row.groundRollFt} ft roll`, () => {
      const rollFt = shortFieldLandingRollFt({
        pressureAltitudeFt: row.altitudeFt,
        temperatureDelta: deviation(row.altitudeFt, row.oatC),
      });
      expect(Math.abs(rollFt / row.groundRollFt - 1)).toBeLessThan(TOLERANCE.landingRollFraction);
    });
  }
});
