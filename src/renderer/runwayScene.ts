import {
  AdditiveBlending,
  BufferAttribute,
  BufferGeometry,
  CanvasTexture,
  Group,
  Mesh,
  MeshStandardMaterial,
  Points,
  RepeatWrapping,
  ShaderMaterial,
  SRGBColorSpace,
} from 'three';
import { clamp, DEG, smoothstep, sub, type Vec3 } from '../physics/math';
import type { Runway } from '../world/airports';
import type { WorldTerrain } from '../world/terrain';
import { paintQuad, runwayFrame, surfaceStrip, type Place } from './runwayGeometry';

/** The asphalt mesh is the physics surface; only paint rises off it, staying under the shadow catcher in terrainProxy.ts. */
const PAINT_LIFT = 0.01;
const DESIGNATOR_LIFT = 0.015;
const EDGE_SPACING = 60;
const PAPI_OFFSET = 300;
const PAPI_SETTINGS = [3.5, 3.1667, 2.8333, 2.5].map((angle) => angle * DEG);
type Colour = readonly [number, number, number];
const WHITE: Colour = [1, 0.95, 0.82],
  AMBER: Colour = [1, 0.72, 0.22],
  GREEN: Colour = [0.2, 1, 0.45],
  RED: Colour = [1, 0.1, 0.06];

const LIGHT_VERTEX = /* glsl */ `
attribute vec3 tint; attribute float size; varying vec3 vTint;
uniform float viewScale; uniform float intensity;
void main() {
  vec4 view = modelViewMatrix * vec4(position, 1.0);
  gl_Position = projectionMatrix * view;
  float pixels = size * viewScale / max(-view.z, 1.0);
  gl_PointSize = clamp(pixels, 2.5, 34.0);
  vTint = tint * intensity * (0.35 + 0.65 * min(pixels / 2.5, 1.0));
}`;
const LIGHT_FRAGMENT = /* glsl */ `
varying vec3 vTint;
void main() {
  float r = length(gl_PointCoord - 0.5) * 2.0;
  float core = smoothstep(1.0, 0.0, r);
  gl_FragColor = vec4(vTint * core * core * 2.2, 0.0);
}`;

const reciprocalId = (runway: Runway) => {
  const number = String(((Number.parseInt(runway.id, 10) + 17) % 36) + 1).padStart(2, '0'),
    side = runway.id.at(-1);
  return number + (side === 'L' ? 'R' : side === 'R' ? 'L' : side === 'C' ? 'C' : '');
};

function asphaltTexture(): CanvasTexture {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 256;
  const context = canvas.getContext('2d')!,
    image = context.createImageData(256, 256);
  let seed = 90127;
  for (let i = 0; i < image.data.length; i += 4) {
    seed = (Math.imul(seed, 1664525) + 1013904223) | 0;
    const shade = 38 + ((seed >>> 24) & 31);
    image.data.set([shade, shade, shade + 2, 255], i);
  }
  context.putImageData(image, 0, 0);
  const texture = new CanvasTexture(canvas);
  texture.wrapS = texture.wrapT = RepeatWrapping;
  texture.colorSpace = SRGBColorSpace;
  return texture;
}

function designatorTexture(text: string): CanvasTexture {
  const canvas = document.createElement('canvas');
  canvas.width = 256;
  canvas.height = 512;
  const context = canvas.getContext('2d')!;
  context.fillStyle = '#ffffff';
  context.textAlign = 'center';
  context.textBaseline = 'middle';
  const number = text.slice(0, 2),
    side = text.slice(2);
  context.font = '700 210px Arial, sans-serif';
  context.fillText(number, 128, side ? 340 : 256, 240);
  if (side) context.fillText(side, 128, 120, 240);
  const texture = new CanvasTexture(canvas);
  texture.colorSpace = SRGBColorSpace;
  return texture;
}

/** Marked runway, edge, threshold and approach lighting, and PAPI for one selected direction. */
export class RunwayScene {
  readonly group = new Group();
  private readonly lightMaterial = new ShaderMaterial({
    vertexShader: LIGHT_VERTEX,
    fragmentShader: LIGHT_FRAGMENT,
    transparent: true,
    depthWrite: false,
    blending: AdditiveBlending,
    premultipliedAlpha: true,
    uniforms: { viewScale: { value: 1 }, intensity: { value: 1 } },
  });
  private readonly surface = new MeshStandardMaterial({
    map: asphaltTexture(),
    roughness: 0.93,
    metalness: 0,
    color: 0xb8b8b8,
  });
  private readonly paint = new MeshStandardMaterial({
    color: 0xe6e6e0,
    roughness: 0.75,
    metalness: 0,
    polygonOffset: true,
    polygonOffsetFactor: -2,
    polygonOffsetUnits: -2,
  });
  private readonly disposable: { dispose(): void }[] = [];
  private anchor: Vec3 = [0, 0, 0];
  private runway: Runway | undefined;
  private papi: { positions: Vec3[]; start: number; colors: BufferAttribute } | undefined;
  private approachStart = 0;
  private approachCount = 0;
  private lightColors: BufferAttribute | undefined;
  private base: Float32Array | undefined;
  private clock = 0;

