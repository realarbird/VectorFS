import { beforeAll, describe, expect, it } from 'vitest';
import { DEG, Flight, sloped } from './support/harness';
import { KNOT, POH } from './support/reference-c172s';

const maxDepth = (flight: Flight) => Math.max(...flight.gearDepthsM);

function landingDrop(stepHz: 120 | 240) {
  const flight = Flight.onGround({ headingDeg: 90, dropM: 0.05, extraPitchDeg: 3, stepHz });
  flight.controls.flaps = 1;
  const speed = 1.15 * POH.stallKcas.flaps30.bank0 * KNOT;
  const { attitude } = flight.state;
  const forward: [number, number, number] = [
    1 - 2 * (attitude[2] ** 2 + attitude[3] ** 2),
    2 * (attitude[1] * attitude[2] + attitude[0] * attitude[3]),
    2 * (attitude[1] * attitude[3] - attitude[0] * attitude[2]),
  ];
  flight.state = {
    ...flight.state,
    velocity: forward.map((v) => v * speed) as typeof forward,
    surfaces: [0, 0, 0, flight.aircraft.limits.flaps],
  };
  flight.addSink(3);

  let peakDepth = -Infinity;
  flight.fly(8, (f) => {
    peakDepth = Math.max(peakDepth, ...f.gearDepthsM.slice(1));
  });
  return { flight, peakDepth };
}

function parked(slope: number, stepHz: 120 | 240 = 120) {
  const flight = Flight.onGround({ terrain: sloped(slope), extraPitchDeg: Math.atan(slope) / DEG, stepHz });
  flight.controls.brakeLeft = 1;
  flight.controls.brakeRight = 1;
  flight.fly(5);
  const start = flight.state.position;
  let peakSpeed = 0;
  flight.fly(60, (f) => {
    peakSpeed = Math.max(peakSpeed, f.speedMps);
  });
  const creep = Math.hypot(...flight.state.position.map((v, i) => v - start[i]!));
  return { creep, peakSpeed };
}

describe('landing drop', () => {
  let result: ReturnType<typeof landingDrop>;
  beforeAll(() => {
    result = landingDrop(120);
  });

  it('survives a 3 m/s sink at touchdown with struts inside their travel', () => {
    expect(result.flight.state.crashed).toBe(false);
    expect(result.peakDepth).toBeLessThanOrEqual(result.flight.aircraft.gear[1]!.maxTravel);
  });

  it('comes to rest on the wheels without a divergent bounce', () => {
    const before = result.flight.sensors.agl;
    let highest = -Infinity;
    let lowest = Infinity;
    result.flight.fly(3, (f) => {
      const { agl } = f.sensors;
      highest = Math.max(highest, agl);
      lowest = Math.min(lowest, agl);
    });
    expect(result.flight.state.crashed).toBe(false);
    expect(Math.abs(before - result.flight.sensors.agl)).toBeLessThan(0.05);
    expect(highest - lowest).toBeLessThan(0.05);
  });
});

describe('contact energy', () => {
  it('a 0.5 m drop from rest rebounds lower than it fell', () => {
    const flight = Flight.onGround({ dropM: 0.5 });
    const start = flight.sensors.agl;
    let firstContact = false;
    let reboundPeak = -Infinity;
    let lowest = Infinity;
    flight.fly(5, (f) => {
      const { agl, weightOnWheels } = f.sensors;
      firstContact ||= weightOnWheels;
      lowest = Math.min(lowest, agl);
      if (firstContact && agl > lowest) reboundPeak = Math.max(reboundPeak, agl);
    });
    expect(reboundPeak).toBeLessThan(start - 0.1);
    expect(flight.state.crashed).toBe(false);
  });

  it('the wheels stay inside the ground plane by no more than strut travel at rest', () => {
    const flight = Flight.onGround();
    flight.fly(6);
    expect(maxDepth(flight)).toBeLessThan(flight.aircraft.gear[1]!.maxTravel);
    expect(maxDepth(flight)).toBeGreaterThan(0);
  });
});

describe('parking', () => {
  it('holds on a level ramp with brakes set, with no creep or jitter', () => {
    const { creep, peakSpeed } = parked(0);
    expect(creep).toBeLessThan(0.01);
    expect(peakSpeed).toBeLessThan(0.01);
  });

  it('holds on a 3 degree slope for 60 s, creeping under 1 cm', () => {
    const { creep, peakSpeed } = parked(Math.tan(3 * DEG));
    expect(creep).toBeLessThan(0.01);
    expect(peakSpeed).toBeLessThan(0.01);
  });
});

describe('contact convergence between 480 and 960 Hz', () => {
  it('landing drop peak depth and rollout agree', () => {
    const coarse = landingDrop(120);
    const fine = landingDrop(240);
    expect(Math.abs(coarse.peakDepth - fine.peakDepth)).toBeLessThan(0.003);
    const gap = Math.hypot(...coarse.flight.state.position.map((v, i) => v - fine.flight.state.position[i]!));
    expect(gap).toBeLessThan(0.25);
  });

  it('braking stop distance agrees within 1 percent', () => {
    function stop(stepHz: 120 | 240) {
      const flight = Flight.onGround({ headingDeg: 90, stepHz });
      flight.fly(4);
      flight.controls.throttle = 1;
      flight.flyUntil((f) => f.sensors.groundSpeed > 20, 40);
      flight.controls.throttle = 0;
      const start = flight.state.position;
      flight.controls.brakeLeft = 1;
      flight.controls.brakeRight = 1;
      flight.flyUntil((f) => f.speedMps < 0.3, 30);
      return Math.hypot(...flight.state.position.map((v, i) => v - start[i]!));
    }
    const coarse = stop(120);
    const fine = stop(240);
    expect(Math.abs(coarse / fine - 1)).toBeLessThan(0.01);
  });

  it('slope hold agrees', () => {
    const coarse = parked(Math.tan(3 * DEG), 120);
    const fine = parked(Math.tan(3 * DEG), 240);
    expect(Math.abs(coarse.creep - fine.creep)).toBeLessThan(0.005);
  });
});
