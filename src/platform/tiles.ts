import type { TileTransport } from '../world/terrain';
import { detectRuntime } from './runtime';

const TILE_HOST = 'elevation-tiles-prod.s3.amazonaws.com';
const TILE_PATH = /^\/terrarium\/(\d{1,2})\/(\d{1,7})\/(\d{1,7})\.png$/;
const MAX_ZOOM = 20;
const REQUEST_TIMEOUT_MS = 15_000;
const MAX_TILE_BYTES = 1024 * 1024;
const CAPACITOR_CACHE_BYTES = 128 * 1024 * 1024;
let capacitorCacheReady: Promise<void> | undefined;
let capacitorWrites: Promise<void> = Promise.resolve();
let writesSincePrune = 0;
let capacitorCacheWritable = true;

/** Native shells only fetch the Terrarium bucket; returns the cache path for an accepted URL. */
export function tileCachePath(url: string): string {
  let parsed: URL;
  try {
    parsed = new URL(url);
  } catch {
    throw new Error(`Tile source not permitted: ${url}`);
  }
  const match = TILE_PATH.exec(parsed.pathname);
  if (
    parsed.protocol !== 'https:' ||
    parsed.host !== TILE_HOST ||
    parsed.username !== '' ||
    parsed.password !== '' ||
    parsed.search !== '' ||
    parsed.hash !== '' ||
    !match
  ) {
    throw new Error(`Tile source not permitted: ${url}`);
  }
  const zoom = Number(match[1]);
  const column = Number(match[2]);
  const row = Number(match[3]);
  const span = 2 ** zoom;
  if (!Number.isInteger(zoom) || zoom > MAX_ZOOM || column >= span || row >= span) {
    throw new Error(`Tile source not permitted: ${url}`);
  }
  return `tiles/${zoom}/${column}/${row}.png`;
}

export function bytesFromBase64(text: string): ArrayBuffer {
  const payload = text.startsWith('data:') ? (text.split(',')[1] ?? '') : text;
  const binary = atob(payload.replace(/\s/g, ''));
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
  return bytes.buffer;
}

function bytesToBase64(buffer: ArrayBuffer): string {
  const bytes = new Uint8Array(buffer);
  let binary = '';
  for (let i = 0; i < bytes.length; i++) binary += String.fromCharCode(bytes[i]!);
  return btoa(binary);
}

function normalizeBytes(raw: unknown): ArrayBuffer {
  if (raw instanceof ArrayBuffer) return raw;
  if (ArrayBuffer.isView(raw)) {
    const copy = new Uint8Array(raw.byteLength);
    copy.set(new Uint8Array(raw.buffer, raw.byteOffset, raw.byteLength));
    return copy.buffer;
  }
  if (Array.isArray(raw)) return new Uint8Array(raw).buffer;
  if (typeof raw === 'string') return bytesFromBase64(raw);
  throw new Error('Unexpected tile payload format');
}

const abortable = <T>(task: Promise<T>, signal: AbortSignal): Promise<T> =>
  new Promise((resolve, reject) => {
    if (signal.aborted) {
      reject(signal.reason);
      return;
    }
    const abort = () => reject(signal.reason);
    signal.addEventListener('abort', abort, { once: true });
    task.then(resolve, reject).finally(() => signal.removeEventListener('abort', abort));
  });

const tauriTransport: TileTransport = async (url, signal) => {
  tileCachePath(url);
  const { invoke } = await import('@tauri-apps/api/core');
  const bytes = normalizeBytes(await abortable(invoke<unknown>('fetch_tile', { url }), signal));
  return bytes.byteLength === 0 ? undefined : bytes;
};

export const MAX_CAPACITOR_CACHED_TILES = 1024;
const capacitorTileQueue: string[] = [];
const capacitorTileSet = new Set<string>();

/**
 * Tracks cached tile paths to enforce bounded storage on Capacitor/Android.
 * Refreshes existing items (LRU) and returns the evicted path when exceeding MAX_CAPACITOR_CACHED_TILES.
 */
export function recordCapacitorTile(path: string): string | undefined {
  if (capacitorTileSet.has(path)) {
    const index = capacitorTileQueue.indexOf(path);
    if (index >= 0) capacitorTileQueue.splice(index, 1);
    capacitorTileQueue.push(path);
    return undefined;
  }
  capacitorTileSet.add(path);
  capacitorTileQueue.push(path);
  if (capacitorTileQueue.length > MAX_CAPACITOR_CACHED_TILES) {
    const evicted = capacitorTileQueue.shift();
    if (evicted) {
      capacitorTileSet.delete(evicted);
      return evicted;
    }
  }
  return undefined;
}

export function resetCapacitorTileCacheTracker(): void {
  capacitorTileQueue.length = 0;
  capacitorTileSet.clear();
  capacitorCacheReady = undefined;
  writesSincePrune = 0;
  capacitorCacheWritable = true;
}

