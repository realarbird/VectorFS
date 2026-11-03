import {
  BackSide,
  BoxGeometry,
  BufferAttribute,
  BufferGeometry,
  CanvasTexture,
  CircleGeometry,
  Color,
  CylinderGeometry,
  DoubleSide,
  Group,
  LatheGeometry,
  Mesh,
  MeshBasicMaterial,
  MeshPhysicalMaterial,
  MeshStandardMaterial,
  Object3D,
  Quaternion,
  SphereGeometry,
  SRGBColorSpace,
  TorusGeometry,
  Vector2,
  Vector3,
  type Material,
} from 'three';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { TRAINER } from '../physics/aircraft';
import { DEG, clamp, lerp, type Vec3 } from '../physics/math';
import type { GearDefinition, SimulationSnapshot } from '../physics/types';

/** Joint names double as the node names an optional glTF replacement must use to stay articulated. */
export type JointName =
  | 'aileronLeft'
  | 'aileronRight'
  | 'flapLeft'
  | 'flapRight'
  | 'elevator'
  | 'trimTab'
  | 'rudder'
  | 'propeller'
  | 'wheelNose'
  | 'wheelLeft'
  | 'wheelRight'
  | 'noseSteer'
  | 'gearLeft'
  | 'gearRight'
  | 'noseOleo'
  | 'yoke';

interface Joint {
  node: Object3D;
  axis: Vector3;
  base: Quaternion;
  home: Vector3;
}
type Point = [number, number, number];

const FUSELAGE: readonly (readonly [x: number, top: number, bottom: number, half: number])[] = [
  [2.17, 0.1, -0.15, 0.17],
  [2.08, 0.28, -0.29, 0.38],
  [1.82, 0.41, -0.4, 0.5],
  [1.25, 0.53, -0.44, 0.55],
  [1.02, 0.6, -0.45, 0.56],
  [0.72, 0.85, -0.46, 0.57],
  [0.38, 1.04, -0.46, 0.575],
  [-0.3, 1.07, -0.46, 0.57],
  [-0.9, 1.04, -0.42, 0.54],
  [-1.6, 0.86, -0.32, 0.44],
  [-2.6, 0.62, -0.14, 0.3],
  [-3.6, 0.44, 0.02, 0.18],
  [-4.6, 0.3, 0.12, 0.075],
  [-4.98, 0.26, 0.16, 0.02],
];
const COLUMNS = 48;
const ROWS = 72;
const WING_TOP = 1.06;
const WING_ROOT = 0.5,
  WING_BREAK = 2.75,
  WING_TIP = 5.5;
const WING_LE = 0.86,
  WING_CHORD = 1.62,
  TIP_CHORD = 1.13,
  WING_HINGE = 0.74;
const DIHEDRAL = 1.5 * DEG;
const PROP_X = 2.2,
  PROP_Y = 0.02;
const IDLE_BLUR_RPM = 1100;

const windowAt = (x: number, column: number) => {
  const degrees = (column / COLUMNS) * 360,
    fromTop = Math.min(degrees, 360 - degrees);
  if (x > 0.4 && x < 1.0) return fromTop < 67.5;
  if (x > -0.82 && x < 0.36) return fromTop > 37.5 && fromTop < 82.5;
  if (x > -1.55 && x < -0.92) return fromTop > 45 && fromTop < 82.5;
  return false;
};

function fuselageStation(x: number): [number, number, number] {
  let i = 0;
  while (i < FUSELAGE.length - 2 && x < FUSELAGE[i + 1]![0]) i++;
  const p = (k: number) => FUSELAGE[clamp(k, 0, FUSELAGE.length - 1)]!,
    a = p(i),
    b = p(i + 1),
    t = (a[0] - x) / (a[0] - b[0]);
  const blend = (index: 1 | 2 | 3) => {
    const p0 = p(i - 1)[index],
      p1 = a[index],
      p2 = b[index],
      p3 = p(i + 2)[index];
    return p1 + 0.5 * t * (p2 - p0 + t * (2 * p0 - 5 * p1 + 4 * p2 - p3 + t * (3 * (p1 - p2) + p3 - p0)));
  };
  return [blend(1), blend(2), blend(3)];
}

