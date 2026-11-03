import { clamp, DEG, smoothstep, unit, type Vec3 } from '../physics/math';
import { WGS84_A, WGS84_E2 } from '../physics/geodesy';
import type { TerrainSample, TerrainSampler } from '../physics/types';
import type { Runway } from './airports';

const TILE_SIZE = 256;
/** Finest Terrarium level used by contact physics; about 9.5 m per pixel at the equator. */
export const CONTACT_ZOOM = 14;
/** Coarsest level still counted as real local DEM rather than a parent approximation. */
const DEM_ZOOM = 12;
const MAX_MERCATOR_LAT = 1.4844222297453324;
const FETCH_CONCURRENCY = 8;
const FETCH_TIMEOUT_MS = 12000;
const RETRY_BASE_MS = 4000;
const RETRY_MAX_MS = 120000;
const CACHE_NAME = 'vectorfs-terrarium-v1';
const CACHE_ENTRY_LIMIT = 512;
const CACHE_TILE_BYTE_LIMIT = 1024 * 1024;
const DEFAULT_URL = 'https://elevation-tiles-prod.s3.amazonaws.com/terrarium/{z}/{x}/{y}.png';
const PREPARE_RINGS: readonly (readonly [zoom: number, radius: number])[] = [
  [CONTACT_ZOOM, 2],
  [11, 1],
  [8, 1],
  [5, 1],
];
const OVERRUN = 45;
const SHOULDER = 10;
const PATCH_BLEND = 120;
const FRICTION = { asphalt: 0.78, grass: 0.42, water: 0.08 } as const;

/** Fetches raw tile bytes; replaceable for native shells. Returns undefined for a tile the source does not have. */
export type TileTransport = (url: string, signal: AbortSignal) => Promise<ArrayBuffer | undefined>;
/** Decodes an encoded Terrarium image into 256x256 RGBA bytes. */
export type TileDecoder = (bytes: ArrayBuffer) => Promise<Uint8ClampedArray>;

export interface LocalTestRegion {
  lat: number;
  lon: number;
  radius: number;
}

export interface WorldTerrainOptions {
  /** 'local-test' swaps the remote DEM for an original synthetic region, labelled as such in status and tile keys. */
  source?: 'terrarium' | 'local-test';
  testRegion?: LocalTestRegion;
  urlTemplate?: string;
  transport?: TileTransport;
  decoder?: TileDecoder;
  /** Base URL of public/assets; required inside workers, where the document base is unavailable. */
  assetBase?: string;
  geoidBytes?: ArrayBuffer;
  maxTiles?: number;
}

interface Tile {
  key: number;
  name: string;
  z: number;
  x: number;
  y: number;
  heights: Float32Array;
  used: number;
}
interface QueuedTile {
  key: number;
  z: number;
  x: number;
  y: number;
  resolve: (tile: Tile | undefined) => void;
}
interface Failure {
  attempts: number;
  retryAt: number;
  absent: boolean;
}
interface Geoid {
  width: number;
  height: number;
  offset: number;
  scale: number;
  values: Uint16Array;
}

interface RunwayPatch {
  hash: string;
  lat: number;
  lon: number;
  metresLat: number;
  metresLon: number;
  alongEast: number;
  alongNorth: number;
  length: number;
  halfWidth: number;
  h0: number;
  h1: number;
  minLat: number;
  maxLat: number;
  minLon: number;
  maxLon: number;
}

export const tileKey = (z: number, x: number, y: number) => z * 0x40000000 + x * 0x8000 + y;
const mercatorU = (lon: number) => ((((lon + Math.PI) / (2 * Math.PI)) % 1) + 1) % 1;
const mercatorV = (lat: number) =>
  clamp(0.5 - Math.asinh(Math.tan(clamp(lat, -MAX_MERCATOR_LAT, MAX_MERCATOR_LAT))) / (2 * Math.PI), 0, 1);
const inverseMercatorV = (v: number) => Math.atan(Math.sinh(Math.PI * (1 - 2 * v)));

function fnv1a(text: string): string {
  let hash = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) {
    hash ^= text.charCodeAt(i);
    hash = Math.imul(hash, 0x01000193);
  }
  return (hash >>> 0).toString(16).padStart(8, '0');
}