/** Inspect persisted files as well as this session's LRU; restart cannot bypass the quota. */
async function pruneCapacitorFiles(): Promise<void> {
  const { Directory, Filesystem } = await import('@capacitor/filesystem');
  const files: { path: string; size: number; mtime: number }[] = [];
  const walk = async (path: string, depth: number): Promise<void> => {
    const listing = await Filesystem.readdir({ path, directory: Directory.Cache }).catch(() => ({
      files: [],
    }));
    await Promise.all(
      listing.files.map(async (entry) => {
        if (entry.type === 'directory' && depth < 2 && /^\d+$/.test(entry.name))
          await walk(`${path}/${entry.name}`, depth + 1);
        else if (entry.type === 'file' && /^\d+\.png$/.test(entry.name))
          files.push({ path: `${path}/${entry.name}`, size: entry.size, mtime: entry.mtime });
      }),
    );
  };
  await walk('tiles', 0);
  let bytes = files.reduce((sum, file) => sum + file.size, 0),
    count = files.length;
  files.sort((a, b) => a.mtime - b.mtime || a.path.localeCompare(b.path));
  for (const file of files) {
    if (bytes <= CAPACITOR_CACHE_BYTES && count <= MAX_CAPACITOR_CACHED_TILES) break;
    await Filesystem.deleteFile({ path: file.path, directory: Directory.Cache });
    bytes -= file.size;
    count--;
  }
}

const capacitorTransport: TileTransport = async (url, signal) => {
  const path = tileCachePath(url);
  const [{ CapacitorHttp }, { Directory, Filesystem }] = await Promise.all([
    import('@capacitor/core'),
    import('@capacitor/filesystem'),
  ]);
  capacitorCacheReady ??= pruneCapacitorFiles().catch((error) => {
    capacitorCacheWritable = false;
    console.warn('[platform] cache quota check failed', error);
  });
  await capacitorCacheReady;
  const cached = await abortable(Filesystem.readFile({ path, directory: Directory.Cache }), signal).catch(
    (error: unknown) => {
      if (signal.aborted) throw error;
      return undefined;
    },
  );
  if (typeof cached?.data === 'string' && cached.data.length > 0) {
    recordCapacitorTile(path);
    return bytesFromBase64(cached.data);
  }
  const response = await abortable(
    CapacitorHttp.get({
      url,
      responseType: 'arraybuffer',
      connectTimeout: REQUEST_TIMEOUT_MS,
      readTimeout: REQUEST_TIMEOUT_MS,
    }),
    signal,
  );
  if (response.status === 404 || response.status === 403) return undefined;
  if (response.status !== 200) throw new Error(`Terrain HTTP ${response.status}`);
  const buffer = normalizeBytes(response.data);
  if (buffer.byteLength === 0) return undefined;
  if (buffer.byteLength > MAX_TILE_BYTES) throw new Error('Terrain tile exceeds 1 MiB');
  const base64 = typeof response.data === 'string' ? response.data : bytesToBase64(buffer);
  const evicted = recordCapacitorTile(path);
  if (!capacitorCacheWritable) return buffer;
  capacitorWrites = capacitorWrites
    .then(async () => {
      if (evicted)
        await Filesystem.deleteFile({ path: evicted, directory: Directory.Cache }).catch(() => undefined);
      await Filesystem.writeFile({ path, data: base64, directory: Directory.Cache, recursive: true });
      if (++writesSincePrune >= 16) {
        writesSincePrune = 0;
        await pruneCapacitorFiles();
      }
    })
    .catch((error: unknown) => {
      capacitorCacheWritable = false;
      console.warn('[platform] tile cache write failed', error);
    });
  await capacitorWrites;
  return buffer;
};

/** Native cached-file transport; undefined on the web, where WorldTerrain keeps its Cache API transport. */
export function createTileTransport(): TileTransport | undefined {
  const runtime = detectRuntime();
  if (runtime === 'tauri') return tauriTransport;
  return runtime === 'capacitor' ? capacitorTransport : undefined;
}

export interface TileHostTarget {
  postMessage(message: unknown, transfer?: Transferable[]): void;
  addEventListener(type: 'message', listener: (event: MessageEvent) => void): void;
  removeEventListener(type: 'message', listener: (event: MessageEvent) => void): void;
}

interface TileRequestPayload {
  type: 'vectorfs:tile_request';
  id: number;
  url: string;
}

interface TileCancelPayload {
  type: 'vectorfs:tile_cancel';
  id: number;
}

interface TileResponsePayload {
  type: 'vectorfs:tile_response';
  id: number;
  data?: ArrayBuffer;
  error?: string;
}

const isTileRequest = (value: unknown): value is TileRequestPayload =>
  typeof value === 'object' &&
  value !== null &&
  (value as Partial<TileRequestPayload>).type === 'vectorfs:tile_request' &&
  typeof (value as Partial<TileRequestPayload>).id === 'number' &&
  typeof (value as Partial<TileRequestPayload>).url === 'string';

