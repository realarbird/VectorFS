import { TRAINER } from '../physics/aircraft';
import { advance, PHYSICS_DT } from '../physics/dynamics';
import { readSensors } from '../physics/sensors';
import { trimAircraft, type InitialCondition } from '../physics/trim';
import {
  autopilotOff,
  neutralControls,
  type AircraftDefinition,
  type AutopilotCommand,
  type Controls,
  type EnvironmentSnapshot,
  type SimulationSnapshot,
  type SimulationState,
  type Weather,
} from '../physics/types';
import { norm } from '../physics/math';
import { checkedAutopilot, checkedControls as controlsChecked, checkedWeather } from './validation';
import { fromECEF } from '../physics/geodesy';
import { Autopilot } from './autopilot';
export interface Recording {
  version: 1;
  aircraftHash: string;
  physicsDt: number;
  terrainPatch: string;
  initial: SimulationState;
  utc: number;
  seed: number;
  events: { tick: number; controls: Controls; weather: Weather; autopilot: AutopilotCommand }[];
  ticks: number;
}
export function definitionHash(a: AircraftDefinition): string {
  let h = 2166136261;
  for (const ch of JSON.stringify(a)) {
    h ^= ch.charCodeAt(0);
    h = Math.imul(h, 16777619);
  }
  return (h >>> 0).toString(16).padStart(8, '0');
}
export class SimulationEngine {
  state: SimulationState;
  controls = neutralControls();
  ap: AutopilotCommand = autopilotOff();
  paused = true;
  sequence = 0;
  readonly autopilot = new Autopilot();
  private initial: SimulationState;
  private events: Recording['events'] = [];
  private ticks = 0;
  private signature = '';
  private initialWeather: Weather;
  constructor(
    public environment: EnvironmentSnapshot,
    initial: InitialCondition,
    readonly aircraft: AircraftDefinition = TRAINER,
  ) {
    const t = trimAircraft(aircraft, environment, initial);
    this.state = t.state;
    this.controls = t.controls;
    this.initial = structuredClone(t.state);
    this.initialWeather = { ...environment.weather };
  }
  reset(state: SimulationState, controls = neutralControls()) {
    this.state = structuredClone(state);
    this.initial = structuredClone(state);
    this.controls = controlsChecked(controls);
    this.lastActual = undefined;
    this.ap = autopilotOff();
    this.autopilot.reset();
    this.sequence = 0;
    this.ticks = 0;
    this.events = [];
    this.signature = '';
    this.initialWeather = { ...this.environment.weather };
  }
  setControls(c: Controls) {
    this.controls = controlsChecked(c);
  }
  step(dt = PHYSICS_DT): SimulationSnapshot {
    if (dt !== PHYSICS_DT) throw new Error('SimulationEngine outer timestep is fixed at 120 Hz');
    if (!this.paused && !this.state.crashed) {
      const geo = fromECEF(this.state.position);
      if (!this.environment.terrain.ready(geo.lat, geo.lon)) {
        this.paused = true;
        return this.snapshot();
      }
      const before = readSensors(this.state, this.controls, this.environment, this.aircraft),
        actual = this.autopilot.update(this.ap, this.controls, before, dt);
      const signature = JSON.stringify([this.controls, this.environment.weather, this.ap]);
      if (signature !== this.signature) {
        this.events.push({
          tick: this.ticks,
          controls: { ...this.controls },
          weather: { ...this.environment.weather },
          autopilot: { ...this.ap },
        });
        this.signature = signature;
      }
      this.state = advance(this.state, actual, this.environment, this.aircraft, dt);
      this.lastActual = actual;
      this.sequence++;
      this.ticks++;
      if (this.state.crashed) {
        this.paused = true;
        this.ap.enabled = false;
      }
    }
    return this.snapshot();
  }
  private lastActual: Controls | undefined;
  snapshot(stepCost = 0): SimulationSnapshot {
    const controls = this.lastActual ?? this.controls;
    return {
      state: structuredClone(this.state),
      controls: { ...controls },
      sensors: readSensors(this.state, controls, this.environment, this.aircraft),
      autopilot: { ...this.ap },
      paused: this.paused,
      sequence: this.sequence,
      stepCost,
    };
  }
  recording(): Recording {
    const g = fromECEF(this.initial.position);
    return {
      version: 1,
      aircraftHash: definitionHash(this.aircraft),
      physicsDt: PHYSICS_DT,
      terrainPatch: this.environment.terrain.sample(g.lat, g.lon).patchHash,
      initial: structuredClone(this.initial),
      utc: this.environment.utc,
      seed: this.environment.turbulenceSeed,
      events: structuredClone(
        this.events.length
          ? this.events
          : [{ tick: 0, controls: this.controls, weather: this.initialWeather, autopilot: autopilotOff() }],
      ),
      ticks: this.ticks,
    };
  }
  replay(recording: Recording): SimulationSnapshot {
    if (
      recording.version !== 1 ||
      recording.aircraftHash !== definitionHash(this.aircraft) ||
      recording.physicsDt !== PHYSICS_DT ||
      !Number.isInteger(recording.ticks) ||
      recording.ticks < 0 ||
      recording.ticks > 120 * 3600 ||
      !Number.isFinite(recording.utc) ||
      !Number.isInteger(recording.seed)
    )
      throw new Error('Incompatible or oversized recording');
    const x = recording.initial;
    if (
      !x ||
      x.position?.length !== 3 ||
      x.velocity?.length !== 3 ||
      x.attitude?.length !== 4 ||
      x.omega?.length !== 3 ||
      x.surfaces?.length !== 4 ||
      x.wheels?.length !== 3 ||
      x.friction?.length !== 3 ||
      ![
        ...x.position,
        ...x.velocity,
        ...x.attitude,
        ...x.omega,
        ...x.surfaces,
        ...x.wheels,
        ...x.friction,
        x.fuel,
        x.rpm,
        x.time,
      ].every(Number.isFinite)
    )
      throw new Error('Invalid recording state');
    if (
      Math.abs(Math.hypot(...x.attitude) - 1) > 1e-6 ||
      norm(x.position) < 6000000 ||
      x.fuel < 0 ||
      x.fuel > this.aircraft.fuelCapacity ||
      x.rpm < 0 ||
      x.rpm > 10000 ||
      !Number.isInteger(x.rng) ||
      typeof x.contactMode !== 'boolean' ||
      typeof x.crashed !== 'boolean'
    )
      throw new Error('Invalid recording state bounds');
    const g = fromECEF(x.position);
    if (recording.terrainPatch !== this.environment.terrain.sample(g.lat, g.lon).patchHash)
      throw new Error('Recording terrain patch does not match resident terrain');
    if (!Array.isArray(recording.events) || recording.events.length === 0 || recording.events[0].tick !== 0)
      throw new Error('Recording has no initial control event');
    let previous = -1;
    for (const event of recording.events) {
      if (
        !Number.isInteger(event.tick) ||
        event.tick < previous ||
        event.tick < 0 ||
        event.tick > recording.ticks
      )
        throw new Error('Invalid recording event order');
      previous = event.tick;
      controlsChecked(event.controls);
      checkedWeather(event.weather);
      checkedAutopilot(event.autopilot);
    }
    const saved = structuredClone(recording);
    this.environment.utc = saved.utc;
    this.environment.turbulenceSeed = saved.seed;
    this.reset(saved.initial);
    this.paused = false;
    let index = 0;
    for (let tick = 0; tick < saved.ticks; tick++) {
      while (index + 1 < saved.events.length && saved.events[index + 1].tick <= tick) index++;
      const event = saved.events[index];
      this.setControls(event.controls);
      this.environment.weather = { ...event.weather };
      this.ap = { ...event.autopilot };
      this.step();
      if (this.paused && tick + 1 < saved.ticks)
        throw new Error('Replay stopped: terrain unavailable or aircraft contact limit exceeded');
    }
    this.paused = true;
    return this.snapshot();
  }
}
