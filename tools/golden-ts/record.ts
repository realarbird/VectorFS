/** Frozen TypeScript oracle. Imports the web-final model without editing it. */
import { readFileSync, readdirSync } from 'node:fs';
import { resolve } from 'node:path';
import { execFileSync } from 'node:child_process';
import { TRAINER } from '../../src/physics/aircraft';
import { derivatives, advance, pack, PHYSICS_DT } from '../../src/physics/dynamics';
import { evaluateForces, massProperties } from '../../src/physics/aerodynamics';
import { createState, trimAircraft } from '../../src/physics/trim';
import { AnalyticTerrain } from '../../src/physics/terrain';
import { DEG, KNOT, rotate, qmul, qEuler, unrotate, add } from '../../src/physics/math';
import { EARTH_RATE, toECEF, nedQuaternion, fromECEF } from '../../src/physics/geodesy';
import {
  standardWeather,
  neutralControls,
  type EnvironmentSnapshot,
  type SimulationState,
} from '../../src/physics/types';
import { SimulationEngine } from '../../src/simulation/engine';
import { PID } from '../../src/simulation/autopilot';
import { checkedControls, checkedWeather, checkedAutopilot } from '../../src/simulation/validation';
import { rk4 } from '../../src/physics/integrator';
import {
  Flight,
  pohAircraft,
  kcasToKtas,
  mslForPressureAltitude,
} from '../../tests/acceptance/support/harness';
import { SpeedPilot, WingLeveler, AltitudePilot } from '../../tests/acceptance/support/pilot';
import {
  fullThrottleClimb,
  shortFieldTakeoff,
  shortFieldLandingRollFt,
} from '../../tests/acceptance/support/scenarios';
import { POH, FOOT } from '../../tests/acceptance/support/reference-c172s';
import { bits, encode, runtime, sha256, writeJson, writeRows } from './encoding';
import {
  region,
  acquire,
  frozenTerrain,
  writeTerrainManifest,
  fixtureRoot,
  type FrozenRegion,
} from './terrain';

const root = resolve(import.meta.dirname, '../..');
const output = resolve(root, 'crates/vfs-sim/tests/golden');
const toleranceSha256 = sha256(readFileSync(resolve(output, 'tolerances.json')));
const baselineCommit = execFileSync('git', ['rev-parse', 'web-final'], {
  cwd: root,
  encoding: 'utf8',
}).trim();
const sourceFiles = ['src/physics', 'src/simulation', 'src/world', 'tests/acceptance/support'].flatMap(
  (dir) =>
    readdirSync(resolve(root, dir))
      .filter((f) => f.endsWith('.ts'))
      .map((f) => dir + '/' + f),
);
const sourceHashes = Object.fromEntries(
  sourceFiles.map((file) => [file, sha256(readFileSync(resolve(root, file)))]),
);
const generatorHashes = Object.fromEntries(
  ['record.ts', 'encoding.ts', 'png.ts', 'terrain.ts'].map((file) => [
    file,
    sha256(readFileSync(resolve(import.meta.dirname, file))),
  ]),
);
const metadata = {
  schemaVersion: 1,
  runtime,
  baselineCommit,
  sourceHashes,
  generatorHashes,
  toleranceSha256,
  f64: 'ieee754-binary64-big-endian-hex',
};
type CaseInfo = {
  id: string;
  file: string;
  bytes: number;
  sha256: string;
  decodedSha256: string;
  rows: number;
  ticks?: number;
  status?: string;
};
const cases: CaseInfo[] = [];
const environment = (terrain = new AnalyticTerrain(40 * DEG, -75 * DEG, 0)): EnvironmentSnapshot => ({
  terrain,
  weather: standardWeather(),
  utc: Date.UTC(2026, 10, 1, 15),
  turbulenceSeed: 172,
});
let terrainManifestHash = '';
const envData = (env: EnvironmentSnapshot) =>
  encode({
    weather: env.weather,
    utc: env.utc,
    turbulenceSeed: env.turbulenceSeed,
    terrain:
      env.terrain instanceof AnalyticTerrain
        ? {
            kind: 'analytic',
            latitude: env.terrain.latitude,
            longitude: env.terrain.longitude,
            elevation: env.terrain.elevation,
            slopeNorth: env.terrain.slopeNorth,
            slopeEast: env.terrain.slopeEast,
          }
        : {
            kind: 'world',
            airport: world?.region.airport.icao,
            runwayOrder: world?.region.airport.runways.map((r) => r.id),
            fixtureManifestSha256: terrainManifestHash,
          },
  });