const isTileCancel = (value: unknown): value is TileCancelPayload =>
  typeof value === 'object' &&
  value !== null &&
  (value as Partial<TileCancelPayload>).type === 'vectorfs:tile_cancel' &&
  typeof (value as Partial<TileCancelPayload>).id === 'number';

const isTileResponse = (value: unknown): value is TileResponsePayload =>
  typeof value === 'object' &&
  value !== null &&
  (value as Partial<TileResponsePayload>).type === 'vectorfs:tile_response' &&
  typeof (value as Partial<TileResponsePayload>).id === 'number';

/**
 * Hosts native tile transport requests on the main thread for a DedicatedWorker or MessagePort.
 * Returns an unbind callback to stop handling requests and abort any in-flight requests.
 */
export function attachTileHost(
  target: TileHostTarget,
  transport: TileTransport = createTileTransport() ?? (async () => undefined),
): () => void {
  const activeControllers = new Map<number, AbortController>();

  const onMessage = (event: MessageEvent) => {
    if (isTileCancel(event.data)) {
      const controller = activeControllers.get(event.data.id);
      if (controller) {
        controller.abort();
        activeControllers.delete(event.data.id);
      }
      return;
    }

    if (!isTileRequest(event.data)) return;
    const { id, url } = event.data;
    const controller = new AbortController();
    activeControllers.set(id, controller);

    transport(url, controller.signal)
      .then((data) => {
        if (controller.signal.aborted) return;
        if (data) target.postMessage({ type: 'vectorfs:tile_response', id, data }, [data]);
        else target.postMessage({ type: 'vectorfs:tile_response', id });
      })
      .catch((error: unknown) => {
        if (controller.signal.aborted) return;
        target.postMessage({
          type: 'vectorfs:tile_response',
          id,
          error: error instanceof Error ? error.message : String(error),
        });
      })
      .finally(() => {
        activeControllers.delete(id);
      });
  };

  target.addEventListener('message', onMessage);
  return () => {
    target.removeEventListener('message', onMessage);
    for (const controller of activeControllers.values()) {
      controller.abort();
    }
    activeControllers.clear();
  };
}

export interface WorkerTileTransportOptions {
  target?: TileHostTarget;
  enabled?: boolean;
}

/**
 * Creates a worker-safe TileTransport that delegates fetching across postMessage to the host thread.
 * When enabled is false, returns undefined to use CacheStorage.
 * In a DedicatedWorker, globals like window.__TAURI_INTERNALS__ and Capacitor are absent,
 * so the caller should pass enabled: true (or nativeTiles) explicitly based on main thread initialization.
 */
export function createWorkerTileTransport(
  targetOrOptions?: TileHostTarget | WorkerTileTransportOptions | boolean,
  explicitEnabled?: boolean,
): TileTransport | undefined {
  let target: TileHostTarget;
  let enabled: boolean;

  if (typeof targetOrOptions === 'boolean') {
    enabled = targetOrOptions;
    target = globalThis as unknown as TileHostTarget;
  } else if (typeof explicitEnabled === 'boolean') {
    enabled = explicitEnabled;
    target = (targetOrOptions as TileHostTarget) ?? (globalThis as unknown as TileHostTarget);
  } else if (targetOrOptions && typeof targetOrOptions === 'object' && 'enabled' in targetOrOptions) {
    enabled = (targetOrOptions as WorkerTileTransportOptions).enabled ?? true;
    target =
      (targetOrOptions as WorkerTileTransportOptions).target ?? (globalThis as unknown as TileHostTarget);
  } else if (targetOrOptions) {
    target = targetOrOptions as TileHostTarget;
    enabled = true;
  } else {
    target = globalThis as unknown as TileHostTarget;
    enabled = true;
  }

  if (!enabled) return undefined;

  let nextId = 1;
  const pending = new Map<
    number,
    {
      resolve: (value: ArrayBuffer | undefined) => void;
      reject: (reason?: unknown) => void;
    }
  >();

  const onMessage = (event: MessageEvent) => {
    if (!isTileResponse(event.data)) return;
    const { id, data, error } = event.data;
    const task = pending.get(id);
    if (!task) return;
    pending.delete(id);
    if (error !== undefined) task.reject(new Error(error));
    else task.resolve(data);
  };

  target.addEventListener('message', onMessage);

  return async (url: string, signal: AbortSignal) => {
    tileCachePath(url);
    if (signal.aborted) throw signal.reason;

    const id = nextId++;
    return new Promise<ArrayBuffer | undefined>((resolve, reject) => {
      const abort = () => {
        pending.delete(id);
        target.postMessage({ type: 'vectorfs:tile_cancel', id });
        reject(signal.reason);
      };
      signal.addEventListener('abort', abort, { once: true });

      pending.set(id, {
        resolve: (val) => {
          signal.removeEventListener('abort', abort);
          resolve(val);
        },
        reject: (err) => {
          signal.removeEventListener('abort', abort);
          reject(err);
        },
      });

      target.postMessage({ type: 'vectorfs:tile_request', id, url });
    });
  };
}
