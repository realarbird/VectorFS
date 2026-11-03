import type { Flight } from './harness';

const clamp = (value: number, low: number, high: number) => Math.min(high, Math.max(low, value));

/** Pitch-attitude autopilot: proportional, integral, and rate damping on the elevator. */
export class PitchPilot {
  private integral = 0;

  constructor(private readonly baseElevator: number) {}

  elevator(flight: Flight, targetPitch: number): number {
    const error = targetPitch - flight.sensors.pitch;
    this.integral = clamp(this.integral + error / 120, -0.5, 0.5);
    return clamp(this.baseElevator + 3 * error + 1.2 * this.integral - 1.2 * flight.pitchRate, -1, 1);
  }
}

/** Holds indicated airspeed by flying a pitch attitude, as a pilot does on a glide or climb. */
export class SpeedPilot {
  private readonly pitch: PitchPilot;
  private integral = 0;

  constructor(
    private readonly targetMps: number,
    private readonly referencePitch: number,
    baseElevator: number,
  ) {
    this.pitch = new PitchPilot(baseElevator);
  }

  elevator(flight: Flight): number {
    const error = flight.sensors.ias - this.targetMps;
    this.integral = clamp(this.integral + error / 120, -8, 8);
    const target = this.referencePitch + clamp(0.02 * error + 0.002 * this.integral, -0.35, 0.35);
    return this.pitch.elevator(flight, target);
  }
}

/** Holds altitude by raising pitch as speed decays, which is the entry to a stall. */
export class AltitudePilot {
  private readonly pitch: PitchPilot;

  constructor(
    private readonly targetMsl: number,
    private readonly referencePitch: number,
    baseElevator: number,
  ) {
    this.pitch = new PitchPilot(baseElevator);
  }

  elevator(flight: Flight): number {
    const { msl, verticalSpeed } = flight.sensors;
    const target =
      this.referencePitch + clamp(0.01 * (this.targetMsl - msl) - 0.03 * verticalSpeed, -0.2, 0.6);
    return this.pitch.elevator(flight, target);
  }
}

/** Keeps the wings level and the ball centred, which a real pilot does whenever power changes. */
export class WingLeveler {
  constructor(
    private readonly baseAileron: number,
    private readonly baseRudder: number,
  ) {}

  apply(flight: Flight): void {
    const { roll, beta } = flight.sensors;
    flight.controls.aileron = clamp(this.baseAileron - 1.2 * roll - 0.35 * flight.rollRate, -1, 1);
    flight.controls.rudder = clamp(this.baseRudder + 2.5 * beta - 0.6 * flight.yawRate, -1, 1);
  }
}

/** Tracks the runway heading with the pedals during a ground roll. */
export class RunwayPilot {
  constructor(private readonly headingDeg: number) {}

  apply(flight: Flight): void {
    const error = (((this.headingDeg - flight.sensors.heading + 540) % 360) - 180) * (Math.PI / 180);
    flight.controls.rudder = clamp(2.5 * error - 0.5 * flight.yawRate, -1, 1);
  }
}

export function peaks(samples: readonly number[]): number[] {
  const indices: number[] = [];
  for (let i = 1; i < samples.length - 1; i++) {
    if (samples[i]! > samples[i - 1]! && samples[i]! >= samples[i + 1]!) indices.push(i);
  }
  return indices;
}
