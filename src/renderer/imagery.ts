export type ImageryMode = 'esri' | 'nasa';

export interface ImagerySource {
  url: string;
  maximumLevel: number;
  attribution: string;
  /** Tile the service returns where it has no data, compared so that those tiles fall back to a parent. */
  missingTileUrl?: string;
  style: { brightness: number; gamma: number; saturation: number };
}

const ESRI_ROOT = 'https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile';
const ESRI_LEVEL = 19;

/** Esri is the first-load default; Blue Marble is the keyless low-resolution fallback. */
export const IMAGERY: Record<ImageryMode, ImagerySource> = {
  esri: {
    url: `${ESRI_ROOT}/{z}/{y}/{x}`,
    maximumLevel: ESRI_LEVEL,
    missingTileUrl: `${ESRI_ROOT}/${ESRI_LEVEL}/0/0`,
    attribution: 'Imagery: Source: Esri, Vantor, Earthstar Geographics, and the GIS User Community',
    style: { brightness: 1, gamma: 1, saturation: 1 },
  },
  nasa: {
    url: 'https://gibs.earthdata.nasa.gov/wmts/epsg3857/best/BlueMarble_NextGeneration/default/GoogleMapsCompatible_Level8/{z}/{y}/{x}.jpeg',
    maximumLevel: 8,
    attribution: 'Imagery: Blue Marble Next Generation, NASA Earth Observatory via GIBS',
    style: { brightness: 1.55, gamma: 0.82, saturation: 1.05 },
  },
};

export const ELEVATION_ATTRIBUTION = 'Elevation: Mapzen Terrain Tiles on AWS, EGM96 by NGA';
/** Consecutive tile errors, with no tile succeeding in between, that count as a persistent outage. */
export const FAILOVER_THRESHOLD = 12;

/** Decides the active source. Only an unbroken run of errors on Esri switches to NASA; a pilot's choice clears it. */
export class ImageryFailover {
  private errors = 0;
  private failedOver = false;
  mode: ImageryMode = 'esri';

  constructor(private readonly threshold = FAILOVER_THRESHOLD) {}

  get note(): string {
    return this.failedOver ? 'Esri imagery unavailable, using NASA fallback' : '';
  }

  select(mode: ImageryMode): void {
    this.mode = mode;
    this.errors = 0;
    this.failedOver = false;
  }

  tileLoaded(): void {
    this.errors = 0;
  }

  /** Returns true when this error makes the caller switch to NASA. */
  tileFailed(): boolean {
    if (this.mode !== 'esri' || ++this.errors < this.threshold) return false;
    this.mode = 'nasa';
    this.errors = 0;
    this.failedOver = true;
    return true;
  }
}
