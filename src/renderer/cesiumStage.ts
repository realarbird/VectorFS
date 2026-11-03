import {
  Cartesian2,
  Cartesian3,
  CesiumWidget,
  Color,
  Credit,
  DiscardMissingTileImagePolicy,
  ImageryLayer,
  JulianDate,
  PerspectiveFrustum,
  UrlTemplateImageryProvider,
  WebMercatorTilingScheme,
} from 'cesium';
import { clamp, type Vec3 } from '../physics/math';
import type { Weather } from '../physics/types';
import type { WorldTerrain } from '../world/terrain';
import { IMAGERY, ImageryFailover, type ImageryMode } from './imagery';
import { WorldTerrainProvider } from './terrainProvider';

const MISSING_TILE_PIXELS = [
  [0, 0],
  [200, 20],
  [20, 200],
  [80, 110],
  [160, 130],
].map(([x, y]) => new Cartesian2(x, y));
/** Moves Cesium's day and night terms to ground level. Fade-in below fade-out is deliberate; see the constructor. */
const NEAR_GROUND = { fadeOut: 1, fadeIn: 2 };
/** Above any camera, so tiles use per-vertex scattering at their true terrain position. */
const NIGHT_FADE_OUT = 1e9;

/** Owns the Cesium globe. No ion resource is ever touched: imagery, terrain and sky are all explicit. */
export class CesiumStage {
  readonly widget: CesiumWidget;
  private readonly destination = new Cartesian3();
  private readonly direction = new Cartesian3();
  private readonly up = new Cartesian3();
  private readonly date = new JulianDate();
  private readonly failover = new ImageryFailover();
  private layer: ImageryLayer;

  /** `onImagery` fires after every change of active source, including an automatic fallback. */
  constructor(
    container: HTMLElement,
    credits: HTMLElement,
    private readonly terrain: WorldTerrain,
    private readonly onImagery: (mode: ImageryMode) => void,
  ) {
    this.layer = this.createLayer(this.failover.mode);
    this.widget = new CesiumWidget(container, {
      baseLayer: this.layer,
      terrainProvider: new WorldTerrainProvider(terrain),
      useDefaultRenderLoop: false,
      showRenderLoopErrors: false,
      shouldAnimate: false,
      useBrowserRecommendedResolution: false,
      scene3DOnly: true,
      requestRenderMode: false,
      creditContainer: credits,
      msaaSamples: matchMedia('(pointer: coarse)').matches ? 1 : 4,
      orderIndependentTranslucency: false,
      automaticallyTrackDataSourceClocks: false,
      blurActiveElementOnCanvasFocus: false,
      contextOptions: { webgl: { alpha: false, powerPreference: 'high-performance' } },
    });
    const { scene } = this.widget,
      { globe } = scene;
    scene.screenSpaceCameraController.enableInputs = false;
    scene.backgroundColor = Color.BLACK;
    globe.baseColor = Color.fromCssColorString('#0b1a2c');
    globe.enableLighting = true;
    globe.dynamicAtmosphereLighting = true;
    globe.dynamicAtmosphereLightingFromSun = true;
    globe.showGroundAtmosphere = true;
    /* Cesium otherwise fades lighting out near the ground, which would leave low-altitude night scenes fully lit. */
    globe.lightingFadeOutDistance = NEAR_GROUND.fadeOut;
    globe.lightingFadeInDistance = NEAR_GROUND.fadeIn;
    /*
     * A camera beyond nightFadeOutDistance scatters per fragment from a ray cast to the bare ellipsoid. At low level over
     * raised terrain those rays miss it, which is what blackened distant ground. Keeping the camera inside that distance
     * selects per-vertex scattering, and a tiny fade-in keeps the shader's sunlit term at its 5 percent night floor.
     */
    globe.nightFadeOutDistance = NIGHT_FADE_OUT;
    globe.nightFadeInDistance = NEAR_GROUND.fadeIn;
    globe.depthTestAgainstTerrain = true;
    const mobile = matchMedia('(pointer: coarse)').matches;
    globe.maximumScreenSpaceError = mobile ? 3.2 : 1.6;
    globe.tileCacheSize = mobile ? 120 : 400;
    this.widget.resolutionScale = mobile
      ? 1 / Math.max(1, window.devicePixelRatio)
      : Math.min(1, 2 / Math.max(1, window.devicePixelRatio));
    globe.preloadAncestors = true;
    globe.preloadSiblings = true;
    if (scene.skyAtmosphere) scene.skyAtmosphere.show = true;
    scene.fog.enabled = true;
    this.widget.resize();
  }

