// Independent mesh interpolation, elevation alignment and imagery failover checks.
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import type { Mesh } from 'three';
import { beforeAll, describe, expect, it } from 'vitest';
import { fromECEF, toECEF } from '../../src/physics/geodesy';
import { add, scale, sub, type Vec3 } from '../../src/physics/math';
import { AIRPORTS, findAirport, type Airport, type Runway } from '../../src/world/airports';
import { WorldTerrain } from '../../src/world/terrain';
import { FAILOVER_THRESHOLD, IMAGERY, ImageryFailover } from '../../src/renderer/imagery';
import { paintQuad, runwayFrame, surfaceStrip, SURFACE_COLUMNS } from '../../src/renderer/runwayGeometry';
import { tileGrid } from '../../src/renderer/terrainProvider';
import { gridOffset, TerrainProxy } from '../../src/renderer/terrainProxy';

const REPO = resolve(import.meta.dirname, '../..');
const GATE = 0.05;
const TILE = 256;
const percentile = (values: number[], p: number) =>
  values.toSorted((a, b) => a - b)[Math.min(values.length - 1, Math.floor(values.length * p))]!;

/** Original rough relief with per-pixel noise at contact zoom, so triangulation error is not hidden by smooth ground. */
function reliefAt(px: number, py: number, z: number): number {
  const u = px / (TILE * 2 ** z),
    v = py / (TILE * 2 ** z),
    s = 2 ** 14 * TILE;
  const smooth =
    1900 + 60 * Math.sin((u * s) / 1900) * Math.cos((v * s) / 1300) + 9 * Math.sin(((u + v) * s) / 90);
  if (z < 14) return smooth;
  const seed = Math.imul(px | 0, 73856093) ^ Math.imul(py | 0, 19349663),
    hash = (Math.imul(seed ^ (seed >>> 13), 1274126177) >>> 0) / 2 ** 32;
  return smooth + (hash - 0.5) * 0.8;
}

/** Terrarium tile source; encoding rounds heights to 1/256 m exactly as the real format does. */
const roughTerrain = (geoidBytes: ArrayBuffer) =>
  new WorldTerrain({
    geoidBytes,
    urlTemplate: '{z}/{x}/{y}',
    maxTiles: 4096,
    transport: async (url) => new TextEncoder().encode(url).buffer as ArrayBuffer,
    decoder: async (bytes) => {
      const [z, x, y] = new TextDecoder().decode(bytes).split('/').map(Number) as [number, number, number],
        rgba = new Uint8ClampedArray(TILE * TILE * 4);
      for (let j = 0; j < TILE; j++)
        for (let i = 0; i < TILE; i++) {
          const value = Math.round((reliefAt(x * TILE + i + 0.5, y * TILE + j + 0.5, z) + 32768) * 256),
            at = (j * TILE + i) * 4;
          rgba[at] = value >> 16;
          rgba[at + 1] = (value >> 8) & 255;
          rgba[at + 2] = value & 255;
          rgba[at + 3] = 255;
        }
      return rgba;
    },
  });

const airport = (code: string): Airport => {
  const found = findAirport(code);
  if (!found) throw new Error(`${code} is missing from the airport set`);
  return found;
};

const longest = (field: Airport) =>
  field.runways.reduce((best, runway) => (runway.length > best.length ? runway : best));

function prepared(geoidBytes: ArrayBuffer, field: Airport): Promise<WorldTerrain> {
  const terrain = roughTerrain(geoidBytes);
  return terrain.initialize().then(async () => {
    for (const runway of field.runways) terrain.patchRunway(runway);
    const runway = longest(field);
    await terrain.prepare(runway.lat, runway.lon);
    await terrain.prepare((runway.lat + runway.endLat) / 2, (runway.lon + runway.endLon) / 2);
    await terrain.prepare(runway.endLat, runway.endLon);
    return terrain;
  });
}

