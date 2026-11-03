import { DEG, Flight, kcasToKtas, mslForPressureAltitude } from './harness';
import { RunwayPilot, SpeedPilot, WingLeveler } from './pilot';
import { FOOT, KNOT, POH } from './reference-c172s';

const STATIC_SETTLE_S = 5;

export interface FieldConditions {
  pressureAltitudeFt?: number;
  /** Departure from the standard temperature at that altitude, kelvin. */
  temperatureDelta?: number;
}

function field({ pressureAltitudeFt = 0, temperatureDelta = 0 }: FieldConditions) {
  return {
    elevationM: mslForPressureAltitude(pressureAltitudeFt * FOOT, temperatureDelta),
    weather: { temperatureDelta },
  };
}

const distanceFrom = (flight: Flight, start: readonly number[]) =>
  Math.hypot(...flight.state.position.map((value, i) => value - start[i]!));

/** Page 5-14: full power on the brakes, rotate at 51 KIAS, fly 56 KIAS to 50 ft. */
export function shortFieldTakeoff(conditions: FieldConditions = {}) {
  const flight = Flight.onGround({ headingDeg: 90, ...field(conditions) });
  flight.controls.brakeLeft = 1;
  flight.controls.brakeRight = 1;
  flight.controls.flaps = POH.takeoff.flapsDeg / 30;
  flight.fly(STATIC_SETTLE_S);

  flight.controls.throttle = 1;
  flight.fly(5);
  const startAgl = flight.sensors.agl;
  const start = flight.state.position;
  flight.controls.brakeLeft = 0;
  flight.controls.brakeRight = 0;

  const speed = new SpeedPilot(POH.takeoff.at50FtKias * KNOT, 8 * DEG, 0.1);
  const runway = new RunwayPilot(90);
  const wings = new WingLeveler(0, 0);
  const fly = (f: Flight) => {
    f.controls.elevator = f.sensors.ias < POH.takeoff.liftOffKias * KNOT ? 0 : speed.elevator(f);
    if (f.sensors.weightOnWheels) runway.apply(f);
    else wings.apply(f);
  };

  flight.flyUntil((f) => !f.sensors.weightOnWheels, 60, fly);
  const groundRollFt = distanceFrom(flight, start) / FOOT;
  flight.flyUntil((f) => f.sensors.agl - startAgl > 50 * FOOT, 60, fly);
  return { groundRollFt, over50FtFt: distanceFrom(flight, start) / FOOT };
}

/** Enters at the end of the flare; the roll follows page 4-26. */
export function shortFieldLandingRollFt(conditions: FieldConditions = {}): number {
  const flight = Flight.onGround({ headingDeg: 90, dropM: 0.15, extraPitchDeg: 2, ...field(conditions) });
  flight.controls.flaps = 1;
  flight.state = { ...flight.state, surfaces: [0, 0, 0, flight.aircraft.limits.flaps], rpm: 900 };

  const flareTas = flight.sensors.ias === 0 ? trueSpeedFor(flight) : flight.sensors.tas;
  const { attitude } = flight.state;
  const forward: [number, number, number] = [
    1 - 2 * (attitude[2] ** 2 + attitude[3] ** 2),
    2 * (attitude[1] * attitude[2] + attitude[0] * attitude[3]),
    2 * (attitude[1] * attitude[3] - attitude[0] * attitude[2]),
  ];
  flight.state = { ...flight.state, velocity: forward.map((value) => value * flareTas) as typeof forward };

  flight.flyUntil((f) => f.sensors.weightOnWheels, 6);
  const touchdown = flight.state.position;
  const runway = new RunwayPilot(90);
  // Page 4-26: lower the nose wheel, then retract flaps, hold the wheel full back, and brake hard.
  flight.flyUntil(
    (f) => f.sensors.gearLoads[0] > 100,
    6,
    (f) => runway.apply(f),
  );
  flight.controls.flaps = 0;
  flight.controls.brakeLeft = 1;
  flight.controls.brakeRight = 1;
  flight.controls.elevator = 1;
  flight.flyUntil(
    (f) => f.speedMps < 0.3,
    60,
    (f) => runway.apply(f),
  );
  return distanceFrom(flight, touchdown) / FOOT;
}

/** The flare speed as a true airspeed, so a hot or high field touches down faster over the ground. */
function trueSpeedFor(flight: Flight): number {
  const flareEas = 1.1 * POH.stallKcas.flaps30.bank0 * KNOT;
  const { density } = flight.airData;
  return flareEas * Math.sqrt(1.225 / density);
}

/** The fastest steady level flight the trim solver can find at this altitude. */
export function maximumLevelFlight(altitudeM: number, temperatureDelta: number): Flight {
  const casPerTas = 100 / kcasToKtas(100, altitudeM, temperatureDelta);
  let low = 80;
  let high = 150;
  let fastest: Flight | undefined;
  for (let i = 0; i < 14; i++) {
    const middle = (low + high) / 2;
    try {
      fastest = Flight.trimmed({ kcas: middle * casPerTas, altitudeM, weather: { temperatureDelta } });
      low = middle;
    } catch {
      high = middle;
    }
  }
  if (!fastest) throw new Error('No level flight exists at this altitude');
  return fastest;
}

/** Full throttle at a held airspeed, wings level; returns the rate in metres per second. */
export function fullThrottleClimb(
  kcas: number,
  startMslM: number,
  windowS: number,
  temperatureDelta = 0,
): number {
  const flight = Flight.trimmed({ kcas, altitudeM: startMslM, weather: { temperatureDelta } });
  const pilot = new SpeedPilot(kcas * KNOT, flight.sensors.pitch + 0.08, flight.controls.elevator);
  const wings = new WingLeveler(flight.controls.aileron, flight.controls.rudder);
  flight.controls.throttle = 1;
  const hold = (f: Flight) => {
    f.controls.elevator = pilot.elevator(f);
    wings.apply(f);
  };
  flight.fly(25, hold);
  const before = flight.sensors.msl;
  flight.fly(windowS, hold);
  return (flight.sensors.msl - before) / windowS;
}