  /** Rebuilds render tiles after the patch set changes. */
  refreshTerrain(): void {
    this.widget.terrainProvider = new WorldTerrainProvider(this.terrain);
  }

  /** Text the renderer must keep on screen for the active source. */
  get attribution(): string {
    return IMAGERY[this.failover.mode].attribution;
  }
  /** Empty unless an outage has forced the fallback. */
  get imageryNote(): string {
    return this.failover.note;
  }

  setImagery(mode: ImageryMode): void {
    this.failover.select(mode);
    this.replaceLayer();
  }

  setWeather(weather: Weather): void {
    const { fog } = this.widget.scene;
    fog.density = clamp(2.2 / Math.max(weather.visibility, 200), 2e-5, 0.008);
    fog.visualDensityScalar = 0.2;
  }

  render(
    eye: Vec3,
    forward: Vec3,
    up: Vec3,
    verticalFov: number,
    aspect: number,
    near: number,
    utcMs: number,
  ): void {
    const { camera } = this.widget,
      frustum = camera.frustum;
    if (!(frustum instanceof PerspectiveFrustum))
      throw new Error('Cesium camera lost its perspective frustum');
    frustum.fov = aspect >= 1 ? 2 * Math.atan(Math.tan(verticalFov / 2) * aspect) : verticalFov;
    frustum.aspectRatio = aspect;
    frustum.near = near;
    frustum.far = 2e8;
    camera.setView({
      destination: Cartesian3.fromElements(eye[0], eye[1], eye[2], this.destination),
      orientation: {
        direction: Cartesian3.fromElements(forward[0], forward[1], forward[2], this.direction),
        up: Cartesian3.fromElements(up[0], up[1], up[2], this.up),
      },
    });
    this.widget.clock.currentTime = JulianDate.fromDate(new Date(utcMs), this.date);
    this.widget.render();
  }

  /** True once every visible tile has terrain and imagery. */
  get settled(): boolean {
    return this.widget.scene.globe.tilesLoaded;
  }

  resize(): void {
    this.widget.resize();
  }
  destroy(): void {
    if (!this.widget.isDestroyed()) this.widget.destroy();
  }

  private replaceLayer(): void {
    const layers = this.widget.scene.imageryLayers;
    layers.remove(this.layer, true);
    this.layer = this.createLayer(this.failover.mode);
    layers.add(this.layer, 0);
    this.onImagery(this.failover.mode);
  }

  private createLayer(mode: ImageryMode): ImageryLayer {
    const source = IMAGERY[mode],
      provider = new UrlTemplateImageryProvider({
        url: source.url,
        tilingScheme: new WebMercatorTilingScheme(),
        minimumLevel: 0,
        maximumLevel: source.maximumLevel,
        tileWidth: 256,
        tileHeight: 256,
        credit: new Credit(source.attribution),
        ...(source.missingTileUrl
          ? {
              tileDiscardPolicy: new DiscardMissingTileImagePolicy({
                missingImageUrl: source.missingTileUrl,
                pixelsToCheck: MISSING_TILE_PIXELS,
                disableCheckIfAllPixelsAreTransparent: true,
              }),
            }
          : {}),
      });
    /* Cancelled requests never reach errorEvent, so flying past a tile does not count against the source. */
    const requestImage = provider.requestImage.bind(provider);
    provider.requestImage = (x, y, level, request) => {
      const image = requestImage(x, y, level, request);
      void image?.then(
        () => {
          if (mode === this.failover.mode) this.failover.tileLoaded();
        },
        () => undefined,
      );
      return image;
    };
    provider.errorEvent.addEventListener(() => {
      if (mode === this.failover.mode && this.failover.tileFailed()) this.replaceLayer();
    });
    return new ImageryLayer(provider, { ...source.style, nightAlpha: 0.07, dayAlpha: 1 });
  }
}
