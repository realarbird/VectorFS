import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  autopilotOff,
  neutralControls,
  standardWeather,
  type SimulationSnapshot,
} from '../../src/physics/types';

const tauriCoreMocks = vi.hoisted(() => ({
  invoke: vi.fn(),
}));

const tauriEventMocks = vi.hoisted(() => {
  const listeners = new Map<string, Set<(event: { payload: unknown }) => void>>();
  return {
    listeners,
    emit: vi.fn(async (eventName: string, payload: unknown) => {
      for (const handler of listeners.get(eventName) ?? []) {
        handler({ payload });
      }
    }),
    listen: vi.fn(async (eventName: string, handler: (event: { payload: unknown }) => void) => {
      let set = listeners.get(eventName);
      if (!set) {
        set = new Set();
        listeners.set(eventName, set);
      }
      set.add(handler);
      return () => {
        set?.delete(handler);
      };
    }),
  };
});

const capacitorCoreMocks = vi.hoisted(() => ({
  httpGet: vi.fn(),
}));

const capacitorFsMocks = vi.hoisted(() => ({
  readFile: vi.fn(),
  writeFile: vi.fn(),
  readdir: vi.fn<
    (options: {
      path: string;
    }) => Promise<{ files: { name: string; type: string; size?: number; mtime?: number }[] }>
  >(async () => ({ files: [] })),
  deleteFile: vi.fn(async () => ({})),
}));

vi.mock('@tauri-apps/api/core', () => ({
  invoke: tauriCoreMocks.invoke,
}));

vi.mock('@tauri-apps/api/event', () => ({
  emit: tauriEventMocks.emit,
  listen: tauriEventMocks.listen,
}));

vi.mock('@capacitor/core', () => ({
  CapacitorHttp: {
    get: capacitorCoreMocks.httpGet,
  },
}));

vi.mock('@capacitor/filesystem', () => ({
  Directory: { Cache: 'CACHE' },
  Filesystem: {
    readFile: capacitorFsMocks.readFile,
    writeFile: capacitorFsMocks.writeFile,
    readdir: capacitorFsMocks.readdir,
    deleteFile: capacitorFsMocks.deleteFile,
  },
}));

import {
  attachTileHost,
  createTileTransport,
  createWorkerTileTransport,
  detachInstruments,
  fetchLiveMetar,
  publishSnapshot,
  startNativeControllers,
  subscribeSnapshots,
  type NativeController,
} from '../../src/platform';
import { assertStation, parseAwcRecords } from '../../src/platform/metar';
import { detectRuntime } from '../../src/platform/runtime';
import { decodeMessage, encodeMessage, resetSnapshotLink } from '../../src/platform/snapshots';
import {
  bytesFromBase64,
  MAX_CAPACITOR_CACHED_TILES,
  recordCapacitorTile,
  resetCapacitorTileCacheTracker,
  tileCachePath,
} from '../../src/platform/tiles';

const globals = globalThis as Record<string, unknown>;
const originalFetch = globalThis.fetch;
const originalBroadcastChannel = globalThis.BroadcastChannel;

function createStorage(): Storage {
  const map = new Map<string, string>();
  return {
    get length() {
      return map.size;
    },
    clear: () => map.clear(),
    getItem: (key: string) => map.get(key) ?? null,
    key: (index: number) => Array.from(map.keys())[index] ?? null,
    removeItem: (key: string) => {
      map.delete(key);
    },
    setItem: (key: string, value: string) => {
      map.set(key, value);
    },
  };
}

function makeSnapshot(sequence: number, agl = 120): SimulationSnapshot {
  return {
    sequence,
    paused: false,
    stepCost: 0.42,
    controls: neutralControls(),
    autopilot: autopilotOff(),
    context: {
      airport: 'KBOS',
      runway: '33L',
      weather: standardWeather(),
    },
    state: {
      time: sequence / 60,
      position: [1531450, -4464320, 4275820],
      velocity: [45, 12, 0],
      attitude: [1, 0, 0, 0],
      omega: [0, 0, 0],
      fuel: 105,
      rpm: 2400,
      surfaces: [0, 0, 0, 0],
      wheels: [0, 0, 0],
      friction: [0, 0, 0],
      contactMode: false,
      rng: 12345,
      crashed: false,
    },
    sensors: {
      time: sequence / 60,
      utc: Date.UTC(2026, 10, 1, 16, 45),
      location: { lat: 0.7394, lon: -1.2393, altitude: 150 },
      msl: 178,
      agl,
      ias: 52,
      tas: 54,
      mach: 0.16,
      groundSpeed: 53,
      altitudeIndicated: 150,
      pressureAltitude: 150,
      verticalSpeed: 0,
      roll: 0,
      pitch: 0.03,
      heading: 332,
      track: 331,
      rollRate: 0,
      pitchRate: 0,
      yawRate: 0,
      alpha: 0.05,
      beta: 0,
      slip: 0,
      loadFactor: 1,
      rpm: 2400,
      fuel: 105,
      fuelFlow: 0.0068,
      throttle: 0,
      flaps: 0,
      trim: 0,
      stall: 0,
      weightOnWheels: false,
      gearLoads: [0, 0, 0],
      valid: Number.isFinite(agl),
      crashed: false,
      terrainQuality: 'dem',
    },
  };
}