/** Parses a GeographicLib 16-bit binary PGM, keeping the published quantisation. */
export function parseGeoidPgm(bytes: ArrayBuffer): Geoid {
  const raw = new Uint8Array(bytes);
  let position = 0,
    offset = Number.NaN,
    scale = Number.NaN;
  const tokens: number[] = [];
  const magic = String.fromCharCode(raw[0] ?? 0, raw[1] ?? 0);
  if (magic !== 'P5') throw new Error('Geoid grid is not a binary PGM');
  position = 2;
  while (tokens.length < 3 && position < raw.length) {
    let end = position;
    while (end < raw.length && raw[end] !== 10) end++;
    const line = String.fromCharCode(...raw.subarray(position, end));
    position = end + 1;
    if (line.startsWith('#')) {
      const [, name, value] = line.split(/\s+/);
      if (name === 'Offset') offset = Number(value);
      if (name === 'Scale') scale = Number(value);
    } else if (line.trim()) tokens.push(...line.trim().split(/\s+/).map(Number));
  }
  const [width, height, maximum] = tokens;
  if (!width || !height || maximum !== 65535 || !Number.isFinite(offset) || !Number.isFinite(scale))
    throw new Error('Geoid grid header is invalid');
  if (raw.length - position < width * height * 2) throw new Error('Geoid grid is truncated');
  const view = new DataView(bytes, position),
    values = new Uint16Array(width * height);
  for (let i = 0; i < values.length; i++) values[i] = view.getUint16(i * 2, false);
  return { width, height, offset, scale, values };
}

/** Catmull-Rom cubic through four samples. */
const cubic = (a: number, b: number, c: number, d: number, t: number) =>
  b + 0.5 * t * (c - a + t * (2 * a - 5 * b + 4 * c - d + t * (3 * (b - c) + d - a)));

export async function decodeTerrariumImage(bytes: ArrayBuffer): Promise<Uint8ClampedArray> {
  const bitmap = await createImageBitmap(new Blob([bytes], { type: 'image/png' }), {
    premultiplyAlpha: 'none',
    colorSpaceConversion: 'none',
  });
  try {
    const canvas = new OffscreenCanvas(bitmap.width, bitmap.height);
    const context = canvas.getContext('2d', { willReadFrequently: true });
    if (!context) throw new Error('2D canvas unavailable for terrain decode');
    context.drawImage(bitmap, 0, 0);
    return context.getImageData(0, 0, bitmap.width, bitmap.height).data;
  } finally {
    bitmap.close();
  }
}

async function defaultTransport(url: string, signal: AbortSignal): Promise<ArrayBuffer | undefined> {
  const cache =
    typeof caches === 'undefined' ? undefined : await caches.open(CACHE_NAME).catch(() => undefined);
  const hit = await cache?.match(url);
  if (hit) return hit.arrayBuffer();
  const response = await fetch(url, { signal, mode: 'cors', credentials: 'omit' });
  if (response.status === 404 || response.status === 403) return undefined;
  if (!response.ok) throw new Error(`Terrain HTTP ${response.status}`);
  const bytes = await response.arrayBuffer();
  if (cache && bytes.byteLength <= CACHE_TILE_BYTE_LIMIT) {
    try {
      await cache.put(url, new Response(bytes, { headers: { 'content-type': 'image/png' } }));
      const keys = await cache.keys();
      await Promise.all(
        keys.slice(0, Math.max(0, keys.length - CACHE_ENTRY_LIMIT)).map((key) => cache.delete(key)),
      );
    } catch {
      /* Storage eviction and private browsing must not interrupt an acquired tile. */
    }
  }
  return bytes;
}

/** Original synthetic relief: never presented as surveyed elevation. */
function testRelief(region: LocalTestRegion, lat: number, lon: number): number {
  const x = (lon - region.lon) * Math.cos(region.lat) * WGS84_A,
    y = (lat - region.lat) * WGS84_A;
  const ridge = 1 - Math.abs(Math.sin(x / 5200 + 0.6 * Math.sin(y / 7100)));
  const valley = smoothstep(2500, 16000, Math.hypot(x, y));
  return (
    260 +
    valley *
      (520 * ridge * ridge + 140 * Math.sin(y / 2300) * Math.cos(x / 3100) + 40 * Math.sin((x + y) / 690))
  );
}

/**
 * Shared elevation model for physics and rendering. Terrarium heights are EGM96-referenced,
 * so every consumer goes through the same MSL-to-ellipsoid conversion and runway patches.
 */