/** Height of the triangle mesh over a grid cell, as metres above WGS84, by ECEF interpolation on the mesh diagonal rule. */
function meshPoint(positions: number[], runway: Runway, along: number, across: number): Vec3 {
  const rows = Math.ceil(runway.length / 10),
    stride = SURFACE_COLUMNS + 1,
    half = runway.width / 2;
  const fs = (along / runway.length) * rows,
    fk = ((across + half) / runway.width) * SURFACE_COLUMNS;
  const s = Math.min(Math.floor(fs), rows - 1),
    k = Math.min(Math.floor(fk), SURFACE_COLUMNS - 1),
    ts = fs - s,
    tk = fk - k;
  const at = (index: number): Vec3 => [
    positions[index * 3]!,
    positions[index * 3 + 1]!,
    positions[index * 3 + 2]!,
  ];
  const a = at(s * stride + k),
    b = at(s * stride + k + 1),
    c = at((s + 1) * stride + k),
    d = at((s + 1) * stride + k + 1);
  return tk + ts <= 1
    ? add(a, add(scale(sub(b, a), tk), scale(sub(c, a), ts)))
    : add(d, add(scale(sub(c, d), 1 - tk), scale(sub(b, d), 1 - ts)));
}

describe('render surface against physics', () => {
  let geoidBytes: ArrayBuffer;
  beforeAll(() => {
    const file = readFileSync(resolve(REPO, 'public/assets/geoid-egm96-15.pgm'));
    geoidBytes = file.buffer.slice(file.byteOffset, file.byteOffset + file.byteLength) as ArrayBuffer;
  });

  /** Every wheel of a tricycle aircraft, anywhere on the runway centreline region and inside its edges. */
  it.each(AIRPORTS.map((field) => field.icao))(
    '%s runway mesh stays within the gate at all gear locations',
    async (code) => {
      const field = airport(code),
        terrain = await prepared(geoidBytes, field);
      for (const runway of field.runways) {
        const { anchor, place } = runwayFrame(terrain, runway),
          { positions } = surfaceStrip(runway, place);
        let worst = 0;
        for (let along = 2; along < runway.length - 2; along += 3.7)
          for (const across of [
            -1.22,
            0,
            1.22,
            runway.width * 0.31,
            -runway.width * 0.47,
            runway.width * 0.47,
          ]) {
            const geo = fromECEF(add(anchor, meshPoint(positions, runway, along, across)));
            worst = Math.max(
              worst,
              Math.abs(geo.altitude - terrain.sample(geo.lat, geo.lon).heightEllipsoid),
            );
          }
        expect(worst, `${code} ${runway.id}`).toBeLessThanOrEqual(GATE);
      }
    },
  );

  it('long painted stripes follow the surface instead of cutting a chord under it', async () => {
    const field = airport('KJFK'),
      terrain = await prepared(geoidBytes, field),
      runway = longest(field);
    const { anchor, place } = runwayFrame(terrain, runway),
      positions: number[] = [],
      indices: number[] = [];
    paintQuad(positions, indices, place, 0, runway.length, 10, 11, 0.01);
    for (let t = 0; t < indices.length; t += 3) {
      const [a, b] = [indices[t]!, indices[t + 2]!].map((i): Vec3 => [
        positions[i * 3]!,
        positions[i * 3 + 1]!,
        positions[i * 3 + 2]!,
      ]) as [Vec3, Vec3];
      const geo = fromECEF(add(anchor, scale(add(a, b), 0.5)));
      const clearance = geo.altitude - terrain.sample(geo.lat, geo.lon).heightEllipsoid;
      expect(clearance).toBeGreaterThan(0);
      expect(clearance).toBeLessThanOrEqual(GATE);
    }
  });

  /** The proxy writes depth first, so any point above the coincident mesh would show as a hole in the runway. */
  it.each(['KJAC', 'KJFK'])('%s depth proxy never rises above the runway surface', async (code) => {
    const field = airport(code),
      terrain = await prepared(geoidBytes, field),
      runway = longest(field),
      proxy = new TerrainProxy(terrain);
    const depth = proxy.group.children[0] as Mesh;
    let checked = 0;
    for (const along of [100, runway.length / 2, runway.length - 100]) {
      const lat = runway.lat + ((runway.endLat - runway.lat) * along) / runway.length,
        lon = runway.lon + ((runway.endLon - runway.lon) * along) / runway.length;
      const focus = toECEF(lat, lon, terrain.surfaceEllipsoid(lat, lon) + 3);
      proxy.update(focus, focus, 3);
      const data = depth.geometry.getAttribute('position');
      for (let i = 0; i < data.count; i++) {
        const geo = fromECEF(add(focus, [data.getX(i), data.getY(i), data.getZ(i)])),
          surface = terrain.sample(geo.lat, geo.lon);
        if (surface.surface !== 'asphalt') continue;
        expect(geo.altitude).toBeLessThan(surface.heightEllipsoid);
        checked++;
      }
    }
    expect(checked).toBeGreaterThan(100);
  });

  it('proxy grid resolves half a contact pixel where gear can be and still spans the full radius', () => {
    const step = 2 / 160;
    expect(gridOffset(1)).toBeCloseTo(5000, 6);
    let s = 0;
    while (gridOffset(s) < 30) s += step;
    expect(gridOffset(s + step) - gridOffset(s)).toBeLessThan(4.7);
  });

  /** Off the runway the wheels rest on Cesium tiles, whose finest level is the only one that can be near physics. */
  it('finest Cesium tile triangles follow contact physics at gear locations on rough ground', async () => {
    const field = airport('KJAC'),
      terrain = await prepared(geoidBytes, field),
      runway = longest(field),
      level = 16,
      size = tileGrid(level),
      n = 2 ** level;
    const lat = runway.lat + 0.004,
      lon = runway.lon + 0.004;
    await terrain.prepare(lat, lon);
    const x = Math.floor(((lon + Math.PI) / (2 * Math.PI)) * n),
      y = Math.floor((0.5 - Math.asinh(Math.tan(lat)) / (2 * Math.PI)) * n);
    const heights = await terrain.tileHeights(x, y, level, size),
      errors: number[] = [];
    for (let j = 0; j < 400; j++) {
      const fx = 0.03 + 0.94 * ((j * 0.6180339887) % 1),
        fy = 0.03 + 0.94 * ((j * 0.7548776662) % 1);
      const gx = fx * (size - 1),
        gy = fy * (size - 1),
        i0 = Math.floor(gx),
        j0 = Math.floor(gy),
        tx = gx - i0,
        ty = gy - j0;
      const a = heights[j0 * size + i0]!,
        b = heights[j0 * size + i0 + 1]!,
        c = heights[(j0 + 1) * size + i0]!,
        d = heights[(j0 + 1) * size + i0 + 1]!;
      /* Cesium splits each quad along one diagonal; the worse of the two is held to the gate. */
      const upper =
        tx + ty <= 1 ? a + (b - a) * tx + (c - a) * ty : d + (c - d) * (1 - tx) + (b - d) * (1 - ty);
      const lower = tx >= ty ? a + (b - a) * tx + (d - b) * ty : a + (c - a) * ty + (d - c) * tx;
      const pointLon = ((x + fx) / n) * 2 * Math.PI - Math.PI,
        pointLat = Math.atan(Math.sinh(Math.PI * (1 - (2 * (y + fy)) / n)));
      const truth = terrain.sample(pointLat, pointLon).heightEllipsoid;
      errors.push(Math.max(Math.abs(upper - truth), Math.abs(lower - truth)));
    }
    expect(percentile(errors, 0.95)).toBeLessThanOrEqual(GATE);
  });
});

describe('imagery selection', () => {
  it('ships Esri first with attribution for both sources', () => {
    expect(new ImageryFailover().mode).toBe('esri');
    expect(IMAGERY.esri.attribution).toContain('Esri');
    expect(IMAGERY.nasa.attribution).toContain('NASA');
  });

  it('falls back only after an unbroken run of tile errors', () => {
    const failover = new ImageryFailover();
    for (let round = 0; round < 3; round++) {
      for (let i = 0; i < FAILOVER_THRESHOLD - 1; i++) expect(failover.tileFailed()).toBe(false);
      failover.tileLoaded();
    }
    expect(failover.mode).toBe('esri');
    for (let i = 0; i < FAILOVER_THRESHOLD - 1; i++) failover.tileFailed();
    expect(failover.tileFailed()).toBe(true);
    expect(failover.mode).toBe('nasa');
    expect(failover.note).toContain('fallback');
  });

  it('a pilot selection retries Esri and NASA errors never bounce the source', () => {
    const failover = new ImageryFailover(2);
    failover.select('nasa');
    for (let i = 0; i < 20; i++) expect(failover.tileFailed()).toBe(false);
    failover.select('esri');
    expect(failover.note).toBe('');
    expect(failover.mode).toBe('esri');
  });
});
