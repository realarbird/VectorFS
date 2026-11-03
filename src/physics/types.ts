import type { Mat3, Quat, Vec3 } from './math';
import type { Geodetic } from './geodesy';
export interface Controls {
  elevator: number;
  aileron: number;
  rudder: number;
  throttle: number;
  trim: number;
  flaps: number;
  brakeLeft: number;
  brakeRight: number;
}
export const neutralControls = (): Controls => ({
  elevator: 0,
  aileron: 0,
  rudder: 0,
  throttle: 0,
  trim: 0,
  flaps: 0,
  brakeLeft: 0,
  brakeRight: 0,
});
export interface AeroSurface {
  id: string;
  position: Vec3;
  area: number;
  span: number;
  chord: number;
  incidence: number;
  liftSlope: number;
  zeroLift: number;
  clMax: number;
  cd0: number;
  efficiency: number;
  kind: 'wing' | 'tail' | 'fin';
  side: number;
}
export interface GearDefinition {
  id: string;
  position: Vec3;
  radius: number;
  stiffness: number;
  damping: number;
  maxTravel: number;
  steering: boolean;
  wheelInertia: number;
  brakeTorque: number;
}
export interface AircraftDefinition {
  id: string;
  name: string;
  version: number;
  emptyMass: number;
  payloadMass: number;
  fuelCapacity: number;
  fuelPosition: Vec3;
  emptyInertia: Mat3;
  wingArea: number;
  wingSpan: number;
  chord: number;
  power: number;
  engineLoss: { inductionExponent: number; pumpingFraction: number; rpmEfficiencyLoss: number };
  propDiameter: number;
  propInertia: number;
  surfaces: AeroSurface[];
  gear: GearDefinition[];
  vSpeeds: {
    stallClean: number;
    stallLanding: number;
    rotate: number;
    bestClimb: number;
    approach: number;
    neverExceed: number;
    flapsMax: number;
  };
  limits: { elevator: number; aileron: number; rudder: number; trim: number; flaps: number };
  provenance: Record<string, { source: string; method: string; status: 'published' | 'estimated' }>;
}
export interface SimulationState {
  time: number;
  position: Vec3;
  velocity: Vec3;
  attitude: Quat;
  omega: Vec3;
  fuel: number;
  rpm: number;
  surfaces: [number, number, number, number];
  wheels: Vec3;
  friction: Vec3;
  contactMode: boolean;
  rng: number;
  crashed: boolean;
}
export interface TerrainSample {
  heightEllipsoid: number;
  heightMsl: number;
  normal: Vec3;
  friction: number;
  surface: 'asphalt' | 'grass' | 'water';
  quality: 'patched' | 'dem' | 'parent' | 'stale';
  tileKey: string;
  patchHash: string;
}
export interface TerrainSampler {
  sample(lat: number, lon: number): TerrainSample;
  geoid(lat: number, lon: number): number;
  ready(lat: number, lon: number): boolean;
}
export interface Weather {
  windDirection: number;
  windSpeed: number;
  gust: number;
  turbulence: number;
  temperatureDelta: number;
  qnh: number;
  visibility: number;
  cloudBase: number;
  cloudCoverage: number;
}
export const standardWeather = (): Weather => ({
  windDirection: 270,
  windSpeed: 0,
  gust: 0,
  turbulence: 0,
  temperatureDelta: 0,
  qnh: 1013.25,
  visibility: 50000,
  cloudBase: 1800,
  cloudCoverage: 0.18,
});
export interface EnvironmentSnapshot {
  terrain: TerrainSampler;
  weather: Weather;
  utc: number;
  turbulenceSeed: number;
}
export interface ForceResult {
  force: Vec3;
  moment: Vec3;
  mass: number;
  cg: Vec3;
  inertia: Mat3;
  tas: number;
  alpha: number;
  beta: number;
  dynamicPressure: number;
  stall: number;
  thrust: number;
  fuelFlow: number;
  rpmDerivative: number;
  gearLoads: Vec3;
  wheelDerivatives: Vec3;
  frictionDerivatives: Vec3;
  frictionRates: Vec3;
  frictionTargets: Vec3;
  agl: number;
  atmosphere: { pressure: number; temperature: number; density: number; soundSpeed: number };
  wind: Vec3;
}
export interface SensorFrame {
  time: number;
  utc: number;
  location: Geodetic;
  msl: number;
  agl: number;
  ias: number;
  tas: number;
  mach: number;
  groundSpeed: number;
  altitudeIndicated: number;
  pressureAltitude: number;
  verticalSpeed: number;
  roll: number;
  pitch: number;
  heading: number;
  track: number;
  rollRate: number;
  pitchRate: number;
  yawRate: number;
  alpha: number;
  beta: number;
  slip: number;
  loadFactor: number;
  rpm: number;
  fuel: number;
  fuelFlow: number;
  throttle: number;
  flaps: number;
  trim: number;
  stall: number;
  weightOnWheels: boolean;
  gearLoads: Vec3;
  valid: boolean;
  crashed: boolean;
  terrainQuality: TerrainSample['quality'];
}
export interface AutopilotCommand {
  enabled: boolean;
  headingHold: boolean;
  verticalMode: 'off' | 'altitude' | 'verticalSpeed';
  throttleHold: boolean;
  heading: number;
  altitude: number;
  verticalSpeed: number;
  airspeed: number;
}
export const autopilotOff = (): AutopilotCommand => ({
  enabled: false,
  headingHold: false,
  verticalMode: 'off',
  throttleHold: false,
  heading: 0,
  altitude: 1000,
  verticalSpeed: 0,
  airspeed: 51.4444,
});
export interface SimulationSnapshot {
  state: SimulationState;
  sensors: SensorFrame;
  controls: Controls;
  autopilot: AutopilotCommand;
  paused: boolean;
  sequence: number;
  stepCost: number;
  context?: { airport: string; runway: string; weather: Weather };
}
