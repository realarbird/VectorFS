import {
  ACESFilmicToneMapping,
  BackSide,
  DepthTexture,
  DirectionalLight,
  FloatType,
  HalfFloatType,
  Matrix4,
  Mesh,
  OrthographicCamera,
  PCFShadowMap,
  PerspectiveCamera,
  PlaneGeometry,
  PMREMGenerator,
  Scene,
  ShaderMaterial,
  SphereGeometry,
  Vector2,
  Vector3,
  WebGLRenderer,
  WebGLRenderTarget,
  type Texture,
} from 'three';
import 'cesium/Build/Cesium/Widgets/widgets.css';
import { clamp, cross, dot, qmul, smoothstep, sub, unit, type Quat, type Vec3 } from '../physics/math';
import { fromECEF, nedBasis } from '../physics/geodesy';
import type { SimulationSnapshot, Weather } from '../physics/types';
import { standardWeather } from '../physics/types';
import { AIRPORTS, type Runway } from '../world/airports';
import type { WorldTerrain } from '../world/terrain';
import { CameraRig, type CameraMode } from './cameraRig';
import { CesiumStage } from './cesiumStage';
import { CloudPass } from './clouds';
import { ELEVATION_ATTRIBUTION, IMAGERY, type ImageryMode } from './imagery';
import { RunwayScene } from './runwayScene';
import { sunDirectionEcef } from './solar';
import { TerrainProxy } from './terrainProxy';
import { TrainerModel } from './trainer';

const MAX_PIXEL_RATIO = 2;
const FAR_PLANE = 120000;
const SHADOW_EXTENT = 14;
const ENVIRONMENT_REFRESH = 0.05;
/** Rotation from model axes (x forward, y up, z right) into body FRD. */
const MODEL_TO_BODY: Quat = [Math.SQRT1_2, -Math.SQRT1_2, 0, 0];

const COMPOSITE_VERTEX = /* glsl */ `
varying vec2 vUv;
void main() { vUv = uv; gl_Position = vec4(position.xy, 0.0, 1.0); }`;
/** Three output is premultiplied, with lights adding colour at zero alpha so they brighten the globe below. */
const COMPOSITE_FRAGMENT = /* glsl */ `
varying vec2 vUv;
uniform sampler2D sceneMap, cloudMap;
uniform vec2 cloudTexel;
uniform float cloudOn;
void main() {
  vec4 s = texture2D(sceneMap, vUv), c = vec4(0.0);
  if (cloudOn > 0.0) {
    /* Tent filter hides the per-pixel dither of the low resolution march. */
    for (int y = -1; y <= 1; y++) for (int x = -1; x <= 1; x++) c += texture2D(cloudMap, vUv + vec2(float(x), float(y)) * cloudTexel) * (2.0 - abs(float(x))) * (2.0 - abs(float(y)));
    c /= 16.0;
  }
  vec3 colour = c.rgb + s.rgb * (1.0 - c.a);
  float alpha = c.a + s.a * (1.0 - c.a), k = alpha > 0.000001 ? alpha : 1.0;
  gl_FragColor = vec4(colour / k, 1.0);
  #include <tonemapping_fragment>
  #include <colorspace_fragment>
  gl_FragColor = vec4(gl_FragColor.rgb * k, alpha);
}`;
const SKY_VERTEX = /* glsl */ `
varying vec3 vDirection;
void main() { vDirection = position; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }`;
const SKY_FRAGMENT = /* glsl */ `
varying vec3 vDirection;
uniform vec3 up, sun; uniform float day;
void main() {
  vec3 d = normalize(vDirection);
  float h = dot(d, up), toSun = max(dot(d, sun), 0.0);
  vec3 sky = mix(vec3(0.75, 0.84, 0.95), vec3(0.2, 0.4, 0.78), smoothstep(0.0, 0.6, h));
  vec3 ground = vec3(0.17, 0.17, 0.14);
  vec3 colour = (h > 0.0 ? sky : ground) * day + vec3(0.012, 0.016, 0.03);
  gl_FragColor = vec4(colour + vec3(1.0, 0.9, 0.75) * pow(toSun, 96.0) * 18.0 * day, 1.0);
}`;

