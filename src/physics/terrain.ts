import { add, dot, scale, sub, unit } from './math';
import { nedBasis, toECEF } from './geodesy';
import type { TerrainSampler, TerrainSample } from './types';
/** Explicit analytic engineering test range, not a substitute for streamed world terrain. */
export class AnalyticTerrain implements TerrainSampler {
  readonly origin;
  constructor(
    readonly latitude = 0,
    readonly longitude = 0,
    readonly elevation = 0,
    readonly slopeNorth = 0,
    readonly slopeEast = 0,
  ) {
    this.origin = toECEF(latitude, longitude, 0);
  }
  geoid(_lat: number, _lon: number): number {
    return 0;
  }
  ready(_lat: number, _lon: number): boolean {
    return true;
  }
  sample(lat: number, lon: number): TerrainSample {
    const [n, e, d] = nedBasis(this.latitude, this.longitude),
      offset = sub(toECEF(lat, lon, 0), this.origin),
      height = this.elevation + dot(offset, n) * this.slopeNorth + dot(offset, e) * this.slopeEast;
    return {
      heightEllipsoid: height,
      heightMsl: height,
      normal: unit(add(scale(d, -1), add(scale(n, -this.slopeNorth), scale(e, -this.slopeEast)))),
      friction: 0.8,
      surface: 'asphalt',
      quality: 'patched',
      tileKey: 'analytic-range-v1',
      patchHash: `analytic:${this.elevation}:${this.slopeNorth}:${this.slopeEast}`,
    };
  }
}