const stateData = (s: SimulationState) => encode(s);
const writeCase = (id: string, rows: unknown[], info: Record<string, unknown> = {}) => {
  const file = 'cases/' + id + '.jsonl.gz';
  const data = writeRows(resolve(output, file), [{ kind: 'header', id, ...metadata, ...info }, ...rows]);
  cases.push({ id, file, ...data, ...(typeof info.ticks === 'number' ? { ticks: info.ticks } : {}) });
};
let world: { region: FrozenRegion; terrain: Awaited<ReturnType<typeof frozenTerrain>> } | undefined;
function initialFlight(ground: boolean, options: Record<string, any> = {}): Flight {
  const a = options.aircraft ?? pohAircraft();
  if (!world) return ground ? originalGround(options) : originalTrimmed(options as any);
  const r = world.region.runway,
    lat = r.lat + (Math.cos(r.heading) * 100) / 6378137;
  const lon = r.lon + (Math.sin(r.heading) * 100) / (6378137 * Math.cos(r.lat));
  const env: EnvironmentSnapshot = {
    terrain: world.terrain,
    weather: { ...standardWeather(), ...options.weather },
    utc: 0,
    turbulenceSeed: 1,
  };
  const elevation = env.terrain.sample(lat, lon).heightMsl;
  if (!ground) {
    const t = trimAircraft(a, env, {
      lat,
      lon,
      altitudeMsl: Math.max(elevation + 100, options.altitudeM ?? 1000),
      heading: (options.headingDeg ?? 0) * DEG,
      airspeed: options.kcas * KNOT,
      flightPath: (options.flightPathDeg ?? 0) * DEG,
    });
    return new Flight(t.state, t.controls, env, a, options.stepHz ?? 120);
  }
  const { cg } = massProperties(a, a.fuelCapacity),
    nose = a.gear[0]!,
    left = a.gear[1]!;
  const noseBottom = nose.position[2] - cg[2] + nose.radius,
    mainBottom = left.position[2] - cg[2] + left.radius;
  const pitch = Math.atan2(mainBottom - noseBottom, nose.position[0] - left.position[0]);
  const height = mainBottom * Math.cos(pitch) + (left.position[0] - cg[0]) * Math.sin(pitch);
  const state = createState(
    a,
    env,
    {
      lat,
      lon,
      altitudeMsl: elevation + height + (options.dropM ?? 0),
      heading: (options.headingDeg ?? 90) * DEG,
      airspeed: 0,
    },
    pitch + (options.extraPitchDeg ?? 0) * DEG,
  );
  state.rpm = 700;
  return new Flight(state, neutralControls(), env, a, options.stepHz ?? 120);
}
const originalGround = Flight.onGround.bind(Flight),
  originalTrimmed = Flight.trimmed.bind(Flight),
  originalTick = Flight.prototype.tick;
Flight.onGround = (options = {}) => initialFlight(true, options);
Flight.trimmed = (options) => initialFlight(false, options);
let active:
  | { rows: unknown[]; tick: number; flight?: Flight; previousFlags?: string; lastControls?: string }
  | undefined;