export class WorldTerrain implements TerrainSampler {
  private readonly tiles = new Map<number, Tile>();
  private readonly pending = new Map<number, Promise<Tile | undefined>>();
  private readonly failures = new Map<number, Failure>();
  private readonly pinned = new Set<number>();
  private readonly queue: QueuedTile[] = [];
  private readonly patches: RunwayPatch[] = [];
  private readonly abort = new AbortController();
  private readonly maxTiles: number;
  private readonly urlTemplate: string;
  private readonly transport: TileTransport;
  private readonly decoder: TileDecoder;
  private readonly source: 'terrarium' | 'local-test';
  private readonly testRegion: LocalTestRegion;
  private geoidGrid: Geoid | undefined;
  private active = 0;
  private clock = 0;
  private failedRequests = 0;
  private lastFailure = '';
  private patchSetHash = '';
  private heldMsl = Number.NaN;
  private heldName = '';
  private hitTile: Tile | undefined;
  private hitWeight = 0;
  private hitSurface: 'asphalt' | 'grass' | undefined;
  private hitDem = Number.NaN;
  private phase = 'Terrain not initialised';
  /** Increments whenever patches alter the surface, so render tiles can be rebuilt. */
  revision = 0;

  constructor(private readonly options: WorldTerrainOptions = {}) {
    this.source = options.source ?? 'terrarium';
    this.testRegion = options.testRegion ?? { lat: 43.6 * DEG, lon: -110.74 * DEG, radius: 0.012 };
    this.maxTiles = options.maxTiles ?? 512;
    this.urlTemplate = options.urlTemplate ?? DEFAULT_URL;
    this.transport = options.transport ?? defaultTransport;
    this.decoder = options.decoder ?? decodeTerrariumImage;
  }

  get status(): string {
    const label =
      this.source === 'local-test'
        ? 'LOCAL TEST REGION (synthetic relief, not real-world elevation)'
        : 'Terrarium DEM';
    const offline = this.lastFailure ? `; remote terrain degraded: ${this.lastFailure}` : '';
    return `${this.phase}; ${label}; ${this.tiles.size} tiles cached; ${this.queue.length + this.active} loading${offline}`;
  }

  /** True while the fetch backlog is deep enough that background consumers should defer. */
  get saturated(): boolean {
    return this.queue.length > 48;
  }

  async initialize(): Promise<void> {
    if (this.geoidGrid) return;
    this.phase = 'Loading EGM96 geoid';
    const bytes = this.options.geoidBytes ?? (await this.fetchGeoid());
    this.geoidGrid = parseGeoidPgm(bytes);
    this.phase = 'Terrain initialised';
  }

  private async fetchGeoid(): Promise<ArrayBuffer> {
    const base =
      this.options.assetBase ?? new URL(`${import.meta.env.BASE_URL}assets/`, globalThis.location.href).href;
    const response = await fetch(new URL('geoid-egm96-15.pgm', base));
    if (!response.ok) throw new Error(`EGM96 geoid grid unavailable (HTTP ${response.status})`);
    return response.arrayBuffer();
  }

  /** Loads the surroundings of a point. Resolves even if remote data fails; status and ready() report the outcome. */
  async prepare(lat: number, lon: number): Promise<void> {
    this.pinned.clear();
    const loads: Promise<Tile | undefined>[] = [];
    const u = mercatorU(lon),
      v = mercatorV(lat);
    for (const [zoom, radius] of PREPARE_RINGS) {
      const n = 2 ** zoom,
        cx = Math.floor(u * n),
        cy = Math.floor(v * n);
      for (let dy = -radius; dy <= radius; dy++)
        for (let dx = -radius; dx <= radius; dx++) {
          const y = cy + dy;
          if (y < 0 || y >= n) continue;
          const x = (cx + dx + n) % n;
          this.pinned.add(tileKey(zoom, x, y));
          loads.push(this.loadTile(zoom, x, y, true));
        }
    }
    await Promise.all(loads);
    this.phase = this.ready(lat, lon) ? 'Terrain ready' : 'Terrain unavailable at aircraft';
  }

