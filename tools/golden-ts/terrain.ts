import { existsSync, readFileSync, mkdirSync, writeFileSync } from 'node:fs';
import { resolve, dirname } from 'node:path';
import { findAirport, type Airport, type Runway } from '../../src/world/airports';
import { WorldTerrain } from '../../src/world/terrain';
import { sha256, writeJson } from './encoding';
import { decodePng, heightBytes } from './png';

const root = resolve(import.meta.dirname, '../..');
export const fixtureRoot = resolve(root, 'crates/vfs-world/tests/fixtures');
const source = 'https://elevation-tiles-prod.s3.amazonaws.com/terrarium';
export interface FrozenRegion {
  airport: Airport;
  runway: Runway;
  tiles: { z: number; x: number; y: number; key: string }[];
}
export function region(icao: string): FrozenRegion {
  const airport = findAirport(icao);
  if (!airport) throw new Error('Airport missing: ' + icao);
  const runway = airport.runways.find((r) => r.id === (icao === 'KJAC' ? '19' : '33L'))!;
  const tiles: FrozenRegion['tiles'] = [];
  for (const [z, radius] of [
    [14, 2],
    [11, 1],
    [8, 1],
    [5, 1],
  ]) {
    const n = 2 ** z,
      cx = Math.floor(((runway.lon + Math.PI) / (2 * Math.PI)) * n);
    const cy = Math.floor((0.5 - Math.asinh(Math.tan(runway.lat)) / (2 * Math.PI)) * n);
    for (let y = cy - radius; y <= cy + radius; y++)
      for (let x = cx - radius; x <= cx + radius; x++) tiles.push({ z, x, y, key: z + '/' + x + '/' + y });
  }
  return { airport, runway, tiles };
}
export async function acquire(regions: FrozenRegion[], allowFetch: boolean) {
  const entries = [...new Map(regions.flatMap((r) => r.tiles).map((t) => [t.key, t])).values()].sort((a, b) =>
    a.key.localeCompare(b.key),
  );
  const manifest: unknown[] = [];
  let total = 0;
  for (const tile of entries) {
    const path = resolve(fixtureRoot, 'tiles', tile.key + '.png');
    if (!existsSync(path)) {
      if (!allowFetch)
        throw new Error('Missing frozen tile ' + tile.key + '; acquisition requires explicit --fetch');
      const response = await fetch(source + '/' + tile.key + '.png', { signal: AbortSignal.timeout(30000) });
      if (!response.ok) throw new Error('Terrain HTTP ' + response.status + ' ' + tile.key);
      const bytes = new Uint8Array(await response.arrayBuffer());
      decodePng(bytes);
      mkdirSync(dirname(path), { recursive: true });
      writeFileSync(path, bytes);
    }
    const png = readFileSync(path),
      rgba = decodePng(png);
    total += png.length;
    if (total >= 10 * 1024 * 1024) throw new Error('Frozen tiles exceed approved 10 MiB budget');
    manifest.push({
      ...tile,
      file: 'tiles/' + tile.key + '.png',
      bytes: png.length,
      url: source + '/' + tile.key + '.png',
      pngSha256: sha256(png),
      decodedF32Sha256: sha256(heightBytes(rgba)),
    });
  }
  const geoid = readFileSync(resolve(root, 'public/assets/geoid-egm96-15.pgm'));
  return {
    schemaVersion: 1,
    source,
    accessed: '2026-11-03',
    pngBytes: total,
    geoid: { file: 'public/assets/geoid-egm96-15.pgm', sha256: sha256(geoid) },
    regions: regions.map((r) => ({
      icao: r.airport.icao,
      runway: r.runway.id,
      keys: r.tiles.map((t) => t.key),
    })),
    tiles: manifest,
  };
}
export async function frozenTerrain(
  r: FrozenRegion,
  mode: 'resident' | 'parent' | 'missing' = 'resident',
): Promise<WorldTerrain> {
  const geoid = readFileSync(resolve(root, 'public/assets/geoid-egm96-15.pgm'));
  const available = new Map(
    r.tiles
      .filter((t) => mode === 'resident' || (mode === 'parent' && t.z < 14))
      .map((t) => [t.key, readFileSync(resolve(fixtureRoot, 'tiles', t.key + '.png'))]),
  );
  const terrain = new WorldTerrain({
    geoidBytes: geoid.buffer.slice(geoid.byteOffset, geoid.byteOffset + geoid.byteLength) as ArrayBuffer,
    maxTiles: 4096,
    urlTemplate: '{z}/{x}/{y}',
    transport: async (url) => {
      const bytes = available.get(url);
      return bytes ? Uint8Array.from(bytes).buffer : undefined;
    },
    decoder: async (bytes) => decodePng(new Uint8Array(bytes)),
  });
  await terrain.initialize();
  for (const runway of r.airport.runways) terrain.patchRunway(runway);
  for (const tile of r.tiles)
    if (available.has(tile.key)) await terrain.tileHeights(tile.x, tile.y, tile.z, 2);
  return terrain;
}
export function writeTerrainManifest(value: unknown) {
  return writeJson(resolve(fixtureRoot, 'manifest.json'), value);
}