Flight.prototype.tick = function (pilot) {
  const recorder = active;
  if (!recorder) return originalTick.call(this, pilot);
  if (recorder.flight && recorder.flight !== this)
    throw new Error('One trajectory file may contain only one aircraft');
  if (!recorder.flight) {
    recorder.flight = this;
    recorder.rows.push({
      kind: 'initial',
      tick: 0,
      state: stateData(this.state),
      controls: encode(this.controls),
      environment: envData(this.env),
      aircraft: encode(this.aircraft),
      stepHz: this.stepHz,
    });
  }
  originalTick.call(this, (flight) => {
    pilot?.(flight);
    const signature = JSON.stringify([flight.controls, flight.env.weather]);
    if (signature !== recorder.lastControls) {
      recorder.rows.push({
        kind: 'input',
        tick: recorder.tick,
        controls: encode(flight.controls),
        environment: envData(flight.env),
      });
      recorder.lastControls = signature;
    }
  });
  recorder.tick++;
  if (recorder.tick > 180 * 120) throw new Error('Trace exceeds frozen 180-second duration ceiling');
  const sensors = this.sensors,
    flags = JSON.stringify([
      this.state.contactMode,
      this.state.crashed,
      sensors.weightOnWheels,
      sensors.valid,
    ]);
  if (recorder.tick <= 120 || recorder.tick % 10 === 0 || flags !== recorder.previousFlags) {
    recorder.rows.push({
      kind: 'step',
      tick: recorder.tick,
      state: stateData(this.state),
      packed: encode(pack(this.state)),
      controls: encode(this.controls),
      ...(recorder.tick <= 120 || recorder.tick % 120 === 0 || flags !== recorder.previousFlags
        ? {
            sensors: encode(sensors),
            force: encode(evaluateForces(this.state, this.controls, this.env, this.aircraft)),
          }
        : {}),
    });
  }
  recorder.previousFlags = flags;
};
function capture(id: string, run: () => unknown, source: string, profile = 'smooth') {
  active = { rows: [], tick: 0 };
  try {
    const result = run(),
      recorder = active;
    if (recorder.flight && (recorder.tick === 0 || recorder.tick % 10 !== 0))
      recorder.rows.push({
        kind: 'final',
        tick: recorder.tick,
        state: stateData(recorder.flight.state),
        sensors: encode(recorder.flight.sensors),
      });
    recorder.rows.push({ kind: 'metrics', value: encode(result) });
    writeCase(id, recorder.rows, {
      source,
      profile,
      ticks: recorder.tick,
      terrain: world?.region.airport.icao ?? 'analytic',
      worldAltitudeRule: world
        ? 'max(surface MSL + 100, requested source MSL); ground on actual patched surface'
        : undefined,
    });
    console.log(id + ': ' + recorder.tick + ' ticks');
  } finally {
    active = undefined;
  }
}
function derivativeCorpus(prefix: string) {
  const rows: unknown[] = [];
  const names = [
    'ground-roll',
    'rotation',
    'climb',
    'cruise',
    'stall',
    'post-stall',
    'flaps',
    'crosswind',
    'nose-contact',
    'three-gear-contact',
  ];
  for (let group = 0; group < names.length; group++)
    for (let i = 0; i < 24; i++) {
      const ground = group === 0 || group === 1 || group >= 8;
      const flight = initialFlight(true, { aircraft: TRAINER, headingDeg: 90 });
      const env = flight.env,
        s = structuredClone(flight.state),
        a = flight.aircraft;
      const base = fromECEF(s.position),
        alpha = (group === 4 ? 14 : group === 5 ? 26 : group === 2 ? 8 : 3) * DEG;
      if (!ground) {
        s.position = toECEF(
          base.lat,
          base.lon,
          env.terrain.sample(base.lat, base.lon).heightMsl +
            env.terrain.geoid(base.lat, base.lon) +
            [300, 1200, 2400][i % 3]!,
        );
        s.attitude = qmul(
          nedQuaternion(base.lat, base.lon),
          qEuler(((i % 5) - 2) * 3 * DEG, alpha, 90 * DEG),
        );
      }
      s.time = i * 0.37;
      s.fuel = [0, 72, 144][i % 3]!;
      s.rpm = 700 + (i % 8) * 270;
      s.rng = [0, 1, 172, 0xffffffff][i % 4]!;
      const speed = ground
        ? group === 1
          ? 26 + i * 0.12
          : 5 + i * 0.4
        : group >= 4 && group <= 5
          ? 24 + i * 0.3
          : 35 + i * 0.8;
      s.velocity = rotate(s.attitude, [
        speed,
        ((i % 5) - 2) * 0.4,
        ground ? ((i % 3) - 1) * 0.15 : speed * Math.tan(alpha),
      ]);
      s.omega = add(unrotate(s.attitude, EARTH_RATE), [
        ((i % 3) - 1) * 0.03,
        ((i % 5) - 2) * 0.02,
        ((i % 7) - 3) * 0.01,
      ]);
      s.wheels = [speed / 0.23, speed / 0.3, speed / 0.3];
      s.friction = [0, ((i % 3) - 1) * 1e-4, ((i % 5) - 2) * 1e-4];
      if (group === 9) {
        s.position = toECEF(base.lat, base.lon, base.altitude - 0.08);
        s.contactMode = true;
      }
      if (group === 8) s.attitude = qmul(s.attitude, qEuler(0, -4 * DEG, 0));
      const controls = {
        ...neutralControls(),
        elevator: ((i % 5) - 2) * 0.15,
        aileron: ((i % 7) - 3) * 0.1,
        rudder: ((i % 3) - 1) * 0.2,
        throttle: 0.1 + (i % 8) * 0.12,
        trim: ((i % 3) - 1) * 0.1,
        flaps: group === 6 ? [0, 1 / 3, 1][i % 3]! : 0,
        brakeLeft: ground ? (i % 3) / 2 : 0,
        brakeRight: ground ? (i % 4) / 3 : 0,
      };
      s.surfaces = [
        controls.elevator * a.limits.elevator,
        controls.aileron * a.limits.aileron,
        controls.rudder * a.limits.rudder,
        controls.flaps * a.limits.flaps,
      ];
      if (group === 7)
        env.weather = {
          ...env.weather,
          windDirection: 180,
          windSpeed: 20 * KNOT,
          gust: 28 * KNOT,
          turbulence: 0.4,
        };
      const d = derivatives(s, controls, env, a),
        force = evaluateForces(s, controls, env, a);
      if (![...d, ...force.force, ...force.moment].every(Number.isFinite))
        throw new Error('Non-finite derivative in ' + prefix + names[group] + i);
      rows.push({
        kind: 'derivative',
        id: names[group] + '-' + i,
        state: stateData(s),
        controls: encode(controls),
        environment: envData(env),
        aircraft: encode(a),
        derivative: encode(d),
        force: encode(force),
        next: stateData(advance(s, controls, env, a)),
      });
    }
  writeCase(prefix + 'derivatives', rows, {
    vectors: rows.length,
    terrain: world?.region.airport.icao ?? 'analytic',
    source: 'src/physics/{dynamics,aerodynamics}.ts',
    profile: 'derivative',
  });
}
function glide() {
  const f = Flight.trimmed({ kcas: 68, altitudeM: 2000 }),
    pilot = new SpeedPilot(68 * KNOT, f.sensors.pitch - 0.1, f.controls.elevator),
    wings = new WingLeveler(f.controls.aileron, f.controls.rudder);
  f.controls.throttle = 0;
  const hold = (x: Flight) => {
    x.controls.elevator = pilot.elevator(x);
    wings.apply(x);
  };
  f.fly(30, hold);
  const before = f.sensors.msl,
    d = f.distanceM;
  f.fly(60, hold);
  return { ratio: (f.distanceM - d) / (before - f.sensors.msl), rpm: f.state.rpm };
}
function stall(flap: number) {
  const f = Flight.trimmed({ kcas: 75, altitudeM: 1500 }),
    pilot = new AltitudePilot(f.sensors.msl, f.sensors.pitch, f.controls.elevator),
    wings = new WingLeveler(f.controls.aileron, f.controls.rudder);
  f.controls.throttle = 0;
  f.controls.flaps = flap;
  f.flyUntil(
    (x) => x.sensors.verticalSpeed < -1.5 && x.sensors.alpha > 10 * DEG,
    120,
    (x) => {
      x.controls.elevator = pilot.elevator(x);
      wings.apply(x);
    },
  );
  f.fly(6, (x) => {
    x.controls.elevator = 1;
    wings.apply(x);
  });
  return { alpha: f.sensors.alpha, pitch: f.sensors.pitch };
}
function flightCases(prefix: string) {
  capture(
    prefix + 'takeoff',
    () => shortFieldTakeoff(),
    'tests/acceptance/support/scenarios.ts#shortFieldTakeoff',
    'contact',
  );
  capture(
    prefix + 'landing',
    () => shortFieldLandingRollFt(),
    'tests/acceptance/support/scenarios.ts#shortFieldLandingRollFt',
    'contact',
  );
  for (const [pa, kcas] of [
    [0, 74],
    [8000, 72],
  ])
    capture(
      prefix + 'climb-' + pa,
      () => fullThrottleClimb(kcas!, mslForPressureAltitude(pa! * FOOT, 0) - 100, 20),
      'scripts/scenarios.ts#climb',
    );
  for (const point of POH.cruise8000Ft)
    capture(
      prefix + 'cruise-' + point.rpm,
      () => {
        const h = mslForPressureAltitude(8000 * FOOT, 0),
          f = Flight.trimmed({ kcas: (point.ktas * 100) / kcasToKtas(100, h), altitudeM: h });
        f.fly(120);
        return { rpm: f.state.rpm, fuelFlow: f.sensors.fuelFlow };
      },
      'scripts/scenarios.ts#cruise',
    );
  capture(prefix + 'glide', glide, 'scripts/scenarios.ts#glide');
  capture(prefix + 'stall-clean', () => stall(0), 'tests/acceptance/stall.test.ts#stallEntry', 'contact');
  capture(prefix + 'stall-flaps', () => stall(1), 'tests/acceptance/stall.test.ts#stallEntry', 'contact');
}
function engineCases(prefix: string, terrain?: EnvironmentSnapshot['terrain']) {
  const env = terrain
    ? { terrain, weather: standardWeather(), utc: Date.UTC(2026, 10, 1, 15), turbulenceSeed: 172 }
    : environment();
  const r = world?.region.runway;
  const initial = {
    lat: r?.lat ?? 40 * DEG,
    lon: r?.lon ?? -75 * DEG,
    altitudeMsl: (r?.elevation ?? 0) + 1000,
    heading: 0,
    airspeed: 100 * KNOT,
  };
  const engine = new SimulationEngine(env, initial);
  engine.ap = {
    enabled: true,
    headingHold: true,
    verticalMode: 'altitude',
    throttleHold: true,
    heading: 20,
    altitude: initial.altitudeMsl,
    verticalSpeed: 0,
    airspeed: 100 * KNOT,
  };
  engine.paused = false;
  const rows: unknown[] = [
    {
      kind: 'initial',
      state: stateData(engine.state),
      controls: encode(engine.controls),
      environment: envData(env),
      aircraft: encode(TRAINER),
      autopilot: encode(engine.ap),
    },
  ];
  let flags = '';
  for (let tick = 0; tick < 12000; tick++) {
    const requested = encode(engine.controls),
      command = encode(engine.ap),
      s = engine.step();
    const nextFlags = JSON.stringify([
      s.paused,
      s.autopilot.enabled,
      s.state.contactMode,
      s.state.crashed,
      s.sensors.weightOnWheels,
      s.sensors.valid,
    ]);
    rows.push({ kind: 'input', tick, controls: requested, autopilot: command });
    if (tick < 120 || (tick + 1) % 10 === 0 || nextFlags !== flags)
      rows.push({ kind: 'step', tick: tick + 1, snapshot: encode(s) });
    flags = nextFlags;
  }
  writeCase(prefix + 'autopilot', rows, {
    ticks: 12000,
    source: 'tests/systems.test.ts#autopilot control',
    terrain: world?.region.airport.icao ?? 'analytic',
    profile: 'smooth',
  });
  if (world) return;
  const replayEngine = new SimulationEngine(environment(), initial);
  replayEngine.paused = false;
  for (let tick = 0; tick < 600; tick++) {
    if (tick === 180) replayEngine.controls.elevator += 0.03;
    if (tick === 300) replayEngine.environment.weather.windSpeed = 2;
    replayEngine.step();
  }
  const recording = replayEngine.recording(),
    expected = structuredClone(replayEngine.state),
    replayed = new SimulationEngine(environment(), initial);
  replayed.replay(recording);
  if (JSON.stringify(replayed.state) !== JSON.stringify(expected))
    throw new Error('Source recording failed its own replay');
  writeCase(
    'lifecycle-replay',
    [
      {
        kind: 'replay',
        recording: encode(recording),
        expected: stateData(expected),
        paused: replayed.paused,
      },
    ],
    { source: 'tests/systems.test.ts#simulation lifecycle' },
  );
}
function mathCases() {
  const hypotInputs = [
    [],
    [-0],
    [3, 4],
    [1e308, 1e308],
    [1e-300, 1e-300],
    [1, 1e-8, 1e-8],
    [1, 2, 3, 4],
    [NaN, Infinity],
    [NaN, 1],
  ];
  const rows: unknown[] = hypotInputs.map((input) => ({
    kind: 'math',
    operation: 'hypot',
    input: encode(input),
    output: bits(Math.hypot(...input)),
  }));
  for (const base of [0, 0.01, 0.1, 0.5, 0.8, 1, 1.2, 2, 10, 100, 1000])
    for (const exponent of [-1, -0.5, 0, 0.5, 0.94, 1.5, 2, 3, 4, 5, 5.255879812716677])
      rows.push({
        kind: 'math',
        operation: 'pow',
        input: encode([base, exponent]),
        output: bits(base ** exponent),
      });
  const stages: unknown[] = [];
  const out = rk4(new Float64Array([1]), 0, 0.1, (time, x) => {
    stages.push({ time: bits(time), state: encode(x), derivative: encode(x) });
    return x;
  });
  rows.push({ kind: 'rk4', input: encode([1]), time: bits(0), dt: bits(0.1), stages, output: encode(out) });
  for (const name of ['sin', 'cos', 'exp', 'log', 'sqrt', 'tanh', 'asin'] as const)
    for (const x of [0, 0.01, 0.1, 0.5, 0.9, 1])
      rows.push({ kind: 'math', operation: name, input: encode([x]), output: bits(Math[name](x)) });
  const pid = new PID(5, 2, 0, 1);
  for (let i = 0; i < 1200; i++) pid.update(10, PHYSICS_DT);
  rows.push({ kind: 'pid', integral: bits(pid.integral), reversal: bits(pid.update(-0.05, PHYSICS_DT)) });
  for (const [operation, base] of [
    ['controls', neutralControls()],
    ['weather', standardWeather()],
    [
      'autopilot',
      {
        enabled: false,
        headingHold: false,
        verticalMode: 'off',
        throttleHold: false,
        heading: 0,
        altitude: 1000,
        verticalSpeed: 0,
        airspeed: 50,
      },
    ],
  ] as const) {
    const fn =
      operation === 'controls'
        ? checkedControls
        : operation === 'weather'
          ? checkedWeather
          : checkedAutopilot;
    for (const key of Object.keys(base).filter((k) => typeof (base as any)[k] === 'number'))
      for (const value of [NaN, Infinity, -Infinity, -100000, 0, 100000]) {
        const input = { ...base, [key]: value };
        let result: unknown;
        try {
          result = { accepted: true, value: encode((fn as any)(input)) };
        } catch {
          result = { accepted: false };
        }
        rows.push({ kind: 'validation', operation, field: key, input: encode(input), result });
      }
  }
  writeJson(resolve(root, 'crates/vfs-core/tests/math-vectors.json'), {
    runtime,
    baselineCommit,
    vectors: rows.filter((row: any) => row.kind === 'math'),
  });
  writeCase('math-and-validation', rows, {
    source: 'src/physics/{math,integrator}.ts; src/simulation/{autopilot,validation}.ts',
  });
}
async function terrainCases(r: FrozenRegion) {
  const rows: unknown[] = [];
  for (const mode of ['resident', 'parent', 'missing'] as const) {
    const t = await frozenTerrain(r, mode),
      runway = r.runway;
    for (const [along, across] of [
      [0, 0],
      [100, 0],
      [500, 0],
      [1000, 0],
      [500, 25],
      [500, 60],
      [500, 140],
      [500, 250],
    ]) {
      const lat =
        runway.lat + (along! * Math.cos(runway.heading) - across! * Math.sin(runway.heading)) / 6378137;
      const lon =
        runway.lon +
        (along! * Math.sin(runway.heading) + across! * Math.cos(runway.heading)) /
          (6378137 * Math.cos(runway.lat));
      rows.push({
        kind: 'terrain',
        mode,
        lat: bits(lat),
        lon: bits(lon),
        ready: t.ready(lat, lon),
        geoid: bits(t.geoid(lat, lon)),
        sample: encode(t.sample(lat, lon)),
      });
    }
    t.dispose();
  }
  writeCase(r.airport.icao.toLowerCase() + '-terrain', rows, {
    source: 'src/world/terrain.ts; tests/renderer/surface-match.test.ts',
    profile: 'terrain',
  });
}
mathCases();
derivativeCorpus('analytic-');
flightCases('analytic-');
engineCases('analytic-');
const regions = [region('KJAC'), region('KBOS')];
const terrainManifest = await acquire(regions, process.argv.includes('--fetch'));
writeTerrainManifest(terrainManifest);
terrainManifestHash = sha256(readFileSync(resolve(fixtureRoot, 'manifest.json')));
for (const r of regions) {
  world = { region: r, terrain: await frozenTerrain(r) };
  derivativeCorpus(r.airport.icao.toLowerCase() + '-');
  flightCases(r.airport.icao.toLowerCase() + '-');
  engineCases(r.airport.icao.toLowerCase() + '-', world.terrain);
  world.terrain.dispose();
  world = undefined;
  await terrainCases(r);
}
const bytes = cases.reduce((sum, c) => sum + c.bytes, 0) + terrainManifest.pngBytes;
if (bytes >= 25_000_000) throw new Error('Committed oracle data exceeds approved 25 MB budget: ' + bytes);
writeJson(resolve(output, 'manifest.json'), {
  ...metadata,
  sampling:
    'Every tick for first 120, every 10 thereafter, plus discrete changes/final; control changes retain source tick',
  scope: 'TS oracle parity, not flight-test validation',
  terrainManifestSha256: sha256(readFileSync(resolve(fixtureRoot, 'manifest.json'))),
  toleranceFreezeCommit: 'c6db946',
  totalOracleBytes: bytes,
  cases,
});
console.log(JSON.stringify({ cases: cases.length, derivativeVectors: 720, bytes, runtime }));