beforeEach(() => {
  delete globals.__TAURI_INTERNALS__;
  delete globals.Capacitor;
  delete globals.window;
  delete globals.location;
  globals.localStorage = createStorage();
  globalThis.fetch = originalFetch;
  globalThis.BroadcastChannel = originalBroadcastChannel;
  tauriCoreMocks.invoke.mockReset();
  tauriEventMocks.emit.mockClear();
  tauriEventMocks.listen.mockClear();
  tauriEventMocks.listeners.clear();
  capacitorCoreMocks.httpGet.mockReset();
  capacitorFsMocks.readFile.mockReset();
  capacitorFsMocks.writeFile.mockReset();
  capacitorFsMocks.readdir.mockReset().mockResolvedValue({ files: [] });
  capacitorFsMocks.deleteFile.mockClear();
  resetCapacitorTileCacheTracker();
  resetSnapshotLink();
});

afterEach(() => {
  resetSnapshotLink();
  delete globals.__TAURI_INTERNALS__;
  delete globals.Capacitor;
  delete globals.window;
  delete globals.location;
  globalThis.fetch = originalFetch;
  globalThis.BroadcastChannel = originalBroadcastChannel;
});

describe('runtime detection and platform selection', () => {
  it('selects web, capacitor, or tauri strictly from runtime globals', () => {
    expect(detectRuntime()).toBe('web');

    globals.Capacitor = { isNativePlatform: () => false };
    expect(detectRuntime()).toBe('web');

    globals.Capacitor = { isNativePlatform: () => true };
    expect(detectRuntime()).toBe('capacitor');

    globals.__TAURI_INTERNALS__ = {};
    expect(detectRuntime()).toBe('tauri');
  });

  it('routes detached instruments and native controllers per runtime', async () => {
    // Web opens popup window
    const focus = vi.fn();
    const open = vi.fn(() => ({ focus }));
    globals.location = { href: 'http://127.0.0.1:5173/index.html#flight' };
    globals.window = { open };
    await detachInstruments();
    expect(open).toHaveBeenCalledWith(
      'http://127.0.0.1:5173/index.html?instruments=1',
      'vectorfs-instruments',
      'popup,width=960,height=560',
    );
    expect(focus).toHaveBeenCalledTimes(1);

    // Web pop-up blocked surfaces actionable error
    globals.window = { open: () => null };
    await expect(detachInstruments()).rejects.toThrow('blocked the instrument window');

    // Web native controllers is a clean no-op
    const webOff = await startNativeControllers(() => undefined);
    expect(typeof webOff).toBe('function');
    webOff();

    // Capacitor rejects detached window with single-display message
    globals.Capacitor = { isNativePlatform: () => true };
    await expect(detachInstruments()).rejects.toThrow('single display');

    // Tauri invokes open_instruments and streams gilrs controller events
    delete globals.Capacitor;
    globals.__TAURI_INTERNALS__ = {};
    tauriCoreMocks.invoke.mockResolvedValue(undefined);
    await detachInstruments();
    expect(tauriCoreMocks.invoke).toHaveBeenCalledWith('open_instruments');

    const received: NativeController[] = [];
    const stopControllers = await startNativeControllers((pad) => received.push(pad));
    expect(tauriCoreMocks.invoke).toHaveBeenCalledWith('start_controllers');

    const samplePad: NativeController = {
      id: 'Flight Yoke (0)',
      axes: [0.25, -0.5, 0, 0.8],
      buttons: [{ value: 0 }, { value: 1 }],
      connected: true,
    };
    await tauriEventMocks.emit('vectorfs://controller', samplePad);
    expect(received).toEqual([samplePad]);

    stopControllers();
    expect(tauriCoreMocks.invoke).toHaveBeenCalledWith('stop_controllers');
  });
});

