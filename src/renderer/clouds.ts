import {
  ClampToEdgeWrapping,
  Data3DTexture,
  GLSL3,
  HalfFloatType,
  LinearFilter,
  Matrix3,
  Matrix4,
  Mesh,
  OrthographicCamera,
  PlaneGeometry,
  RepeatWrapping,
  RGFormat,
  RGBAFormat,
  Scene,
  ShaderMaterial,
  UnsignedByteType,
  Vector3,
  WebGLRenderTarget,
  type DepthTexture,
  type PerspectiveCamera,
  type WebGLRenderer,
} from 'three';
import type { Vec3 } from '../physics/math';
import type { Weather } from '../physics/types';

const NOISE_SIZE = 64;
const SHAPE_SCALE = 5200,
  DETAIL_SCALE = 610,
  COVERAGE_SCALE = 46000;
const LAYER_DEPTH = 1500;
const EARTH_RADIUS = 6371000;
const SCALES = [0.25, 0.334, 0.5] as const;
const STEP_COUNTS = [26, 38, 56] as const;

const VERTEX = /* glsl */ `
out vec2 vUv;
void main() { vUv = uv; gl_Position = vec4(position.xy, 0.0, 1.0); }`;

const FRAGMENT = /* glsl */ `
precision highp float;
precision highp sampler3D;
in vec2 vUv;
uniform sampler3D noise;
uniform sampler2D depthMap;
uniform mat4 inverseProjection;
uniform mat3 viewToWorld;
uniform vec3 up, sun, sunColor, skyColor, offsetShape, offsetDetail, offsetCover;
uniform float height, base, top, ground, coverage, earthRadius, frame, visibility;
uniform int steps;
out vec4 result;

float altitudeAt(vec3 p) { return height + dot(p, up) + dot(p, p) / (2.0 * earthRadius); }
/* Ray parameter where altitude reaches a, using a stable small-curvature expansion. Returns -1 when missed. */
vec2 shell(float a, float mu) {
  float d = mu * mu - 2.0 * (height - a) / earthRadius;
  if (d < 0.0) return vec2(-1.0);
  float root = sqrt(d);
  return earthRadius * vec2(-mu - root, -mu + root);
}
float remap(float x, float a, float b, float c, float d) { return c + (x - a) * (d - c) / (b - a); }
float density(vec3 p, bool detailed) {
  float fraction = clamp((altitudeAt(p) - base) / (top - base), 0.0, 1.0);
  float profile = smoothstep(0.0, 0.1, fraction) * smoothstep(1.0, 0.45, fraction);
  float cover = texture(noise, (p + offsetCover) / ${COVERAGE_SCALE.toFixed(1)}).r;
  float amount = clamp(coverage * 1.3 + (cover - 0.5) * 0.8, 0.0, 1.0);
  vec2 shape = texture(noise, (p + offsetShape) / ${SHAPE_SCALE.toFixed(1)}).rg;
  float body = clamp(remap(shape.r * 0.72 + shape.g * 0.28, 1.0 - amount, 1.0, 0.0, 1.0), 0.0, 1.0) * profile;
  if (body <= 0.0 || !detailed) return body;
  vec2 fine = texture(noise, (p + offsetDetail) / ${DETAIL_SCALE.toFixed(1)}).rg;
  return clamp(body - (1.0 - fine.g * 0.6 - fine.r * 0.4) * 0.34 * (1.0 - body), 0.0, 1.0);
}
float phase(float c, float g) { float h = g * g; return (1.0 - h) / (12.566 * pow(1.0 + h - 2.0 * g * c, 1.5)); }
float lightMarch(vec3 p) {
  float optical = 0.0, stride = 70.0;
  for (int i = 0; i < 5; i++) {
    p += sun * stride;
    optical += density(p, false) * stride;
    stride *= 1.5;
  }
  return exp(-optical * 0.012);
}
void main() {
  vec4 clip = inverseProjection * vec4(vUv * 2.0 - 1.0, 1.0, 1.0);
  vec3 view = clip.xyz / clip.w, rayView = normalize(view), ray = viewToWorld * rayView;
  float mu = dot(ray, up), start = 0.0, finish = 0.0;
  vec2 lower = shell(base, mu), upper = shell(top, mu);
  if (height < base) {
    if (lower.y < 0.0) { result = vec4(0.0); return; }
    start = lower.y; finish = upper.y;
  } else if (height > top) {
    if (upper.x < 0.0) { result = vec4(0.0); return; }
    start = upper.x; finish = lower.x > 0.0 ? lower.x : upper.y;
  } else {
    finish = lower.x > 0.0 ? lower.x : upper.y;
  }
  vec2 terrain = shell(ground, mu);
  if (terrain.x > 0.0) finish = min(finish, terrain.x);
  float stored = texelFetch(depthMap, ivec2(vUv * vec2(textureSize(depthMap, 0))), 0).r;
#ifdef REVERSED_DEPTH
  if (stored > 0.0) {
    vec4 surface = inverseProjection * vec4(vUv * 2.0 - 1.0, stored, 1.0);
#else
  if (stored < 1.0) {
    vec4 surface = inverseProjection * vec4(vUv * 2.0 - 1.0, stored * 2.0 - 1.0, 1.0);
#endif
    finish = min(finish, length(surface.xyz / surface.w));
  }
  finish = min(finish, start + 42000.0);
  if (finish <= start) { result = vec4(0.0); return; }
  float stride = (finish - start) / float(steps);
  float dither = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))) + frame * 0.61803399);
  float t = start + stride * dither, transmittance = 1.0;
  float cosine = dot(ray, sun), scatter = mix(phase(cosine, 0.72), phase(cosine, -0.2), 0.32);
  vec3 light = vec3(0.0);
  for (int i = 0; i < steps && transmittance > 0.015; i++, t += stride) {
    vec3 p = ray * t;
    float d = density(p, false);
    if (d <= 0.0) continue;
    d = density(p, true);
    if (d <= 0.0) continue;
    float direct = lightMarch(p), powder = 1.0 - exp(-d * 9.0), absorbed = exp(-d * stride * 0.014);
    float fraction = clamp((altitudeAt(p) - base) / (top - base), 0.0, 1.0);
    vec3 energy = sunColor * direct * scatter * 7.5 * mix(0.55, 1.0, powder) + skyColor * mix(0.45, 1.0, fraction);
    light += transmittance * (1.0 - absorbed) * energy;
    transmittance *= absorbed;
  }
  float fade = exp(-start / max(visibility * 2.2, 500.0));
  result = vec4(light, 1.0 - transmittance) * fade;
}`;

