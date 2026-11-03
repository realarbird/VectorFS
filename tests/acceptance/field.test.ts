import { beforeAll, describe, expect, it } from 'vitest';
import { Flight } from './support/harness';
import { POH, TOLERANCE } from './support/reference-c172s';
import { shortFieldLandingRollFt, shortFieldTakeoff } from './support/scenarios';

const STATIC_SETTLE_S = 5;

describe('take-off, POH page iii and figure 5-4', () => {
  let result: ReturnType<typeof shortFieldTakeoff>;
  beforeAll(() => {
    result = shortFieldTakeoff();
  });

  it(`ground roll ${POH.takeoff.groundRollFt} ft`, () => {
    expect(Math.abs(result.groundRollFt / POH.takeoff.groundRollFt - 1)).toBeLessThan(
      TOLERANCE.takeoffRollFraction,
    );
  });

  it(`total over a 50 ft obstacle ${POH.takeoff.over50FtFt} ft`, () => {
    expect(Math.abs(result.over50FtFt / POH.takeoff.over50FtFt - 1)).toBeLessThan(
      TOLERANCE.takeoffOver50FtFraction,
    );
  });
});

describe('landing, POH page iii', () => {
  it(`maximum-braking ground roll ${POH.landing.groundRollFt} ft`, () => {
    const rollFt = shortFieldLandingRollFt();
    expect(Math.abs(rollFt / POH.landing.groundRollFt - 1)).toBeLessThan(TOLERANCE.landingRollFraction);
  });
});

describe('static run-up, POH section 2', () => {
  it(`full throttle holds ${POH.staticRpm.min} to ${POH.staticRpm.max} RPM on the brakes`, () => {
    const flight = Flight.onGround({ headingDeg: 90 });
    flight.controls.brakeLeft = 1;
    flight.controls.brakeRight = 1;
    flight.fly(STATIC_SETTLE_S);
    flight.controls.throttle = 1;
    flight.fly(10);
    expect(flight.state.rpm).toBeGreaterThanOrEqual(POH.staticRpm.min);
    expect(flight.state.rpm).toBeLessThanOrEqual(POH.staticRpm.max);
  });
});

describe('ground handling', () => {
  it('turns toward the rudder pedal at taxi speed', () => {
    const flight = Flight.onGround({ headingDeg: 90 });
    flight.fly(STATIC_SETTLE_S);
    flight.controls.throttle = 0.35;
    flight.flyUntil((f) => f.sensors.groundSpeed > 4, 40);
    flight.controls.throttle = 0.15;
    flight.controls.rudder = 1;
    const start = flight.sensors.heading;
    flight.fly(4);
    const turned = ((flight.sensors.heading - start + 540) % 360) - 180;
    expect(turned).toBeGreaterThan(15);
  });

  it('differential braking yaws toward the braked wheel', () => {
    const flight = Flight.onGround({ headingDeg: 90 });
    flight.fly(STATIC_SETTLE_S);
    flight.controls.throttle = 0.35;
    flight.flyUntil((f) => f.sensors.groundSpeed > 4, 40);
    flight.controls.brakeLeft = 0.8;
    const start = flight.sensors.heading;
    flight.fly(2);
    const turned = ((flight.sensors.heading - start + 540) % 360) - 180;
    expect(turned).toBeLessThan(-2);
  });
});