describe('platform METAR routing and caching across web, Tauri and Capacitor', () => {
  it('validates ICAO identifiers and parses AWC records', () => {
    expect(() => assertStation('KBOS')).not.toThrow();
    expect(() => assertStation('kbos')).toThrow();
    expect(parseAwcRecords('', 'KBOS', '2026-11-01T16:50:00.000Z')).toBeUndefined();
    const parsed = parseAwcRecords(
      [{ icaoId: 'KBOS', rawOb: 'METAR KBOS 011654Z 27012KT 10SM CLR', obsTime: 1793552040 }],
      'KBOS',
      '2026-11-01T16:55:00.000Z',
    );
    expect(parsed?.raw).toContain('KBOS');
  });

  it('fetches via /api/metar on web, invoke on Tauri, and cached CapacitorHttp on Android', async () => {
    // Web path
    globalThis.fetch = vi.fn(
      async () =>
        new Response(
          JSON.stringify({
            raw: 'METAR KBOS 011654Z 26011KT 10SM CLR',
            fetchedAt: '2026-11-01T16:55:00.000Z',
            stale: false,
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        ),
    ) as typeof globalThis.fetch;

    const webMetar = await fetchLiveMetar('KBOS');
    expect(webMetar.raw).toContain('KBOS');
    expect(globalThis.fetch).toHaveBeenCalledWith('/api/metar?station=KBOS', expect.any(Object));

    // Tauri path
    globals.__TAURI_INTERNALS__ = {};
    tauriCoreMocks.invoke.mockResolvedValueOnce({
      raw: 'METAR KJAC 011653Z 21008KT 10SM CLR',
      fetchedAt: '2026-11-01T16:55:00.000Z',
      stale: false,
    });
    const tauriMetar = await fetchLiveMetar('KJAC');
    expect(tauriMetar.raw).toContain('KJAC');
    expect(tauriCoreMocks.invoke).toHaveBeenCalledWith('fetch_metar', { station: 'KJAC' });

    // Capacitor path: fresh cache then stale fallback when offline
    delete globals.__TAURI_INTERNALS__;
    globals.Capacitor = { isNativePlatform: () => true };

    capacitorCoreMocks.httpGet.mockResolvedValueOnce({
      status: 200,
      data: [{ icaoId: 'KSFO', rawOb: 'METAR KSFO 011656Z 29014KT 10SM FEW015', obsTime: 1793552160 }],
    });
    const freshAndroid = await fetchLiveMetar('KSFO');
    expect(freshAndroid.stale).toBe(false);
    expect(capacitorCoreMocks.httpGet).toHaveBeenCalledTimes(1);

    // Immediate second call uses fresh localStorage entry without HTTP
    const cachedAndroid = await fetchLiveMetar('KSFO');
    expect(cachedAndroid.stale).toBe(false);
    expect(capacitorCoreMocks.httpGet).toHaveBeenCalledTimes(1);

    // Age stored entry past 5 min (fresh) but within 6 hours (stale), then fail network
    const agedTimestamp = new Date(Date.now() - 10 * 60_000).toISOString();
    globalThis.localStorage.setItem(
      'vectorfs.metar.KSFO',
      JSON.stringify({ raw: freshAndroid.raw, fetchedAt: agedTimestamp }),
    );
    capacitorCoreMocks.httpGet.mockRejectedValueOnce(new Error('offline'));
    const staleAndroid = await fetchLiveMetar('KSFO');
    expect(staleAndroid.stale).toBe(true);
    expect(staleAndroid.raw).toBe(freshAndroid.raw);
  });
});

describe('native tile transport validation and caching', () => {
  it('validates Terrarium tile URLs and routes web, Tauri and Capacitor transports', async () => {
    const validUrl = 'https://elevation-tiles-prod.s3.amazonaws.com/terrarium/12/1240/1516.png';
    expect(tileCachePath(validUrl)).toBe('tiles/12/1240/1516.png');

    for (const invalid of [
      'http://elevation-tiles-prod.s3.amazonaws.com/terrarium/12/1240/1516.png',
      'https://evil.example.com/terrarium/12/1240/1516.png',
      'https://elevation-tiles-prod.s3.amazonaws.com/terrarium/12/1240/1516.png?token=1',
      'https://elevation-tiles-prod.s3.amazonaws.com/terrarium/12/1240/1516.png#frag',
      'https://elevation-tiles-prod.s3.amazonaws.com/terrarium/1/2/0.png',
      'https://elevation-tiles-prod.s3.amazonaws.com/terrarium/21/0/0.png',
    ]) {
      expect(() => tileCachePath(invalid)).toThrow();
    }

    const decoded = new Uint8Array(bytesFromBase64('data:image/png;base64,AQIDBA=='));
    expect(Array.from(decoded)).toEqual([1, 2, 3, 4]);

    // Web uses WorldTerrain's built-in Cache API transport
    expect(createTileTransport()).toBeUndefined();

    // Tauri transport
    globals.__TAURI_INTERNALS__ = {};
    const tauriTx = createTileTransport()!;
    tauriCoreMocks.invoke.mockResolvedValueOnce(new Uint8Array([9, 8, 7]).buffer);
    const tauriBytes = await tauriTx(validUrl, new AbortController().signal);
    expect(Array.from(new Uint8Array(tauriBytes!))).toEqual([9, 8, 7]);

    tauriCoreMocks.invoke.mockResolvedValueOnce(new ArrayBuffer(0));
    expect(await tauriTx(validUrl, new AbortController().signal)).toBeUndefined();

    // Capacitor transport: cache miss writes to Filesystem, cache hit reads directly
    delete globals.__TAURI_INTERNALS__;
    globals.Capacitor = { isNativePlatform: () => true };
    const capTx = createTileTransport()!;

    capacitorFsMocks.readFile.mockRejectedValueOnce(new Error('ENOENT'));
    capacitorFsMocks.writeFile.mockResolvedValueOnce({});
    capacitorCoreMocks.httpGet.mockResolvedValueOnce({ status: 200, data: 'AQIDBA==' });

    const missBytes = await capTx(validUrl, new AbortController().signal);
    expect(Array.from(new Uint8Array(missBytes!))).toEqual([1, 2, 3, 4]);
    expect(capacitorFsMocks.writeFile).toHaveBeenCalledWith({
      path: 'tiles/12/1240/1516.png',
      data: 'AQIDBA==',
      directory: 'CACHE',
      recursive: true,
    });

    capacitorFsMocks.readFile.mockResolvedValueOnce({ data: 'BQYH' });
    const hitBytes = await capTx(validUrl, new AbortController().signal);
    expect(Array.from(new Uint8Array(hitBytes!))).toEqual([5, 6, 7]);
    expect(capacitorCoreMocks.httpGet).toHaveBeenCalledTimes(1);
  });
});

describe('detached instrument snapshot transport', () => {
  it('preserves NaN/Infinity values across Tauri JSON encoding and streams authoritative snapshots', async () => {
    const nanSnapshot = makeSnapshot(1, Number.NaN);
    const encoded = encodeMessage({ type: 'snapshot', snapshot: nanSnapshot });
    const decoded = decodeMessage(encoded);
    expect(decoded.type).toBe('snapshot');
    if (decoded.type === 'snapshot') {
      expect(Number.isNaN(decoded.snapshot.sensors.agl)).toBe(true);
      expect(decoded.snapshot.context?.airport).toBe('KBOS');
    }

    // Browser BroadcastChannel handshake: primary publishes before detached attaches
    const received: SimulationSnapshot[] = [];
    publishSnapshot(makeSnapshot(10));

    // Allow BroadcastChannel listener promise to settle, then attach detached subscriber
    await new Promise((resolve) => setTimeout(resolve, 15));
    const unsubscribe = await subscribeSnapshots((snap) => received.push(snap));
    await new Promise((resolve) => setTimeout(resolve, 25));

    expect(received.length).toBeGreaterThanOrEqual(1);
    expect(received[0]?.sequence).toBe(10);
    expect(received[0]?.context?.runway).toBe('33L');
    unsubscribe();

    // Tauri event bus handshake
    resetSnapshotLink();
    globals.__TAURI_INTERNALS__ = {};
    const tauriReceived: SimulationSnapshot[] = [];
    publishSnapshot(makeSnapshot(42, Number.NaN));
    await Promise.resolve();
    await new Promise((resolve) => setTimeout(resolve, 10));
    const offTauri = await subscribeSnapshots((snap) => tauriReceived.push(snap));
    await new Promise((resolve) => setTimeout(resolve, 10));

    expect(tauriReceived.length).toBe(1);
    expect(tauriReceived[0]?.sequence).toBe(42);
    expect(Number.isNaN(tauriReceived[0]!.sensors.agl)).toBe(true);
    offTauri();
  });

  it('bridges tile requests from worker to host across postMessage with cancellation', async () => {
    const validUrl = 'https://elevation-tiles-prod.s3.amazonaws.com/terrarium/14/4960/6064.png';
    const mockChannel = new MessageChannel();

    let hostSignalReceived: AbortSignal | undefined;
    const hostUnbind = attachTileHost(mockChannel.port1, async (url, signal) => {
      hostSignalReceived = signal;
      if (url.includes('4960/6064')) {
        await new Promise((resolve) => setTimeout(resolve, 20));
        return new Uint8Array([10, 20, 30]).buffer;
      }
      return undefined;
    });

    // Enabled flags behave correctly
    expect(createWorkerTileTransport(mockChannel.port2, false)).toBeUndefined();
    expect(createWorkerTileTransport({ target: mockChannel.port2, enabled: false })).toBeUndefined();

    const workerTransport = createWorkerTileTransport(mockChannel.port2, true)!;
    expect(typeof workerTransport).toBe('function');

    const result = await workerTransport(validUrl, new AbortController().signal);
    expect(Array.from(new Uint8Array(result!))).toEqual([10, 20, 30]);

    // Pre-aborted signal fails immediately without sending request
    const preAborted = new AbortController();
    preAborted.abort(new Error('Pre-aborted'));
    await expect(workerTransport(validUrl, preAborted.signal)).rejects.toThrow('Pre-aborted');

    // In-flight cancellation posts vectorfs:tile_cancel and aborts host controller
    const inflightAbort = new AbortController();
    const inflightPromise = workerTransport(validUrl, inflightAbort.signal);
    await new Promise((resolve) => setTimeout(resolve, 5));
    inflightAbort.abort(new Error('Worker cancelled tile'));
    await expect(inflightPromise).rejects.toThrow('Worker cancelled tile');
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(hostSignalReceived?.aborted).toBe(true);

    hostUnbind();
    mockChannel.port1.close();
    mockChannel.port2.close();
  });

  it('prunes persisted Android files on a fresh session before adding more tiles', async () => {
    globals.Capacitor = { isNativePlatform: () => true };
    capacitorFsMocks.readdir.mockImplementation(
      async ({ path }: { path: string }) =>
        ({
          files:
            path === 'tiles'
              ? [{ name: '14', type: 'directory' }]
              : path === 'tiles/14'
                ? [{ name: '100', type: 'directory' }]
                : Array.from({ length: 1030 }, (_, index) => ({
                    name: `${index}.png`,
                    type: 'file',
                    size: 100,
                    mtime: index,
                  })),
        }) as never,
    );
    capacitorFsMocks.readFile.mockRejectedValue(new Error('ENOENT'));
    capacitorFsMocks.writeFile.mockResolvedValue({});
    capacitorCoreMocks.httpGet.mockResolvedValue({ status: 200, data: 'AQIDBA==' });
    const transport = createTileTransport()!;
    await transport(
      'https://elevation-tiles-prod.s3.amazonaws.com/terrarium/14/100/2000.png',
      new AbortController().signal,
    );
    expect(capacitorFsMocks.deleteFile).toHaveBeenCalledTimes(6);
    expect(capacitorFsMocks.deleteFile).toHaveBeenNthCalledWith(1, {
      path: 'tiles/14/100/0.png',
      directory: 'CACHE',
    });
    expect(capacitorFsMocks.writeFile).toHaveBeenCalledTimes(1);
  });

  it('bounds Capacitor tile cache size with LRU eviction', () => {
    resetCapacitorTileCacheTracker();
    expect(MAX_CAPACITOR_CACHED_TILES).toBe(1024);

    // Record up to limit
    for (let i = 0; i < MAX_CAPACITOR_CACHED_TILES; i++) {
      const evicted = recordCapacitorTile(`tiles/14/100/${i}.png`);
      expect(evicted).toBeUndefined();
    }

    // Refresh tile 0 to move it to the end of LRU
    expect(recordCapacitorTile('tiles/14/100/0.png')).toBeUndefined();

    // Adding next new tile evicts tile 1 (since tile 0 was accessed and refreshed)
    const evicted = recordCapacitorTile('tiles/14/100/1024.png');
    expect(evicted).toBe('tiles/14/100/1.png');

    resetCapacitorTileCacheTracker();
  });
});