async function buildNoise(): Promise<Uint8Array> {
  const size = NOISE_SIZE,
    data = new Uint8Array(size ** 3 * 2);
  let seed = 7193;
  const random = () => {
    seed = (Math.imul(seed, 1664525) + 1013904223) | 0;
    return (seed >>> 0) / 4294967296;
  };
  const octaves = [5, 11, 23].map((cells) => ({
    cells,
    points: Float32Array.from({ length: cells ** 3 * 3 }, random),
  }));
  const worley = (x: number, y: number, z: number, { cells, points }: (typeof octaves)[number]) => {
    const fx = x * cells,
      fy = y * cells,
      fz = z * cells,
      ix = Math.floor(fx),
      iy = Math.floor(fy),
      iz = Math.floor(fz);
    let best = 9;
    for (let dz = -1; dz <= 1; dz++)
      for (let dy = -1; dy <= 1; dy++)
        for (let dx = -1; dx <= 1; dx++) {
          const cx = (ix + dx + cells) % cells,
            cy = (iy + dy + cells) % cells,
            cz = (iz + dz + cells) % cells,
            at = (cz * cells + cy) * cells * 3 + cx * 3;
          const px = ix + dx + points[at]! - fx,
            py = iy + dy + points[at + 1]! - fy,
            pz = iz + dz + points[at + 2]! - fz;
          best = Math.min(best, px * px + py * py + pz * pz);
        }
    return 1 - Math.min(1, Math.sqrt(best));
  };
  /** Periodic value noise, summed over octaves, gives billows that Worley cells alone cannot. */
  const lattice = Float32Array.from({ length: 64 ** 3 }, random);
  const value = (x: number, y: number, z: number, period: number) => {
    const fx = x * period,
      fy = y * period,
      fz = z * period,
      ix = Math.floor(fx),
      iy = Math.floor(fy),
      iz = Math.floor(fz);
    const tx = smooth(fx - ix),
      ty = smooth(fy - iy),
      tz = smooth(fz - iz);
    const at = (dx: number, dy: number, dz: number) =>
      lattice[(((iz + dz) % period) * 64 + ((iy + dy) % period)) * 64 + ((ix + dx) % period)]!;
    const edge = (dy: number, dz: number) => at(0, dy, dz) + (at(1, dy, dz) - at(0, dy, dz)) * tx;
    const face = (dz: number) => edge(0, dz) + (edge(1, dz) - edge(0, dz)) * ty;
    return face(0) + (face(1) - face(0)) * tz;
  };
  const billow = (x: number, y: number, z: number) =>
    value(x, y, z, 4) * 0.55 + value(x, y, z, 8) * 0.28 + value(x, y, z, 16) * 0.17;
  const [coarse, middle, fine] = octaves as [
    (typeof octaves)[number],
    (typeof octaves)[number],
    (typeof octaves)[number],
  ];
  for (let z = 0, i = 0; z < size; z++) {
    for (let y = 0; y < size; y++)
      for (let x = 0; x < size; x++) {
        const u = x / size,
          v = y / size,
          w = z / size;
        const a = worley(u, v, w, coarse),
          b = worley(u, v, w, middle),
          c = worley(u, v, w, fine);
        const cells = a * 0.62 + b * 0.28 + c * 0.1,
          soft = billow(u, v, w);
        data[i++] = Math.round(Math.max(0, Math.min(1, (soft - (1 - cells) * 0.55) / 0.62)) * 255);
        data[i++] = Math.round((b * 0.6 + c * 0.4) * 255);
      }
    if (z % 8 === 7) await new Promise((resolve) => setTimeout(resolve));
  }
  return data;
}

