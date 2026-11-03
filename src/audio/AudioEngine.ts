import { clamp, FOOT, KNOT } from '../physics/math';
import type { SensorFrame } from '../physics/types';
const CALLOUTS = [500, 100, 50, 40, 30, 20, 10];
export class AudioEngine {
  private context: AudioContext | undefined;
  private master: GainNode | undefined;
  private engineGain: GainNode | undefined;
  private windGain: GainNode | undefined;
  private hornGain: GainNode | undefined;
  private prop: OscillatorNode | undefined;
  private exhaust: OscillatorNode | undefined;
  private horn: OscillatorNode | undefined;
  private noise: AudioBufferSourceNode | undefined;
  private windFilter: BiquadFilterNode | undefined;
  private samples = new Map<string, AudioBuffer>();
  private previous: SensorFrame | undefined;
  private played = new Set<number>();
  private activeCallout: AudioBufferSourceNode | undefined;
  private lastWarning = -Infinity;
  muted = false;
  async start() {
    if (this.context) {
      await this.context.resume();
      return;
    }
    const ctx = new AudioContext();
    this.context = ctx;
    const master = ctx.createGain();
    master.gain.value = 0.35;
    master.connect(ctx.destination);
    this.master = master;
    this.engineGain = ctx.createGain();
    this.engineGain.gain.value = 0;
    const filter = ctx.createBiquadFilter();
    filter.type = 'lowpass';
    filter.frequency.value = 1800;
    this.engineGain.connect(filter).connect(master);
    this.prop = ctx.createOscillator();
    this.prop.type = 'triangle';
    this.prop.frequency.value = 30;
    this.prop.connect(this.engineGain);
    this.prop.start();
    this.exhaust = ctx.createOscillator();
    this.exhaust.type = 'sawtooth';
    this.exhaust.frequency.value = 60;
    const ex = ctx.createGain();
    ex.gain.value = 0.16;
    this.exhaust.connect(ex).connect(this.engineGain);
    this.exhaust.start();
    const buffer = ctx.createBuffer(1, ctx.sampleRate * 3, ctx.sampleRate),
      data = buffer.getChannelData(0);
    let seed = 172;
    for (let i = 0; i < data.length; i++) {
      seed ^= seed << 13;
      seed ^= seed >>> 17;
      seed ^= seed << 5;
      data[i] = (seed >>> 0) / 2147483648 - 1;
    }
    this.noise = ctx.createBufferSource();
    this.noise.buffer = buffer;
    this.noise.loop = true;
    this.windFilter = ctx.createBiquadFilter();
    this.windFilter.type = 'bandpass';
    this.windFilter.frequency.value = 500;
    this.windFilter.Q.value = 0.45;
    this.windGain = ctx.createGain();
    this.windGain.gain.value = 0;
    this.noise.connect(this.windFilter).connect(this.windGain).connect(master);
    this.noise.start();
    this.horn = ctx.createOscillator();
    this.horn.type = 'square';
    this.horn.frequency.value = 850;
    this.hornGain = ctx.createGain();
    this.hornGain.gain.value = 0;
    this.horn.connect(this.hornGain).connect(master);
    this.horn.start();
    await Promise.all(
      [...CALLOUTS.map(String), 'sink-rate', 'pull-up'].map(async (key) => {
        const r = await fetch(`${import.meta.env.BASE_URL}assets/audio/${key}.wav`);
        if (!r.ok) throw new Error(`GPWS audio unavailable: ${key}`);
        this.samples.set(key, await ctx.decodeAudioData(await r.arrayBuffer()));
      }),
    );
  }
  setMuted(value: boolean) {
    this.muted = value;
    if (this.context && this.master)
      this.master.gain.setTargetAtTime(value ? 0 : 0.35, this.context.currentTime, 0.05);
  }
  reset() {
    this.previous = undefined;
    this.played.clear();
    this.lastWarning = -Infinity;
    this.activeCallout?.stop();
    this.activeCallout = undefined;
  }
  private callout(key: string) {
    const ctx = this.context,
      buffer = this.samples.get(key);
    if (!ctx || !buffer || !this.master) return;
    this.activeCallout?.stop();
    const source = ctx.createBufferSource();
    source.buffer = buffer;
    const gain = ctx.createGain();
    gain.gain.value = 1.2;
    source.connect(gain).connect(this.master);
    source.start();
    source.onended = () => {
      source.disconnect();
      gain.disconnect();
      if (this.activeCallout === source) this.activeCallout = undefined;
    };
    this.activeCallout = source;
  }
  update(s: SensorFrame, paused: boolean) {
    const ctx = this.context;
    if (!ctx) return;
    const t = ctx.currentTime,
      rpm = Math.max(0, s.rpm),
      running = !paused && s.valid && !s.crashed;
    this.prop?.frequency.setTargetAtTime(Math.max(10, rpm / 30), t, 0.08);
    this.exhaust?.frequency.setTargetAtTime(Math.max(15, rpm / 15), t, 0.08);
    this.engineGain?.gain.setTargetAtTime(
      running ? clamp(rpm / 2700, 0, 1) * (0.2 + s.throttle * 0.4) : 0,
      t,
      0.08,
    );
    this.windGain?.gain.setTargetAtTime(
      running ? clamp((s.ias / KNOT / 130) ** 2 * 0.45, 0, 0.7) : 0,
      t,
      0.08,
    );
    this.windFilter?.frequency.setTargetAtTime(300 + s.ias * 12, t, 0.1);
    this.hornGain?.gain.setTargetAtTime(running && s.stall > 0.02 ? 0.1 : 0, t, 0.025);
    if (!running) {
      this.previous = s;
      return;
    }
    const feet = s.agl / FOOT,
      previous = this.previous;
    if (previous) {
      for (const n of CALLOUTS) if (feet > n + 100) this.played.delete(n);
      if (s.verticalSpeed < -0.1) {
        const crossed = CALLOUTS.filter((n) => previous.agl / FOOT > n && feet <= n && !this.played.has(n));
        if (crossed.length) {
          crossed.forEach((n) => this.played.add(n));
          this.callout(String(crossed[crossed.length - 1]));
        }
      }
      if (!previous.weightOnWheels && s.weightOnWheels && this.master) {
        const osc = ctx.createOscillator(),
          g = ctx.createGain();
        osc.type = 'sine';
        osc.frequency.setValueAtTime(90, t);
        osc.frequency.exponentialRampToValueAtTime(25, t + 0.15);
        g.gain.setValueAtTime(clamp(Math.abs(previous.verticalSpeed) * 0.12, 0.05, 0.5), t);
        g.gain.exponentialRampToValueAtTime(0.001, t + 0.25);
        osc.connect(g).connect(this.master);
        osc.start(t);
        osc.stop(t + 0.3);
        osc.onended = () => {
          osc.disconnect();
          g.disconnect();
        };
      }
    }
    if (!s.weightOnWheels && s.time - this.lastWarning > 5) {
      if (feet < 150 && s.verticalSpeed < -4) {
        this.callout('pull-up');
        this.lastWarning = s.time;
      } else if (feet < 1000 && s.verticalSpeed < -7) {
        this.callout('sink-rate');
        this.lastWarning = s.time;
      }
    }
    this.previous = s;
  }
  async destroy() {
    this.prop?.stop();
    this.exhaust?.stop();
    this.horn?.stop();
    this.noise?.stop();
    this.activeCallout?.stop();
    await this.context?.close();
    this.context = undefined;
  }
}
