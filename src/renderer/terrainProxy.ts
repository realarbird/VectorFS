import {
  BufferAttribute,
  BufferGeometry,
  DoubleSide,
  Group,
  Mesh,
  MeshBasicMaterial,
  ShadowMaterial,
} from 'three';
import { sub, type Vec3 } from '../physics/math';
import { fromECEF, nedBasis, toECEF } from '../physics/geodesy';
import type { WorldTerrain } from '../world/terrain';

const CELLS = 160;
const RADIUS = 5000;
const REBUILD_DISTANCE = 30;
const MAX_HEIGHT_AGL = 2500;
/** Share of the grid that is uniform. The rest grows as the fourth power, keeping cells near DEM spacing within the rebuild distance. */
const UNIFORM = 0.03;
/** Fixed drop that resolves the tie with the coplanar runway mesh. */
const BASE_SINK = 0.003;
/** Cell size at which the error-covering drop reaches one metre; large cells bridge terrain the true surface dips under. */
const SINK_SCALE = 60;
/** Lifts the shadow catcher above paint, so it covers runway and grass alike. */
const SHADOW_LIFT = 0.02;

/** Offset in metres of grid coordinate `s`, from -1 to 1. */
export const gridOffset = (s: number) =>
  Math.sign(s) * RADIUS * (UNIFORM * Math.abs(s) + (1 - UNIFORM) * s ** 4);
const gridSpacing = (s: number) => Math.abs(gridOffset(s + 2 / CELLS) - gridOffset(s));

/**
 * Depth-only copy of the shared terrain around the aircraft. It stops the Three layer drawing through
 * Cesium ground it cannot see, and catches the aircraft shadow. Vertices are sunk by a function of cell size,
 * so the proxy lies under the true surface and cannot punch holes in the coincident runway mesh.
 */
export class TerrainProxy {
  readonly group = new Group();
  private readonly geometry = new BufferGeometry();
  private readonly positions = new Float32Array((CELLS + 1) ** 2 * 3);
  private readonly depthMaterial = new MeshBasicMaterial({ colorWrite: false, side: DoubleSide });
  private readonly shadowMaterial = new ShadowMaterial({ opacity: 0.42 });
  private anchor: Vec3 | undefined;
  private builtRevision = -1;
  private tilesVersion = 0;

  constructor(private readonly terrain: WorldTerrain) {
    const indices = new Uint32Array(CELLS * CELLS * 6),
      normals = new Float32Array(this.positions.length);
    let at = 0;
    for (let j = 0; j < CELLS; j++)
      for (let i = 0; i < CELLS; i++) {
        const a = j * (CELLS + 1) + i,
          b = a + 1,
          c = a + CELLS + 1,
          d = c + 1;
        indices.set([a, c, b, b, c, d], at);
        at += 6;
      }
    this.geometry.setAttribute('position', new BufferAttribute(this.positions, 3));
    this.geometry.setAttribute('normal', new BufferAttribute(normals, 3));
    this.geometry.setIndex(new BufferAttribute(indices, 1));
    const depth = new Mesh(this.geometry, this.depthMaterial),
      shadow = new Mesh(this.geometry, this.shadowMaterial);
    depth.renderOrder = -100;
    shadow.renderOrder = 5;
    shadow.receiveShadow = true;
    depth.frustumCulled = shadow.frustumCulled = false;
    this.shadowMaterial.onBeforeCompile = (shader) => {
      shader.vertexShader = shader.vertexShader.replace(
        '#include <begin_vertex>',
        `#include <begin_vertex>\ntransformed += normal * ${SHADOW_LIFT.toFixed(3)};`,
      );
    };
    this.group.add(depth, shadow);
    this.group.visible = false;
  }

  invalidate(): void {
    this.anchor = undefined;
  }

  update(focus: Vec3, eye: Vec3, agl: number): void {
    if (agl > MAX_HEIGHT_AGL) {
      this.group.visible = false;
      return;
    }
    if (
      !this.anchor ||
      this.builtRevision !== this.terrain.revision ||
      Math.hypot(...sub(focus, this.anchor)) > REBUILD_DISTANCE ||
      ++this.tilesVersion % 300 === 0
    )
      this.rebuild(focus);
    this.group.visible = true;
    const offset = sub(this.anchor!, eye);
    this.group.position.set(offset[0], offset[1], offset[2]);
  }

  private rebuild(focus: Vec3): void {
    const geo = fromECEF(focus),
      down = nedBasis(geo.lat, geo.lon)[2];
    const cos = Math.max(Math.cos(geo.lat), 1e-3),
      metresLon = 6378137 * cos,
      metresLat = 6356752,
      normals = this.geometry.getAttribute('normal');
    const ground = this.terrain.surfaceEllipsoid(geo.lat, geo.lon),
      fallback = (Number.isNaN(ground) ? geo.altitude : ground) - 1000;
    const reference = toECEF(geo.lat, geo.lon, geo.altitude);
    let v = 0;
    for (let j = 0; j <= CELLS; j++) {
      const sv = (j / CELLS) * 2 - 1,
        n = gridOffset(sv),
        spacingNorth = gridSpacing(Math.min(sv, -sv));
      for (let i = 0; i <= CELLS; i++) {
        const su = (i / CELLS) * 2 - 1,
          e = gridOffset(su),
          lat = geo.lat + n / metresLat,
          lon = geo.lon + e / metresLon;
        const spacing = Math.max(spacingNorth, gridSpacing(Math.min(su, -su))),
          height = this.terrain.surfaceEllipsoid(lat, lon);
        const point = sub(
          toECEF(
            lat,
            lon,
            (Number.isNaN(height) ? fallback : height) - BASE_SINK - (spacing / SINK_SCALE) ** 2,
          ),
          reference,
        );
        this.positions.set(point, v * 3);
        normals.setXYZ(v++, -down[0], -down[1], -down[2]);
      }
    }
    this.geometry.getAttribute('position').needsUpdate = true;
    normals.needsUpdate = true;
    this.anchor = reference;
    this.builtRevision = this.terrain.revision;
  }

  dispose(): void {
    this.geometry.dispose();
    this.depthMaterial.dispose();
    this.shadowMaterial.dispose();
  }
}
