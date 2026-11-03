import { beforeAll, describe, expect, it } from 'vitest';
import { DEG, Flight, STALL_HORN_THRESHOLD, trimmedStallKcas } from './support/harness';
import { AltitudePilot, WingLeveler } from './support/pilot';
import { KNOT, POH, TOLERANCE } from './support/reference-c172s';

interface StallEntry {
  alphaAtBreakDeg: number;
  noseDropDeg: number;
  warningKcas: number;
}

/** Idle power, hold altitude until the airplane can no longer do so, then keep the yoke aft. */
function stallEntry(flapFraction: number): StallEntry {
  const flight = Flight.trimmed({ kcas: 75, altitudeM: 1500 });
  const pilot = new AltitudePilot(flight.sensors.msl, flight.sensors.pitch, flight.controls.elevator);
  const wings = new WingLeveler(flight.controls.aileron, flight.controls.rudder);
  flight.controls.throttle = 0;
  flight.controls.flaps = flapFraction;

  let minimumIas = Infinity;
  let alphaAtMinimum = 0;
  let warningKcas = NaN;
  let peakPitch = -Infinity;
  flight.flyUntil(
    (f) => f.sensors.verticalSpeed < -1.5 && f.sensors.alpha > 10 * DEG,
    120,
    (f) => {
      f.controls.elevator = pilot.elevator(f);
      wings.apply(f);
      const sensors = f.sensors;
      if (sensors.ias < minimumIas) {
        minimumIas = sensors.ias;
        alphaAtMinimum = sensors.alpha;
      }
      if (Number.isNaN(warningKcas) && sensors.stall > STALL_HORN_THRESHOLD) warningKcas = sensors.ias / KNOT;
      peakPitch = Math.max(peakPitch, sensors.pitch);
    },
  );

  let lowestPitch = Infinity;
  flight.fly(6, (f) => {
    f.controls.elevator = 1;
    wings.apply(f);
    lowestPitch = Math.min(lowestPitch, f.sensors.pitch);
  });
  return {
    alphaAtBreakDeg: alphaAtMinimum / DEG,
    noseDropDeg: (peakPitch - lowestPitch) / DEG,
    warningKcas,
  };
}

describe('1 g stall speed from maximum trimmed lift, POH figure 5-3', () => {
  const cases = [
    { name: 'flaps up', flapFraction: 0, kcas: POH.stallKcas.flapsUp.bank0 },
    { name: 'flaps 10', flapFraction: 10 / 30, kcas: POH.stallKcas.flaps10.bank0 },
    { name: 'flaps 30', flapFraction: 1, kcas: POH.stallKcas.flaps30.bank0 },
  ];

  for (const { name, flapFraction, kcas } of cases) {
    it(`${name}, power off, ${kcas} KCAS`, () => {
      expect(Math.abs(trimmedStallKcas(flapFraction) - kcas)).toBeLessThan(TOLERANCE.stallKcas);
    });
  }
});

describe('stall entry', () => {
  let clean: StallEntry;
  let landing: StallEntry;

  beforeAll(() => {
    clean = stallEntry(0);
    landing = stallEntry(1);
  });

  it('the horn sounds 5 to 10 knots above the stall (POH page 4-30)', () => {
    const margins = [clean.warningKcas - trimmedStallKcas(0), landing.warningKcas - trimmedStallKcas(1)];
    for (const margin of margins) {
      expect(margin).toBeGreaterThanOrEqual(POH.stallWarningMarginKt.min - 1);
      expect(margin).toBeLessThanOrEqual(POH.stallWarningMarginKt.max + 1);
    }
  });

  // Model-behaviour checks: the brief's stall AoA and the conventional nose drop, not handbook data.
  it('breaks near the critical angle of attack set by the brief', () => {
    expect(clean.alphaAtBreakDeg).toBeGreaterThan(13);
    expect(clean.alphaAtBreakDeg).toBeLessThan(19);
  });

  it('drops the nose with the yoke held aft', () => {
    expect(clean.noseDropDeg).toBeGreaterThan(3);
  });
});