export type { CameraMode, ImageryMode };

/**
 * Stacks a Cesium globe under a transparent Three canvas and draws one synchronised frame per update.
 * Three world space is ECEF translated to the eye, which keeps Float32 precision from Earth-radius coordinates.
 */
export class HybridRenderer {
  private readonly root = document.createElement('div');
  private readonly globeHost = document.createElement('div');
  private readonly credits = document.createElement('div');
  private readonly attribution = document.createElement('div');
  private readonly canvas = document.createElement('canvas');
  private readonly rig: CameraRig;
  private readonly scene = new Scene();
  private readonly camera = new PerspectiveCamera(55, 1, 0.5, FAR_PLANE);
  private readonly basis = new Matrix4();
  private readonly sunLight = new DirectionalLight(0xffffff, 3);
  private readonly quadCamera = new OrthographicCamera(-1, 1, 1, -1, 0, 1);
  private readonly quadScene = new Scene();
  private readonly quad = new PlaneGeometry(2, 2);
  private readonly skyScene = new Scene();
  private readonly skyGeometry = new SphereGeometry(100, 32, 16);
  private readonly skyMaterial = new ShaderMaterial({
    vertexShader: SKY_VERTEX,
    fragmentShader: SKY_FRAGMENT,
    side: BackSide,
    depthWrite: false,
    toneMapped: false,
    uniforms: {
      up: { value: new Vector3(0, 0, 1) },
      sun: { value: new Vector3(0, 0, 1) },
      day: { value: 1 },
    },
  });
  private renderer: WebGLRenderer | undefined;
  private target: WebGLRenderTarget | undefined;
  private composite: ShaderMaterial | undefined;
  private stage: CesiumStage | undefined;
  private clouds: CloudPass | undefined;
  private pmrem: PMREMGenerator | undefined;
  private environment: { dispose(): void; texture: Texture } | undefined;
  private environmentSun: Vec3 = [0, 0, 0];
  private environmentUp: Vec3 = [0, 0, 0];
  private trainer: TrainerModel | undefined;
  private runwayScene: RunwayScene | undefined;
  private proxy: TerrainProxy | undefined;
  private pendingRunway: Runway | undefined;
  /** Weather reports cloud base above the field, so the layer hangs from the selected runway's MSL elevation. */
  private cloudDatum: number | undefined;
  private weather: Weather = standardWeather();
  private imagery: ImageryMode = 'esri';
  private width = 1;
  private height = 1;
  private lastUtc = 0;
  private problem = '';
  private phase = 'Renderer not initialised';
  private readonly observer = new ResizeObserver(() => this.resize());
  private readonly onContextLost = (event: Event) => {
    event.preventDefault();
    this.problem = 'WebGL context lost';
  };
  private readonly onContextRestored = () => {
    this.environmentSun = [0, 0, 0];
    this.environmentUp = [0, 0, 0];
    this.problem = '';
  };

  constructor(
    private readonly container: HTMLElement,
    private readonly terrain: WorldTerrain,
  ) {
    this.rig = new CameraRig(terrain);
    for (const element of [this.root, this.globeHost, this.canvas])
      element.style.cssText = 'position:absolute;inset:0;width:100%;height:100%;display:block';
    this.canvas.style.pointerEvents = 'none';
    this.credits.style.cssText =
      'position:absolute;left:8px;bottom:20px;font:10px sans-serif;color:#d7dbe0;pointer-events:auto;max-width:60%';
    this.attribution.style.cssText =
      'position:absolute;left:0;bottom:0;padding:2px 8px;font:10px sans-serif;color:#e8ebee;background:rgba(0,0,0,0.55);z-index:1000;pointer-events:none';
    this.showAttribution(this.imagery);
    this.root.append(this.globeHost, this.canvas, this.credits, this.attribution);
  }

  get status(): string {
    const loading = this.stage && !this.stage.settled ? '; globe tiles loading' : '';
    const imagery = this.stage?.imageryNote ? `; ${this.stage.imageryNote}` : '';
    return `${this.phase}${loading}${imagery}${this.problem ? `; ${this.problem}` : ''}`;
  }

