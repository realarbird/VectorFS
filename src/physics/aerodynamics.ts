import {
  add,
  clamp,
  cross,
  DEG,
  dot,
  lerp,
  norm,
  rotate,
  scale,
  smoothstep,
  sub,
  unrotate,
  unit,
  type Mat3,
  type Vec3,
} from './math';
import { EARTH_RATE, fromECEF, nedBasis } from './geodesy';
import { isa } from './atmosphere';
import type {
  AircraftDefinition,
  Controls,
  EnvironmentSnapshot,
  ForceResult,
  SimulationState,
} from './types';

export function massProperties(
  a: AircraftDefinition,
  fuel: number,
): { mass: number; cg: Vec3; inertia: Mat3 } {
  const dry = a.emptyMass + a.payloadMass,
    mass = dry + Math.max(0, fuel),
    cg = scale(a.fuelPosition, Math.max(0, fuel) / mass);
  const inertia = [...a.emptyInertia] as Mat3;
  // Parallel-axis build-up about the current CG. Payload lies at the dry CG.
  for (const [m, r] of [
    [dry, scale(cg, -1)],
    [Math.max(0, fuel) / 2, sub(add(a.fuelPosition, [0, -2.2, 0]), cg)],
    [Math.max(0, fuel) / 2, sub(add(a.fuelPosition, [0, 2.2, 0]), cg)],
  ] as [number, Vec3][]) {
    const rr = dot(r, r);
    for (let i = 0; i < 3; i++)
      for (let j = 0; j < 3; j++) inertia[i * 3 + j] += m * ((i === j ? rr : 0) - r[i] * r[j]);
  }
  return { mass, cg, inertia };
}
/** Continuous post-stall transition to a separated-flow flat-plate polar. */
export function liftPolar(
  alpha: number,
  zeroLift: number,
  slope: number,
  clMax: number,
  critical = 15.5 * DEG,
): { cl: number; separation: number } {
  const separation = smoothstep(critical, critical + 12 * DEG, Math.abs(alpha));
  const attached = clamp(zeroLift + slope * alpha, -clMax, clMax);
  return { cl: lerp(attached, 1.05 * Math.sin(2 * alpha), separation), separation };
}
/** Seeded continuous field: evaluating RK stages never advances an RNG. */
export function windAt(env: EnvironmentSnapshot, time: number, position: Vec3): Vec3 {
  const g = fromECEF(position),
    [n, e, d] = nedBasis(g.lat, g.lon),
    w = env.weather,
    dir = w.windDirection * DEG;
  const phase = (env.turbulenceSeed >>> 0) * 0.0000137;
  const spatial = (position[0] + position[1] * 0.71 + position[2] * 0.19) * 0.0002;
  const gust = Math.max(0, w.gust - w.windSpeed) * (0.5 + 0.5 * Math.sin(time * 0.43 + phase));
  const intensity = w.turbulence * 3;
  return add(
    add(
      scale(n, -Math.cos(dir) * (w.windSpeed + gust) + intensity * Math.sin(0.71 * time + spatial + phase)),
      scale(
        e,
        -Math.sin(dir) * (w.windSpeed + gust) + intensity * Math.sin(1.13 * time - spatial + phase * 1.3),
      ),
    ),
    scale(d, intensity * 0.6 * Math.sin(1.7 * time + phase * 1.9)),
  );
}
export function evaluateForces(
  s: SimulationState,
  c: Controls,
  env: EnvironmentSnapshot,
  a: AircraftDefinition,
): ForceResult {
  const geo = fromECEF(s.position),
    terrain = env.terrain.sample(geo.lat, geo.lon),
    msl = geo.altitude - env.terrain.geoid(geo.lat, geo.lon),
    atmosphere = isa(msl, env.weather.temperatureDelta, env.weather.qnh);
  const { mass, cg, inertia } = massProperties(a, s.fuel),
    wind = windAt(env, s.time, s.position),
    v = unrotate(s.attitude, sub(s.velocity, wind)),
    tas = norm(v);
  const omega = sub(s.omega, unrotate(s.attitude, EARTH_RATE));
  const alpha = Math.atan2(v[2], v[0]),
    beta = Math.atan2(v[1], Math.hypot(v[0], v[2])),
    dynamicPressure = 0.5 * atmosphere.density * tas * tas,
    agl = geo.altitude - terrain.heightEllipsoid;
  const turns = Math.max(0, s.rpm) / 60,
    advance = tas / (Math.max(turns, 3) * a.propDiameter);
  const j = Math.min(advance, 1.25),
    past = Math.max(0, advance - 1.25);
  const cpAt = (x: number) =>
    0.06 - 0.022183073826246576 * x + 0.058567973629838316 * x * x - 0.07998938158019016 * x * x * x;
  const cpSlope =
    -0.022183073826246576 + 2 * 0.058567973629838316 * 1.25 - 3 * 0.07998938158019016 * 1.25 ** 2;
  const cp = clamp(cpAt(j) + cpSlope * past, -0.05, 0.075);
  const cq = cp / (2 * Math.PI);
  const ct =
    clamp(
      0.065 + 0.005 * smoothstep(0, 0.4, j) + 0.073 * j - 0.143 * j * j + (0.073 - 2 * 0.143 * 1.25) * past,
      -0.09,
      0.09,
    ) -
    0.04 * smoothstep(0.85, 1.1, advance);
  const thrust = ct * atmosphere.density * turns * turns * a.propDiameter ** 4;
  const propTorque = cq * atmosphere.density * turns * turns * a.propDiameter ** 5;
  const rpmRatio = s.rpm / 2700,
    torqueShape = clamp((1 - 0.32 * (rpmRatio - 0.8) ** 2) / 0.9872, 0.1, 1.02);
  // Restrictive induction lies between choked (p/sqrt(T)) and volumetric (p/T) filling.
  // The authored pumping-loss correction grows with the intake pressure deficit.
  const charge =
    (atmosphere.pressure / 101325) * (288.15 / atmosphere.temperature) ** a.engineLoss.inductionExponent;
  const pressureDeficit = Math.max(0, 1 - atmosphere.pressure / 101325);
  const filling = Math.max(
    0,
    1 - a.engineLoss.rpmEfficiencyLoss * pressureDeficit ** 3 * Math.max(0, 1 - rpmRatio) ** 2,
  );
  const altitudePower = Math.max(0, charge - a.engineLoss.pumpingFraction * pressureDeficit) * filling;
  const torque =
    s.fuel > 0 ? ((c.throttle * a.power) / ((2700 * Math.PI) / 30)) * torqueShape * altitudePower : 0;
  const rpmDerivative = (((torque - propTorque - 2 * Math.tanh(s.rpm / 80)) / a.propInertia) * 30) / Math.PI;
  const fuelFlow =
    s.fuel > 0 && s.rpm > 300 ? Math.max(0, (torque * s.rpm * Math.PI) / 30) * 6.45e-8 + 0.00122 : 0;
  let force: Vec3 = [thrust, 0, 0],
    moment: Vec3 = [-torque, 0, 0],
    stall = 0;
  // Airframe experiences shaft reaction torque and the rotating propeller's gyroscopic couple.
  moment = sub(moment, cross(omega, [(a.propInertia * s.rpm * Math.PI) / 30, 0, 0]));
  const flap = s.surfaces[3],
    flapFraction = flap / a.limits.flaps;
  for (const surf of a.surfaces) {
    const r = sub(surf.position, cg);
    let local = add(v, cross(omega, r));
    if (surf.kind === 'tail' || surf.kind === 'fin') {
      const wash = Math.sqrt(
        v[0] * v[0] + (Math.max(0, thrust) * 2) / (atmosphere.density * Math.PI * (a.propDiameter / 2) ** 2),
      );
      local = [lerp(local[0], wash, 0.42), local[1], local[2]];
    }
    const speed = norm(local),
      q = 0.5 * atmosphere.density * speed * speed;
    if (surf.kind === 'fin') {
      const b = Math.atan2(local[1], Math.hypot(local[0], local[2])) + s.surfaces[2] * 0.65;
      const polar = liftPolar(b, 0, surf.liftSlope, surf.clMax, 22 * DEG),
        fy = -q * surf.area * polar.cl;
      const drag =
        q *
        surf.area *
        (surf.cd0 + polar.cl ** 2 / (Math.PI * (surf.span ** 2 / surf.area) * surf.efficiency));
      const f: Vec3 = [-drag, fy, 0];
      force = add(force, f);
      moment = add(moment, cross(r, f));
      continue;
    }
    let localAlpha = Math.atan2(local[2], local[0]) + surf.incidence;
    if (surf.kind === 'wing') localAlpha += -surf.side * s.surfaces[1] * 0.32 + flap * 0.12;
    else localAlpha -= 0.38 * alpha + s.surfaces[0] * 0.65 + c.trim * a.limits.trim;
    const polar = liftPolar(
      localAlpha,
      surf.zeroLift + (surf.kind === 'wing' ? 0.4 * flapFraction : 0),
      surf.liftSlope,
      surf.clMax + (surf.kind === 'wing' ? 0.25 * flapFraction : 0),
    );
    if (surf.kind === 'wing')
      stall = Math.max(stall, smoothstep((12 - 2.5 * flapFraction) * DEG, 20 * DEG, Math.abs(localAlpha)));
    const aspect = surf.span ** 2 / (surf.kind === 'wing' ? a.wingArea : surf.area),
      height = Math.max(0.1, agl - surf.position[2]);
    const ground =
      surf.kind === 'wing' ? ((16 * height) / a.wingSpan) ** 2 / (1 + ((16 * height) / a.wingSpan) ** 2) : 1;
    const cl = polar.cl * (1 + (1 - ground) * 0.18);
    const cd =
      surf.cd0 +
      (ground * cl * cl) / (Math.PI * aspect * surf.efficiency) +
      1.4 * polar.separation * Math.sin(localAlpha) ** 2 +
      (surf.kind === 'wing' ? 0.03 * flapFraction * flapFraction : 0);
    const lift = q * surf.area * cl,
      drag = q * surf.area * cd,
      flow = Math.atan2(local[2], local[0]);
    const f: Vec3 = [
      lift * Math.sin(flow) - drag * Math.cos(flow),
      0,
      -lift * Math.cos(flow) - drag * Math.sin(flow),
    ];
    force = add(force, f);
    moment = add(moment, cross(r, f));
    if (surf.kind === 'wing')
      moment[1] += q * surf.area * surf.chord * (-0.028 - 0.065 * flapFraction - 0.13 * polar.separation);
  }
  // Fuselage crossflow and fixed-gear form drag are separate from lifting-surface drag.
  force = add(force, scale(unit(v), -dynamicPressure * 0.19));
  const bodySide = -dynamicPressure * 0.9 * Math.sin(beta),
    bodyNormal = -dynamicPressure * 0.5 * Math.sin(alpha);
  force = add(force, [0, bodySide, bodyNormal]);
  // Deterministic low-amplitude separated-flow load fluctuation; no imposed attitude animation.
  moment[1] +=
    stall *
    stall *
    dynamicPressure *
    a.wingArea *
    a.chord *
    0.0015 *
    Math.sin(39 * s.time + (s.rng >>> 0) * 0.0001);
  const gearLoads: Vec3 = [0, 0, 0],
    wheelDerivatives: Vec3 = [0, 0, 0],
    frictionDerivatives: Vec3 = [0, 0, 0],
    frictionRates: Vec3 = [20, 20, 20],
    frictionTargets: Vec3 = [0, 0, 0];
  // Airframe scrape contacts prevent a missing tail/belly collider from allowing a ground somersault.
  // Their spring work and tangential friction are dissipative; structural damage is outside this model.
  if (agl < 8)
    for (const pointBody of [
      [-4.35, 0, 0.14],
      [0, 0, 0.55],
      [2.4, 0, 0.3],
      [0, -5.2, -0.65],
      [0, 5.2, -0.65],
    ] as Vec3[]) {
      const r = sub(pointBody, cg),
        point = add(s.position, rotate(s.attitude, r)),
        g = fromECEF(point),
        surface = env.terrain.sample(g.lat, g.lon),
        depth = surface.heightEllipsoid - g.altitude;
      if (depth <= 0) continue;
      const normal = unit(surface.normal),
        velocity = add(s.velocity, rotate(s.attitude, cross(omega, r))),
        vn = dot(velocity, normal),
        load = Math.max(0, 500000 * depth - 12000 * vn),
        tangent = sub(velocity, scale(normal, vn));
      const friction = scale(unit(tangent), -0.25 * load * Math.tanh(norm(tangent) / 0.25)),
        f = unrotate(s.attitude, add(scale(normal, load), friction));
      force = add(force, f);
      moment = add(moment, cross(r, f));
    }
  for (let i = 0; i < 3; i++) {
    const gear = a.gear[i],
      r = sub(gear.position, cg),
      point = add(s.position, rotate(s.attitude, r)),
      pgeo = fromECEF(point),
      sample = env.terrain.sample(pgeo.lat, pgeo.lon);
    const depth = gear.radius - (pgeo.altitude - sample.heightEllipsoid),
      normal = unit(sample.normal),
      pv = add(s.velocity, rotate(s.attitude, cross(omega, r))),
      vn = dot(pv, normal);
    if (depth <= 0) {
      wheelDerivatives[i] = -s.wheels[i] * 0.2;
      continue;
    }
    const compression = Math.min(depth, gear.maxTravel),
      load = Math.max(
        0,
        gear.stiffness * compression +
          gear.stiffness * 12 * Math.max(0, depth - gear.maxTravel) ** 2 -
          gear.damping * vn,
      );
    gearLoads[i] = load;
    const steer = gear.steering ? s.surfaces[2] * 0.75 : 0,
      forward = rotate(s.attitude, [Math.cos(steer), Math.sin(steer), 0]);
    const tangent = unit(sub(forward, scale(normal, dot(forward, normal)))),
      right = unit(cross(tangent, normal));
    const vl = dot(pv, tangent),
      vs = dot(pv, right),
      slip = vl - s.wheels[i] * gear.radius;
    const brake = gear.steering ? 0 : i === 1 ? c.brakeLeft : c.brakeRight;
    const mu = sample.friction,
      limit = Math.max(1, mu * load),
      sigma = 180000;
    const zdot = slip - (Math.abs(slip) * sigma * s.friction[i]) / limit;
    const fxRaw = -sigma * s.friction[i] - 100 * zdot - 20 * slip - load * 0.018 * Math.tanh(vl / 0.2);
    const fyRaw = -load * mu * Math.tanh(vs / 0.25),
      mag = Math.hypot(fxRaw, fyRaw),
      fac = Math.min(1, limit / Math.max(1, mag));
    const fx = fxRaw * fac,
      fy = fyRaw * fac;
    // Bristles are advanced analytically by the contact split, not by the non-stiff RK4 stages.
    frictionRates[i] = (Math.abs(slip) * sigma) / limit;
    frictionTargets[i] = Math.abs(slip) > 1e-12 ? (Math.sign(slip) * limit) / sigma : s.friction[i];
    const drive = -fx * gear.radius - 0.02 * s.wheels[i];
    // Bounded impulse brake: at rest it can support a nonzero static torque, without sign chatter.
    const capacity = brake * gear.brakeTorque * (1 + 0.4 * Math.exp(-((s.wheels[i] / 0.5) ** 2)));
    const brakeReaction = clamp(drive + (gear.wheelInertia * s.wheels[i]) / (1 / 480), -capacity, capacity);
    wheelDerivatives[i] = (drive - brakeReaction) / gear.wheelInertia;
    const fE = add(scale(normal, load), add(scale(tangent, fx), scale(right, fy))),
      f = unrotate(s.attitude, fE);
    force = add(force, f);
    moment = add(moment, cross(r, f));
  }
  return {
    force,
    moment,
    mass,
    cg,
    inertia,
    tas,
    alpha,
    beta,
    dynamicPressure,
    stall,
    thrust,
    fuelFlow,
    rpmDerivative,
    gearLoads,
    wheelDerivatives,
    frictionDerivatives,
    frictionRates,
    frictionTargets,
    agl,
    atmosphere,
    wind,
  };
}