  constructor(private readonly terrain: WorldTerrain) {}

  setRunway(runway: Runway): void {
    this.clear();
    this.runway = runway;
    const { anchor, place } = runwayFrame(this.terrain, runway);
    this.anchor = anchor;
    this.buildSurface(runway, place);
    this.buildMarkings(runway, place);
    this.buildLights(runway, place);
  }

  update(eye: Vec3, sunElevation: number, verticalFov: number, viewportHeight: number, dt: number): void {
    if (!this.runway) return;
    const offset = sub(this.anchor, eye);
    this.group.position.set(offset[0], offset[1], offset[2]);
    const uniforms = this.lightMaterial.uniforms as {
      viewScale: { value: number };
      intensity: { value: number };
    };
    uniforms.viewScale.value = (viewportHeight / (2 * Math.tan(verticalFov / 2))) * 0.6;
    uniforms.intensity.value = 0.35 + 0.65 * (1 - smoothstep(-0.02, 0.2, sunElevation));
    this.updatePapi(eye);
    this.updateApproachFlash(dt);
  }

  dispose(): void {
    this.clear();
    this.lightMaterial.dispose();
    this.surface.map?.dispose();
    this.surface.dispose();
    this.paint.dispose();
  }

  private clear(): void {
    for (const item of this.disposable.splice(0)) item.dispose();
    this.group.clear();
    this.papi = undefined;
    this.approachCount = 0;
    this.lightColors = undefined;
    this.runway = undefined;
  }

  private buildSurface(runway: Runway, place: Place): void {
    const { positions, uvs, indices } = surfaceStrip(runway, place);
    const geometry = new BufferGeometry();
    geometry.setAttribute('position', new BufferAttribute(new Float32Array(positions), 3));
    geometry.setAttribute('uv', new BufferAttribute(new Float32Array(uvs), 2));
    geometry.setIndex(indices);
    geometry.computeVertexNormals();
    const mesh = new Mesh(geometry, this.surface);
    mesh.frustumCulled = false;
    this.group.add(mesh);
    this.disposable.push(geometry);
  }

  private buildMarkings(runway: Runway, place: Place): void {
    const positions: number[] = [],
      indices: number[] = [];
    const quad = (a0: number, a1: number, c0: number, c1: number) =>
      paintQuad(positions, indices, place, a0, a1, c0, c1, PAINT_LIFT);
    const half = runway.width / 2,
      displaced = runway.displaced ?? 0,
      length = runway.length;
    const ends: [from: number, sign: number][] = [
      [displaced, 1],
      [length, -1],
    ];
    for (const [from, sign] of ends) {
      const stripes = Math.max(4, Math.floor(runway.width / 7));
      for (let s = 0; s < stripes; s++) {
        const c = -half + 3 + ((2 * half - 6) * (s + 0.5)) / stripes;
        quad(from + sign * 6, from + sign * 36, c - 0.9, c + 0.9);
      }
      for (const distance of [150, 300, 450, 600, 750, 900]) {
        const lateral = Math.min(half - 4, 9);
        const bars = distance === 300 ? 1 : 3 - Math.min(2, Math.floor(distance / 300));
        for (let b = 0; b < bars; b++)
          for (const side of [-1, 1])
            quad(
              from + sign * distance,
              from + sign * (distance + 22.5),
              side * (lateral + b * 2.8),
              side * (lateral + b * 2.8 + 1.8),
            );
      }
      quad(from + sign * 300, from + sign * 345, -half * 0.42, -half * 0.42 + 8);
      quad(from + sign * 300, from + sign * 345, half * 0.42 - 8, half * 0.42);
    }
    for (let a = displaced + 100; a < length - 130; a += 60) quad(a, a + 36, -0.45, 0.45);
    for (const side of [-1, 1]) quad(0, length, side * (half - 0.9), side * (half - 0.2));
    const geometry = new BufferGeometry();
    geometry.setAttribute('position', new BufferAttribute(new Float32Array(positions), 3));
    geometry.setIndex(indices);
    geometry.computeVertexNormals();
    const mesh = new Mesh(geometry, this.paint);
    mesh.frustumCulled = false;
    mesh.renderOrder = 1;
    this.group.add(mesh);
    this.disposable.push(geometry);
    this.addDesignator(runway.id, displaced + 44, 1, place);
    this.addDesignator(reciprocalId(runway), length - 44, -1, place);
  }