function gridGeometry(
  rings: Point[][],
  closed: boolean,
  keep: (row: number, column: number) => boolean,
  uv?: (row: number, column: number) => [number, number],
  flip = false,
): BufferGeometry {
  const rows = rings.length,
    columns = rings[0]!.length,
    positions = new Float32Array(rows * columns * 3),
    uvs = new Float32Array(rows * columns * 2),
    indices: number[] = [];
  for (let r = 0; r < rows; r++)
    for (let c = 0; c < columns; c++) {
      positions.set(rings[r]![c]!, (r * columns + c) * 3);
      uvs.set(uv ? uv(r, c) : [r / (rows - 1), c / (columns - 1)], (r * columns + c) * 2);
    }
  const last = closed ? columns : columns - 1;
  for (let r = 0; r < rows - 1; r++)
    for (let c = 0; c < last; c++) {
      if (!keep(r, c)) continue;
      const a = r * columns + c,
        b = r * columns + ((c + 1) % columns),
        d = a + columns,
        e = b + columns;
      if (flip) indices.push(a, b, d, b, e, d);
      else indices.push(a, d, b, b, d, e);
    }
  const geometry = new BufferGeometry();
  geometry.setAttribute('position', new BufferAttribute(positions, 3));
  geometry.setAttribute('uv', new BufferAttribute(uvs, 2));
  geometry.setIndex(indices);
  geometry.computeVertexNormals();
  return geometry;
}

/** NACA 4-digit outline between two chord fractions: aft-top to fore, then fore to aft-bottom. */
function airfoil(
  from: number,
  to: number,
  thickness: number,
  camber: number,
  position: number,
  points = 18,
): [number, number][] {
  const surface = (x: number, side: 1 | -1): [number, number] => {
    const t =
      5 *
      thickness *
      (0.2969 * Math.sqrt(x) - 0.126 * x - 0.3516 * x * x + 0.2843 * x ** 3 - 0.1036 * x ** 4);
    const c =
      camber === 0
        ? 0
        : x < position
          ? (camber / position ** 2) * (2 * position * x - x * x)
          : (camber / (1 - position) ** 2) * (1 - 2 * position + 2 * position * x - x * x);
    return [x, c + side * t];
  };
  const outline: [number, number][] = [];
  for (let i = 0; i <= points; i++)
    outline.push(surface(lerp(to, from, (1 - Math.cos((i / points) * Math.PI)) / 2), 1));
  for (let i = from === 0 ? 1 : 0; i <= points; i++)
    outline.push(surface(lerp(from, to, (1 - Math.cos((i / points) * Math.PI)) / 2), -1));
  return outline;
}

/** Closes a loft end with a fan. */
function capped(rings: Point[][], flip: boolean, uv?: Parameters<typeof gridGeometry>[3]): BufferGeometry {
  const body = gridGeometry(rings, true, () => true, uv, flip),
    index = Array.from(body.index!.array);
  const columns = rings[0]!.length,
    lastRow = (rings.length - 1) * columns;
  for (let c = 1; c < columns - 1; c++) {
    if (flip) {
      index.push(0, c + 1, c, lastRow, lastRow + c, lastRow + c + 1);
    } else {
      index.push(0, c, c + 1, lastRow, lastRow + c + 1, lastRow + c);
    }
  }
  body.setIndex(index);
  return body;
}

const wingChord = (span: number) =>
  span <= WING_BREAK
    ? WING_CHORD
    : lerp(WING_CHORD, TIP_CHORD, (span - WING_BREAK) / (WING_TIP - WING_BREAK));
const wingLeading = (span: number) =>
  span <= WING_BREAK ? WING_LE : WING_LE - (WING_CHORD - wingChord(span)) * 0.25;
const wingHeight = (span: number) => WING_TOP + (span - WING_ROOT) * Math.tan(DIHEDRAL);