  /** Registers a runway in the elevation model. Reciprocal ends share one patch. */
  patchRunway(runway: Runway): void {
    const forward =
      runway.lat < runway.endLat || (runway.lat === runway.endLat && runway.lon <= runway.endLon);
    const hash = fnv1a(
      JSON.stringify(
        forward
          ? [
              runway.lat,
              runway.lon,
              runway.endLat,
              runway.endLon,
              runway.elevation,
              runway.endElevation,
              runway.width,
            ]
          : [
              runway.endLat,
              runway.endLon,
              runway.lat,
              runway.lon,
              runway.endElevation,
              runway.elevation,
              runway.width,
            ],
      ),
    );
    if (this.patches.some((patch) => patch.hash === hash)) return;
    const middle = (runway.lat + runway.endLat) / 2,
      w = 1 - WGS84_E2 * Math.sin(middle) ** 2;
    const metresLat = (WGS84_A * (1 - WGS84_E2)) / w ** 1.5,
      metresLon = (WGS84_A / Math.sqrt(w)) * Math.cos(middle);
    const east = (runway.endLon - runway.lon) * metresLon,
      north = (runway.endLat - runway.lat) * metresLat;
    const length = Math.hypot(east, north),
      reach = PATCH_BLEND + OVERRUN + runway.width / 2 + SHOULDER;
    this.patches.push({
      hash,
      lat: runway.lat,
      lon: runway.lon,
      metresLat,
      metresLon,
      alongEast: east / length,
      alongNorth: north / length,
      length,
      halfWidth: runway.width / 2,
      h0: runway.elevation,
      h1: runway.endElevation,
      minLat: Math.min(runway.lat, runway.endLat) - reach / metresLat,
      maxLat: Math.max(runway.lat, runway.endLat) + reach / metresLat,
      minLon: Math.min(runway.lon, runway.endLon) - reach / metresLon,
      maxLon: Math.max(runway.lon, runway.endLon) + reach / metresLon,
    });
    this.patchSetHash = fnv1a(
      this.patches
        .map((patch) => patch.hash)
        .toSorted()
        .join(),
    );
    this.revision++;
  }

  geoid(lat: number, lon: number): number {
    const grid = this.geoidGrid;
    if (!grid) throw new Error('WorldTerrain.initialize() must complete before geoid()');
    const { width, height, values } = grid;
    const fx = (((((lon * 180) / Math.PI) % 360) + 360) % 360) * 4,
      fy = clamp((90 - (lat * 180) / Math.PI) * 4, 0, height - 1);
    const x1 = Math.floor(fx),
      y1 = Math.min(Math.floor(fy), height - 2),
      tx = fx - x1,
      ty = fy - y1;
    const row = (y: number) => {
      const r = clamp(y, 0, height - 1) * width;
      return cubic(
        values[r + ((x1 + width - 1) % width)]!,
        values[r + (x1 % width)]!,
        values[r + ((x1 + 1) % width)]!,
        values[r + ((x1 + 2) % width)]!,
        tx,
      );
    };
    return grid.offset + grid.scale * cubic(row(y1 - 1), row(y1), row(y1 + 1), row(y1 + 2), ty);
  }

  ready(lat: number, lon: number): boolean {
    if (!this.geoidGrid) return false;
    this.resolve(lat, lon, CONTACT_ZOOM);
    if (this.hitWeight >= 1) return true;
    const tile = this.hitTile;
    if (tile && tile.z === CONTACT_ZOOM) return true;
    this.requestContactTile(lat, lon);
    return false;
  }

  sample(lat: number, lon: number): TerrainSample {
    const undulation = this.geoid(lat, lon);
    const resolved = this.resolve(lat, lon, CONTACT_ZOOM);
    const tile = this.hitTile,
      weight = this.hitWeight,
      surface = this.hitSurface,
      dem = this.hitDem;
    if (Number.isNaN(resolved)) return this.unresolvedSample(lat, lon, undulation);
    if (!tile || tile.z < CONTACT_ZOOM) this.requestContactTile(lat, lon);
    this.heldMsl = resolved;
    this.heldName = tile?.name ?? 'patch';
    const water = surface === undefined && dem <= 0;
    const kind = surface ?? (water ? 'water' : 'grass');
    return {
      heightEllipsoid: resolved + undulation,
      heightMsl: resolved,
      normal: this.surfaceNormal(lat, lon, resolved),
      friction: FRICTION[kind],
      surface: kind,
      quality:
        weight >= 1
          ? 'patched'
          : !tile
            ? 'stale'
            : weight > 0
              ? 'patched'
              : tile.z >= DEM_ZOOM
                ? 'dem'
                : 'parent',
      tileKey: tile?.name ?? 'patch',
      patchHash: this.patchSetHash,
    };
  }