  private addDesignator(text: string, along: number, sign: number, place: Place): void {
    const halfWidth = 4.5,
      length = 18,
      near = along,
      far = along + sign * length,
      left = -sign * halfWidth,
      right = sign * halfWidth;
    const positions = [
      ...place(near, left, DESIGNATOR_LIFT),
      ...place(near, right, DESIGNATOR_LIFT),
      ...place(far, left, DESIGNATOR_LIFT),
      ...place(far, right, DESIGNATOR_LIFT),
    ];
    const geometry = new BufferGeometry();
    geometry.setAttribute('position', new BufferAttribute(new Float32Array(positions), 3));
    geometry.setAttribute('uv', new BufferAttribute(new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]), 2));
    geometry.setIndex([0, 1, 2, 1, 3, 2]);
    geometry.computeVertexNormals();
    const texture = designatorTexture(text),
      material = new MeshStandardMaterial({
        map: texture,
        transparent: true,
        roughness: 0.75,
        polygonOffset: true,
        polygonOffsetFactor: -3,
        polygonOffsetUnits: -3,
        depthWrite: false,
      });
    const mesh = new Mesh(geometry, material);
    mesh.frustumCulled = false;
    mesh.renderOrder = 2;
    this.group.add(mesh);
    this.disposable.push(geometry, texture, material);
  }

  private buildLights(runway: Runway, place: Place): void {
    const positions: number[] = [],
      colors: number[] = [],
      sizes: number[] = [];
    const add = (point: Vec3, colour: Colour, size: number) => {
      positions.push(...point);
      colors.push(...colour);
      sizes.push(size);
    };
    const half = runway.width / 2 + 3,
      length = runway.length,
      displaced = runway.displaced ?? 0;
    for (let a = 0; a <= length; a += EDGE_SPACING)
      for (const side of [-1, 1]) add(place(a, side * half, 0.45), length - a < 600 ? AMBER : WHITE, 1.8);
    for (let c = -half; c <= half; c += 3.2) {
      add(place(displaced, c, 0.4), GREEN, 1.6);
      add(place(length + 1, c, 0.4), RED, 1.6);
    }
    this.approachStart = positions.length / 3;
    for (let distance = 60; distance <= 720; distance += 60) {
      for (let c = -6; c <= 6; c += 3) add(place(displaced - distance, c, 0.9), WHITE, 2.2);
      this.approachCount += 5;
    }
    const papiStart = positions.length / 3,
      papiPositions: Vec3[] = [];
    PAPI_SETTINGS.forEach((_setting, index) => {
      const point = place(displaced + PAPI_OFFSET, -(runway.width / 2 + 15 + 9 * index), 0.8);
      papiPositions.push(point);
      add(point, WHITE, 3.6);
    });
    const geometry = new BufferGeometry(),
      tints = new BufferAttribute(new Float32Array(colors), 3);
    geometry.setAttribute('position', new BufferAttribute(new Float32Array(positions), 3));
    geometry.setAttribute('tint', tints);
    geometry.setAttribute('size', new BufferAttribute(new Float32Array(sizes), 1));
    const points = new Points(geometry, this.lightMaterial);
    points.frustumCulled = false;
    points.renderOrder = 8;
    this.group.add(points);
    this.disposable.push(geometry);
    this.lightColors = tints;
    this.base = new Float32Array(colors);
    this.papi = { positions: papiPositions, start: papiStart, colors: tints };
  }

  /** Colours each PAPI unit from the eye's elevation angle, using the generic 3 degree setting. */
  private updatePapi(eye: Vec3): void {
    if (!this.papi) return;
    const relative = sub(eye, this.anchor),
      up = this.upAtAnchor();
    this.papi.positions.forEach((unit, index) => {
      const to = sub(relative, unit),
        height = to[0] * up[0] + to[1] * up[1] + to[2] * up[2];
      const ground = Math.sqrt(Math.max(1, to[0] ** 2 + to[1] ** 2 + to[2] ** 2 - height * height));
      const white = smoothstep(-0.05 * DEG, 0.05 * DEG, Math.atan2(height, ground) - PAPI_SETTINGS[index]!);
      this.papi!.colors.setXYZ(
        this.papi!.start + index,
        1,
        clamp(0.1 + 0.85 * white, 0, 1),
        clamp(0.06 + 0.76 * white, 0, 1),
      );
    });
    this.papi.colors.needsUpdate = true;
  }

  private upAtAnchor(): Vec3 {
    const runway = this.runway!,
      c = Math.cos(runway.lat);
    return [c * Math.cos(runway.lon), c * Math.sin(runway.lon), Math.sin(runway.lat)];
  }

  /** Runs a sequenced flash toward the threshold through the approach lighting. */
  private updateApproachFlash(dt: number): void {
    const colors = this.lightColors,
      base = this.base;
    if (!colors || !base || this.approachCount === 0) return;
    this.clock = (this.clock + dt) % 1;
    const bars = this.approachCount / 5,
      lit = bars - 1 - Math.floor(this.clock * bars);
    for (let bar = 0; bar < bars; bar++)
      for (let k = 0; k < 5; k++) {
        const index = this.approachStart + bar * 5 + k,
          boost = bar === lit ? 2.4 : 1;
        colors.setXYZ(
          index,
          base[index * 3]! * boost,
          base[index * 3 + 1]! * boost,
          base[index * 3 + 2]! * boost,
        );
      }
    colors.needsUpdate = true;
  }
}
