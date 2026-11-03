import { describe, expect, it } from 'vitest';
import { DEG, Flight, massProperties, pohAircraft } from './support/harness';
import { FUEL_KG_PER_US_GAL, GPH, KNOT, POH } from './support/reference-c172s';

describe('geometry and limits against the handbook', () => {
  it('matches published wing area, power, propeller and fuel', () => {
    const aircraft = pohAircraft();
    expect(aircraft.wingArea).toBeCloseTo(POH.geometry.wingAreaSqFt * 0.3048 ** 2, 1);
    expect(aircraft.power / 745.7).toBeCloseTo(POH.geometry.powerBhp, 0);
    expect(aircraft.propDiameter).toBeCloseTo(POH.geometry.propDiameterIn * 0.0254, 1);
    expect(aircraft.fuelCapacity).toBeCloseTo(POH.geometry.usableFuelGal * FUEL_KG_PER_US_GAL, 0);
  });

  it('wheelbase matches the 65 inch figure', () => {
    const { gear } = pohAircraft();
    expect(
      Math.abs((gear[0]!.position[0] - gear[1]!.position[0]) / 0.0254 - POH.geometry.wheelBaseIn),
    ).toBeLessThan(3);
  });

  it('the propeller clears the ground by the published margin at rest', () => {
    const flight = Flight.onGround();
    flight.fly(6);
    const tipBelowCg = flight.aircraft.propDiameter / 2;
    const clearanceIn = (flight.sensors.agl - tipBelowCg) / 0.0254;
    expect(Math.abs(clearanceIn - POH.geometry.propClearanceIn)).toBeLessThan(4);
  });
});

describe('fuel burn', () => {
  it('reduces mass at the modelled flow rate', () => {
    const flight = Flight.trimmed({ kcas: 100, altitudeM: 2400 });
    const before = flight.mass;
    const flow = flight.sensors.fuelFlow;
    let burned = 0;
    flight.fly(600, (f) => {
      burned += f.sensors.fuelFlow / 120;
    });
    expect(Math.abs((before - flight.mass) / burned - 1)).toBeLessThan(0.01);
    expect(flow).toBeGreaterThan(5 * GPH);
  });

  it('moves roll inertia as the wing tanks empty', () => {
    const aircraft = pohAircraft();
    const full = massProperties(aircraft, aircraft.fuelCapacity);
    const low = massProperties(aircraft, 0.1 * aircraft.fuelCapacity);
    const burned = full.mass - low.mass;
    // C172 tanks sit in the wings, at least 1.5 m outboard. Model-behaviour bound.
    expect(full.inertia[0]! - low.inertia[0]!).toBeGreaterThan(burned * 1.5 ** 2);
    expect(low.inertia[8]!).toBeLessThan(full.inertia[8]!);
  });

  it('starves the engine when the tanks run dry', () => {
    const flight = Flight.trimmed({ kcas: 100, altitudeM: 1500 });
    flight.state = { ...flight.state, fuel: 0 };
    const rpm = flight.state.rpm;
    flight.fly(10);
    expect(flight.state.rpm).toBeLessThan(rpm);
    expect(flight.sensors.fuelFlow).toBe(0);
  });
});

describe('ground effect, brief section 4', () => {
  const free = Flight.trimmed({ kcas: 70, altitudeM: 300 });
  const span = free.aircraft.wingSpan;
  const freeForce = free.bodyForce;
  const forceAt = (heightOverSpan: number) => free.withGroundBelow(heightOverSpan * span).bodyForce;

  it('adds at least 0.5 percent lift at 0.25 span', () => {
    expect(Math.abs(forceAt(0.25)[2]) / Math.abs(freeForce[2])).toBeGreaterThan(1.005);
  });

  it('reduces drag at 0.25 span', () => {
    expect(forceAt(0.25)[0]).toBeGreaterThan(freeForce[0]);
  });

  it('has faded out beyond one wingspan', () => {
    expect(Math.abs(forceAt(1.2)[2] / freeForce[2] - 1)).toBeLessThan(0.001);
  });
});

describe('wind', () => {
  it('a 20 kt wind from the west shifts ground speed, not airspeed', () => {
    const windy = Flight.trimmed({
      kcas: 100,
      altitudeM: 1000,
      headingDeg: 90,
      weather: { windDirection: 270, windSpeed: 20 * KNOT, gust: 20 * KNOT },
    });
    const calm = Flight.trimmed({ kcas: 100, altitudeM: 1000, headingDeg: 90 });
    expect(windy.sensors.ias).toBeCloseTo(calm.sensors.ias, 1);
    expect(windy.sensors.groundSpeed - calm.sensors.groundSpeed).toBeCloseTo(20 * KNOT, 0);
  });

  it('turbulence changes the air data and stays repeatable from the seed', () => {
    const run = (turbulence: number) => {
      const flight = Flight.trimmed({ kcas: 100, altitudeM: 1000, weather: { turbulence } });
      flight.fly(10);
      return flight.sensors;
    };
    const first = run(0.6);
    const second = run(0.6);
    const calm = run(0);
    expect(first.ias).toBe(second.ias);
    expect(Math.abs(first.ias - calm.ias)).toBeGreaterThan(0.1);
    expect(Math.abs(first.alpha)).toBeLessThan(25 * DEG);
  });
});
