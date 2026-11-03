import {
  add,
  clamp,
  DEG,
  inverse,
  matVec,
  norm,
  qmul,
  rotate,
  solve,
  sub,
  unrotate,
  type Vec3,
} from './math';
import { EARTH_RATE, nedQuaternion, toECEF } from './geodesy';
import { qEuler } from './math';
import { derivatives } from './dynamics';
import { windAt } from './aerodynamics';
import { isa, trueAirspeed } from './atmosphere';
import {
  neutralControls,
  type AircraftDefinition,
  type Controls,
  type EnvironmentSnapshot,
  type SimulationState,
} from './types';
export interface InitialCondition {
  lat: number;
  lon: number;
  altitudeMsl: number;
  heading: number;
  airspeed: number;
  fuel?: number;
  flightPath?: number;
}
export interface TrimResult {
  state: SimulationState;
  controls: Controls;
  residual: number;
  iterations: number;
}
export function createState(
  a: AircraftDefinition,
  env: EnvironmentSnapshot,
  p: InitialCondition,
  alpha = 0,
): SimulationState {
  const attitude = qmul(nedQuaternion(p.lat, p.lon), qEuler(0, alpha + (p.flightPath ?? 0), p.heading));
  const position = toECEF(p.lat, p.lon, p.altitudeMsl + env.terrain.geoid(p.lat, p.lon)),
    tas = trueAirspeed(p.airspeed, isa(p.altitudeMsl, env.weather.temperatureDelta, env.weather.qnh));
  return {
    time: 0,
    position,
    velocity: add(
      rotate(attitude, [tas * Math.cos(alpha), 0, tas * Math.sin(alpha)]),
      windAt(env, 0, position),
    ),
    attitude,
    omega: unrotate(attitude, EARTH_RATE),
    fuel: p.fuel ?? a.fuelCapacity,
    rpm: 2400,
    surfaces: [0, 0, 0, 0],
    wheels: [0, 0, 0],
    friction: [0, 0, 0],
    contactMode: false,
    rng: env.turbulenceSeed,
    crashed: false,
  };
}
export function trimAircraft(
  a: AircraftDefinition,
  env: EnvironmentSnapshot,
  p: InitialCondition,
): TrimResult {
  const calm = { ...env, weather: { ...env.weather, turbulence: 0, gust: env.weather.windSpeed } };
  const initial = createState(a, calm, p);
  const make = (x: number[]) => {
    const controls = neutralControls();
    controls.elevator = x[1];
    controls.throttle = x[2];
    controls.aileron = x[3];
    controls.rudder = x[4];
    const state = createState(a, calm, p, x[0]);
    state.rpm = x[6];
    state.surfaces = [x[1] * a.limits.elevator, x[3] * a.limits.aileron, x[4] * a.limits.rudder, 0];
    const tas = norm(sub(initial.velocity, windAt(calm, 0, initial.position)));
    state.velocity = add(
      rotate(state.attitude, [
        tas * Math.cos(x[0]) * Math.cos(x[5]),
        tas * Math.sin(x[5]),
        tas * Math.sin(x[0]) * Math.cos(x[5]),
      ]),
      windAt(calm, 0, state.position),
    );
    return { state, controls };
  };
  const residual = (x: number[]) => {
    const { state, controls } = make(x),
      d = derivatives(state, controls, calm, a);
    const acc = unrotate(state.attitude, Array.from(d.slice(3, 6)) as Vec3);
    return [...acc, ...Array.from(d.slice(10, 13)), d[14] / 200];
  };
  const bounds = (x: number[]) =>
    x.map((v, i) =>
      clamp(
        v,
        [-8 * DEG, -0.98, 0.001, -0.8, -0.8, -0.2, 700][i],
        [20 * DEG, 0.98, 1, 0.8, 0.8, 0.2, 3300][i],
      ),
    );
  let x = [3 * DEG, -0.05, 0.65, 0.02, 0.01, 0, 2500],
    r = residual(x),
    error = Math.hypot(...r),
    iteration = 0;
  for (; iteration < 60 && error > 1e-5; iteration++) {
    const eps = [1e-5, 1e-5, 1e-5, 1e-5, 1e-5, 1e-5, 0.1];
    const columns = x.map((_, j) => {
      const xx = [...x];
      xx[j] += eps[j];
      return residual(xx).map((v, i) => (v - r[i]) / eps[j]);
    });
    const jac = r.map((_, i) => columns.map((col) => col[i]));
    const jt = columns,
      normal = jt.map((row) => jt.map((col) => row.reduce((s, v, k) => s + v * col[k], 0))),
      rhs = jt.map((row) => -row.reduce((s, v, k) => s + v * r[k], 0));
    for (let j = 0; j < 7; j++) normal[j][j] += 1e-9;
    let delta: number[];
    try {
      delta = solve(normal, rhs);
    } catch {
      break;
    }
    let improved = false;
    for (let f = 1; f >= 1 / 128; f /= 2) {
      const trial = bounds(x.map((v, i) => v + delta[i] * f)),
        rr = residual(trial),
        ee = Math.hypot(...rr);
      if (ee < error) {
        x = trial;
        r = rr;
        error = ee;
        improved = true;
        break;
      }
    }
    if (!improved) break;
    // The Jacobian is explicitly formed above to keep its row/column convention inspectable.
    if (!jac.every((row) => row.every(Number.isFinite))) throw new Error('Non-finite trim Jacobian');
  }
  if (error > 1e-3)
    throw new Error(
      `Trim failed at ${(p.airspeed / 0.514444).toFixed(1)} KCAS: residual ${error.toExponential(3)}; x=${JSON.stringify(x)}, r=${JSON.stringify(r)}`,
    );
  return { ...make(x), residual: error, iterations: iteration };
}
/** Torque-free rotational derivative exposed for independent conservation verification. */
export const rotationalAcceleration = (
  inertia: AircraftDefinition['emptyInertia'],
  omega: Vec3,
  moment: Vec3,
): Vec3 => {
  const h = matVec(inertia, omega);
  return matVec(inverse(inertia), [
    moment[0] - (omega[1] * h[2] - omega[2] * h[1]),
    moment[1] - (omega[2] * h[0] - omega[0] * h[2]),
    moment[2] - (omega[0] * h[1] - omega[1] * h[0]),
  ]);
};