function wingPiece(
  start: number,
  end: number,
  from: number,
  to: number,
  side: 1 | -1,
  origin: Point = [0, 0, 0],
): BufferGeometry {
  const outline = airfoil(from, to, 0.12, 0.02, 0.4),
    rings: Point[][] = [];
  for (let i = 0; i <= 6; i++) {
    const span = lerp(start, end, i / 6),
      chord = wingChord(span),
      lead = wingLeading(span),
      up = wingHeight(span);
    rings.push(
      outline.map(([x, y]) => [
        lead - x * chord - origin[0],
        up + y * chord - origin[1],
        side * span - origin[2],
      ]),
    );
  }
  return capped(rings, side < 0);
}

function surfacePiece(rings: Point[][], flip: boolean): BufferGeometry {
  return capped(rings, flip);
}

const travel = (gear: GearDefinition, load: number) => clamp(load / gear.stiffness, 0, gear.maxTravel);
const inset = (point: Point): Point => [point[0], point[1] * 0.985 + 0.004, point[2] * 0.975];

/** Model axes: x forward, y up, z right. */
const bodyToModel = (v: Vec3): Point => [v[0], -v[2], v[1]];

function liveryTexture(): CanvasTexture {
  const canvas = document.createElement('canvas');
  canvas.width = 2048;
  canvas.height = 1024;
  const c = canvas.getContext('2d')!,
    W = canvas.width,
    H = canvas.height;
  c.fillStyle = '#f2f0ea';
  c.fillRect(0, 0, W, H);
  const band = (y: number, h: number, colour: string, from = 0, to = W) => {
    c.fillStyle = colour;
    c.fillRect(from, y, to - from, h);
  };
  for (const centre of [H * 0.25, H * 0.75]) {
    band(centre + 8, 34, '#1f3a5f');
    band(centre + 46, 12, '#c8502e');
  }
  band(H * 0.46, H * 0.08, '#d9d6cd');
  c.strokeStyle = 'rgba(70,74,80,0.55)';
  c.lineWidth = 2;
  for (const centre of [H * 0.25, H * 0.75]) c.strokeRect(W * 0.235, centre - 112, W * 0.135, 200);
  for (const u of [0.13, 0.19, 0.42, 0.56, 0.74]) {
    c.beginPath();
    c.moveTo(W * u, 0);
    c.lineTo(W * u, H);
    c.stroke();
  }
  c.fillStyle = '#1f3a5f';
  c.textAlign = 'center';
  c.textBaseline = 'middle';
  c.font = '700 74px Arial, sans-serif';
  c.fillText('N172VF', W * 0.62, H * 0.25 - 34);
  c.save();
  c.translate(W * 0.62, H * 0.75 + 34);
  c.rotate(Math.PI);
  c.fillText('N172VF', 0, 0);
  c.restore();
  const texture = new CanvasTexture(canvas);
  texture.colorSpace = SRGBColorSpace;
  texture.anisotropy = 8;
  return texture;
}

/** Original procedural high-wing trainer. Gear positions come from the flight model so wheels meet its contact points. */
export class TrainerModel {
  readonly root = new Group();
  private readonly exterior = new Group();
  private readonly joints = new Map<JointName, Joint>();
  private readonly textures: CanvasTexture[] = [];
  private readonly materials = new Set<Material>();
  private external: Group | undefined;
  private readonly bladeGroup = new Group();
  private readonly disc: Mesh;
  private beacon: MeshBasicMaterial | undefined;
  private strobe: MeshBasicMaterial | undefined;
  private propAngle = 0;
  private wheelAngles = [0, 0, 0];
  private clock = 0;
  private readonly scratch = new Quaternion();

  private readonly paint = this.track(
    new MeshPhysicalMaterial({
      color: 0xffffff,
      roughness: 0.34,
      metalness: 0.02,
      clearcoat: 0.7,
      clearcoatRoughness: 0.22,
      side: DoubleSide,
    }),
  );
  private readonly wingPaint = this.track(
    new MeshPhysicalMaterial({
      color: 0xf1efe9,
      roughness: 0.4,
      metalness: 0.02,
      clearcoat: 0.5,
      clearcoatRoughness: 0.3,
    }),
  );
  private readonly metal = this.track(
    new MeshStandardMaterial({ color: 0x9aa0a6, roughness: 0.38, metalness: 0.85 }),
  );
  private readonly rubber = this.track(new MeshStandardMaterial({ color: 0x151517, roughness: 0.9 }));
  private readonly trim = this.track(
    new MeshStandardMaterial({ color: 0x1f3a5f, roughness: 0.45, metalness: 0.1 }),
  );
  private readonly cabin = this.track(new MeshStandardMaterial({ color: 0x2a2c30, roughness: 0.8 }));
  private readonly lining = this.track(
    new MeshStandardMaterial({ color: 0x5a5852, roughness: 0.9, side: BackSide }),
  );
  private readonly seat = this.track(new MeshStandardMaterial({ color: 0x4a4238, roughness: 0.85 }));
  private readonly glass = this.track(
    new MeshPhysicalMaterial({
      color: 0xbfd4dc,
      roughness: 0.04,
      metalness: 0,
      transparent: true,
      opacity: 0.2,
      side: DoubleSide,
      depthWrite: false,
      envMapIntensity: 1.6,
    }),
  );

