/**
 * The only file in tests/acceptance that binds to the physics API.
 * If the API changes, adapt it here and leave the scenarios untouched.
 */
import { evaluateForces, massProperties } from '../../../src/physics/aerodynamics';
import { TRAINER } from '../../../src/physics/aircraft';
import { trueAirspeed, isa } from '../../../src/physics/atmosphere';
import { advance } from '../../../src/physics/dynamics';
import { fromECEF, nedBasis, normalGravity } from '../../../src/physics/geodesy';
import { DEG, add, cross, norm, rotate, scale, sub, unrotate, type Vec3 } from '../../../src/physics/math';
import { readSensors } from '../../../src/physics/sensors';
import { AnalyticTerrain } from '../../../src/physics/terrain';
import { createState, trimAircraft } from '../../../src/physics/trim';
import {
  neutralControls,
  standardWeather,
  type AircraftDefinition,
  type Controls,
  type EnvironmentSnapshot,
  type SensorFrame,
  type SimulationState,
  type TerrainSampler,
  type Weather,
} from '../../../src/physics/types';
import { KNOT, POH, POUND } from './reference-c172s';

export { DEG, massProperties, isa, normalGravity };
export type { Controls, SensorFrame, Vec3 };

export const LAT = 40 * DEG;
export const LON = -75 * DEG;
/** Binds the continuous `stall` sensor to a horn: it sounds as soon as the sensor leaves zero. */
export const STALL_HORN_THRESHOLD = 0.02;
/** Puts the ground far below free-flight scenarios so no ground effect applies. */
const FAR_BELOW_M = -5000;

export interface FlightOptions {
  /** 120 is the sim rate. 240 halves every timestep, including contact substeps. */
  stepHz?: 120 | 240;
  terrain?: TerrainSampler;
  weather?: Partial<Weather>;
  aircraft?: AircraftDefinition;
}

export interface FreeFlightRequest extends FlightOptions {
  kcas: number;
  altitudeM: number;
  headingDeg?: number;
  flightPathDeg?: number;
  lat?: number;
}

export interface GroundRequest extends FlightOptions {
  elevationM?: number;
  headingDeg?: number;
  /** Clear air between the lowest wheel and the ground at the start. */
  dropM?: number;
  extraPitchDeg?: number;
}

/** The handbook's reference configuration: 2550 lb with full usable fuel. */
export function pohAircraft(): AircraftDefinition {
  const gross = POH.grossWeightLb * POUND;
  return { ...TRAINER, payloadMass: gross - TRAINER.emptyMass - TRAINER.fuelCapacity };
}

function environment(terrain: TerrainSampler, weather: Partial<Weather> = {}): EnvironmentSnapshot {
  return { terrain, weather: { ...standardWeather(), ...weather }, utc: 0, turbulenceSeed: 1 };
}

export class Flight {
  time = 0;
  readonly start: Vec3;

  constructor(
    public state: SimulationState,
    public readonly controls: Controls,
    public readonly env: EnvironmentSnapshot,
    public readonly aircraft: AircraftDefinition,
    public readonly stepHz: 120 | 240,
  ) {
    this.start = [...state.position];
  }

  /** Steady flight from the model's own trim solver. Throws if no trim exists. */
  static trimmed(request: FreeFlightRequest): Flight {
    const aircraft = request.aircraft ?? pohAircraft();
    const lat = request.lat ?? LAT;
    const terrain = request.terrain ?? new AnalyticTerrain(lat, LON, FAR_BELOW_M);
    const env = environment(terrain, request.weather);
    const flightPath = (request.flightPathDeg ?? 0) * DEG;
    const result = trimAircraft(aircraft, env, {
      lat,
      lon: LON,
      altitudeMsl: request.altitudeM,
      heading: (request.headingDeg ?? 0) * DEG,
      airspeed: request.kcas * KNOT,
      flightPath,
    });
    return new Flight(result.state, result.controls, env, aircraft, request.stepHz ?? 120);
  }

