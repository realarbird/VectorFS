import { clamp, DEG } from '../physics/math';
import { neutralControls, type Controls } from '../physics/types';
export interface AxisMapping {
  roll: number;
  pitch: number;
  yaw: number;
  throttle: number;
  deadzone: number;
  curve: number;
  absoluteThrottle: boolean;
}
const defaultMapping: AxisMapping = {
  roll: 0,
  pitch: 1,
  yaw: 2,
  throttle: 3,
  deadzone: 0.06,
  curve: 1.35,
  absoluteThrottle: false,
};
export class InputManager {
  private nativePad:
    { id: string; axes: number[]; buttons: { value: number }[]; connected: boolean } | undefined;
  controls = neutralControls();
  mapping: AxisMapping = { ...defaultMapping };
  device = 'KEYBOARD';
  private keys = new Set<string>();
  private abort = new AbortController();
  private gyro: [number, number] | undefined;
  private gyroOrigin: [number, number] | undefined;
  private touch: [number, number] | undefined;
  constructor(readonly onAction: (action: 'pause' | 'camera' | 'panel' | 'flaps') => void) {
    try {
      const m = JSON.parse(localStorage.getItem('vectorfs.input') ?? 'null');
      if (m && ['roll', 'pitch', 'yaw', 'throttle', 'deadzone', 'curve'].every((k) => Number.isFinite(m[k])))
        this.mapping = { ...defaultMapping, ...m };
    } catch {
      /* Invalid saved mappings are replaced by the documented defaults. */
    }
    const signal = this.abort.signal;
    window.addEventListener(
      'keydown',
      (e) => {
        if (
          e.target instanceof HTMLInputElement ||
          e.target instanceof HTMLSelectElement ||
          e.target instanceof HTMLTextAreaElement
        )
          return;
        if (['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Space'].includes(e.code)) e.preventDefault();
        this.keys.add(e.code);
        if (!e.repeat) {
          const a = ({ Space: 'pause', KeyC: 'camera', KeyM: 'panel', KeyF: 'flaps' } as const)[
            e.code as 'Space' | 'KeyC' | 'KeyM' | 'KeyF'
          ];
          if (a) this.onAction(a);
        }
      },
      { signal },
    );
    window.addEventListener('keyup', (e) => this.keys.delete(e.code), { signal });
    window.addEventListener('blur', () => this.keys.clear(), { signal });
  }
  setBase(c: Controls) {
    this.controls = { ...c };
  }
  setNativeController(pad: { id: string; axes: number[]; buttons: { value: number }[]; connected: boolean }) {
    this.nativePad = pad.connected ? pad : undefined;
  }
  saveMapping(m: AxisMapping) {
    this.mapping = { ...m, deadzone: clamp(m.deadzone, 0, 0.4), curve: clamp(m.curve, 0.5, 3) };
    localStorage.setItem('vectorfs.input', JSON.stringify(this.mapping));
  }
  private axis(value: number) {
    const a = Math.abs(value),
      d = this.mapping.deadzone;
    return a < d ? 0 : Math.sign(value) * ((a - d) / (1 - d)) ** this.mapping.curve;
  }
  poll(dt: number): Controls {
    const c = { ...this.controls },
      k = this.keys;
    let roll = (k.has('ArrowRight') ? 1 : 0) - (k.has('ArrowLeft') ? 1 : 0),
      pitch = (k.has('ArrowDown') ? 1 : 0) - (k.has('ArrowUp') ? 1 : 0),
      yaw = (k.has('KeyD') ? 1 : 0) - (k.has('KeyA') ? 1 : 0);
    c.throttle = clamp(c.throttle + ((k.has('KeyW') ? 1 : 0) - (k.has('KeyS') ? 1 : 0)) * dt * 0.3, 0, 1);
    c.trim = clamp(c.trim + ((k.has('KeyE') ? 1 : 0) - (k.has('KeyQ') ? 1 : 0)) * dt * 0.12, -1, 1);
    c.brakeLeft = c.brakeRight = k.has('KeyB') ? 1 : 0;
    const pad = navigator.getGamepads?.().find((p) => p?.connected) ?? this.nativePad;
    this.device = pad?.id ?? (this.gyro ? 'DEVICE ORIENTATION' : this.touch ? 'TOUCH YOKE' : 'KEYBOARD');
    if (pad) {
      const m = this.mapping;
      roll += this.axis(pad.axes[m.roll] ?? 0);
      pitch += this.axis(pad.axes[m.pitch] ?? 0);
      yaw += this.axis(pad.axes[m.yaw] ?? 0);
      const axis = this.axis(pad.axes[m.throttle] ?? 0);
      if (m.absoluteThrottle) c.throttle = clamp((1 - (pad.axes[m.throttle] ?? 1)) / 2, 0, 1);
      else c.throttle = clamp(c.throttle - axis * dt * 0.25, 0, 1);
      c.brakeLeft = Math.max(c.brakeLeft, pad.buttons[6]?.value ?? 0);
      c.brakeRight = Math.max(c.brakeRight, pad.buttons[7]?.value ?? 0);
    }
    if (this.touch) {
      roll += this.touch[0];
      pitch += this.touch[1];
    } else if (this.gyro && this.gyroOrigin) {
      roll += clamp((this.gyro[0] - this.gyroOrigin[0]) / (30 * DEG), -1, 1);
      pitch += clamp((this.gyro[1] - this.gyroOrigin[1]) / (30 * DEG), -1, 1);
    }
    c.aileron = clamp(c.aileron + roll * 0.7, -1, 1);
    c.elevator = clamp(c.elevator + pitch * 0.6, -1, 1);
    c.rudder = clamp(c.rudder + yaw * 0.7, -1, 1);
    this.controls.throttle = c.throttle;
    this.controls.trim = c.trim;
    return c;
  }
  bindTouch(yoke: HTMLElement, throttle: HTMLInputElement) {
    const signal = this.abort.signal;
    const move = (e: PointerEvent) => {
      const r = yoke.getBoundingClientRect();
      this.touch = [
        clamp((e.clientX - r.left - r.width / 2) / (r.width / 2), -1, 1),
        clamp((e.clientY - r.top - r.height / 2) / (r.height / 2), -1, 1),
      ];
      yoke.style.setProperty('--yoke-x', `${this.touch[0] * 35}px`);
      yoke.style.setProperty('--yoke-y', `${this.touch[1] * 35}px`);
    };
    yoke.addEventListener(
      'pointerdown',
      (e) => {
        yoke.setPointerCapture(e.pointerId);
        move(e);
      },
      { signal },
    );
    yoke.addEventListener(
      'pointermove',
      (e) => {
        if (yoke.hasPointerCapture(e.pointerId)) move(e);
      },
      { signal },
    );
    const release = () => {
      this.touch = undefined;
      yoke.style.setProperty('--yoke-x', '0px');
      yoke.style.setProperty('--yoke-y', '0px');
    };
    yoke.addEventListener('pointerup', release, { signal });
    yoke.addEventListener('pointercancel', release, { signal });
    throttle.addEventListener('input', () => (this.controls.throttle = Number(throttle.value) / 100), {
      signal,
    });
  }
  async enableGyro() {
    const api = DeviceOrientationEvent as typeof DeviceOrientationEvent & {
      requestPermission?: () => Promise<string>;
    };
    if (api.requestPermission && (await api.requestPermission()) !== 'granted')
      throw new Error('Device orientation permission denied');
    window.addEventListener(
      'deviceorientation',
      (e) => {
        if (e.gamma === null || e.beta === null) return;
        this.gyro = [e.gamma * DEG, e.beta * DEG];
        this.gyroOrigin ??= [...this.gyro];
      },
      { signal: this.abort.signal },
    );
  }
  destroy() {
    this.abort.abort();
  }
}