  constructor() {
    const livery = liveryTexture();
    this.textures.push(livery);
    this.paint.map = livery;
    this.root.add(this.exterior);
    this.buildFuselage();
    this.buildWing(1);
    this.buildWing(-1);
    this.buildTail();
    for (const gear of TRAINER.gear) this.buildGear(gear);
    this.disc = this.buildPropeller();
    this.buildCabin();
    this.buildLights();
    this.exterior.traverse((object) => {
      if (object instanceof Mesh && object.material !== this.glass) {
        object.castShadow = true;
        object.receiveShadow = true;
      }
    });
  }

  update(snapshot: SimulationSnapshot, dt: number): void {
    const { state, controls, sensors } = snapshot,
      [elevator, aileron, rudder, flaps] = state.surfaces;
    this.turn('elevator', -elevator);
    this.turn('aileronRight', -aileron);
    this.turn('aileronLeft', aileron);
    this.turn('flapRight', flaps);
    this.turn('flapLeft', flaps);
    this.turn('rudder', rudder);
    this.turn('trimTab', controls.trim * TRAINER.limits.trim * 2);
    this.turn('noseSteer', -rudder * 0.75);
    this.propAngle = (this.propAngle + (state.rpm / 60) * 2 * Math.PI * dt) % (2 * Math.PI);
    this.turn('propeller', this.propAngle);
    const blur = state.rpm > IDLE_BLUR_RPM;
    this.bladeGroup.visible = !blur;
    this.disc.visible = blur;
    state.wheels.forEach((speed, index) => {
      this.wheelAngles[index] = (this.wheelAngles[index]! - speed * dt) % (2 * Math.PI);
    });
    this.turn('wheelNose', this.wheelAngles[0]!);
    this.turn('wheelLeft', this.wheelAngles[1]!);
    this.turn('wheelRight', this.wheelAngles[2]!);
    const [nose, left, right] = TRAINER.gear as [GearDefinition, GearDefinition, GearDefinition];
    this.slide('noseOleo', travel(nose, sensors.gearLoads[0]));
    this.turn('gearLeft', -Math.atan2(travel(left, sensors.gearLoads[1]), Math.abs(left.position[1]) - 0.4));
    this.turn(
      'gearRight',
      Math.atan2(travel(right, sensors.gearLoads[2]), Math.abs(right.position[1]) - 0.4),
    );
    const yoke = this.joints.get('yoke');
    if (yoke) {
      this.turn('yoke', controls.aileron * 45 * DEG);
      yoke.node.position.x = yoke.home.x - controls.elevator * 0.07;
    }
    this.clock += dt;
    const flash = this.clock % 1.2;
    if (this.beacon)
      this.beacon.color.setRGB(flash < 0.12 ? 9 : 0.5, flash < 0.12 ? 0.6 : 0.02, flash < 0.12 ? 0.3 : 0.01);
    if (this.strobe) this.strobe.color.setScalar(flash > 0.6 && flash < 0.66 ? 18 : 0.4);
  }

