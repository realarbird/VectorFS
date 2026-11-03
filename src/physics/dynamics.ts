import {
  add,
  clamp,
  cross,
  inverse,
  matVec,
  qmul,
  qnormalize,
  rotate,
  scale,
  sub,
  unrotate,
  type Quat,
  type Vec3,
} from './math';
import { EARTH_RATE, fromECEF, nedBasis, normalGravity } from './geodesy';
import { evaluateForces } from './aerodynamics';
import { rk4 } from './integrator';
import type { AircraftDefinition, Controls, EnvironmentSnapshot, SimulationState } from './types';
export const PHYSICS_DT = 1 / 120;
export function pack(s: SimulationState): Float64Array {
  return new Float64Array([
    ...s.position,
    ...s.velocity,
    ...s.attitude,
    ...s.omega,
    s.fuel,
    s.rpm,
    ...s.surfaces,
    ...s.wheels,
    ...s.friction,
  ]);
}
export function unpack(x: Float64Array, base: SimulationState, time: number): SimulationState {
  return {
    ...base,
    time,
    position: Array.from(x.slice(0, 3)) as Vec3,
    velocity: Array.from(x.slice(3, 6)) as Vec3,
    attitude: Array.from(x.slice(6, 10)) as Quat,
    omega: Array.from(x.slice(10, 13)) as Vec3,
    fuel: x[13],
    rpm: x[14],
    surfaces: Array.from(x.slice(15, 19)) as SimulationState['surfaces'],
    wheels: Array.from(x.slice(19, 22)) as Vec3,
    friction: Array.from(x.slice(22, 25)) as Vec3,
  };
}
export function derivatives(
  s: SimulationState,
  c: Controls,
  env: EnvironmentSnapshot,
  a: AircraftDefinition,
): Float64Array {
  const f = evaluateForces({ ...s, attitude: qnormalize(s.attitude) }, c, env, a),
    g = fromECEF(s.position),
    down = nedBasis(g.lat, g.lon)[2];
  const acceleration = add(
    add(
      scale(rotate(qnormalize(s.attitude), f.force), 1 / f.mass),
      scale(down, normalGravity(g.lat, g.altitude)),
    ),
    scale(cross(EARTH_RATE, s.velocity), -2),
  );
  const wEarth = sub(s.omega, unrotate(qnormalize(s.attitude), EARTH_RATE)),
    qd = qmul(s.attitude, [0, ...wEarth]);
  const angular = matVec(inverse(f.inertia), sub(f.moment, cross(s.omega, matVec(f.inertia, s.omega))));
  const targets = [
    c.elevator * a.limits.elevator,
    c.aileron * a.limits.aileron,
    c.rudder * a.limits.rudder,
    c.flaps * a.limits.flaps,
  ];
  const rates = s.surfaces.map((v, i) =>
    clamp((targets[i] - v) / (i === 3 ? 1.5 : 0.09), -(i === 3 ? 0.07 : 1.8), i === 3 ? 0.07 : 1.8),
  );
  return new Float64Array([
    ...s.velocity,
    ...acceleration,
    ...qd.map((v) => v * 0.5),
    ...angular,
    -f.fuelFlow,
    f.rpmDerivative,
    ...rates,
    ...f.wheelDerivatives,
    ...f.frictionDerivatives,
  ]);
}
export function advance(
  s: SimulationState,
  c: Controls,
  env: EnvironmentSnapshot,
  a: AircraftDefinition,
  dt = PHYSICS_DT,
): SimulationState {
  if (!Number.isFinite(dt) || dt <= 0 || dt > PHYSICS_DT + 1e-10)
    throw new Error('Physics timestep must be in (0, 1/120] seconds');
  if (s.crashed) return s;
  const geo = fromECEF(s.position),
    ground = env.terrain.sample(geo.lat, geo.lon).heightEllipsoid,
    agl = geo.altitude - ground;
  const contactMode = s.contactMode ? agl < 3 : agl < 2;
  const n = contactMode ? 4 : 1,
    h = dt / n;
  let state = { ...s, contactMode };
  for (let k = 0; k < n; k++) {
    const relax = (half: number) => {
      const f = evaluateForces(state, c, env, a);
      state.friction = state.friction.map(
        (z, i) => f.frictionTargets[i] + (z - f.frictionTargets[i]) * Math.exp(-f.frictionRates[i] * half),
      ) as Vec3;
    };
    if (contactMode) relax(h / 2);
    const result = rk4(pack(state), state.time, h, (t, x) => derivatives(unpack(x, state, t), c, env, a));
    state = unpack(result, state, state.time + h);
    state.attitude = qnormalize(state.attitude);
    state.fuel = Math.max(0, state.fuel);
    state.rpm = Math.max(0, state.rpm);
    if (contactMode) relax(h / 2);
    if (!Array.from(result).every(Number.isFinite))
      throw new Error('Flight dynamics produced a non-finite state');
    const here = fromECEF(state.position),
      surface = env.terrain.sample(here.lat, here.lon);
    if (here.altitude - surface.heightEllipsoid < 0.4) {
      state.crashed = true;
      break;
    }
  }
  return state;
}
