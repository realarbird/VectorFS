/// <reference lib="webworker" />
import { WorldTerrain } from '../world/terrain';
import { createWorkerTileTransport } from '../platform/tiles';
const nativeTileTransport = createWorkerTileTransport();
import { findAirport, approachPoint } from '../world/airports';
import { TRAINER } from '../physics/aircraft';
import { createState, trimAircraft } from '../physics/trim';
import { DEG, KNOT } from '../physics/math';
import { fromECEF } from '../physics/geodesy';
import { neutralControls, type SimulationSnapshot, type EnvironmentSnapshot } from '../physics/types';
import { PHYSICS_DT } from '../physics/dynamics';
import { SimulationEngine } from './engine';
import { checkedAutopilot, checkedWeather } from './validation';
import type { WorkerCommand, WorkerEvent } from './protocol';
const scope = self as unknown as DedicatedWorkerGlobalScope;
let flightContext: SimulationSnapshot['context'];
const send = (event: WorkerEvent) =>
  scope.postMessage(
    event.type === 'snapshot'
      ? { ...event, snapshot: { ...event.snapshot, ...(flightContext ? { context: flightContext } : {}) } }
      : event,
  );
let engine: SimulationEngine | undefined,
  terrain: WorldTerrain | undefined,
  initializing = false,
  last = performance.now(),
  accumulator = 0,
  lastPublish = 0,
  terrainUpdate = 0,
  measuredStepCost = 0;
async function initialize(message: Extract<WorkerCommand, { type: 'initialize' }>) {
  if (initializing) return;
  initializing = true;
  if (engine) engine.paused = true;
  try {
    send({ type: 'status', message: 'Loading aircraft, geoid and local terrain' });
    terrain?.dispose();
    terrain = new WorldTerrain({
      maxTiles: message.mobileQuality ? 128 : 512,
      ...(message.nativeTiles && nativeTileTransport ? { transport: nativeTileTransport } : {}),
      assetBase: message.assetBase,
    });
    await terrain.initialize();
    const airport = findAirport(message.airport);
    if (!airport) throw new Error('Airport not found');
    for (const r of airport.runways) terrain.patchRunway(r);
    const runway = airport.runways.find((r) => r.id === message.runway);
    if (!runway) throw new Error('Runway not found');
    const distance = message.spawn === '3nm' ? 3 * 1852 : message.spawn === '10nm' ? 10 * 1852 : 0;
    const point = approachPoint(runway, distance);
    if (distance === 0) {
      point.lat = runway.lat + (Math.cos(runway.heading) * 40) / 6378137;
      point.lon = runway.lon + (Math.sin(runway.heading) * 40) / (6378137 * Math.cos(runway.lat));
    }
    await terrain.prepare(point.lat, point.lon);
    if (!terrain.ready(point.lat, point.lon))
      throw new Error('Local terrain is unavailable. Reconnect and load the flight again.');
    const env: EnvironmentSnapshot = {
      terrain,
      weather: checkedWeather(message.weather),
      utc: message.utc,
      turbulenceSeed: 172,
    };
    const init = {
      lat: point.lat,
      lon: point.lon,
      altitudeMsl:
        distance > 0 ? point.altitude - terrain.geoid(point.lat, point.lon) + 15.24 : runway.elevation + 1.42,
      heading: runway.heading,
      airspeed: distance > 0 ? 85 * KNOT : 100 * KNOT,
    };
    engine = new SimulationEngine(env, {
      ...init,
      altitudeMsl: Math.max(init.altitudeMsl, airport.elevation + 200),
    });
    if (distance === 0) {
      const c = neutralControls();
      c.throttle = 0.08;
      c.brakeLeft = 1;
      c.brakeRight = 1;
      const state = createState(TRAINER, env, init);
      state.velocity = [0, 0, 0];
      state.rpm = 850;
      state.contactMode = true;
      engine.reset(state, c);
    } else {
      const t = trimAircraft(TRAINER, env, { ...init, flightPath: -3 * DEG });
      engine.reset(t.state, t.controls);
    }
    flightContext = { airport: airport.icao, runway: runway.id, weather: env.weather };
    engine.paused = true;
    last = performance.now();
    accumulator = 0;
    send({ type: 'snapshot', snapshot: engine.snapshot() });
    send({ type: 'ready' });
  } catch (error) {
    send({ type: 'error', message: error instanceof Error ? error.message : String(error) });
  } finally {
    initializing = false;
  }
}
scope.onmessage = (event: MessageEvent<WorkerCommand>) => {
  const m = event.data;
  if (m.type === 'initialize') {
    void initialize(m);
    return;
  }
  if (!engine) return;
  try {
    switch (m.type) {
      case 'controls':
        engine.setControls(m.controls);
        break;
      case 'autopilot':
        engine.ap = checkedAutopilot(m.command);
        send({ type: 'snapshot', snapshot: engine.snapshot(measuredStepCost) });
        break;
      case 'pause':
        engine.paused = m.paused;
        last = performance.now();
        accumulator = 0;
        send({ type: 'snapshot', snapshot: engine.snapshot() });
        break;
      case 'weather':
        if (m.utc !== undefined && (!Number.isFinite(m.utc) || Math.abs(m.utc) > 8.64e15))
          throw new Error('Invalid UTC date');
        engine.environment.weather = checkedWeather(m.weather);
        if (flightContext) flightContext.weather = { ...engine.environment.weather };
        if (m.utc !== undefined) engine.environment.utc = m.utc - engine.state.time * 1000;
        send({ type: 'snapshot', snapshot: engine.snapshot(measuredStepCost) });
        break;
      case 'recording':
        send({ type: 'recording', recording: engine.recording() });
        break;
      case 'replay':
        send({ type: 'status', message: 'Replaying deterministic recording' });
        engine.replay(m.recording);
        if (flightContext) flightContext.weather = { ...engine.environment.weather };
        send({ type: 'snapshot', snapshot: engine.snapshot() });
        send({ type: 'ready' });
        break;
    }
  } catch (error) {
    send({ type: 'error', message: error instanceof Error ? error.message : String(error) });
    engine.paused = true;
  }
};
setInterval(() => {
  const now = performance.now(),
    elapsed = (now - last) / 1000;
  last = now;
  if (!engine || initializing) return;
  if (elapsed > 0.25) {
    engine.paused = true;
    accumulator = 0;
    send({ type: 'status', message: 'Simulation paused after scheduling interruption' });
    send({ type: 'snapshot', snapshot: engine.snapshot() });
    return;
  }
  if (engine.paused) {
    accumulator = 0;
    return;
  }
  accumulator += elapsed;
  const started = performance.now();
  let steps = 0;
  try {
    while (accumulator >= PHYSICS_DT && steps < 24) {
      engine.step();
      accumulator -= PHYSICS_DT;
      steps++;
    }
    if (steps) measuredStepCost = 0.8 * measuredStepCost + (0.2 * (performance.now() - started)) / steps;
    if (now - lastPublish >= 1000 / 60) {
      send({ type: 'snapshot', snapshot: engine.snapshot(measuredStepCost) });
      lastPublish = now;
    }
    if (now - terrainUpdate > 2000 && terrain) {
      const g = fromECEF(engine.state.position);
      void terrain.prepare(g.lat, g.lon);
      terrainUpdate = now;
    }
  } catch (error) {
    engine.paused = true;
    send({ type: 'error', message: error instanceof Error ? error.message : String(error) });
  }
}, 4);