  /** Replaces the exterior with a glTF asset. Nodes named after a JointName inherit its articulation. */
  async loadExternal(url: string): Promise<void> {
    const gltf = await new GLTFLoader().loadAsync(url);
    this.clearExternal();
    this.external = gltf.scene;
    this.exterior.visible = false;
    this.root.add(gltf.scene);
    gltf.scene.traverse((object) => {
      if (object instanceof Mesh) object.castShadow = object.receiveShadow = true;
      const joint = this.joints.get(object.name as JointName);
      if (joint)
        this.joints.set(object.name as JointName, {
          node: object,
          axis: joint.axis,
          base: object.quaternion.clone(),
          home: object.position.clone(),
        });
    });
  }

  clearExternal(): void {
    if (!this.external) return;
    this.root.remove(this.external);
    this.external.traverse((object) => {
      if (!(object instanceof Mesh)) return;
      object.geometry.dispose();
      for (const material of Array.isArray(object.material) ? object.material : [object.material]) {
        for (const value of Object.values(material as unknown as Record<string, unknown>))
          if (value && typeof value === 'object' && 'isTexture' in value)
            (value as unknown as { dispose(): void }).dispose();
        (material as Material).dispose();
      }
    });
    this.external = undefined;
    this.exterior.visible = true;
  }

  dispose(): void {
    this.clearExternal();
    this.exterior.traverse((object) => {
      if (object instanceof Mesh) object.geometry.dispose();
    });
    for (const texture of this.textures) texture.dispose();
    for (const material of this.materials) material.dispose();
  }

  private track<T extends Material>(material: T): T {
    this.materials.add(material);
    return material;
  }

  private mesh(geometry: BufferGeometry, material: Material, parent: Object3D, position?: Point): Mesh {
    const mesh = new Mesh(geometry, material);
    if (position) mesh.position.set(...position);
    parent.add(mesh);
    return mesh;
  }

  /** Creates a pivot whose local origin is on the hinge line. */
  private joint(name: JointName, parent: Object3D, position: Point, axis: Point): Group {
    const node = new Group();
    node.name = name;
    node.position.set(...position);
    parent.add(node);
    this.joints.set(name, {
      node,
      axis: new Vector3(...axis).normalize(),
      base: new Quaternion(),
      home: node.position.clone(),
    });
    return node;
  }

  private turn(name: JointName, angle: number): void {
    const joint = this.joints.get(name);
    if (joint)
      joint.node.quaternion.copy(joint.base).multiply(this.scratch.setFromAxisAngle(joint.axis, angle));
  }

  private slide(name: JointName, up: number): void {
    const joint = this.joints.get(name);
    if (joint) joint.node.position.y = joint.home.y + up;
  }

  private buildFuselage(): void {
    const rows = Array.from({ length: ROWS + 1 }, (_, i) =>
      lerp(FUSELAGE[0]![0], FUSELAGE.at(-1)![0], i / ROWS),
    );
    rows.push(0.4, 0.36, 1.0, -0.82, -0.92, -1.55);
    rows.sort((a, b) => b - a);
    const rings = rows.map((x) => {
      const [top, bottom, half] = fuselageStation(x),
        centre = (top + bottom) / 2,
        height = (top - bottom) / 2,
        ring: Point[] = [];
      for (let c = 0; c < COLUMNS; c++) {
        const angle = (c / COLUMNS) * 2 * Math.PI,
          sin = Math.sin(angle),
          cos = Math.cos(angle);
        ring.push([
          x,
          centre + height * Math.sign(cos) * Math.abs(cos) ** 0.77,
          half * Math.sign(sin) * Math.abs(sin) ** 0.77,
        ]);
      }
      return ring;
    });
    const span = rows[0]! - rows.at(-1)!,
      uv = (r: number, c: number): [number, number] => [(rows[0]! - rows[r]!) / span, c / COLUMNS];
    const middle = (r: number) => (rows[r]! + rows[r + 1]!) / 2;
    this.mesh(
      gridGeometry(rings, true, (r, c) => !windowAt(middle(r), c), uv),
      this.paint,
      this.exterior,
    );
    const glass = this.mesh(
      gridGeometry(rings, true, (r, c) => windowAt(middle(r), c), uv),
      this.glass,
      this.exterior,
    );
    const lining = (r: number, c: number) => middle(r) < 1.0 && middle(r) > -1.6 && !windowAt(middle(r), c);
    this.mesh(
      gridGeometry(
        rings.map((ring) => ring.map(inset)),
        true,
        lining,
        uv,
      ),
      this.lining,
      this.exterior,
    ).castShadow = false;
    glass.renderOrder = 6;
    const exhaust = this.mesh(
      new CylinderGeometry(0.035, 0.035, 0.24, 12),
      this.metal,
      this.exterior,
      [1.32, -0.42, 0.14],
    );
    exhaust.rotation.z = Math.PI / 2 + 0.25;
  }

