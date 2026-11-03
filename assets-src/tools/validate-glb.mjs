/**
 * Binary glTF 2.0 (.glb) validator for VectorFS Trainer 180 exterior blockout.
 *
 * Verifies without third-party dependencies:
 * 1. Valid GLB 2.0 container (JSON + BIN chunks).
 * 2. All 16 JointName nodes from src/renderer/trainer.ts exist uniquely with
 *    identity rotation [0,0,0,1] and unit scale [1,1,1].
 * 3. Joint hierarchy matches trainer.ts (noseOleo -> noseSteer -> wheelNose,
 *    gearLeft -> wheelLeft, gearRight -> wheelRight, elevator -> trimTab).
 * 4. Every joint world position and vfs_axis matches physics (TRAINER) and
 *    profile hinge lines within 0.1 mm (1e-4 m).
 * 5. Uncompressed tire bottom vertex Y of wheelNose, wheelLeft, and wheelRight
 *    touches axle_y - radius within 0.5 mm (exact physics ground contact).
 * 6. Overall airframe bounds (span, length, height) and triangle budget report.
 */
import { readFile } from 'node:fs/promises';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const dimsPath = resolve(here, '../aircraft/trainer180/dims.json');

const glbArg = process.argv[2] ?? (process.env.VFS_ASSETS_OUT
  ? resolve(process.env.VFS_ASSETS_OUT, 'trainer180/trainer180_exterior.glb')
  : null);

if (!glbArg) {
  console.error('usage: node assets-src/tools/validate-glb.mjs <path/to/trainer180_exterior.glb>');
  process.exit(2);
}

const dims = JSON.parse(await readFile(dimsPath, 'utf8'));
const buf = await readFile(glbArg);

if (buf.length < 20 || buf.readUInt32LE(0) !== 0x46546c67 || buf.readUInt32LE(4) !== 2) {
  throw new Error(`${glbArg} is not a valid glTF 2.0 binary (.glb)`);
}

let offset = 12;
let gltf = null;
let binChunk = null;
while (offset + 8 <= buf.length) {
  const chunkLen = buf.readUInt32LE(offset);
  const chunkType = buf.readUInt32LE(offset + 4);
  const data = buf.subarray(offset + 8, offset + 8 + chunkLen);
  if (chunkType === 0x4e4f534a) gltf = JSON.parse(data.toString('utf8'));
  else if (chunkType === 0x004e4942) binChunk = data;
  offset += 8 + chunkLen;
}
if (!gltf || !binChunk) throw new Error('Missing JSON or BIN chunk in GLB');

const nodes = gltf.nodes ?? [];
const meshes = gltf.meshes ?? [];
const accessors = gltf.accessors ?? [];
const bufferViews = gltf.bufferViews ?? [];

// Build parent map & world translation (while asserting identity rotation/scale on joints)
const parentOf = new Map();
nodes.forEach((n, idx) => {
  for (const c of n.children ?? []) parentOf.set(c, idx);
});

function quatMul(a, b) {
  return [
    a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
    a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
    a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
    a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
  ];
}

function quatRotVec(q, v) {
  const [qx, qy, qz, qw] = q;
  const uvx = qy * v[2] - qz * v[1];
  const uvy = qz * v[0] - qx * v[2];
  const uvz = qx * v[1] - qy * v[0];
  const uuvx = qy * uvz - qz * uvy;
  const uuvy = qz * uvx - qx * uvz;
  const uuvz = qx * uvy - qy * uvx;
  return [
    v[0] + 2 * (qw * uvx + uuvx),
    v[1] + 2 * (qw * uvy + uuvy),
    v[2] + 2 * (qw * uvz + uuvz),
  ];
}