  /** Parked at the attitude that puts all wheels on the ground, brakes off, throttle closed. */
  static onGround(request: GroundRequest = {}): Flight {
    const aircraft = request.aircraft ?? pohAircraft();
    const elevation = request.elevationM ?? 0;
    const terrain = request.terrain ?? new AnalyticTerrain(LAT, LON, elevation);
    const env = environment(terrain, request.weather);
    const { cg } = massProperties(aircraft, aircraft.fuelCapacity);
    const [nose, left] = [aircraft.gear[0]!, aircraft.gear[1]!];
    const noseBottom = nose.position[2] - cg[2] + nose.radius;
    const mainBottom = left.position[2] - cg[2] + left.radius;
    const pitch = Math.atan2(mainBottom - noseBottom, nose.position[0] - left.position[0]);
    const height = mainBottom * Math.cos(pitch) + (left.position[0] - cg[0]) * Math.sin(pitch);
    const state = createState(
      aircraft,
      env,
      {
        lat: LAT,
        lon: LON,
        altitudeMsl: elevation + height + (request.dropM ?? 0),
        heading: (request.headingDeg ?? 0) * DEG,
        airspeed: 0,
      },
      pitch + (request.extraPitchDeg ?? 0) * DEG,
    );
    state.rpm = 700;
    return new Flight(state, neutralControls(), env, aircraft, request.stepHz ?? 120);
  }

  /** Advances one control tick (1/120 s), calling the pilot first. */
  tick(pilot?: (flight: Flight) => void): void {
    pilot?.(this);
    const substeps = this.stepHz === 240 ? 2 : 1;
    for (let i = 0; i < substeps; i++) {
      this.state = advance(this.state, this.controls, this.env, this.aircraft, 1 / this.stepHz);
    }
    this.time += 1 / 120;
  }

  fly(seconds: number, pilot?: (flight: Flight) => void): void {
    const ticks = Math.round(seconds * 120);
    for (let i = 0; i < ticks; i++) this.tick(pilot);
  }

  /** Flies until the condition holds, or throws at the time limit. */
  flyUntil(
    condition: (flight: Flight) => boolean,
    limitSeconds: number,
    pilot?: (flight: Flight) => void,
  ): void {
    const ticks = Math.round(limitSeconds * 120);
    for (let i = 0; i < ticks; i++) {
      if (condition(this)) return;
      this.tick(pilot);
    }
    throw new Error(`Condition not reached within ${limitSeconds} s`);
  }

  get sensors(): SensorFrame {
    return readSensors(this.state, this.controls, this.env, this.aircraft);
  }

  get mass(): number {
    return massProperties(this.aircraft, this.state.fuel).mass;
  }

  /** Straight-line distance from the starting position, metres. */
  get distanceM(): number {
    return norm(sub(this.state.position, this.start));
  }

  /** Earth-relative speed, m/s. */
  get speedMps(): number {
    return norm(this.state.velocity);
  }

  /** Body-axis roll rate relative to the Earth, rad/s. */
  get rollRate(): number {
    return this.earthRelativeRates[0];
  }

  /** Body-axis pitch rate relative to the Earth, rad/s. */
  get pitchRate(): number {
    return this.earthRelativeRates[1];
  }

  /** Body-axis yaw rate relative to the Earth, rad/s. */
  get yawRate(): number {
    return this.earthRelativeRates[2];
  }

  private get earthRelativeRates(): Vec3 {
    return sub(this.state.omega, unrotate(this.state.attitude, [0, 0, 7.292115e-5]));
  }

  /** Mechanical energy per the Earth-fixed frame: kinetic plus potential, joules. */
  get energyJ(): number {
    const { lat, altitude } = fromECEF(this.state.position);
    return this.mass * (0.5 * this.speedMps ** 2 + normalGravity(lat, altitude) * altitude);
  }

  /** How far each wheel bottom sits below the ground, metres. Negative means clear. */
  get gearDepthsM(): number[] {
    const { cg } = massProperties(this.aircraft, this.state.fuel);
    return this.aircraft.gear.map((gear) => {
      const point = add(this.state.position, rotate(this.state.attitude, sub(gear.position, cg)));
      const location = fromECEF(point);
      return (
        gear.radius -
        (location.altitude - this.env.terrain.sample(location.lat, location.lon).heightEllipsoid)
      );
    });
  }

