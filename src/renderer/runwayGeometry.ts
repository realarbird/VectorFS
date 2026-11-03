import { sub, type Vec3 } from '../physics/math';
import { toECEF } from '../physics/geodesy';
import type { Runway } from '../world/airports';
import type { WorldTerrain } from '../world/terrain';

/** Longest edge of the opaque surface mesh along the runway, short enough to follow patch crossings. */
export const SURFACE_SPACING = 10;
export const SURFACE_COLUMNS = 8;
/** Longest painted quad; a single quad down a 3 km runway would sag 18 cm below the curved surface. */
export const PAINT_SPACING = 20;

export type Place = (along: number, across: number, lift: number) => Vec3;
export interface RunwayFrame {
  anchor: Vec3;
  place: Place;
}

/** Maps runway coordinates onto the physics surface, returned relative to an anchor at the start end. */
export function runwayFrame(terrain: WorldTerrain, runway: Runway): RunwayFrame {
  const middle = (runway.lat + runway.endLat) / 2,
    e2 = 0.00669437999014;
  const metresLat = (6378137 * (1 - e2)) / (1 - e2 * Math.sin(middle) ** 2) ** 1.5;
  const metresLon = (6378137 / Math.sqrt(1 - e2 * Math.sin(middle) ** 2)) * Math.cos(middle);
  const dirLat = (runway.endLat - runway.lat) / runway.length,
    dirLon = (runway.endLon - runway.lon) / runway.length;
  const span = Math.hypot(dirLat * metresLat, dirLon * metresLon);
  const rightLat = (-dirLon * metresLon) / metresLat / span,
    rightLon = (dirLat * metresLat) / metresLon / span;
  const undulation = terrain.geoid(runway.lat, runway.lon),
    anchor = toECEF(runway.lat, runway.lon, runway.elevation + undulation);
  const place: Place = (along, across, lift) => {
    const lat = runway.lat + dirLat * along + rightLat * across,
      lon = runway.lon + dirLon * along + rightLon * across;
    const height = terrain.surfaceEllipsoid(lat, lon);
    return sub(
      toECEF(lat, lon, (Number.isNaN(height) ? runway.elevation + undulation : height) + lift),
      anchor,
    );
  };
  return { anchor, place };
}

/** Indexed strip of the runway surface. Vertices sit exactly on the physics surface with no lift. */
export function surfaceStrip(
  runway: Runway,
  place: Place,
): { positions: number[]; uvs: number[]; indices: number[] } {
  const positions: number[] = [],
    uvs: number[] = [],
    indices: number[] = [];
  const rows = Math.ceil(runway.length / SURFACE_SPACING),
    half = runway.width / 2,
    stride = SURFACE_COLUMNS + 1;
  for (let s = 0; s <= rows; s++) {
    const along = (runway.length * s) / rows;
    for (let k = 0; k <= SURFACE_COLUMNS; k++) {
      positions.push(...place(along, half * ((2 * k) / SURFACE_COLUMNS - 1), 0));
      uvs.push((k * runway.width) / SURFACE_COLUMNS / 16, along / 16);
    }
    if (s === 0) continue;
    for (let k = 0; k < SURFACE_COLUMNS; k++) {
      const a = (s - 1) * stride + k,
        b = a + 1,
        c = s * stride + k,
        d = c + 1;
      indices.push(a, b, c, b, d, c);
    }
  }
  return { positions, uvs, indices };
}

/** Appends a painted rectangle, split so that it follows the surface instead of cutting a chord through it. */
export function paintQuad(
  positions: number[],
  indices: number[],
  place: Place,
  a0: number,
  a1: number,
  c0: number,
  c1: number,
  lift: number,
): void {
  const pieces = Math.max(1, Math.ceil(Math.abs(a1 - a0) / PAINT_SPACING)),
    base = positions.length / 3;
  for (let i = 0; i <= pieces; i++) {
    const along = a0 + ((a1 - a0) * i) / pieces;
    positions.push(...place(along, c0, lift), ...place(along, c1, lift));
    if (i < pieces) {
      const a = base + i * 2;
      indices.push(a, a + 1, a + 2, a + 1, a + 3, a + 2);
    }
  }
}