function worldTransform(idx) {
  const chain = [];
  let cur = idx;
  while (cur !== undefined) {
    chain.push(cur);
    cur = parentOf.get(cur);
  }
  chain.reverse();
  let pos = [0, 0, 0];
  let rot = [0, 0, 0, 1];
  for (const nIdx of chain) {
    const n = nodes[nIdx];
    if (n.matrix) throw new Error(`Node ${n.name ?? nIdx} uses raw matrix instead of TRS`);
    const s = n.scale ?? [1, 1, 1];
    if (Math.hypot(s[0] - 1, s[1] - 1, s[2] - 1) > 1e-5) {
      throw new Error(`Node ${n.name ?? nIdx} has non-unit scale: ${JSON.stringify(s)}`);
    }
    const t = n.translation ?? [0, 0, 0];
    const rt = quatRotVec(rot, t);
    pos = [pos[0] + rt[0], pos[1] + rt[1], pos[2] + rt[2]];
    const r = n.rotation ?? [0, 0, 0, 1];
    rot = quatMul(rot, r);
  }
  return { pos, rot };
}

const bodyToModel = ([bx, by, bz]) => [bx, -bz, by];
const lerp = (a, b, t) => a + (b - a) * t;
const norm3 = ([x, y, z]) => {
  const n = Math.hypot(x, y, z);
  return [x / n, y / n, z / n];
};

const w = dims.profileModelSpace.wing;
const wingChord = (sp) =>
  sp <= w.breakSpan
    ? w.rootChord
    : lerp(w.rootChord, w.tipChord, (sp - w.breakSpan) / (w.tipSpan - w.breakSpan));
const wingLead = (sp) =>
  sp <= w.breakSpan ? w.rootLeadingX : w.rootLeadingX - (w.rootChord - wingChord(sp)) * 0.25;
const wingY = (sp) => w.topY + (sp - w.rootSpan) * Math.tan(w.dihedralRad);

function wingHingeSpec(s0, s1, side) {
  const a = [wingLead(s0) - w.hingeChordFraction * wingChord(s0), wingY(s0), side * s0];
  const b = [wingLead(s1) - w.hingeChordFraction * wingChord(s1), wingY(s1), side * s1];
  const axis = side < 0 ? norm3([a[0] - b[0], a[1] - b[1], a[2] - b[2]]) : norm3([b[0] - a[0], b[1] - a[1], b[2] - a[2]]);
  return { pos: a, axis };
}

const ht = dims.profileModelSpace.horizontalTail;
const vt = dims.profileModelSpace.verticalTail;
const gearNose = dims.physicsBodyFRD.gear.find((g) => g.id === 'nose');
const gearLeft = dims.physicsBodyFRD.gear.find((g) => g.id === 'left-main');
const gearRight = dims.physicsBodyFRD.gear.find((g) => g.id === 'right-main');

const nosePos = bodyToModel(gearNose.position);
const leftPos = bodyToModel(gearLeft.position);
const rightPos = bodyToModel(gearRight.position);
const leaf = dims.profileModelSpace.mainGearLeafRoot;

const expectedJoints = {
  flapLeft: { ...wingHingeSpec(w.flapSpan[0], w.flapSpan[1], -1), parent: null },
  flapRight: { ...wingHingeSpec(w.flapSpan[0], w.flapSpan[1], 1), parent: null },
  aileronLeft: { ...wingHingeSpec(w.aileronSpan[0], w.aileronSpan[1], -1), parent: null },
  aileronRight: { ...wingHingeSpec(w.aileronSpan[0], w.aileronSpan[1], 1), parent: null },
  elevator: { pos: [ht.hingeX, ht.planeY, 0], axis: [0, 0, 1], parent: null },
  trimTab: {
    pos: [
      ht.hingeX + ht.trimTabLocalOffset[0],
      ht.planeY + ht.trimTabLocalOffset[1],
      ht.trimTabLocalOffset[2],
    ],
    axis: [0, 0, 1],
    parent: 'elevator',
  },
  rudder: {
    pos: vt.hingeLowModel,
    axis: norm3([
      vt.hingeHighModel[0] - vt.hingeLowModel[0],
      vt.hingeHighModel[1] - vt.hingeLowModel[1],
      vt.hingeHighModel[2] - vt.hingeLowModel[2],
    ]),
    parent: null,
  },
  propeller: { pos: dims.profileModelSpace.propeller.hubModel, axis: [1, 0, 0], parent: null },
  noseOleo: { pos: [nosePos[0], nosePos[1], 0], axis: [0, 1, 0], parent: null },
  noseSteer: { pos: [nosePos[0], nosePos[1], 0], axis: [0, 1, 0], parent: 'noseOleo' },
  wheelNose: { pos: [nosePos[0], nosePos[1], 0], axis: [0, 0, 1], parent: 'noseSteer', radius: gearNose.radius },
  gearLeft: { pos: [leftPos[0], leaf.rootY, -leaf.rootAbsZ], axis: [1, 0, 0], parent: null },
  wheelLeft: { pos: leftPos, axis: [0, 0, 1], parent: 'gearLeft', radius: gearLeft.radius },
  gearRight: { pos: [rightPos[0], leaf.rootY, leaf.rootAbsZ], axis: [1, 0, 0], parent: null },
  wheelRight: { pos: rightPos, axis: [0, 0, 1], parent: 'gearRight', radius: gearRight.radius },
  yoke: { pos: dims.profileModelSpace.cabin.yokePivotModel, axis: [1, 0, 0], parent: null },
};

