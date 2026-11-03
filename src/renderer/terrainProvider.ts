import {
  Credit,
  Ellipsoid,
  Event,
  HeightmapTerrainData,
  TerrainProvider,
  WebMercatorTilingScheme,
  type TerrainData,
  type TileAvailability,
} from 'cesium';
import type { WorldTerrain } from '../world/terrain';
import { ELEVATION_ATTRIBUTION } from './imagery';

const GRID = 65;
/** Finest tiles take half-pixel spacing of the contact DEM, so triangles track its bilinear surface under the wheels. */
const FINE_GRID = 129;
const MAX_LEVEL = 16;
export const tileGrid = (level: number) => (level >= MAX_LEVEL ? FINE_GRID : GRID);

/** Cesium heightmap source reading WorldTerrain's patched ellipsoidal surface, so vertices equal physics samples. */
export class WorldTerrainProvider implements TerrainProvider {
  readonly errorEvent = new Event<TerrainProvider.ErrorEvent>();
  readonly credit = new Credit(ELEVATION_ATTRIBUTION);
  readonly tilingScheme = new WebMercatorTilingScheme({ ellipsoid: Ellipsoid.WGS84 });
  readonly hasWaterMask = false;
  readonly hasVertexNormals = false;
  readonly availability: TileAvailability | undefined = undefined;
  private readonly levelZeroError = TerrainProvider.getEstimatedLevelZeroGeometricErrorForAHeightmap(
    Ellipsoid.WGS84,
    GRID,
    this.tilingScheme.getNumberOfXTilesAtLevel(0),
  );

  constructor(private readonly terrain: WorldTerrain) {}

  requestTileGeometry(x: number, y: number, level: number): Promise<TerrainData> | undefined {
    if (this.terrain.saturated) return undefined;
    const size = tileGrid(level);
    return this.terrain.tileHeights(x, y, level, size).then(
      (buffer) =>
        new HeightmapTerrainData({
          buffer,
          width: size,
          height: size,
          childTileMask: level < MAX_LEVEL ? 15 : 0,
        }),
    );
  }

  getLevelMaximumGeometricError(level: number): number {
    return this.levelZeroError / 2 ** level;
  }
  getTileDataAvailable(_x: number, _y: number, level: number): boolean {
    return level <= MAX_LEVEL;
  }
  loadTileDataAvailability(): undefined {
    return undefined;
  }
}