  async initialize(): Promise<void> {
    if (this.renderer) return;
    this.phase = 'Starting renderer';
    this.container.append(this.root);
    (globalThis as { CESIUM_BASE_URL?: string }).CESIUM_BASE_URL ??= `${import.meta.env.BASE_URL}cesium/`;
    const renderer = new WebGLRenderer({
      canvas: this.canvas,
      alpha: true,
      antialias: false,
      premultipliedAlpha: true,
      powerPreference: 'high-performance',
      reversedDepthBuffer: true,
    });
    renderer.setClearColor(0x000000, 0);
    renderer.toneMapping = ACESFilmicToneMapping;
    renderer.toneMappingExposure = 0.9;
    renderer.shadowMap.enabled = true;
    renderer.shadowMap.type = PCFShadowMap;
    this.canvas.addEventListener('webglcontextlost', this.onContextLost);
    this.canvas.addEventListener('webglcontextrestored', this.onContextRestored);
    this.renderer = renderer;
    this.pmrem = new PMREMGenerator(renderer);
    this.stage = new CesiumStage(this.globeHost, this.credits, this.terrain, (mode) =>
      this.showAttribution(mode),
    );
    this.stage.setWeather(this.weather);
    if (this.imagery !== 'esri') this.stage.setImagery(this.imagery);
    const hdr =
      renderer.extensions.has('EXT_color_buffer_float') ||
      renderer.extensions.has('EXT_color_buffer_half_float');
    this.target = new WebGLRenderTarget(1, 1, {
      type: hdr ? HalfFloatType : undefined,
      samples: matchMedia('(pointer: coarse)').matches ? 0 : 4,
      depthTexture: new DepthTexture(1, 1, FloatType),
    });
    this.composite = new ShaderMaterial({
      vertexShader: COMPOSITE_VERTEX,
      fragmentShader: COMPOSITE_FRAGMENT,
      depthTest: false,
      depthWrite: false,
      transparent: false,
      uniforms: {
        sceneMap: { value: this.target.texture },
        cloudMap: { value: null },
        cloudOn: { value: 0 },
        cloudTexel: { value: new Vector2() },
      },
    });
    const quad = new Mesh(this.quad, this.composite);
    quad.frustumCulled = false;
    this.quadScene.add(quad);
    this.skyScene.add(new Mesh(this.skyGeometry, this.skyMaterial));
    this.clouds = new CloudPass(renderer);
    await this.clouds.initialize();
    this.clouds.setWeather(this.weather);
    this.composite.uniforms.cloudMap!.value = this.clouds.target.texture;
    this.trainer = new TrainerModel();
    this.proxy = new TerrainProxy(this.terrain);
    this.runwayScene = new RunwayScene(this.terrain);
    this.sunLight.castShadow = true;
    const shadowSize = matchMedia('(pointer: coarse)').matches ? 1024 : 2048;
    this.sunLight.shadow.mapSize.set(shadowSize, shadowSize);
    Object.assign(this.sunLight.shadow.camera, {
      left: -SHADOW_EXTENT,
      right: SHADOW_EXTENT,
      top: SHADOW_EXTENT,
      bottom: -SHADOW_EXTENT,
      near: 1,
      far: 160,
    });
    this.sunLight.shadow.bias = -0.0004;
    this.sunLight.shadow.normalBias = 0.02;
    this.scene.background = null;
    this.scene.add(
      this.sunLight,
      this.sunLight.target,
      this.proxy.group,
      this.runwayScene.group,
      this.trainer.root,
    );
    this.resize();
    this.observer.observe(this.container);
    if (this.pendingRunway) this.setRunway(this.pendingRunway);
    await renderer.compileAsync(this.scene, this.camera);
    await renderer.compileAsync(this.quadScene, this.quadCamera);
    this.phase = 'Renderer ready';
  }

  /** Optional glTF exterior. Failure leaves the procedural trainer in place. */
  async loadAircraftModel(url: string): Promise<void> {
    await this.trainer?.loadExternal(url);
  }