const errors = [];
const nodeByName = new Map();
nodes.forEach((n, idx) => {
  if (!n.name) return;
  if (n.name in expectedJoints && nodeByName.has(n.name)) {
    errors.push(`Duplicate JointName node '${n.name}'`);
  }
  nodeByName.set(n.name, idx);
});

for (const [name, spec] of Object.entries(expectedJoints)) {
  const idx = nodeByName.get(name);
  if (idx === undefined) {
    errors.push(`Missing JointName node '${name}'`);
    continue;
  }
  const n = nodes[idx];
  const { pos, rot } = worldTransform(idx);
  const rotErr = Math.hypot(rot[0], rot[1], rot[2], 1 - Math.abs(rot[3]));
  if (rotErr > 1e-5) {
    errors.push(`Joint '${name}' does not have identity rotation in glTF: ${JSON.stringify(rot)}`);
  }
  const posErr = Math.hypot(pos[0] - spec.pos[0], pos[1] - spec.pos[1], pos[2] - spec.pos[2]);
  if (posErr > 1e-4) {
    errors.push(`Joint '${name}' world pos ${pos.map((v) => v.toFixed(5))} != expected ${spec.pos.map((v) => v.toFixed(5))} (err ${(posErr * 1000).toFixed(3)} mm)`);
  }
  if (spec.parent) {
    const pIdx = parentOf.get(idx);
    const actualParent = pIdx !== undefined ? nodes[pIdx]?.name : null;
    if (actualParent !== spec.parent) {
      errors.push(`Joint '${name}' parent is '${actualParent}', expected '${spec.parent}'`);
    }
  }
  const axisExtra = n.extras?.vfs_axis;
  if (!Array.isArray(axisExtra) || axisExtra.length !== 3) {
    errors.push(`Joint '${name}' missing extras.vfs_axis`);
  } else {
    const axErr = Math.hypot(
      axisExtra[0] - spec.axis[0],
      axisExtra[1] - spec.axis[1],
      axisExtra[2] - spec.axis[2],
    );
    if (axErr > 1e-4) {
      errors.push(`Joint '${name}' vfs_axis ${JSON.stringify(axisExtra)} != expected ${JSON.stringify(spec.axis)}`);
    }
  }
}

// Read POSITION accessors to compute full world bounds, triangle count, and wheel ground-contact patch
function readVec3Accessor(accIdx) {
  const acc = accessors[accIdx];
  if (!acc || acc.type !== 'VEC3' || acc.componentType !== 5126) {
    throw new Error(`Unsupported POSITION accessor ${accIdx}`);
  }
  const bv = bufferViews[acc.bufferView];
  const stride = bv.byteStride ?? 12;
  const base = (bv.byteOffset ?? 0) + (acc.byteOffset ?? 0);
  const out = [];
  for (let i = 0; i < acc.count; i++) {
    const o = base + i * stride;
    out.push([buf.readFloatLE(o + 12 + 8 - 20 + 0), 0, 0]);
  }
  // Read directly from binChunk
  out.length = 0;
  for (let i = 0; i < acc.count; i++) {
    const o = base + i * stride;
    out.push([binChunk.readFloatLE(o), binChunk.readFloatLE(o + 4), binChunk.readFloatLE(o + 8)]);
  }
  return out;
}