const smooth = (t: number) => t * t * (3 - 2 * t);
const positiveMod = (value: number, modulus: number) => ((value % modulus) + modulus) % modulus;

/** Raymarched cloud layer rendered at reduced resolution, limited by the Three depth buffer and a terrain shell. */
export class CloudPass {
  readonly target: WebGLRenderTarget;
  private readonly scene = new Scene();
  private readonly camera = new OrthographicCamera(-1, 1, 1, -1, 0, 1);
  private readonly geometry = new PlaneGeometry(2, 2);
  private material: ShaderMaterial | undefined;
  private texture: Data3DTexture | undefined;
  private weather: Weather | undefined;
  private drift: Vec3 = [0, 0, 0];
  private level = 1;
  private cooldown = 0;
  private smoothedDt = 1 / 60;
  private frame = 0;
  private width = 1;
  private height = 1;
  private readonly normalMatrix = new Matrix3();

  constructor(private readonly renderer: WebGLRenderer) {
    const hdr =
      renderer.extensions.has('EXT_color_buffer_float') ||
      renderer.extensions.has('EXT_color_buffer_half_float');
    this.target = new WebGLRenderTarget(1, 1, {
      format: RGBAFormat,
      type: hdr ? HalfFloatType : UnsignedByteType,
      depthBuffer: false,
      magFilter: LinearFilter,
      minFilter: LinearFilter,
      wrapS: ClampToEdgeWrapping,
      wrapT: ClampToEdgeWrapping,
    });
  }

  async initialize(): Promise<void> {
    const texture = new Data3DTexture(await buildNoise(), NOISE_SIZE, NOISE_SIZE, NOISE_SIZE);
    texture.format = RGFormat;
    texture.type = UnsignedByteType;
    texture.minFilter = texture.magFilter = LinearFilter;
    texture.wrapS = texture.wrapT = texture.wrapR = RepeatWrapping;
    texture.needsUpdate = true;
    this.texture = texture;
    this.material = new ShaderMaterial({
      glslVersion: GLSL3,
      vertexShader: VERTEX,
      fragmentShader: FRAGMENT,
      depthTest: false,
      depthWrite: false,
      toneMapped: false,
      defines: this.renderer.capabilities.reversedDepthBuffer ? { REVERSED_DEPTH: 1 } : {},
      uniforms: {
        noise: { value: texture },
        depthMap: { value: null },
        inverseProjection: { value: new Matrix4() },
        viewToWorld: { value: new Matrix3() },
        up: { value: new Vector3() },
        sun: { value: new Vector3() },
        sunColor: { value: new Vector3() },
        skyColor: { value: new Vector3() },
        offsetShape: { value: new Vector3() },
        offsetDetail: { value: new Vector3() },
        offsetCover: { value: new Vector3() },
        height: { value: 0 },
        base: { value: 0 },
        top: { value: 0 },
        ground: { value: 0 },
        coverage: { value: 0 },
        earthRadius: { value: EARTH_RADIUS },
        frame: { value: 0 },
        visibility: { value: 50000 },
        steps: { value: STEP_COUNTS[1] },
      },
    });
    const quad = new Mesh(this.geometry, this.material);
    quad.frustumCulled = false;
    this.scene.add(quad);
  }

