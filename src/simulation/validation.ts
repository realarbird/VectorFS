import type { AutopilotCommand, Controls, Weather } from '../physics/types';
import { clamp } from '../physics/math';

const controlNames = [
  'elevator',
  'aileron',
  'rudder',
  'throttle',
  'trim',
  'flaps',
  'brakeLeft',
  'brakeRight',
] as const;

export function checkedControls(value: Controls): Controls {
  if (!value || typeof value !== 'object') throw new Error('Controls are missing');
  const result = {} as Controls;
  for (const key of controlNames) {
    if (!Number.isFinite(value[key])) throw new Error(`Invalid ${key} control`);
    result[key] = clamp(value[key], ['elevator', 'aileron', 'rudder', 'trim'].includes(key) ? -1 : 0, 1);
  }
  return result;
}

export function checkedWeather(value: Weather): Weather {
  const ranges: Record<keyof Weather, readonly [number, number]> = {
    windDirection: [0, 360],
    windSpeed: [0, 100],
    gust: [0, 150],
    turbulence: [0, 1],
    temperatureDelta: [-60, 60],
    qnh: [800, 1100],
    visibility: [0, 200000],
    cloudBase: [0, 20000],
    cloudCoverage: [0, 1],
  };
  if (!value || typeof value !== 'object') throw new Error('Weather is missing');
  const result = {} as Weather;
  for (const key of Object.keys(ranges) as (keyof Weather)[]) {
    const [low, high] = ranges[key];
    if (!Number.isFinite(value[key]) || value[key] < low || value[key] > high)
      throw new Error(`Invalid weather ${key}`);
    result[key] = value[key];
  }
  return result;
}

export function checkedAutopilot(value: AutopilotCommand): AutopilotCommand {
  if (
    !value ||
    !['off', 'altitude', 'verticalSpeed'].includes(value.verticalMode) ||
    ![value.enabled, value.headingHold, value.throttleHold].every((v) => typeof v === 'boolean') ||
    ![value.heading, value.altitude, value.verticalSpeed, value.airspeed].every(Number.isFinite) ||
    value.heading < 0 ||
    value.heading >= 360 ||
    value.altitude < -1000 ||
    value.altitude > 20000 ||
    Math.abs(value.verticalSpeed) > 30 ||
    value.airspeed < 0 ||
    value.airspeed > 200
  ) {
    throw new Error('Invalid autopilot command');
  }
  return { ...value };
}