let totalTriangles = 0;
let totalVertices = 0;
const minB = [Infinity, Infinity, Infinity];
const maxB = [-Infinity, -Infinity, -Infinity];
const subtreeMinY = new Map();

function ancestorJointWheel(nodeIdx) {
  let cur = nodeIdx;
  while (cur !== undefined) {
    const nm = nodes[cur]?.name;
    if (nm === 'wheelNose' || nm === 'wheelLeft' || nm === 'wheelRight') return nm;
    cur = parentOf.get(cur);
  }
  return null;
}

nodes.forEach((n, idx) => {
  if (n.mesh === undefined) return;
  const { pos, rot } = worldTransform(idx);
  const mesh = meshes[n.mesh];
  const wheelOwner = ancestorJointWheel(idx);
  for (const prim of mesh.primitives ?? []) {
    const posAcc = prim.attributes?.POSITION;
    if (posAcc === undefined) continue;
    const pts = readVec3Accessor(posAcc);
    totalVertices += pts.length;
    if (prim.indices !== undefined) {
      totalTriangles += Math.floor(accessors[prim.indices].count / 3);
    } else {
      totalTriangles += Math.floor(pts.length / 3);
    }
    for (const p of pts) {
      const rp = quatRotVec(rot, p);
      const wp = [pos[0] + rp[0], pos[1] + rp[1], pos[2] + rp[2]];
      for (let k = 0; k < 3; k++) {
        if (wp[k] < minB[k]) minB[k] = wp[k];
        if (wp[k] > maxB[k]) maxB[k] = wp[k];
      }
      if (wheelOwner) {
        const prev = subtreeMinY.get(wheelOwner) ?? Infinity;
        if (wp[1] < prev) subtreeMinY.set(wheelOwner, wp[1]);
      }
    }
  }
});

// Verify wheel ground contact points match axle_y - radius within 0.5 mm
for (const wheelName of ['wheelNose', 'wheelLeft', 'wheelRight']) {
  const spec = expectedJoints[wheelName];
  const expectedTouchY = spec.pos[1] - spec.radius;
  const actualMinY = subtreeMinY.get(wheelName);
  if (actualMinY === undefined) {
    errors.push(`Wheel '${wheelName}' has no child tire geometry`);
  } else if (Math.abs(actualMinY - expectedTouchY) > 5e-4) {
    errors.push(
      `Wheel '${wheelName}' tire bottom Y=${actualMinY.toFixed(5)} != physics contact Y=${expectedTouchY.toFixed(5)}`,
    );
  }
}

const spanZ = maxB[2] - minB[2];
const lengthX = maxB[0] - minB[0];
const heightY = maxB[1] - minB[1];

if (Math.abs(spanZ - 11.06) > 0.20) {
  errors.push(`Unexpected wingspan (Z extent): ${spanZ.toFixed(3)} m (expected ~11.00 - 11.15 m)`);
}
if (lengthX < 7.3 || lengthX > 7.8) {
  errors.push(`Unexpected overall length (X extent): ${lengthX.toFixed(3)} m (expected ~7.61 m spinner-to-trim-tab)`);
}

if (errors.length > 0) {
  console.error('GLB validation FAILED:');
  for (const e of errors) console.error(`  - ${e}`);
  process.exit(1);
}

console.log(`GLB validation PASSED: ${glbArg}`);
console.log(`  Joints verified: 16 / 16 (all positions < 0.1 mm, identity rotations, vfs_axis matched)`);
console.log(
  `  Tire contacts:   nose Y=${subtreeMinY.get('wheelNose').toFixed(4)} m, left Y=${subtreeMinY.get('wheelLeft').toFixed(4)} m, right Y=${subtreeMinY.get('wheelRight').toFixed(4)} m`,
);
console.log(`  Bounds (Model):  length X=${lengthX.toFixed(3)} m, height Y=${heightY.toFixed(3)} m, span Z=${spanZ.toFixed(3)} m`);
console.log(`  Geometry:        ${meshes.length} meshes, ${totalVertices} vertices, ${totalTriangles} triangles`);