  get active(): boolean {
    return Boolean(this.material && this.weather && this.weather.cloudCoverage > 0.01);
  }
  get scale(): number {
    return SCALES[this.level]!;
  }

  setWeather(weather: Weather): void {
    this.weather = weather;
  }

  resize(width: number, height: number): void {
    this.width = width;
    this.height = height;
    this.target.setSize(
      Math.max(1, Math.round(width * this.scale)),
      Math.max(1, Math.round(height * this.scale)),
    );
  }

  /** Moves scale and step count one level at a time, with hysteresis, to hold frame time. */
  private adapt(dt: number): void {
    this.smoothedDt += (Math.min(dt, 0.25) - this.smoothedDt) * 0.05;
    if (--this.cooldown > 0) return;
    const next =
      this.smoothedDt > 1 / 42 ? this.level - 1 : this.smoothedDt < 1 / 58 ? this.level + 1 : this.level;
    if (next < 0 || next >= SCALES.length || next === this.level) return;
    this.level = next;
    this.cooldown = 120;
    this.resize(this.width, this.height);
  }

  render(
    camera: PerspectiveCamera,
    depth: DepthTexture,
    eye: Vec3,
    up: Vec3,
    altitude: number,
    ground: number,
    datum: number,
    sun: Vec3,
    sunElevation: number,
    dt: number,
  ): void {
    const material = this.material,
      weather = this.weather;
    if (!material || !weather) return;
    this.adapt(dt);
    const direction = (weather.windDirection * Math.PI) / 180,
      speed = weather.windSpeed * dt;
    const east = unitEast(up),
      north = cross3(up, east),
      toward = [-Math.sin(direction) * speed, -Math.cos(direction) * speed] as const;
    this.drift = [
      this.drift[0] - east[0] * toward[0] - north[0] * toward[1],
      this.drift[1] - east[1] * toward[0] - north[1] * toward[1],
      this.drift[2] - east[2] * toward[0] - north[2] * toward[1],
    ];
    const u = material.uniforms as Record<string, { value: unknown }>;
    const setVector = (name: string, x: number, y: number, z: number) => {
      (u[name]!.value as Vector3).set(x, y, z);
    };
    const offset = (name: string, modulus: number) =>
      setVector(
        name,
        ...(eye.map((value, index) => positiveMod(value + this.drift[index]!, modulus)) as Vec3),
      );
    offset('offsetShape', SHAPE_SCALE);
    offset('offsetDetail', DETAIL_SCALE);
    offset('offsetCover', COVERAGE_SCALE);
    setVector('up', ...up);
    setVector('sun', ...sun);
    const day = Math.max(0, Math.min(1, (sunElevation + 0.08) / 0.3)),
      warm = Math.max(0, Math.min(1, sunElevation / 0.3));
    setVector('sunColor', day * 1.6, day * (1.05 + 0.5 * warm), day * (0.7 + 0.82 * warm));
    setVector('skyColor', 0.03 + 0.62 * day, 0.035 + 0.72 * day, 0.05 + 0.86 * day);
    (u.inverseProjection!.value as Matrix4).copy(camera.projectionMatrixInverse);
    (u.viewToWorld!.value as Matrix3).copy(this.normalMatrix.setFromMatrix4(camera.matrixWorld));
    u.depthMap!.value = depth;
    u.height!.value = altitude;
    u.base!.value = datum + weather.cloudBase;
    u.top!.value = datum + weather.cloudBase + LAYER_DEPTH;
    u.ground!.value = ground;
    u.coverage!.value = weather.cloudCoverage;
    u.visibility!.value = weather.visibility;
    u.frame!.value = this.frame = (this.frame + 1) % 1024;
    u.steps!.value = STEP_COUNTS[this.level];
    this.renderer.setRenderTarget(this.target);
    this.renderer.setClearColor(0x000000, 0);
    this.renderer.clear();
    this.renderer.render(this.scene, this.camera);
  }

  dispose(): void {
    this.target.dispose();
    this.geometry.dispose();
    this.material?.dispose();
    this.texture?.dispose();
  }
}

function unitEast(up: Vec3): Vec3 {
  const length = Math.hypot(up[0], up[1]) || 1;
  return [-up[1] / length, up[0] / length, 0];
}
const cross3 = (a: Vec3, b: Vec3): Vec3 => [
  a[1] * b[2] - a[2] * b[1],
  a[2] * b[0] - a[0] * b[2],
  a[0] * b[1] - a[1] * b[0],
];