  /** Ellipsoidal surface height using data at or below `zoom`; NaN if nothing covers the point. */
  surfaceEllipsoid(lat: number, lon: number, zoom = CONTACT_ZOOM): number {
    return this.resolve(lat, lon, zoom) + this.geoid(lat, lon);
  }

  /**
   * Ellipsoidal height grid for one Web Mercator tile. Vertices are exact samples of the physics
   * surface at that level. Uncovered vertices report mean sea level for display only; contact never sees them.
   */
  async tileHeights(x: number, y: number, level: number, size: number): Promise<Float32Array> {
    const zoom = Math.min(level, CONTACT_ZOOM),
      shift = level - zoom,
      sx = x >> shift,
      sy = y >> shift,
      n = 2 ** zoom;
    const neighbours: Promise<Tile | undefined>[] = [this.loadTile(zoom, sx, sy, false)];
    for (const [dx, dy] of [
      [1, 0],
      [-1, 0],
      [0, 1],
      [0, -1],
    ] as const) {
      const ny = sy + dy;
      if (ny >= 0 && ny < n) neighbours.push(this.loadTile(zoom, (sx + dx + n) % n, ny, false));
    }
    await Promise.all(neighbours);
    const heights = new Float32Array(size * size),
      span = 2 ** level;
    for (let j = 0; j < size; j++) {
      const lat = inverseMercatorV((y + j / (size - 1)) / span);
      for (let i = 0; i < size; i++) {
        const lon = ((x + i / (size - 1)) / span) * 2 * Math.PI - Math.PI,
          height = this.resolve(lat, lon, zoom);
        heights[j * size + i] = (Number.isNaN(height) ? 0 : height) + this.geoid(lat, lon);
      }
    }
    return heights;
  }

  dispose(): void {
    this.abort.abort();
    for (const item of this.queue.splice(0)) item.resolve(undefined);
    this.tiles.clear();
  }

  private unresolvedSample(lat: number, lon: number, undulation: number): TerrainSample {
    this.requestContactTile(lat, lon);
    const known = Number.isFinite(this.heldMsl);
    const height = known ? this.heldMsl : Number.NEGATIVE_INFINITY;
    return {
      heightEllipsoid: height + undulation,
      heightMsl: height,
      normal: this.localUp(lat, lon),
      friction: FRICTION.grass,
      surface: 'grass',
      quality: 'stale',
      tileKey: known ? this.heldName : 'unavailable',
      patchHash: this.patchSetHash,
    };
  }

  private requestContactTile(lat: number, lon: number): void {
    const n = 2 ** CONTACT_ZOOM,
      x = Math.floor(mercatorU(lon) * n),
      y = Math.min(n - 1, Math.floor(mercatorV(lat) * n));
    const key = tileKey(CONTACT_ZOOM, x, y);
    if (this.tiles.has(key) || this.pending.has(key)) return;
    void this.loadTile(CONTACT_ZOOM, x, y, true);
  }

  private localUp(lat: number, lon: number): Vec3 {
    const c = Math.cos(lat);
    return [c * Math.cos(lon), c * Math.sin(lon), Math.sin(lat)];
  }

  private surfaceNormal(lat: number, lon: number, centre: number): Vec3 {
    const up = this.localUp(lat, lon),
      step = 8;
    const w = 1 - WGS84_E2 * Math.sin(lat) ** 2,
      metresLat = (WGS84_A * (1 - WGS84_E2)) / w ** 1.5,
      metresLon = (WGS84_A / Math.sqrt(w)) * Math.max(Math.cos(lat), 1e-3);
    const slope = (dLat: number, dLon: number) => {
      const plus = this.resolve(lat + dLat, lon + dLon, CONTACT_ZOOM),
        minus = this.resolve(lat - dLat, lon - dLon, CONTACT_ZOOM);
      if (Number.isNaN(plus) || Number.isNaN(minus))
        return Number.isNaN(plus)
          ? Number.isNaN(minus)
            ? 0
            : (centre - minus) / step
          : (plus - centre) / step;
      return (plus - minus) / (2 * step);
    };
    const dEast = slope(0, step / metresLon),
      dNorth = slope(step / metresLat, 0);
    const sl = Math.sin(lon),
      cl = Math.cos(lon),
      sp = Math.sin(lat),
      cp = Math.cos(lat);
    return unit([
      up[0] + dEast * sl + dNorth * sp * cl,
      up[1] - dEast * cl + dNorth * sp * sl,
      up[2] - dNorth * cp,
    ]);
  }