  setCamera(mode: CameraMode): void {
    this.rig.setMode(mode);
  }

  /** Selects the globe imagery. Choosing Esri again retries it after an automatic fallback to NASA. */
  setImagery(mode: ImageryMode): void {
    this.imagery = mode;
    this.showAttribution(mode);
    this.stage?.setImagery(mode);
  }

  setRunway(runway: Runway): void {
    this.pendingRunway = runway;
    if (!this.stage || !this.runwayScene || !this.proxy) return;
    const revision = this.terrain.revision;
    for (const patch of AIRPORTS.find((airport) =>
      airport.runways.some((candidate) => candidate.id === runway.id && candidate.lat === runway.lat),
    )?.runways ?? [runway])
      this.terrain.patchRunway(patch);
    if (this.terrain.revision !== revision) this.stage.refreshTerrain();
    this.proxy.invalidate();
    this.runwayScene.setRunway(runway);
    this.cloudDatum = runway.elevation;
    this.pendingRunway = undefined;
  }

  setWeather(weather: Weather): void {
    this.weather = weather;
    this.stage?.setWeather(weather);
    this.clouds?.setWeather(weather);
  }

  resize(): void {
    const { renderer, target, stage, clouds } = this;
    const width = this.container.clientWidth,
      height = this.container.clientHeight;
    if (!renderer || !target || !stage || width === 0 || height === 0) return;
    const ratio = Math.min(
      window.devicePixelRatio || 1,
      matchMedia('(pointer: coarse)').matches ? 1 : MAX_PIXEL_RATIO,
    );
    this.width = width;
    this.height = height;
    renderer.setPixelRatio(ratio);
    renderer.setSize(width, height, false);
    target.setSize(Math.round(width * ratio), Math.round(height * ratio));
    clouds?.resize(Math.round(width * ratio), Math.round(height * ratio));
    stage.resize();
  }

  update(snapshot: SimulationSnapshot, dt: number): void {
    const { renderer, target, composite, stage, clouds, trainer, proxy, runwayScene } = this;
    if (!renderer || !target || !composite || !stage || !clouds || !trainer || !proxy || !runwayScene) return;
    const { state, sensors } = snapshot;
    if (sensors.utc > 0) this.lastUtc = sensors.utc;
    const pose = this.rig.update(snapshot, dt),
      aspect = this.width / this.height,
      near = this.rig.mode === 'cockpit' ? 0.12 : 0.5;
    try {
      stage.render(pose.eye, pose.forward, pose.up, pose.fov, aspect, Math.max(near, 0.5), this.lastUtc);
    } catch (error) {
      this.problem = `Globe render failed: ${error instanceof Error ? error.message : String(error)}`;
    }
    const geo = fromECEF(state.position),
      up = unit(sub([0, 0, 0], nedBasis(geo.lat, geo.lon)[2])),
      sun = sunDirectionEcef(this.lastUtc),
      sunElevation = Math.asin(clamp(dot(sun, up), -1, 1));
    this.placeCamera(pose.forward, pose.up, pose.fov, aspect, near);
    const relative = sub(state.position, pose.eye),
      rotation = qmul(state.attitude, MODEL_TO_BODY);
    trainer.root.position.set(relative[0], relative[1], relative[2]);
    trainer.root.quaternion.set(rotation[1], rotation[2], rotation[3], rotation[0]);
    trainer.update(snapshot, dt);
    this.updateSun(sun, sunElevation, up, relative);
    const ground = this.terrain.surfaceEllipsoid(geo.lat, geo.lon);
    proxy.update(
      state.position,
      pose.eye,
      Number.isNaN(ground) ? Number.POSITIVE_INFINITY : geo.altitude - ground,
    );
    runwayScene.update(pose.eye, sunElevation, pose.fov, this.height * renderer.getPixelRatio(), dt);
    renderer.setRenderTarget(target);
    renderer.setClearColor(0x000000, 0);
    renderer.clear();
    renderer.render(this.scene, this.camera);
    const eyeGeo = fromECEF(pose.eye),
      undulation = this.terrain.geoid(eyeGeo.lat, eyeGeo.lon);
    const cloudy = clouds.active;
    if (cloudy) {
      const groundMsl = (Number.isNaN(ground) ? 0 : ground) - undulation;
      clouds.render(
        this.camera,
        target.depthTexture!,
        pose.eye,
        up,
        eyeGeo.altitude - undulation,
        groundMsl,
        this.cloudDatum ?? groundMsl,
        sun,
        sunElevation,
        dt,
      );
    }
    composite.uniforms.cloudOn!.value = cloudy ? 1 : 0;
    (composite.uniforms.cloudTexel!.value as Vector2).set(1 / clouds.target.width, 1 / clouds.target.height);
    renderer.setRenderTarget(null);
    renderer.render(this.quadScene, this.quadCamera);
  }

