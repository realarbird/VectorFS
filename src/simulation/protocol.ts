import type { AutopilotCommand, Controls, SimulationSnapshot, Weather } from '../physics/types';
import type { Recording } from './engine';
export type WorkerCommand =
  | {
      type: 'initialize';
      airport: string;
      runway: string;
      spawn: 'runway' | '3nm' | '10nm';
      weather: Weather;
      utc: number;
      nativeTiles: boolean;
      mobileQuality: boolean;
      assetBase: string;
    }
  | { type: 'controls'; controls: Controls }
  | { type: 'autopilot'; command: AutopilotCommand }
  | { type: 'pause'; paused: boolean }
  | { type: 'weather'; weather: Weather; utc?: number }
  | { type: 'recording' }
  | { type: 'replay'; recording: Recording };
export type WorkerEvent =
  | { type: 'snapshot'; snapshot: SimulationSnapshot }
  | { type: 'status'; message: string }
  | { type: 'ready' }
  | { type: 'error'; message: string }
  | { type: 'recording'; recording: Recording };