  /** Blended MSL height from DEM and patches. NaN if neither covers the point. Results land in the hit fields. */
  private resolve(lat: number, lon: number, zoom: number): number {
    const dem = this.demHeight(mercatorU(lon), mercatorV(lat), zoom);
    this.hitDem = dem;
    this.hitWeight = 0;
    this.hitSurface = undefined;
    let weight = 0,
      weighted = 0,
      total = 0;
    for (const patch of this.patches) {
      if (lat < patch.minLat || lat > patch.maxLat || lon < patch.minLon || lon > patch.maxLon) continue;
      const east = (lon - patch.lon) * patch.metresLon,
        north = (lat - patch.lat) * patch.metresLat;
      const along = east * patch.alongEast + north * patch.alongNorth,
        across = Math.abs(east * patch.alongNorth - north * patch.alongEast);
      const beyond = Math.max(0, -OVERRUN - along, along - patch.length - OVERRUN),
        outside = Math.max(0, across - patch.halfWidth - SHOULDER);
      const w = 1 - smoothstep(0, PATCH_BLEND, Math.hypot(beyond, outside));
      if (w <= 0) continue;
      const height = patch.h0 + (patch.h1 - patch.h0) * clamp(along / patch.length, 0, 1);
      weighted += w * height;
      total += w;
      if (w > weight) weight = w;
      if (across <= patch.halfWidth && along >= -OVERRUN && along <= patch.length + OVERRUN)
        this.hitSurface = 'asphalt';
      else this.hitSurface ??= 'grass';
    }
    this.hitWeight = weight;
    if (total === 0) return dem;
    const runway = weighted / total;
    return Number.isNaN(dem) ? runway : dem + (runway - dem) * weight;
  }

  /** Bilinear interpolation over pixel centres of the finest loaded tile at or below `zoom`. */
  private demHeight(u: number, v: number, zoom: number): number {
    for (let z = zoom; z >= 0; z--) {
      const n = 2 ** z,
        tile = this.tiles.get(tileKey(z, Math.floor(u * n), Math.min(n - 1, Math.floor(v * n))));
      if (!tile) continue;
      tile.used = ++this.clock;
      this.hitTile = tile;
      const gx = u * n * TILE_SIZE - 0.5,
        gy = v * n * TILE_SIZE - 0.5,
        x0 = Math.floor(gx),
        y0 = Math.floor(gy),
        tx = gx - x0,
        ty = gy - y0;
      const a = this.texel(tile, x0, y0),
        b = this.texel(tile, x0 + 1, y0),
        c = this.texel(tile, x0, y0 + 1),
        d = this.texel(tile, x0 + 1, y0 + 1);
      return (a + (b - a) * tx) * (1 - ty) + (c + (d - c) * tx) * ty;
    }
    this.hitTile = undefined;
    return Number.NaN;
  }

  /** Reads a global pixel; a missing neighbour clamps to the edge of the anchoring tile. */
  private texel(anchor: Tile, px: number, py: number): number {
    const ax = anchor.x * TILE_SIZE,
      ay = anchor.y * TILE_SIZE,
      lx = px - ax,
      ly = py - ay;
    if (lx >= 0 && lx < TILE_SIZE && ly >= 0 && ly < TILE_SIZE) return anchor.heights[ly * TILE_SIZE + lx]!;
    const n = 2 ** anchor.z,
      ny = Math.floor(py / TILE_SIZE);
    if (ny >= 0 && ny < n) {
      const neighbour = this.tiles.get(tileKey(anchor.z, ((Math.floor(px / TILE_SIZE) % n) + n) % n, ny));
      if (neighbour)
        return neighbour.heights[
          (py - ny * TILE_SIZE) * TILE_SIZE + (px - Math.floor(px / TILE_SIZE) * TILE_SIZE)
        ]!;
    }
    return anchor.heights[clamp(ly, 0, TILE_SIZE - 1) * TILE_SIZE + clamp(lx, 0, TILE_SIZE - 1)]!;
  }

  private loadTile(z: number, x: number, y: number, urgent: boolean): Promise<Tile | undefined> {
    const key = tileKey(z, x, y),
      existing = this.tiles.get(key);
    if (existing) return Promise.resolve(existing);
    const running = this.pending.get(key);
    if (running) return running;
    const failure = this.failures.get(key);
    if (failure && (failure.absent || performance.now() < failure.retryAt)) return Promise.resolve(undefined);
    const promise = new Promise<Tile | undefined>((resolve) => {
      const item = { key, z, x, y, resolve };
      if (urgent) this.queue.unshift(item);
      else this.queue.push(item);
    });
    this.pending.set(key, promise);
    this.pump();
    return promise;
  }