  destroy(): void {
    this.observer.disconnect();
    this.canvas.removeEventListener('webglcontextlost', this.onContextLost);
    this.canvas.removeEventListener('webglcontextrestored', this.onContextRestored);
    this.trainer?.dispose();
    this.runwayScene?.dispose();
    this.proxy?.dispose();
    this.clouds?.dispose();
    this.environment?.dispose();
    this.pmrem?.dispose();
    this.target?.depthTexture?.dispose();
    this.target?.dispose();
    this.composite?.dispose();
    this.quad.dispose();
    this.skyGeometry.dispose();
    this.skyMaterial.dispose();
    this.sunLight.shadow.map?.dispose();
    this.renderer?.dispose();
    this.stage?.destroy();
    this.root.remove();
    this.renderer = undefined;
    this.stage = undefined;
    this.phase = 'Renderer destroyed';
  }

  private showAttribution(mode: ImageryMode): void {
    this.attribution.textContent = `${IMAGERY[mode].attribution} | ${ELEVATION_ATTRIBUTION}`;
  }

  private placeCamera(forward: Vec3, up: Vec3, fov: number, aspect: number, near: number): void {
    const right = unit(cross(forward, up)),
      trueUp = cross(right, forward),
      camera = this.camera;
    this.basis.set(
      right[0],
      trueUp[0],
      -forward[0],
      0,
      right[1],
      trueUp[1],
      -forward[1],
      0,
      right[2],
      trueUp[2],
      -forward[2],
      0,
      0,
      0,
      0,
      1,
    );
    camera.position.set(0, 0, 0);
    camera.quaternion.setFromRotationMatrix(this.basis);
    camera.fov = (fov * 180) / Math.PI;
    camera.aspect = aspect;
    camera.near = near;
    camera.far = FAR_PLANE;
    camera.updateProjectionMatrix();
    camera.updateMatrixWorld(true);
  }

  private updateSun(sun: Vec3, elevation: number, up: Vec3, focus: Vec3): void {
    const day = smoothstep(-0.05, 0.08, elevation),
      warm = smoothstep(0, 0.35, elevation),
      light = this.sunLight;
    light.intensity = 3.4 * day;
    light.color.setRGB(1, 0.72 + 0.26 * warm, 0.48 + 0.46 * warm);
    light.visible = day > 0.002;
    light.position.set(focus[0] + sun[0] * 70, focus[1] + sun[1] * 70, focus[2] + sun[2] * 70);
    light.target.position.set(focus[0], focus[1], focus[2]);
    light.target.updateMatrixWorld();
    const moved = Math.max(
      Math.hypot(...sub(sun, this.environmentSun)),
      Math.hypot(...sub(up, this.environmentUp)),
    );
    if (moved < ENVIRONMENT_REFRESH || !this.pmrem) return;
    const uniforms = this.skyMaterial.uniforms as {
      up: { value: Vector3 };
      sun: { value: Vector3 };
      day: { value: number };
    };
    uniforms.up.value.set(...up);
    uniforms.sun.value.set(...sun);
    uniforms.day.value = 0.02 + day;
    const next = this.pmrem.fromScene(this.skyScene, 0, 0.1, 1000);
    this.scene.environment = next.texture;
    this.environment?.dispose();
    this.environment = next;
    this.environmentSun = sun;
    this.environmentUp = up;
  }
}
