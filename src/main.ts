import './ui/style.css';
import { layout } from './ui/layout';
import { drawEngineering, drawEngine, drawND, drawPFD } from './avionics/displays';
import { AudioEngine } from './audio/AudioEngine';
import { InputManager, type AxisMapping } from './input/InputManager';
import { HybridRenderer, type CameraMode } from './renderer/HybridRenderer';
import { WorldTerrain } from './world/terrain';
import { AIRPORTS, approachPoint, findAirport } from './world/airports';
import { parseMetar } from './world/metar';
import { autopilotOff, standardWeather, type SimulationSnapshot, type Weather } from './physics/types';
import { clamp, DEG, FOOT, KNOT, lerp, slerp } from './physics/math';
import { fromECEF } from './physics/geodesy';
import type { WorkerCommand, WorkerEvent } from './simulation/protocol';
import type { Recording } from './simulation/engine';
import {
  detachInstruments,
  fetchLiveMetar,
  publishSnapshot,
  startNativeControllers,
  subscribeSnapshots,
  attachTileHost,
  createTileTransport,
} from './platform';
import { detectRuntime } from './platform/runtime';

const root = document.querySelector<HTMLElement>('#app')!;
function element<T extends HTMLElement = HTMLElement>(id: string): T {
  const node = document.getElementById(id);
  if (!node) throw new Error(`Interface element missing: ${id}`);
  return node as T;
}
function download(name: string, content: string, type: string) {
  const url = URL.createObjectURL(new Blob([content], { type })),
    a = document.createElement('a');
  a.href = url;
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
function dateValue(utc: number) {
  return new Date(utc).toISOString().slice(0, 10);
}

class SimulatorApp {
  private readonly mobileQuality = matchMedia('(pointer: coarse)').matches;
  private readonly tileTransport = createTileTransport();
  private readonly worker = new Worker(new URL('./simulation/worker.ts', import.meta.url), {
    type: 'module',
  });
  private readonly terrain = new WorldTerrain({
    maxTiles: this.mobileQuality ? 128 : 512,
    ...(this.tileTransport ? { transport: this.tileTransport } : {}),
  });
  private readonly stopTileHost = attachTileHost(this.worker);
  private readonly audio = new AudioEngine();
  private readonly input: InputManager;
  private renderer: HybridRenderer | undefined;
  private snapshot: SimulationSnapshot | undefined;
  private previous: SimulationSnapshot | undefined;
  private receivedAt = 0;
  private weather: Weather = standardWeather();
  private utc = Date.now();
  private airport = findAirport('KBOS')!;
  private configurationAirport = this.airport;
  private runway = this.airport.runways.find((r) => r.id === '33L') ?? this.airport.runways[0];
  private spawn: 'runway' | '3nm' | '10nm' = '3nm';
  private camera: CameraMode = 'chase';
  private panel = 0;
  private ready = false;
  private loading = false;
  private ap = autopilotOff();
  private history: SimulationSnapshot[] = [];
  private lastSequence = -1;
  private lastFrame = 0;
  private lastStats = 0;
  private lastPrepare = 0;
  private activity = performance.now();
  private frames = 0;
  private fps = 0;
  private noticeTimer: ReturnType<typeof setTimeout> | undefined;
  private readonly abort = new AbortController();
  private stopHardware: (() => void) | undefined;
  constructor() {
    layout(root);
    this.input = new InputManager((action) => {
      this.activity = performance.now();
      if (action === 'pause') void this.togglePause();
      else if (action === 'camera')
        this.setCamera(
          (['cockpit', 'chase', 'flyby', 'drone'] as CameraMode[])[
            (['cockpit', 'chase', 'flyby', 'drone'].indexOf(this.camera) + 1) % 4
          ]!,
        );
      else if (action === 'panel') this.cyclePanel();
      else {
        this.input.controls.flaps =
          this.input.controls.flaps + 1 / 3 > 1.01 ? 0 : Math.min(1, this.input.controls.flaps + 1 / 3);
      }
    });
    this.worker.onmessage = (event: MessageEvent<WorkerEvent>) => this.receive(event.data);
    this.worker.onerror = (event) => this.fail(event.message || 'Simulation worker failed');
    this.bindInterface();
    this.renderAirports('');
    this.renderRunways();
    this.fillWeatherForm();
    this.updateWeatherLabels();
    this.input.bindTouch(element('touch-yoke'), element<HTMLInputElement>('touch-throttle'));
    document.addEventListener(
      'visibilitychange',
      () => {
        if (document.hidden) {
          this.send({ type: 'pause', paused: true });
          this.activity = performance.now();
        }
      },
      { signal: this.abort.signal },
    );
    window.addEventListener('resize', () => (this.activity = performance.now()), {
      signal: this.abort.signal,
    });
    for (const event of ['pointerdown', 'pointermove', 'wheel', 'keydown'])
      window.addEventListener(event, () => (this.activity = performance.now()), {
        signal: this.abort.signal,
        passive: true,
      });
    window.addEventListener(
      'beforeunload',
      () => {
        this.abort.abort();
        this.worker.terminate();
        this.stopTileHost();
        this.stopHardware?.();
        this.input.destroy();
        this.terrain.dispose();
        this.renderer?.destroy();
        void this.audio.destroy();
      },
      { signal: this.abort.signal },
    );
  }
  private send(command: WorkerCommand) {
    this.worker.postMessage(command);
  }
  async initialize() {
    drawPFD(element('pfd'), undefined, this.weather.qnh);
    drawND(element('nd'), undefined, AIRPORTS, this.runway, this.weather, []);
    drawEngine(element('engine'), undefined);
    this.frame(performance.now());
    await this.terrain.initialize();
    this.renderer = new HybridRenderer(element('world'), this.terrain);
    await this.renderer.initialize();
    this.renderer.setCamera(this.camera);
    this.renderer.setWeather(this.weather);
    this.renderer.setImagery('esri');
    this.stopHardware = await startNativeControllers((pad) => this.input.setNativeController(pad)).catch(
      (error) => {
        this.notify(`Native controller interface: ${String(error)}`);
        return () => undefined;
      },
    );
    await this.loadFlight();
  }
  private receive(message: WorkerEvent) {
    if (message.type === 'snapshot') {
      this.previous = this.snapshot;
      this.snapshot = message.snapshot;
      this.receivedAt = performance.now();
      this.ap = { ...message.snapshot.autopilot };
      if (message.snapshot.context) {
        const nextWeather = message.snapshot.context.weather;
        if (JSON.stringify(nextWeather) !== JSON.stringify(this.weather))
          this.renderer?.setWeather(nextWeather);
        this.weather = { ...nextWeather };
        this.updateWeatherLabels();
      }
      if (message.snapshot.sequence !== this.lastSequence) {
        this.history.push(message.snapshot);
        if (this.history.length > 3600) this.history.shift();
        this.lastSequence = message.snapshot.sequence;
      }
      publishSnapshot(message.snapshot);
      this.updateFlightState();
    } else if (message.type === 'ready') {
      this.ready = true;
      this.loading = false;
      element('loading').hidden = true;
      element<HTMLButtonElement>('pause-button').disabled = false;
      if (this.snapshot) {
        this.input.setBase(this.snapshot.controls);
        element<HTMLInputElement>('touch-throttle').value = String(
          Math.round(this.snapshot.controls.throttle * 100),
        );
        this.ap = {
          ...autopilotOff(),
          heading: Math.round(this.snapshot.sensors.heading) % 360,
          altitude: Math.round(this.snapshot.sensors.altitudeIndicated / FOOT / 100) * 100 * FOOT,
          airspeed: Math.round(this.snapshot.sensors.ias / KNOT) * KNOT,
        };
        this.updateTargets();
        this.send({ type: 'autopilot', command: this.ap });
      }
      this.updateFlightState();
      this.audio.reset();
    } else if (message.type === 'status') {
      element('load-status').textContent = message.message;
      if (!this.loading) this.notify(message.message);
    } else if (message.type === 'error') this.fail(message.message);
    else if (message.type === 'recording')
      download(
        `vectorfs-${this.airport.icao}-${Date.now()}.json`,
        JSON.stringify(message.recording),
        'application/json',
      );
  }
  private async loadFlight() {
    if (this.loading) return;
    this.loading = true;
    this.ready = false;
    this.send({ type: 'pause', paused: true });
    element('loading').hidden = false;
    element('load-status').textContent = 'Preparing EGM96 terrain and runway surface';
    element<HTMLButtonElement>('pause-button').disabled = true;
    this.airport = this.configurationAirport;
    this.runway =
      this.airport.runways.find((r) => r.id === element<HTMLSelectElement>('runway-select').value) ??
      this.airport.runways[0];
    this.spawn = element<HTMLSelectElement>('spawn-select').value as typeof this.spawn;
    element('airport-code').textContent = this.airport.icao;
    element('airport-name').textContent = this.airport.name;
    element('runway-label').textContent =
      `RUNWAY ${this.runway.id} / ${this.spawn === 'runway' ? 'THRESHOLD' : this.spawn.toUpperCase() + ' FINAL'}`;
    this.history = [];
    this.lastSequence = -1;
    this.audio.reset();
    try {
      for (const runway of this.airport.runways) this.terrain.patchRunway(runway);
      this.renderer?.setRunway(this.runway);
      this.renderer?.setWeather(this.weather);
      const point = approachPoint(
        this.runway,
        this.spawn === '3nm' ? 3 * 1852 : this.spawn === '10nm' ? 10 * 1852 : 0,
      );
      await this.terrain.prepare(point.lat, point.lon);
      this.send({
        type: 'initialize',
        airport: this.airport.icao,
        runway: this.runway.id,
        spawn: this.spawn,
        weather: this.weather,
        utc: this.utc,
        nativeTiles: detectRuntime() !== 'web',
        mobileQuality: this.mobileQuality,
        assetBase: new URL('assets/', document.baseURI).href,
      });
    } catch (error) {
      this.fail(String(error));
    }
  }
  private updateFlightState() {
    const snapshot = this.snapshot;
    if (!snapshot) return;
    const s = snapshot.sensors,
      paused = snapshot.paused;
    element('sim-state').textContent = this.loading
      ? 'LOADING'
      : s.crashed
        ? 'CONTACT LIMIT'
        : paused
          ? 'PAUSED'
          : 'SIM RUNNING';
    element('sim-lamp').classList.toggle('live', !paused && !s.crashed);
    element('pause-button').innerHTML = paused
      ? 'START FLIGHT <span>SPACE</span>'
      : 'PAUSE FLIGHT <span>SPACE</span>';
    element('utc-clock').textContent = `${new Date(s.utc).toISOString().slice(11, 19)} UTC`;
    element('flight-position').textContent =
      `${(s.location.lat / DEG).toFixed(4)} / ${(s.location.lon / DEG).toFixed(4)}   ${Math.round(s.msl / FOOT).toLocaleString()} FT MSL`;
    element('ap-status').textContent = this.ap.enabled ? 'ENGAGED' : 'DISENGAGED';
    element('ap-master').classList.toggle('active', this.ap.enabled);
    element('ap-heading').classList.toggle('active', this.ap.headingHold);
    element('ap-altitude').classList.toggle('active', this.ap.verticalMode === 'altitude');
    element('ap-vs').classList.toggle('active', this.ap.verticalMode === 'verticalSpeed');
    element('ap-throttle').classList.toggle('active', this.ap.throttleHold);
    if (s.crashed) this.notify('Aircraft contact limit exceeded. Load a new flight to reset.');
  }
  private async togglePause() {
    if (!this.ready || !this.snapshot) return;
    const paused = !this.snapshot.paused;
    this.send({ type: 'pause', paused });
    if (!paused)
      try {
        await this.audio.start();
        this.audio.setMuted(this.audio.muted);
      } catch (error) {
        this.notify(`Audio: ${String(error)}`);
      }
    this.activity = performance.now();
  }
  private setCamera(camera: CameraMode) {
    this.camera = camera;
    this.renderer?.setCamera(camera);
    document
      .querySelectorAll<HTMLButtonElement>('[data-camera]')
      .forEach((b) => b.classList.toggle('selected', b.dataset.camera === camera));
    this.activity = performance.now();
  }
  private cyclePanel() {
    this.panel = (this.panel + 1) % 3;
    document.body.classList.toggle('minimal-panel', this.panel === 1);
    document.body.classList.toggle('clean-view', this.panel === 2);
    element('view-mode').textContent = ['FULL PANEL', 'MINIMAL HUD', 'CLEAN VIEW'][this.panel]!;
    this.renderer?.resize();
    this.activity = performance.now();
  }
  private updateTargets() {
    element<HTMLInputElement>('hdg-target').value = String(Math.round(this.ap.heading));
    element<HTMLInputElement>('alt-target').value = String(Math.round(this.ap.altitude / FOOT / 100) * 100);
    element<HTMLInputElement>('vs-target').value = String(
      Math.round(((this.ap.verticalSpeed / FOOT) * 60) / 100) * 100,
    );
    element<HTMLInputElement>('ias-target').value = String(Math.round(this.ap.airspeed / KNOT));
  }
  private renderAirports(query: string) {
    const list = element('airport-list');
    list.replaceChildren();
    for (const airport of AIRPORTS.filter((a) =>
      `${a.icao} ${a.name}`.toLowerCase().includes(query.toLowerCase()),
    )) {
      const b = document.createElement('button');
      b.type = 'button';
      b.classList.toggle('selected', airport.icao === this.configurationAirport.icao);
      const code = document.createElement('strong');
      code.textContent = airport.icao;
      const label = document.createElement('span');
      label.textContent = airport.name;
      b.append(code, label);
      b.onclick = () => {
        this.configurationAirport = airport;
        this.renderAirports(query);
        this.renderRunways();
      };
      list.append(b);
    }
  }
  private renderRunways() {
    const select = element<HTMLSelectElement>('runway-select');
    select.replaceChildren();
    for (const r of this.configurationAirport.runways)
      select.add(
        new Option(
          `${r.id} / ${Math.round(r.heading / DEG)
            .toString()
            .padStart(3, '0')} TRUE / ${Math.round(r.length)} M`,
          r.id,
        ),
      );
    if (this.configurationAirport.icao === this.airport.icao) select.value = this.runway.id;
    element('airport-details').textContent =
      `${this.configurationAirport.icao} / FIELD ELEVATION ${Math.round(this.configurationAirport.elevation / FOOT)} FT MSL`;
  }
  private notify(message: string) {
    clearTimeout(this.noticeTimer);
    element('notice').textContent = message;
    element('notice').hidden = false;
    this.noticeTimer = setTimeout(() => (element('notice').hidden = true), 8500);
  }
  private fail(message: string) {
    this.ready = false;
    this.loading = false;
    element('loading').hidden = true;
    element<HTMLButtonElement>('pause-button').disabled = true;
    this.send({ type: 'pause', paused: true });
    element('sim-state').textContent = 'ATTENTION';
    this.notify(message);
    console.error(`[VectorFS] ${message}`);
  }
  private updateWeatherLabels() {
    element('wind-readout').textContent =
      `${Math.round(this.weather.windDirection).toString().padStart(3, '0')} / ${Math.round(this.weather.windSpeed / KNOT)} KT`;
    element('vis-readout').textContent = `${(this.weather.visibility / 1000).toFixed(1)} KM`;
    element('baro-readout').textContent = `${this.weather.qnh.toFixed(1)} HPA`;
  }
  private fillWeatherForm() {
    const form = element<HTMLFormElement>('weather-form'),
      set = (name: string, value: string | number) =>
        ((form.elements.namedItem(name) as HTMLInputElement).value = String(value));
    set('direction', this.weather.windDirection);
    set('wind', Math.round(this.weather.windSpeed / KNOT));
    set('gust', Math.round(this.weather.gust / KNOT));
    set('qnh', this.weather.qnh);
    set('temperature', this.weather.temperatureDelta);
    set('visibility', this.weather.visibility / 1000);
    set('cloudBase', Math.round(this.weather.cloudBase / FOOT / 100) * 100);
    set('coverage', Math.round(this.weather.cloudCoverage * 100));
    set('turbulence', Math.round(this.weather.turbulence * 100));
    set('date', dateValue(this.utc));
    const d = new Date(this.utc);
    set('time', d.getUTCHours() * 60 + d.getUTCMinutes());
    this.updateTimeOutput();
  }
  private updateTimeOutput() {
    const input = element<HTMLFormElement>('weather-form').elements.namedItem('time') as HTMLInputElement,
      n = Number(input.value);
    element('time-output').textContent =
      `${String(Math.floor(n / 60)).padStart(2, '0')}:${String(n % 60).padStart(2, '0')} UTC`;
  }
  private applyWeather(source: string, updateUtc = false) {
    this.renderer?.setWeather(this.weather);
    this.send({ type: 'weather', weather: this.weather, ...(updateUtc ? { utc: this.utc } : {}) });
    element('weather-source').textContent = source;
    this.updateWeatherLabels();
    this.fillWeatherForm();
    this.activity = performance.now();
  }
  private applyMetar(raw: string) {
    const observation = parseMetar(raw, this.weather, new Date(), this.airport.elevation);
    this.weather = observation.weather;
    this.applyWeather(`${observation.station} METAR${observation.stale ? ' / STALE' : ''}`);
    element('metar-status').textContent =
      `Observed ${observation.observedAt?.slice(11, 16) ?? 'unknown'} UTC${observation.stale ? ' / STALE' : ''}. ${observation.raw}`;
  }
  private bindInterface() {
    for (const id of ['flight-menu', 'configure-flight'])
      element(id).onclick = () => element<HTMLDialogElement>('flight-dialog').showModal();
    element('weather-menu').onclick = () => {
      this.utc = this.snapshot?.sensors.utc ?? this.utc;
      this.fillWeatherForm();
      element<HTMLDialogElement>('weather-dialog').showModal();
    };
    element('controls-menu').onclick = () => element<HTMLDialogElement>('controls-dialog').showModal();
    element('engineering-toggle').onclick = () =>
      (element('engineering').hidden = !element('engineering').hidden);
    element('close-engineering').onclick = () => (element('engineering').hidden = true);
    element('airport-search').addEventListener('input', (e) =>
      this.renderAirports((e.target as HTMLInputElement).value),
    );
    element<HTMLFormElement>('flight-form').onsubmit = (e) => {
      e.preventDefault();
      element<HTMLDialogElement>('flight-dialog').close();
      void this.loadFlight();
    };
    element('pause-button').onclick = () => void this.togglePause();
    element('view-mode').onclick = () => this.cyclePanel();
    document
      .querySelectorAll<HTMLButtonElement>('[data-camera]')
      .forEach((b) => (b.onclick = () => this.setCamera(b.dataset.camera as CameraMode)));
    element<HTMLSelectElement>('imagery-select').onchange = (e) =>
      this.renderer?.setImagery((e.target as HTMLSelectElement).value as 'esri' | 'nasa');
    element('audio-toggle').onclick = () => {
      this.audio.setMuted(!this.audio.muted);
      element('audio-toggle').textContent = this.audio.muted ? 'AUDIO OFF' : 'AUDIO ON';
    };
    element('detach-panel').onclick = () => void detachInstruments().catch((e) => this.notify(String(e)));
    document.querySelectorAll<HTMLButtonElement>('[data-ap]').forEach(
      (button) =>
        (button.onclick = () => {
          if (!this.snapshot) return;
          const action = button.dataset.ap;
          if (action === 'master') this.ap.enabled = !this.ap.enabled;
          else if (action === 'heading') this.ap.headingHold = !this.ap.headingHold;
          else if (action === 'altitude')
            this.ap.verticalMode = this.ap.verticalMode === 'altitude' ? 'off' : 'altitude';
          else if (action === 'vs')
            this.ap.verticalMode = this.ap.verticalMode === 'verticalSpeed' ? 'off' : 'verticalSpeed';
          else this.ap.throttleHold = !this.ap.throttleHold;
          this.send({ type: 'autopilot', command: this.ap });
        }),
    );
    const targets = () => {
      this.ap.heading = clamp(Number(element<HTMLInputElement>('hdg-target').value), 0, 359);
      this.ap.altitude = clamp(Number(element<HTMLInputElement>('alt-target').value), 0, 20000) * FOOT;
      this.ap.verticalSpeed =
        (clamp(Number(element<HTMLInputElement>('vs-target').value), -1000, 1000) * FOOT) / 60;
      this.ap.airspeed = clamp(Number(element<HTMLInputElement>('ias-target').value), 60, 130) * KNOT;
      this.send({ type: 'autopilot', command: this.ap });
    };
    for (const id of ['hdg-target', 'alt-target', 'vs-target', 'ias-target'])
      element(id).addEventListener('change', targets);
    element<HTMLFormElement>('weather-form').onsubmit = (e) => {
      e.preventDefault();
      const data = new FormData(element<HTMLFormElement>('weather-form')),
        n = (name: string) => Number(data.get(name));
      this.weather = {
        windDirection: n('direction'),
        windSpeed: n('wind') * KNOT,
        gust: Math.max(n('gust'), n('wind')) * KNOT,
        qnh: n('qnh'),
        temperatureDelta: n('temperature'),
        visibility: n('visibility') * 1000,
        cloudBase: n('cloudBase') * FOOT,
        cloudCoverage: n('coverage') / 100,
        turbulence: n('turbulence') / 100,
      };
      this.utc = Date.parse(`${data.get('date')}T00:00:00Z`) + n('time') * 60000;
      this.applyWeather('MANUAL', true);
      element<HTMLDialogElement>('weather-dialog').close();
    };
    (element<HTMLFormElement>('weather-form').elements.namedItem('time') as HTMLInputElement).oninput = () =>
      this.updateTimeOutput();
    element('parse-metar').onclick = () => {
      try {
        this.applyMetar(element<HTMLTextAreaElement>('metar-input').value);
        this.notify('METAR applied to the simulation atmosphere.');
      } catch (e) {
        this.notify(String(e));
      }
    };
    element('live-metar').onclick = async () => {
      const button = element<HTMLButtonElement>('live-metar');
      button.disabled = true;
      try {
        const observation = await fetchLiveMetar(this.airport.icao);
        this.applyMetar(observation.raw);
        if (observation.stale)
          element('weather-source').textContent = `${this.airport.icao} METAR / STALE CACHE`;
      } catch (e) {
        this.notify(`Live weather unavailable: ${String(e)}. Manual weather remains selected.`);
      } finally {
        button.disabled = false;
      }
    };
    element('gyro-enable').onclick = () =>
      void this.input
        .enableGyro()
        .then(() => this.notify('Device orientation enabled and centered.'))
        .catch((e) => this.notify(String(e)));
    element<HTMLFormElement>('mapping-form').onsubmit = (e) => {
      e.preventDefault();
      const data = new FormData(element<HTMLFormElement>('mapping-form'));
      const mapping = { ...this.input.mapping };
      for (const key of ['roll', 'pitch', 'yaw', 'throttle', 'deadzone', 'curve'] as const)
        mapping[key] = Number(data.get(key));
      mapping.absoluteThrottle = data.has('absoluteThrottle');
      this.input.saveMapping(mapping as AxisMapping);
      element<HTMLDialogElement>('controls-dialog').close();
      this.notify('Controller mapping saved.');
    };
    element<HTMLInputElement>('aircraft-model').onchange = async (e) => {
      const file = (e.target as HTMLInputElement).files?.[0];
      if (!file) return;
      const url = URL.createObjectURL(file);
      try {
        await this.renderer?.loadAircraftModel(url);
        this.notify('Aircraft glTF loaded.');
      } catch (error) {
        this.notify(`Aircraft model: ${String(error)}`);
      } finally {
        URL.revokeObjectURL(url);
      }
    };
    element('save-replay').onclick = () => this.send({ type: 'recording' });
    element<HTMLInputElement>('load-replay').onchange = async (e) => {
      const file = (e.target as HTMLInputElement).files?.[0];
      if (!file) return;
      if (file.size > 16 * 1024 * 1024) {
        this.notify('Recording exceeds 16 MB.');
        return;
      }
      try {
        this.send({ type: 'replay', recording: JSON.parse(await file.text()) as Recording });
      } catch (error) {
        this.notify(`Recording: ${String(error)}`);
      }
    };
    element('export-csv').onclick = () => {
      const fields = [
        'time_s',
        'utc',
        'latitude_deg',
        'longitude_deg',
        'altitude_msl_m',
        'altitude_agl_m',
        'cas_mps',
        'tas_mps',
        'ground_speed_mps',
        'vertical_speed_mps',
        'roll_rad',
        'pitch_rad',
        'heading_true_deg',
        'aoa_rad',
        'rpm',
        'fuel_kg',
        'fuel_flow_kg_s',
      ];
      const rows = this.history.map(({ sensors: s }) =>
        [
          s.time,
          new Date(s.utc).toISOString(),
          s.location.lat / DEG,
          s.location.lon / DEG,
          s.msl,
          s.agl,
          s.ias,
          s.tas,
          s.groundSpeed,
          s.verticalSpeed,
          s.roll,
          s.pitch,
          s.heading,
          s.alpha,
          s.rpm,
          s.fuel,
          s.fuelFlow,
        ].join(','),
      );
      download('vectorfs-telemetry.csv', [fields.join(','), ...rows].join('\n'), 'text/csv');
    };
  }
  private frame = (now: number) => {
    requestAnimationFrame(this.frame);
    if (document.hidden) return;
    const mobile = matchMedia('(pointer: coarse)').matches,
      paused = this.snapshot?.paused ?? true,
      idle = paused && now - this.activity > 1000 && !this.loading,
      interval = idle ? 250 : mobile ? 1000 / 30 : 1000 / 60;
    if (now - this.lastFrame < interval - 1) return;
    const dt = clamp((now - this.lastFrame) / 1000, 0, 0.05);
    this.lastFrame = now;
    const controls = this.input.poll(dt);
    if (this.ready) this.send({ type: 'controls', controls });
    element<HTMLMeterElement>('ail-meter').value = controls.aileron;
    element<HTMLMeterElement>('elev-meter').value = controls.elevator;
    element('input-device').textContent = this.input.device;
    element('controller-details').textContent = this.input.device;
    if (this.snapshot) {
      const snapshot = this.snapshot;
      let rendered = snapshot;
      if (this.previous && !snapshot.paused) {
        const t = clamp((now - this.receivedAt) / (1000 / 60), 0, 1);
        rendered = {
          ...snapshot,
          state: {
            ...snapshot.state,
            position: snapshot.state.position.map((v, i) => lerp(this.previous!.state.position[i], v, t)) as [
              number,
              number,
              number,
            ],
            attitude: slerp(this.previous.state.attitude, snapshot.state.attitude, t),
          },
        };
      }
      try {
        this.renderer?.update(rendered, dt);
      } catch (error) {
        this.notify(`Rendering: ${String(error)}`);
      }
      this.audio.update(snapshot.sensors, snapshot.paused);
      drawPFD(element('pfd'), snapshot, this.weather.qnh);
      drawND(element('nd'), snapshot, AIRPORTS, this.runway, this.weather, this.history);
      drawEngine(element('engine'), snapshot);
      if (!element('engineering').hidden) {
        drawEngineering(element('history-chart'), this.history);
        const s = snapshot.state,
          g = fromECEF(s.position);
        element('state-vector').textContent =
          `ECEF POSITION / M\n${s.position.map((v) => v.toFixed(3)).join('  ')}\nBODY TO ECEF QUATERNION / W X Y Z\n${s.attitude.map((v) => v.toFixed(6)).join('  ')}\nINERTIAL BODY RATES / RAD S\n${s.omega.map((v) => v.toFixed(6)).join('  ')}\nGEAR LOADS / N\n${snapshot.sensors.gearLoads.map((v) => v.toFixed(1)).join('  ')}\nELLIPSOID ${g.altitude.toFixed(2)} M / AGL ${snapshot.sensors.agl.toFixed(2)} M\nFDM ${snapshot.stepCost.toFixed(3)} MS / TICK ${snapshot.sequence}`;
      }
      if (now - this.lastPrepare > 2000 && !this.loading) {
        void this.terrain.prepare(snapshot.sensors.location.lat, snapshot.sensors.location.lon);
        this.lastPrepare = now;
      }
    }
    this.frames++;
    if (now - this.lastStats >= 1000) {
      this.fps = (this.frames * 1000) / (now - this.lastStats);
      this.frames = 0;
      this.lastStats = now;
      element('performance').textContent =
        `${Math.round(this.fps)} FPS / ${(this.snapshot?.stepCost ?? 0).toFixed(2)} MS FDM`;
      element('terrain-state').textContent = this.terrain.status;
      element('terrain-lamp').classList.toggle('live', !!this.snapshot?.sensors.valid);
      element('renderer-state').textContent = this.renderer?.status ?? 'RENDERER INITIALIZING';
    }
  };
}

async function detached() {
  root.innerHTML =
    '<main class="standalone"><header><strong>VECTORFS / INSTRUMENT PANEL</strong><span id="link-state">WAITING FOR PRIMARY SIMULATOR</span></header><canvas id="detached-pfd"></canvas><canvas id="detached-nd"></canvas></main>';
  drawPFD(element('detached-pfd'), undefined, 0);
  const off = await subscribeSnapshots((snapshot) => {
    const ctx = snapshot.context;
    if (!ctx) {
      element('link-state').textContent = 'AWAITING FLIGHT CONTEXT';
      return;
    }
    const airport = findAirport(ctx.airport),
      runway = airport?.runways.find((r) => r.id === ctx.runway);
    if (!runway) return;
    element('link-state').textContent = snapshot.paused ? 'SIMULATION PAUSED' : 'LIVE / PRIMARY SIMULATOR';
    drawPFD(element('detached-pfd'), snapshot, ctx.weather.qnh);
    drawND(element('detached-nd'), snapshot, AIRPORTS, runway, ctx.weather, []);
  });
  window.addEventListener('beforeunload', off, { once: true });
}
if (new URLSearchParams(location.search).has('instruments'))
  void detached().catch((error) => console.error(error));
else {
  const app = new SimulatorApp();
  void app.initialize().catch((error) => {
    element('loading').hidden = true;
    element('notice').hidden = false;
    element('notice').textContent = `Initialization failed: ${String(error)}`;
    console.error(error);
  });
}