  private pump(): void {
    while (this.active < FETCH_CONCURRENCY && this.queue.length > 0 && !this.abort.signal.aborted) {
      const item = this.queue.shift()!;
      this.active++;
      void this.acquire(item).then((tile) => {
        this.active--;
        this.pending.delete(item.key);
        item.resolve(tile);
        this.pump();
      });
    }
  }

  private async acquire({ key, z, x, y }: QueuedTile): Promise<Tile | undefined> {
    try {
      const heights =
        this.source === 'local-test' ? this.syntheticTile(z, x, y) : await this.remoteTile(z, x, y);
      if (!heights) {
        this.failures.set(key, { attempts: 1, retryAt: Number.POSITIVE_INFINITY, absent: true });
        return undefined;
      }
      this.failures.delete(key);
      this.lastFailure = '';
      const prefix = this.source === 'local-test' ? 'local-test:' : '';
      const tile: Tile = { key, name: `${prefix}${z}/${x}/${y}`, z, x, y, heights, used: ++this.clock };
      this.tiles.set(key, tile);
      this.evict();
      return tile;
    } catch (error) {
      const attempts = (this.failures.get(key)?.attempts ?? 0) + 1;
      this.failures.set(key, {
        attempts,
        retryAt: performance.now() + Math.min(RETRY_MAX_MS, RETRY_BASE_MS * 2 ** (attempts - 1)),
        absent: false,
      });
      this.failedRequests++;
      this.lastFailure = `${this.failedRequests} failed requests, last: ${error instanceof Error ? error.message : String(error)}`;
      return undefined;
    }
  }

  private async remoteTile(z: number, x: number, y: number): Promise<Float32Array | undefined> {
    const url = this.urlTemplate
      .replace('{z}', String(z))
      .replace('{x}', String(x))
      .replace('{y}', String(y));
    const bytes = await this.transport(
      url,
      AbortSignal.any([this.abort.signal, AbortSignal.timeout(FETCH_TIMEOUT_MS)]),
    );
    if (!bytes) return undefined;
    const rgba = await this.decoder(bytes);
    if (rgba.length !== TILE_SIZE * TILE_SIZE * 4)
      throw new Error(`Terrain tile ${z}/${x}/${y} has unexpected size`);
    const heights = new Float32Array(TILE_SIZE * TILE_SIZE);
    for (let i = 0; i < heights.length; i++)
      heights[i] = rgba[i * 4]! * 256 + rgba[i * 4 + 1]! + rgba[i * 4 + 2]! / 256 - 32768;
    return heights;
  }

  private syntheticTile(z: number, x: number, y: number): Float32Array | undefined {
    const region = this.testRegion,
      n = 2 ** z * TILE_SIZE;
    const north = inverseMercatorV(y / 2 ** z),
      south = inverseMercatorV((y + 1) / 2 ** z);
    const west = (x / 2 ** z) * 2 * Math.PI - Math.PI,
      east = ((x + 1) / 2 ** z) * 2 * Math.PI - Math.PI;
    if (
      south > region.lat + region.radius ||
      north < region.lat - region.radius ||
      west > region.lon + region.radius / Math.cos(region.lat) ||
      east < region.lon - region.radius / Math.cos(region.lat)
    )
      return undefined;
    const heights = new Float32Array(TILE_SIZE * TILE_SIZE);
    for (let j = 0; j < TILE_SIZE; j++) {
      const lat = inverseMercatorV((y * TILE_SIZE + j + 0.5) / n);
      for (let i = 0; i < TILE_SIZE; i++)
        heights[j * TILE_SIZE + i] = testRelief(
          region,
          lat,
          ((x * TILE_SIZE + i + 0.5) / n) * 2 * Math.PI - Math.PI,
        );
    }
    return heights;
  }

  private evict(): void {
    while (this.tiles.size > this.maxTiles) {
      let oldest: Tile | undefined;
      for (const tile of this.tiles.values())
        if (!this.pinned.has(tile.key) && (!oldest || tile.used < oldest.used)) oldest = tile;
      if (!oldest) return;
      this.tiles.delete(oldest.key);
    }
  }
}
