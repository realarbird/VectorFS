import { dot, euler, norm, qconj, qmul, sub, unrotate, wrap360, DEG } from './math';
import { EARTH_RATE, fromECEF, nedBasis, nedQuaternion, normalGravity } from './geodesy';
import { altitudeFromPressure, calibratedAirspeed } from './atmosphere';
import { evaluateForces } from './aerodynamics';
import type {
  AircraftDefinition,
  Controls,
  EnvironmentSnapshot,
  SensorFrame,
  SimulationState,
} from './types';
export function readSensors(
  s: SimulationState,
  c: Controls,
  env: EnvironmentSnapshot,
  a: AircraftDefinition,
): SensorFrame {
  const location = fromECEF(s.position),
    terrain = env.terrain.sample(location.lat, location.lon),
    [n, e, d] = nedBasis(location.lat, location.lon),
    attitude = qmul(qconj(nedQuaternion(location.lat, location.lon)), s.attitude),
    angles = euler(attitude),
    f = evaluateForces(s, c, env, a);
  const vn = dot(s.velocity, n),
    ve = dot(s.velocity, e),
    msl = location.altitude - env.terrain.geoid(location.lat, location.lon),
    specific = unrotate(s.attitude, sub(s.velocity, f.wind));
  const rates = sub(s.omega, unrotate(s.attitude, EARTH_RATE));
  const sample: SensorFrame = {
    time: s.time,
    utc: env.utc + s.time * 1000,
    location,
    msl,
    agl: f.agl,
    ias: calibratedAirspeed(f.tas, f.atmosphere),
    tas: f.tas,
    mach: f.tas / f.atmosphere.soundSpeed,
    groundSpeed: Math.hypot(vn, ve),
    altitudeIndicated: altitudeFromPressure(f.atmosphere.pressure, env.weather.qnh),
    pressureAltitude: altitudeFromPressure(f.atmosphere.pressure),
    verticalSpeed: -dot(s.velocity, d),
    roll: angles[0],
    pitch: angles[1],
    heading: wrap360(angles[2] / DEG),
    track: wrap360(Math.atan2(ve, vn) / DEG),
    rollRate: rates[0],
    pitchRate: rates[1],
    yawRate: rates[2],
    alpha: f.alpha,
    beta: f.beta,
    slip: Math.atan2(f.force[1], Math.max(1, -f.force[2])),
    loadFactor: -f.force[2] / f.mass / normalGravity(location.lat, location.altitude),
    rpm: s.rpm,
    fuel: s.fuel,
    fuelFlow: f.fuelFlow,
    throttle: c.throttle,
    flaps: s.surfaces[3] / a.limits.flaps,
    trim: c.trim,
    stall: f.stall,
    weightOnWheels: f.gearLoads.some((v) => v > 50),
    gearLoads: f.gearLoads,
    valid: env.terrain.ready(location.lat, location.lon) && norm(specific) < 400,
    crashed: s.crashed,
    terrainQuality: terrain.quality,
  };
  if (
    !Object.values(sample)
      .filter((v) => typeof v === 'number')
      .every(Number.isFinite)
  )
    sample.valid = false;
  return sample;
}