  private buildWing(side: 1 | -1): void {
    const left = side < 0,
      parent = this.exterior;
    this.mesh(wingPiece(WING_ROOT, WING_TIP, 0, WING_HINGE, side), this.wingPaint, parent);
    for (const [from, to] of [
      [WING_ROOT, 0.62],
      [2.75, 3.05],
      [5.1, WING_TIP],
    ] as const)
      this.mesh(wingPiece(from, to, WING_HINGE, 1, side), this.wingPaint, parent);
    const hinge = (name: JointName, from: number, to: number) => {
      const a: Point = [wingLeading(from) - WING_HINGE * wingChord(from), wingHeight(from), side * from];
      const b: Point = [wingLeading(to) - WING_HINGE * wingChord(to), wingHeight(to), side * to];
      const axis: Point = left
        ? [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
        : [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
      const node = this.joint(name, parent, a, axis);
      this.mesh(wingPiece(from, to, WING_HINGE, 1, side, a), this.wingPaint, node);
    };
    hinge(left ? 'flapLeft' : 'flapRight', 0.62, 2.75);
    hinge(left ? 'aileronLeft' : 'aileronRight', 3.05, 5.1);
    const root = new Vector3(0.1, -0.2, side * 0.52),
      tip = new Vector3(0.18, wingHeight(2.95) - 0.08, side * 2.95);
    const strut = this.mesh(
      new CylinderGeometry(0.035, 0.05, root.distanceTo(tip), 10),
      this.wingPaint,
      parent,
      [(root.x + tip.x) / 2, (root.y + tip.y) / 2, (root.z + tip.z) / 2],
    );
    strut.quaternion.setFromUnitVectors(new Vector3(0, 1, 0), tip.clone().sub(root).normalize());
    const cap = this.mesh(
      new SphereGeometry(0.05, 12, 8),
      left
        ? this.track(new MeshBasicMaterial({ color: new Color(6, 0.2, 0.15) }))
        : this.track(new MeshBasicMaterial({ color: new Color(0.15, 5, 0.6) })),
      parent,
      [wingLeading(WING_TIP) - TIP_CHORD * 0.3, wingHeight(WING_TIP), side * (WING_TIP + 0.03)],
    );
    cap.castShadow = false;
  }

  private buildTail(): void {
    const stab = (
      side: 1 | -1,
      from: number,
      to: number,
      origin: Point,
      body = this.exterior as Object3D,
    ) => {
      const outline = airfoil(from, to, 0.1, 0, 0.4),
        rings: Point[][] = [];
      for (let i = 0; i <= 5; i++) {
        const t = i / 5,
          span = lerp(0.05, 1.72, t),
          chord = lerp(1.22, 0.72, t),
          lead = lerp(-3.92, -4.16, t);
        rings.push(
          outline.map(([x, y]) => [
            lead - x * chord - origin[0],
            0.2 + y * chord - origin[1],
            side * span - origin[2],
          ]),
        );
      }
      this.mesh(surfacePiece(rings, side < 0), this.wingPaint, body);
    };
    for (const side of [1, -1] as const) stab(side, 0, 0.62, [0, 0, 0]);
    const hingeX = -3.92 - 0.62 * 1.22;
    const elevator = this.joint('elevator', this.exterior, [hingeX, 0.2, 0], [0, 0, 1]);
    for (const side of [1, -1] as const) stab(side, 0.62, 1, [hingeX, 0.2, 0], elevator);
    const tab = this.joint('trimTab', elevator, [-0.34, 0, -0.5], [0, 0, 1]);
    this.mesh(new BoxGeometry(0.1, 0.012, 0.42), this.trim, tab, [-0.05, 0, 0]);
    const fin = (from: number, to: number, origin: Point, parent: Object3D) => {
      const outline = airfoil(from, to, 0.09, 0, 0.4),
        rings: Point[][] = [];
      for (let i = 0; i <= 5; i++) {
        const t = i / 5,
          height = lerp(0.3, 1.86, t),
          chord = lerp(1.52, 0.68, t),
          lead = lerp(-3.32, -4.42, t);
        rings.push(
          outline.map(([x, y]) => [lead - x * chord - origin[0], height - origin[1], y * chord - origin[2]]),
        );
      }
      this.mesh(surfacePiece(rings, false), this.wingPaint, parent);
    };
    fin(0, 0.72, [0, 0, 0], this.exterior);
    const low: Point = [-3.32 - 0.72 * 1.52, 0.3, 0],
      high: Point = [-4.42 - 0.72 * 0.68, 1.86, 0];
    const rudder = this.joint('rudder', this.exterior, low, [high[0] - low[0], high[1] - low[1], 0]);
    fin(0.72, 1, low, rudder);
  }

  private buildGear(gear: GearDefinition): void {
    const position = bodyToModel(gear.position),
      radius = gear.radius,
      isNose = gear.steering,
      side = Math.sign(gear.position[1]);
    const profile = [
      [0.32, -0.42],
      [0.74, -0.46],
      [0.94, -0.3],
      [1, 0],
      [0.94, 0.3],
      [0.74, 0.46],
      [0.32, 0.42],
    ].map(([r, h]) => new Vector2(r! * radius, h! * radius * 0.82));
    const tyre = new LatheGeometry(profile, 28),
      hub = new CylinderGeometry(radius * 0.36, radius * 0.36, radius * 0.72, 18);
    const addWheel = (name: JointName, parent: Object3D, at: Point) => {
      const wheel = this.joint(name, parent, at, [0, 0, 1]);
      this.mesh(tyre, this.rubber, wheel).rotation.x = Math.PI / 2;
      this.mesh(hub, this.metal, wheel).rotation.x = Math.PI / 2;
    };
    const fairing = (parent: Object3D, at: Point) => {
      const pant = this.mesh(new SphereGeometry(1, 20, 14), this.paint, parent, at);
      pant.scale.set(radius * 1.65, radius * 0.92, radius * 0.5);
    };
    if (isNose) {
      const oleo = this.joint('noseOleo', this.exterior, [position[0], position[1], 0], [0, 1, 0]);
      const steer = this.joint('noseSteer', oleo, [0, 0, 0], [0, 1, 0]);
      const length = -0.45 - position[1];
      this.mesh(new CylinderGeometry(0.03, 0.034, Math.abs(length) + 0.08, 12), this.metal, steer, [
        -0.03,
        length / 2,
        0,
      ]);
      addWheel('wheelNose', steer, [0, 0, 0]);
      fairing(steer, [0, 0.02, 0]);
      return;
    }
    const rootZ = side * 0.44,
      rootY = -0.38,
      name = side < 0 ? 'gearLeft' : 'gearRight';
    const leaf = this.joint(name, this.exterior, [position[0], rootY, rootZ], [1, 0, 0]);
    const tipY = position[1] - rootY + 0.08,
      tipZ = position[2] - rootZ,
      length = Math.hypot(tipY, tipZ);
    const spring = this.mesh(new BoxGeometry(0.1, length, 0.03), this.paint, leaf, [0, tipY / 2, tipZ / 2]);
    spring.rotation.x = side * Math.atan2(Math.abs(tipZ), Math.abs(tipY));
    addWheel(side < 0 ? 'wheelLeft' : 'wheelRight', leaf, [0, position[1] - rootY, tipZ]);
    fairing(leaf, [0, position[1] - rootY + 0.03, tipZ]);
  }

  private buildPropeller(): Mesh {
    const spinnerProfile = [
      [0, 0.3],
      [0.05, 0.28],
      [0.11, 0.2],
      [0.15, 0.1],
      [0.165, 0],
    ].map(([r, h]) => new Vector2(r!, h!));
    const hub = this.joint('propeller', this.exterior, [PROP_X, PROP_Y, 0], [1, 0, 0]);
    const spinner = this.mesh(new LatheGeometry(spinnerProfile, 24), this.trim, hub, [-0.03, 0, 0]);
    spinner.rotation.z = -Math.PI / 2;
    hub.add(this.bladeGroup);
    const tip = TRAINER.propDiameter / 2,
      outline = airfoil(0, 1, 0.12, 0.03, 0.4, 8);
    const material = this.track(
      new MeshStandardMaterial({ color: 0x17181a, roughness: 0.55, metalness: 0.15 }),
    );
    for (const sign of [1, -1] as const) {
      const rings: Point[][] = [];
      for (let i = 0; i <= 10; i++) {
        const t = i / 10,
          r = lerp(0.1, tip, t),
          chord =
            lerp(0.1, 0.16, Math.sin((Math.min(1, t * 1.25) * Math.PI) / 1.3)) *
            (t > 0.92 ? 1 - (t - 0.92) * 5 : 1),
          twist = lerp(38, 13, t) * DEG * sign;
        rings.push(
          outline.map(([x, y]) => {
            const px = (x - 0.4) * chord,
              py = y * chord;
            return [
              py * Math.cos(twist) - px * Math.sin(twist),
              sign * r,
              px * Math.cos(twist) * sign + py * Math.sin(twist),
            ];
          }),
        );
      }
      this.mesh(capped(rings, sign < 0), material, this.bladeGroup);
    }
    const disc = this.mesh(
      new CircleGeometry(tip, 48),
      this.track(
        new MeshBasicMaterial({
          color: 0x24262a,
          transparent: true,
          opacity: 0.16,
          side: DoubleSide,
          depthWrite: false,
        }),
      ),
      hub,
      [0.01, 0, 0],
    );
    disc.rotation.y = Math.PI / 2;
    disc.visible = false;
    return disc;
  }

  private buildCabin(): void {
    const parent = this.exterior;
    this.mesh(new BoxGeometry(2.1, 0.04, 1.08), this.cabin, parent, [-0.1, -0.3, 0]);
    this.mesh(new BoxGeometry(0.05, 0.46, 1.06), this.cabin, parent, [0.97, 0.26, 0]);
    this.mesh(new BoxGeometry(0.2, 0.04, 1.06), this.cabin, parent, [0.92, 0.5, 0]);
    for (const z of [-0.27, 0.27]) {
      this.mesh(new BoxGeometry(0.46, 0.09, 0.42), this.seat, parent, [-0.12, -0.05, z]);
      this.mesh(new BoxGeometry(0.09, 0.62, 0.42), this.seat, parent, [-0.34, 0.3, z]);
    }
    this.mesh(new BoxGeometry(0.46, 0.09, 1), this.seat, parent, [-0.95, -0.05, 0]);
    this.mesh(new BoxGeometry(0.09, 0.6, 1), this.seat, parent, [-1.16, 0.26, 0]);
    const yoke = this.joint('yoke', parent, [0.72, 0.3, -0.27], [1, 0, 0]);
    this.mesh(new TorusGeometry(0.1, 0.012, 8, 24, Math.PI), this.cabin, yoke, [0, -0.02, 0]).rotation.set(
      0,
      Math.PI / 2,
      Math.PI,
    );
    const column = this.mesh(
      new CylinderGeometry(0.012, 0.012, 0.25, 8),
      this.metal,
      parent,
      [0.84, 0.3, -0.27],
    );
    column.rotation.z = Math.PI / 2;
  }

  private buildLights(): void {
    const parent = this.exterior;
    this.beacon = this.track(new MeshBasicMaterial({ color: new Color(0.5, 0.02, 0.01) }));
    this.strobe = this.track(new MeshBasicMaterial({ color: new Color(0.4, 0.4, 0.4) }));
    this.mesh(new SphereGeometry(0.05, 12, 8), this.beacon, parent, [-4.86, 1.92, 0]);
    this.mesh(new SphereGeometry(0.03, 8, 6), this.strobe, parent, [-5.02, 0.27, 0]);
    this.mesh(
      new SphereGeometry(0.075, 12, 8),
      this.track(new MeshBasicMaterial({ color: new Color(3.2, 3.1, 2.7) })),
      parent,
      [wingLeading(1.7) + 0.005, WING_TOP + 0.03, -1.7],
    );
  }
}
