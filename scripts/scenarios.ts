/** Reproducible engineering flights. All reported values are measured from the FDM. */
import { Flight, kcasToKtas, mslForPressureAltitude } from '../tests/acceptance/support/harness';
import { SpeedPilot, WingLeveler } from '../tests/acceptance/support/pilot';
import { FOOT, FPM, GPH, KNOT, POH } from '../tests/acceptance/support/reference-c172s';
import {
  fullThrottleClimb,
  shortFieldLandingRollFt,
  shortFieldTakeoff,
} from '../tests/acceptance/support/scenarios';

const report: Record<string, unknown> = {
  model: 'Original VectorFS Trainer 180',
  conditions: '2550 lb class, ISA, no wind, level dry hard runway; speeds are ideal calibrated airspeed',
  caveat: 'Calibrated engineering model. These regression flights are not flight-test validation.',
};

report.climb = [0, 8000].map((pressureAltitudeFt) => {
  const msl = mslForPressureAltitude(pressureAltitudeFt * FOOT, 0);
  const kcas = pressureAltitudeFt === 0 ? 74 : 72;
  return { pressureAltitudeFt, kcas, fpm: fullThrottleClimb(kcas, msl - 100, 20) / FPM };
});
report.cruise = POH.cruise8000Ft.map((point) => {
  const altitudeM = mslForPressureAltitude(8000 * FOOT, 0);
  const flight = Flight.trimmed({ kcas: (point.ktas * 100) / kcasToKtas(100, altitudeM), altitudeM });
  return {
    pressureAltitudeFt: 8000,
    ktas: flight.sensors.tas / KNOT,
    rpm: flight.state.rpm,
    gph: flight.sensors.fuelFlow / GPH,
    throttle: flight.controls.throttle,
  };
});
report.takeoff = shortFieldTakeoff();
report.landing = { groundRollFt: shortFieldLandingRollFt() };

const glide = Flight.trimmed({ kcas: 68, altitudeM: 2000 });
const speed = new SpeedPilot(68 * KNOT, glide.sensors.pitch - 0.1, glide.controls.elevator);
const wings = new WingLeveler(glide.controls.aileron, glide.controls.rudder);
glide.controls.throttle = 0;
const hold = (flight: Flight) => {
  flight.controls.elevator = speed.elevator(flight);
  wings.apply(flight);
};
glide.fly(30, hold);
const beforeDistance = glide.distanceM,
  beforeAltitude = glide.sensors.msl;
glide.fly(60, hold);
report.glide = {
  kcas: glide.sensors.ias / KNOT,
  ratio: (glide.distanceM - beforeDistance) / (beforeAltitude - glide.sensors.msl),
  windmillingRpm: glide.state.rpm,
};
console.log(JSON.stringify(report, null, 2));