  /** Local air at the aircraft. */
  get airData(): { density: number } {
    return evaluateForces(this.state, this.controls, this.env, this.aircraft).atmosphere;
  }

  /** Force the model produces right now in the body frame, newtons. */
  get bodyForce(): Vec3 {
    return evaluateForces(this.state, this.controls, this.env, this.aircraft).force;
  }

  /** The same aircraft state with flat ground the given distance below the CG. */
  withGroundBelow(heightM: number): Flight {
    const { lat, lon, altitude } = fromECEF(this.state.position);
    const terrain = new AnalyticTerrain(lat, lon, altitude - heightM);
    return new Flight(this.state, this.controls, { ...this.env, terrain }, this.aircraft, this.stepHz);
  }

  /** Adds a downward velocity, m/s, for touchdown scenarios. */
  addSink(metersPerSecond: number): void {
    const { lat, lon } = fromECEF(this.state.position);
    this.state = {
      ...this.state,
      velocity: add(this.state.velocity, scale(nedBasis(lat, lon)[2], metersPerSecond)),
    };
  }
}

/**
 * The 1 g stall speed from maximum trimmed lift. At each angle of attack the elevator
 * balances the pitching moment; angles the elevator cannot trim are left out.
 */
export function trimmedStallKcas(flapFraction: number, aircraft = pohAircraft()): number {
  const env = environment(new AnalyticTerrain(LAT, LON, FAR_BELOW_M));
  const evaluate = (alpha: number, elevator: number) => {
    const state = createState(
      aircraft,
      env,
      { lat: LAT, lon: LON, altitudeMsl: 1500, heading: 0, airspeed: 60 * KNOT },
      alpha,
    );
    state.rpm = 1000;
    state.surfaces = [elevator * aircraft.limits.elevator, 0, 0, flapFraction * aircraft.limits.flaps];
    return evaluateForces(state, neutralControls(), env, aircraft);
  };

  let maxLiftCoefficient = 0;
  let mass = 0;
  for (let alphaDeg = 0; alphaDeg <= 24; alphaDeg += 0.25) {
    const alpha = alphaDeg * DEG;
    let low = -1;
    let high = 1;
    if (evaluate(alpha, low).moment[1] > 0 || evaluate(alpha, high).moment[1] < 0) continue;
    for (let i = 0; i < 40; i++) {
      const middle = (low + high) / 2;
      if (evaluate(alpha, middle).moment[1] > 0) high = middle;
      else low = middle;
    }
    const forces = evaluate(alpha, (low + high) / 2);
    const lift = -forces.force[2] * Math.cos(alpha) + forces.force[0] * Math.sin(alpha);
    maxLiftCoefficient = Math.max(maxLiftCoefficient, lift / (forces.dynamicPressure * aircraft.wingArea));
    mass = forces.mass;
  }
  return Math.sqrt((2 * mass * 9.80665) / (1.225 * aircraft.wingArea * maxLiftCoefficient)) / KNOT;
}

export const sloped = (slope: number) => new AnalyticTerrain(LAT, LON, 0, slope, 0);
export const kcasToKtas = (kcas: number, altitudeM: number, temperatureDelta = 0) =>
  trueAirspeed(kcas * KNOT, isa(altitudeM, temperatureDelta)) / KNOT;

/** The handbook lists pressure altitude; off-standard days put that level at another height. */
export function mslForPressureAltitude(pressureAltitudeM: number, temperatureDelta: number): number {
  const target = isa(pressureAltitudeM).pressure;
  let low = -1000;
  let high = 20000;
  for (let i = 0; i < 50; i++) {
    const middle = (low + high) / 2;
    if (isa(middle, temperatureDelta).pressure > target) low = middle;
    else high = middle;
  }
  return (low + high) / 2;
}
export { cross };
