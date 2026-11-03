import { clamp, DEG, wrapPi } from '../physics/math';
import type { AutopilotCommand, Controls, SensorFrame } from '../physics/types';
export class PID {
  integral = 0;
  private last: number | undefined;
  constructor(
    readonly kp: number,
    readonly ki: number,
    readonly kd: number,
    readonly limit = 1,
    readonly minimum = -limit,
  ) {}
  reset() {
    this.integral = 0;
    this.last = undefined;
  }
  update(error: number, dt: number, feedForward = 0): number {
    const rate = this.last === undefined ? 0 : (error - this.last) / dt;
    this.last = error;
    const next = clamp(
      this.integral + error * dt,
      -this.limit / Math.max(this.ki, 1e-6),
      this.limit / Math.max(this.ki, 1e-6),
    );
    const raw = this.kp * error + this.ki * next + this.kd * rate + feedForward,
      out = clamp(raw, this.minimum, this.limit);
    if (raw === out || Math.sign(error) !== Math.sign(raw - out)) this.integral = next;
    return out;
  }
}
export class Autopilot {
  private roll = new PID(2.5, 0.15, 0.4, 0.7);
  private pitch = new PID(3.2, 0.35, 0.55, 0.65);
  private speed = new PID(0.07, 0.012, 0, 1, 0);
  private active = false;
  private reference: Controls | undefined;
  private alpha = 0;
  reset() {
    this.roll.reset();
    this.pitch.reset();
    this.speed.reset();
    this.active = false;
    this.reference = undefined;
  }
  update(command: AutopilotCommand, input: Controls, s: SensorFrame, dt: number): Controls {
    if (!command.enabled) {
      if (this.active) this.reset();
      return { ...input };
    }
    if (!this.active) {
      this.reference = { ...input };
      this.alpha = s.alpha;
      this.roll.reset();
      this.pitch.reset();
      this.speed.reset();
      this.active = true;
    }
    const ref = this.reference!;
    if (
      s.crashed ||
      !s.valid ||
      s.weightOnWheels ||
      s.stall > 0.85 ||
      s.ias < 26 ||
      Math.abs(s.roll) > 65 * DEG ||
      Math.abs(input.elevator - ref.elevator) > 0.3 ||
      Math.abs(input.aileron - ref.aileron) > 0.3
    ) {
      command.enabled = false;
      this.reset();
      return { ...input };
    }
    const output = { ...input };
    if (command.headingHold) {
      const bank = clamp(wrapPi((command.heading - s.heading) * DEG) * 1.4, -25 * DEG, 25 * DEG);
      output.aileron = clamp(ref.aileron + this.roll.update(bank - s.roll, dt), -1, 1);
      output.rudder = clamp(ref.rudder + 2.5 * s.beta - 0.6 * s.yawRate, -1, 1);
    }
    if (command.verticalMode !== 'off') {
      let targetVs =
        command.verticalMode === 'altitude'
          ? clamp((command.altitude - s.altitudeIndicated) * 0.045, -4, 4)
          : clamp(command.verticalSpeed, -5, 5);
      if (command.throttleHold && targetVs > 0)
        targetVs = clamp(targetVs + 0.6 * Math.min(0, s.ias - command.airspeed), -2, targetVs);
      const targetPitch = clamp(Math.atan2(targetVs, Math.max(25, s.tas)) + this.alpha, -10 * DEG, 15 * DEG);
      output.elevator = clamp(ref.elevator + this.pitch.update(targetPitch - s.pitch, dt), -1, 1);
    }
    if (command.throttleHold) output.throttle = this.speed.update(command.airspeed - s.ias, dt, ref.throttle);
    return output;
  }
}
