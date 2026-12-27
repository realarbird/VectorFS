/**
 * Zero-dependency binary glTF 2.0 (.glb) validator for VectorFS Trainer 180
 * exterior (LOD0/LOD1/LOD2) and interactive 3D cockpit (TOML gate).
 *
 * Modes:
 *   1. Exterior mode (default):
 *        node assets-src/tools/validate-glb.mjs <exterior.glb> [--wheels 1|2] [--lod-of <lod0.glb> --expect-ratio <min>:<max>]
 *      --wheels: the airplane's version whose wheels it stands on (`gear` or `gearV2` in dims.json).
 *      Verifies all 16 JointName pivots, identity rest rotations, unit scales,
 *      joint hierarchy, sub-0.1 mm hinge alignment, tire ground contacts,
 *      overall airframe bounds, and optional LOD triangle ratio.
 *
 *   2. Cockpit TOML gate mode (--cockpit, --toml <path>, or *cockpit*.glb):
 *        node assets-src/tools/validate-glb.mjs <cockpit.glb> [--toml assets-src/aircraft/trainer180/interaction_map.toml]
 *      Parses interaction_map.toml directly and verifies:
 *        - All 97 [nodes.<name>] entries exist uniquely with identity rotation [0,0,0,1] & unit scale [1,1,1]
 *        - Mechanical parent-child chains (yokes -> columns, toe brakes -> rudder pedals)
 *        - Node extras (vfs_domain, vfs_channel, vfs_zone, vfs_motion, vfs_gesture, vfs_axis,
 *          vfs_travel, vfs_detents, vfs_detent_angles, vfs_linked_from) match interaction_map.toml
 *        - Strict SI units on sim_system, spring_from/spring_return membership, no follower double-inversion
 *        - Real-scale ~1.06 m main panel, glareshield, radio stack bay, eight 3.125-in (79.4 mm)
 *          six-pack/nav/tach cutouts + UV-mapped blank faces, and five 2.25-in (57.2 mm) engine/clock cutouts + UV faces.
 */
import { readFile } from 'node:fs/promises';
import { basename, dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const defaultDimsPath = resolve(here, '../aircraft/trainer180/dims.json');
const defaultTomlPath = resolve(here, '../aircraft/trainer180/interaction_map.toml');
const defaultAirportLayoutPath = resolve(here, '../airports/KJAC/layout.toml');

function parseCli(argv) {
  const opts = {
    glbPath: null,
    cockpit: false,
    airport: false,
    commonKit: false,
    commonKitDir: null,
    tomlPath: null,
    layoutPath: null,
    lodOfPath: null,
    expectRatio: null,
    wheels: 1,
  };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--cockpit') {
      opts.cockpit = true;
    } else if (a === '--airport') {
      opts.airport = true;
    } else if (a === '--common-kit') {
      opts.commonKit = true;
      if (i + 1 < argv.length && !argv[i + 1].startsWith('-')) {
        opts.commonKitDir = argv[++i];
      }
    } else if (a === '--toml') {
      opts.cockpit = true;
      opts.tomlPath = argv[++i];
    } else if (a === '--layout') {
      opts.airport = true;
      opts.layoutPath = argv[++i];
    } else if (a === '--wheels') {
      opts.wheels = Number(argv[++i]);
      if (opts.wheels !== 1 && opts.wheels !== 2) {
        throw new Error('Invalid --wheels (expected 1 or 2, the airplane version whose wheels it stands on)');
      }
    } else if (a === '--lod-of') {
      opts.lodOfPath = argv[++i];
    } else if (a === '--expect-ratio') {
      const parts = (argv[++i] ?? '').split(':').map(Number);
      if (parts.length !== 2 || !Number.isFinite(parts[0]) || !Number.isFinite(parts[1])) {
        throw new Error(`Invalid --expect-ratio (expected min:max, e.g. 0.40:0.60)`);
      }
      opts.expectRatio = parts;
    } else if (!a.startsWith('-') && !opts.glbPath) {
      opts.glbPath = a;
    } else {
      throw new Error(`Unknown argument: ${a}`);
    }
  }
  if (opts.commonKit && !opts.commonKitDir && process.env.VFS_ASSETS_OUT) {
    opts.commonKitDir = resolve(process.env.VFS_ASSETS_OUT, 'airports/common/kit');
  }
  if (!opts.commonKit && !opts.glbPath && process.env.VFS_ASSETS_OUT) {
    opts.glbPath = resolve(
      process.env.VFS_ASSETS_OUT,
      opts.airport
        ? 'airports/KJAC/kjac_scene.glb'
        : opts.cockpit
          ? 'trainer180/trainer180_cockpit.glb'
          : `trainer180/trainer180_exterior${opts.wheels === 2 ? '_v2' : ''}.glb`,
    );
  }
  if (!opts.commonKit && opts.glbPath && basename(opts.glbPath).toLowerCase().includes('cockpit')) {
    opts.cockpit = true;
  }
  if (!opts.commonKit && opts.glbPath && basename(opts.glbPath).toLowerCase().includes('kjac')) {
    opts.airport = true;
  }
  if (opts.cockpit && !opts.tomlPath) {
    opts.tomlPath = defaultTomlPath;
  }
  if (opts.airport && !opts.layoutPath) {
    opts.layoutPath = defaultAirportLayoutPath;
  }
  return opts;
}

function stripInlineComment(line) {
  let inQuotes = false;
  let escaped = false;
  for (let i = 0; i < line.length; i++) {
    const ch = line[i];
    if (escaped) {
      escaped = false;
      continue;
    }
    if (ch === '\\' && inQuotes) {
      escaped = true;
      continue;
    }
    if (ch === '"') {
      inQuotes = !inQuotes;
      continue;
    }
    if (ch === '#' && !inQuotes) {
      return line.slice(0, i).trim();
    }
  }
  return line.trim();
}

function parseTomlValue(raw, lineNo) {
  const s = raw.trim();
  if (s.startsWith('"') && s.endsWith('"')) {
    return JSON.parse(s);
  }
  if (s === 'true') return true;
  if (s === 'false') return false;
  if (s.startsWith('[') && s.endsWith(']')) {
    const inner = s.slice(1, -1).trim();
    if (!inner) return [];
    const items = [];
    let cur = '';
    let inQuotes = false;
    for (let i = 0; i < inner.length; i++) {
      const ch = inner[i];
      if (ch === '"' && inner[i - 1] !== '\\') inQuotes = !inQuotes;
      if (ch === ',' && !inQuotes) {
        if (cur.trim()) items.push(parseTomlValue(cur, lineNo));
        cur = '';
      } else {
        cur += ch;
      }
    }
    if (cur.trim()) items.push(parseTomlValue(cur, lineNo));
    return items;
  }
  const num = Number(s);
  if (Number.isFinite(num)) return num;
  throw new Error(`Unsupported TOML value at line ${lineNo}: ${s}`);
}

function parseInteractionMapToml(text) {
  const root = { nodes: {} };
  let activeTable = root;
  const lines = text.split(/\r?\n/);
  for (let i = 0; i < lines.length; i++) {
    const line = stripInlineComment(lines[i]);
    if (!line) continue;
    if (line.startsWith('[') && line.endsWith(']')) {
      const header = line.slice(1, -1).trim();
      if (header.startsWith('nodes.')) {
        const nodeName = header.slice('nodes.'.length).trim();
        if (!nodeName || root.nodes[nodeName]) {
          throw new Error(`Invalid or duplicate TOML section [${header}] at line ${i + 1}`);
        }
        root.nodes[nodeName] = {};
        activeTable = root.nodes[nodeName];
      } else {
        throw new Error(`Unexpected TOML table [${header}] at line ${i + 1}`);
      }
      continue;
    }
    const eq = line.indexOf('=');
    if (eq < 0) throw new Error(`Malformed TOML key=value at line ${i + 1}: ${line}`);
    const key = line.slice(0, eq).trim();
    const valRaw = line.slice(eq + 1).trim();
    activeTable[key] = parseTomlValue(valRaw, i + 1);
  }
  return root;
}

async function loadGlb(glbPath) {
  const buf = await readFile(glbPath);
  if (buf.length < 20 || buf.readUInt32LE(0) !== 0x46546c67 || buf.readUInt32LE(4) !== 2) {
    throw new Error(`${glbPath} is not a valid glTF 2.0 binary (.glb)`);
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
  if (!gltf || !binChunk) throw new Error(`Missing JSON or BIN chunk in ${glbPath}`);
  return { gltf, binChunk };
}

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

function inspectScene({ gltf, binChunk }) {
  const nodes = gltf.nodes ?? [];
  const meshes = gltf.meshes ?? [];
  const accessors = gltf.accessors ?? [];
  const bufferViews = gltf.bufferViews ?? [];

  const parentOf = new Map();
  nodes.forEach((n, idx) => {
    for (const c of n.children ?? []) parentOf.set(c, idx);
  });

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
      out.push([binChunk.readFloatLE(o), binChunk.readFloatLE(o + 4), binChunk.readFloatLE(o + 8)]);
    }
    return out;
  }

  function readVec2Accessor(accIdx) {
    const acc = accessors[accIdx];
    if (!acc || acc.type !== 'VEC2' || acc.componentType !== 5126) {
      throw new Error(`Unsupported TEXCOORD_0 accessor ${accIdx}`);
    }
    const bv = bufferViews[acc.bufferView];
    const stride = bv.byteStride ?? 8;
    const base = (bv.byteOffset ?? 0) + (acc.byteOffset ?? 0);
    const out = [];
    for (let i = 0; i < acc.count; i++) {
      const o = base + i * stride;
      out.push([binChunk.readFloatLE(o), binChunk.readFloatLE(o + 4)]);
    }
    return out;
  }

  let totalTriangles = 0;
  let totalVertices = 0;
  const minB = [Infinity, Infinity, Infinity];
  const maxB = [-Infinity, -Infinity, -Infinity];
  const nodeBounds = new Map();
  const nodeHasUv = new Map();

  nodes.forEach((n, idx) => {
    const wt = worldTransform(idx);
    if (n.mesh === undefined) return;
    const mesh = meshes[n.mesh];
    const nMin = [Infinity, Infinity, Infinity];
    const nMax = [-Infinity, -Infinity, -Infinity];
    let hasUv = true;
    let uvMin = [Infinity, Infinity];
    let uvMax = [-Infinity, -Infinity];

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
        const rp = quatRotVec(wt.rot, p);
        const wp = [wt.pos[0] + rp[0], wt.pos[1] + rp[1], wt.pos[2] + rp[2]];
        for (let k = 0; k < 3; k++) {
          if (wp[k] < minB[k]) minB[k] = wp[k];
          if (wp[k] > maxB[k]) maxB[k] = wp[k];
          if (wp[k] < nMin[k]) nMin[k] = wp[k];
          if (wp[k] > nMax[k]) nMax[k] = wp[k];
        }
      }
      if (prim.attributes?.TEXCOORD_0 === undefined) {
        hasUv = false;
      } else {
        const uvs = readVec2Accessor(prim.attributes.TEXCOORD_0);
        for (const [u, v] of uvs) {
          if (u < uvMin[0]) uvMin[0] = u;
          if (v < uvMin[1]) uvMin[1] = v;
          if (u > uvMax[0]) uvMax[0] = u;
          if (v > uvMax[1]) uvMax[1] = v;
        }
      }
    }
    if (n.name) {
      nodeBounds.set(n.name, { min: nMin, max: nMax });
      nodeHasUv.set(n.name, { hasUv, uvMin, uvMax });
    }
  });

  return {
    nodes,
    meshes,
    parentOf,
    worldTransform,
    readVec3Accessor,
    totalTriangles,
    totalVertices,
    minB,
    maxB,
    nodeBounds,
    nodeHasUv,
  };
}

async function validateExterior(opts) {
  const dims = JSON.parse(await readFile(defaultDimsPath, 'utf8'));
  const loaded = await loadGlb(opts.glbPath);
  const scene = inspectScene(loaded);
  const { nodes, meshes, parentOf, worldTransform, readVec3Accessor, totalTriangles, totalVertices, minB, maxB } =
    scene;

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
    const axis =
      side < 0 ? norm3([a[0] - b[0], a[1] - b[1], a[2] - b[2]]) : norm3([b[0] - a[0], b[1] - a[1], b[2] - a[2]]);
    return { pos: a, axis };
  }

  const ht = dims.profileModelSpace.horizontalTail;
  const vt = dims.profileModelSpace.verticalTail;
  // Version 2 has wheel positions of its own, and everything else of version 1's.
  const { gear, gearV2 } = dims.physicsBodyFRD;
  const gearOf = (id) => {
    const wheel = gear.find((g) => g.id === id);
    return opts.wheels === 2 ? { ...wheel, position: gearV2.find((g) => g.id === id).position } : wheel;
  };
  const [gearNose, gearLeft, gearRight] = ['nose', 'left-main', 'right-main'].map(gearOf);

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
      errors.push(
        `Joint '${name}' world pos ${pos.map((v) => v.toFixed(5))} != expected ${spec.pos.map((v) => v.toFixed(5))} (err ${(posErr * 1000).toFixed(3)} mm)`,
      );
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
    const wheelOwner = ancestorJointWheel(idx);
    if (!wheelOwner) return;
    const { pos, rot } = worldTransform(idx);
    const mesh = meshes[n.mesh];
    for (const prim of mesh.primitives ?? []) {
      const posAcc = prim.attributes?.POSITION;
      if (posAcc === undefined) continue;
      for (const p of readVec3Accessor(posAcc)) {
        const rp = quatRotVec(rot, p);
        const wy = pos[1] + rp[1];
        const prev = subtreeMinY.get(wheelOwner) ?? Infinity;
        if (wy < prev) subtreeMinY.set(wheelOwner, wy);
      }
    }
  });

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

  if (Math.abs(spanZ - 11.06) > 0.22) {
    errors.push(`Unexpected wingspan (Z extent): ${spanZ.toFixed(3)} m (expected ~11.00 - 11.18 m)`);
  }
  if (lengthX < 7.3 || lengthX > 7.8) {
    errors.push(`Unexpected overall length (X extent): ${lengthX.toFixed(3)} m (expected ~7.61 m spinner-to-trim-tab)`);
  }

  let lodReport = null;
  if (opts.lodOfPath) {
    const lod0Scene = inspectScene(await loadGlb(opts.lodOfPath));
    const ratio = totalTriangles / lod0Scene.totalTriangles;
    lodReport = { lod0Tris: lod0Scene.totalTriangles, ratio };
    if (opts.expectRatio && (ratio < opts.expectRatio[0] || ratio > opts.expectRatio[1])) {
      errors.push(
        `LOD triangle ratio ${(ratio * 100).toFixed(1)}% (${totalTriangles} / ${lod0Scene.totalTriangles}) outside expected ${(opts.expectRatio[0] * 100).toFixed(0)}%..${(opts.expectRatio[1] * 100).toFixed(0)}%`,
      );
    }
  }

  if (errors.length > 0) {
    console.error('Exterior GLB validation FAILED:');
    for (const e of errors) console.error(`  - ${e}`);
    process.exit(1);
  }

  console.log(`GLB validation PASSED: ${opts.glbPath}`);
  console.log(`  Joints verified: 16 / 16 (all positions < 0.1 mm, identity rotations, vfs_axis matched)`);
  console.log(
    `  Tire contacts:   nose Y=${subtreeMinY.get('wheelNose').toFixed(4)} m, left Y=${subtreeMinY.get('wheelLeft').toFixed(4)} m, right Y=${subtreeMinY.get('wheelRight').toFixed(4)} m`,
  );
  console.log(
    `  Bounds (Model):  length X=${lengthX.toFixed(3)} m, height Y=${heightY.toFixed(3)} m, span Z=${spanZ.toFixed(3)} m`,
  );
  console.log(`  Geometry:        ${meshes.length} meshes, ${totalVertices} vertices, ${totalTriangles} triangles`);
  if (lodReport) {
    console.log(
      `  LOD budget:      ${(lodReport.ratio * 100).toFixed(1)}% of LOD0 (${totalTriangles} / ${lodReport.lod0Tris} triangles)`,
    );
  }
}

async function validateCockpit(opts) {
  const tomlText = await readFile(opts.tomlPath, 'utf8');
  const imap = parseInteractionMapToml(tomlText);
  const nodeSpecs = imap.nodes ?? {};
  const nodeNames = Object.keys(nodeSpecs);

  const loaded = await loadGlb(opts.glbPath);
  const scene = inspectScene(loaded);
  const { nodes, meshes, parentOf, worldTransform, totalTriangles, totalVertices, minB, maxB, nodeBounds, nodeHasUv } =
    scene;

  const errors = [];
  if (imap.schema_version !== 1) errors.push(`Expected schema_version = 1, got ${imap.schema_version}`);
  if (imap.coordinate_space !== 'vfs-model-yup') {
    errors.push(`Expected coordinate_space = 'vfs-model-yup', got ${imap.coordinate_space}`);
  }
  if (nodeNames.length < 90) {
    errors.push(`Unexpectedly few nodes in ${opts.tomlPath}: ${nodeNames.length}`);
  }

  const nodeByName = new Map();
  nodes.forEach((n, idx) => {
    if (!n.name) return;
    if (nodeSpecs[n.name] && nodeByName.has(n.name)) {
      errors.push(`Duplicate interactive cockpit node '${n.name}' in GLB`);
    }
    nodeByName.set(n.name, idx);
  });

  const allowedSimSystemUnits = new Set(['norm', 'rad', 'm', 'm/s', 'Pa', 'K', 'kg', 'bool', 'enum']);

  for (const [name, spec] of Object.entries(nodeSpecs)) {
    const idx = nodeByName.get(name);
    if (idx === undefined) {
      errors.push(`Missing interactive node '${name}' required by interaction_map.toml`);
      continue;
    }
    const n = nodes[idx];
    const extras = n.extras ?? {};
    const { pos, rot } = worldTransform(idx);

    const rotErr = Math.hypot(rot[0], rot[1], rot[2], 1 - Math.abs(rot[3]));
    if (rotErr > 1e-5) {
      errors.push(`Node '${name}' does not have identity rest rotation: ${JSON.stringify(rot)}`);
    }

    if (
      pos[0] < -1.2 ||
      pos[0] > 1.25 ||
      pos[1] < -0.45 ||
      pos[1] > 1.15 ||
      pos[2] < -0.65 ||
      pos[2] > 0.65
    ) {
      errors.push(`Node '${name}' world pivot ${pos.map((v) => v.toFixed(3))} lies outside cabin bounds`);
    }

    for (const [extraKey, tomlKey] of [
      ['vfs_domain', 'domain'],
      ['vfs_channel', 'channel'],
      ['vfs_zone', 'zone'],
      ['vfs_motion', 'motion'],
      ['vfs_gesture', 'gesture'],
    ]) {
      if (extras[extraKey] !== spec[tomlKey]) {
        errors.push(
          `Node '${name}' extras.${extraKey}=${JSON.stringify(extras[extraKey])} != TOML ${tomlKey}=${JSON.stringify(spec[tomlKey])}`,
        );
      }
    }

    if (spec.domain === 'sim_system' && !allowedSimSystemUnits.has(spec.unit)) {
      errors.push(`Node '${name}' in sim_system uses non-SI unit '${spec.unit}'`);
    }

    if (spec.motion !== 'none') {
      if (!Array.isArray(spec.axis) || spec.axis.length !== 3) {
        errors.push(`Node '${name}' missing 3D axis in TOML`);
      } else {
        const axNorm = Math.hypot(spec.axis[0], spec.axis[1], spec.axis[2]);
        if (Math.abs(axNorm - 1.0) > 1e-5) {
          errors.push(`Node '${name}' TOML axis is not unit length (norm=${axNorm})`);
        }
        const ga = extras.vfs_axis;
        if (!Array.isArray(ga) || ga.length !== 3) {
          errors.push(`Node '${name}' missing extras.vfs_axis`);
        } else if (Math.hypot(ga[0] - spec.axis[0], ga[1] - spec.axis[1], ga[2] - spec.axis[2]) > 1e-4) {
          errors.push(`Node '${name}' extras.vfs_axis ${JSON.stringify(ga)} != TOML ${JSON.stringify(spec.axis)}`);
        }
      }
    }

    if (spec.travel !== undefined) {
      const gt = extras.vfs_travel;
      if (!Array.isArray(gt) || gt.length !== 2) {
        errors.push(`Node '${name}' missing extras.vfs_travel`);
      } else if (Math.hypot(gt[0] - spec.travel[0], gt[1] - spec.travel[1]) > 1e-5) {
        errors.push(`Node '${name}' extras.vfs_travel ${JSON.stringify(gt)} != TOML ${JSON.stringify(spec.travel)}`);
      }
    }

    if (spec.detents !== undefined) {
      const gd = extras.vfs_detents;
      if (!Array.isArray(gd) || gd.length !== spec.detents.length) {
        errors.push(
          `Node '${name}' extras.vfs_detents count ${gd?.length} != TOML count ${spec.detents.length}`,
        );
      } else {
        for (let k = 0; k < spec.detents.length; k++) {
          const a = gd[k];
          const b = spec.detents[k];
          const mismatch = typeof b === 'number' ? Math.abs(Number(a) - b) > 1e-6 : a !== b;
          if (mismatch) {
            errors.push(`Node '${name}' detent[${k}] ${JSON.stringify(a)} != TOML ${JSON.stringify(b)}`);
          }
        }
      }
    }

    if (spec.detent_angles !== undefined) {
      if (!Array.isArray(spec.detents) || spec.detent_angles.length !== spec.detents.length || spec.detents.length < 2) {
        errors.push(`Node '${name}' detent_angles length must equal detents length (>= 2)`);
      }
      const gda = extras.vfs_detent_angles;
      if (!Array.isArray(gda) || gda.length !== spec.detent_angles.length) {
        errors.push(`Node '${name}' missing matching extras.vfs_detent_angles`);
      } else {
        for (let k = 0; k < spec.detent_angles.length; k++) {
          if (Math.abs(gda[k] - spec.detent_angles[k]) > 1e-5) {
            errors.push(`Node '${name}' detent_angles[${k}] ${gda[k]} != TOML ${spec.detent_angles[k]}`);
          }
        }
      }
    }

    if (spec.value_type === 'enum' && spec.spring_return !== undefined) {
      if (!Array.isArray(spec.detents) || !spec.detents.includes(spec.spring_return)) {
        errors.push(`Node '${name}' spring_return '${spec.spring_return}' is not in detents`);
      }
      if (Array.isArray(spec.detents) && spec.detents.length > 2) {
        if (spec.spring_from === undefined || !spec.detents.includes(spec.spring_from)) {
          errors.push(`Multi-detent enum node '${name}' with spring_return must specify valid spring_from in detents`);
        }
      }
    }

    if (spec.gesture === 'follower') {
      const leaderName = spec.linked_from;
      if (!leaderName || !nodeSpecs[leaderName] || !nodeByName.has(leaderName)) {
        errors.push(`Follower node '${name}' references missing leader '${leaderName}'`);
      } else {
        if (extras.vfs_linked_from !== leaderName) {
          errors.push(`Follower node '${name}' extras.vfs_linked_from != '${leaderName}'`);
        }
        const leader = nodeSpecs[leaderName];
        const scale = spec.linked_scale ?? 1.0;
        if (scale < 0 && Array.isArray(spec.travel) && Array.isArray(leader.travel)) {
          const dF = spec.travel[1] - spec.travel[0];
          const dL = leader.travel[1] - leader.travel[0];
          if (dF * dL <= 0) {
            errors.push(
              `Follower '${name}' has linked_scale=${scale} AND inverted travel vs '${leaderName}' (double inversion)`,
            );
          }
        }
      }
    }
  }

  // Mechanical parent hierarchy checks
  const requiredParents = [
    ['yoke', 'yoke_column_left'],
    ['yoke_right', 'yoke_column_right'],
    ['pedal_brake_left', 'pedal_rudder_left'],
    ['pedal_brake_right', 'pedal_rudder_right'],
  ];
  for (const [childName, expectedParent] of requiredParents) {
    const cIdx = nodeByName.get(childName);
    if (cIdx !== undefined) {
      const pIdx = parentOf.get(cIdx);
      const actualParent = pIdx !== undefined ? nodes[pIdx]?.name : null;
      if (actualParent !== expectedParent) {
        errors.push(`Cockpit hierarchy: '${childName}' parent is '${actualParent}', expected '${expectedParent}'`);
      }
    }
  }

  // Real-scale panel, glareshield, radio stack, and instrument cutout dimension gates
  const panelB = nodeBounds.get('panel_main');
  let panelWidth = 0;
  let panelHeight = 0;
  if (!panelB) {
    errors.push(`Missing 'panel_main' mesh node for panel dimension gate`);
  } else {
    panelWidth = panelB.max[2] - panelB.min[2];
    panelHeight = panelB.max[1] - panelB.min[1];
    if (panelWidth < 1.00 || panelWidth > 1.10) {
      errors.push(`panel_main width Z=${panelWidth.toFixed(4)} m outside ~1.0 m class [1.00, 1.10] m`);
    }
    if (panelHeight < 0.30 || panelHeight > 0.40) {
      errors.push(`panel_main height Y=${panelHeight.toFixed(4)} m outside [0.30, 0.40] m`);
    }
  }

  const glareB = nodeBounds.get('glareshield_eyebrow');
  if (!glareB) {
    errors.push(`Missing 'glareshield_eyebrow' mesh node`);
  } else {
    const glareW = glareB.max[2] - glareB.min[2];
    if (glareW < 1.02 || glareW > 1.12 || glareB.max[1] < 0.50) {
      errors.push(`glareshield_eyebrow bounds invalid: width=${glareW.toFixed(3)} m, maxY=${glareB.max[1].toFixed(3)} m`);
    }
  }

  const stackB = nodeBounds.get('panel_radio_stack_bay');
  if (!stackB) {
    errors.push(`Missing 'panel_radio_stack_bay' mesh node`);
  } else {
    const stackW = stackB.max[2] - stackB.min[2];
    if (stackW < 0.155 || stackW > 0.215) {
      errors.push(`panel_radio_stack_bay width Z=${stackW.toFixed(4)} m outside standard 6.25 in rack bay`);
    }
  }

  // Eight 3.125-in (79.375 mm) flight/nav/tach gauge cutouts & UV-mapped blank faces
  const std3125Faces = [
    'gauge_face_asi',
    'gauge_face_ai',
    'gauge_face_alt',
    'gauge_face_tc',
    'gauge_face_dg',
    'gauge_face_vsi',
    'gauge_face_cdi1',
    'gauge_face_tach',
  ];
  const target3125 = 0.079375; // 3.125 inches in metres
  for (const faceName of std3125Faces) {
    const b = nodeBounds.get(faceName);
    const uv = nodeHasUv.get(faceName);
    if (!b) {
      errors.push(`Missing 3.125-in UV instrument face '${faceName}'`);
      continue;
    }
    const dy = b.max[1] - b.min[1];
    const dz = b.max[2] - b.min[2];
    if (Math.abs(dy - target3125) > 0.0012 || Math.abs(dz - target3125) > 0.0012) {
      errors.push(
        `3.125-in face '${faceName}' diameter (${(dy * 1000).toFixed(2)} x ${(dz * 1000).toFixed(2)} mm) != 79.38 mm`,
      );
    }
    if (!uv?.hasUv || uv.uvMin[0] < -0.01 || uv.uvMax[0] > 1.01 || uv.uvMax[0] - uv.uvMin[0] < 0.9) {
      errors.push(`Instrument face '${faceName}' missing normalized [0,1] UV map`);
    }
  }

  // Five 2.25-in (57.15 mm) clock/engine gauge cutouts & UV-mapped blank faces
  const std225Faces = [
    'gauge_face_clock',
    'gauge_face_fuel_qty',
    'gauge_face_egt_ff',
    'gauge_face_oil_tp',
    'gauge_face_vac_amp',
  ];
  const target225 = 0.05715; // 2.25 inches in metres
  for (const faceName of std225Faces) {
    const b = nodeBounds.get(faceName);
    const uv = nodeHasUv.get(faceName);
    if (!b) {
      errors.push(`Missing 2.25-in UV instrument face '${faceName}'`);
      continue;
    }
    const dy = b.max[1] - b.min[1];
    const dz = b.max[2] - b.min[2];
    if (Math.abs(dy - target225) > 0.0012 || Math.abs(dz - target225) > 0.0012) {
      errors.push(
        `2.25-in face '${faceName}' diameter (${(dy * 1000).toFixed(2)} x ${(dz * 1000).toFixed(2)} mm) != 57.15 mm`,
      );
    }
    if (!uv?.hasUv || uv.uvMin[0] < -0.01 || uv.uvMax[0] > 1.01 || uv.uvMax[0] - uv.uvMin[0] < 0.9) {
      errors.push(`Instrument face '${faceName}' missing normalized [0,1] UV map`);
    }
  }

  for (const dispName of [
    'display_face_gps',
    'display_face_navcom',
    'display_face_xpdr',
    'display_face_ap',
    'display_face_annunciator',
  ]) {
    const uv = nodeHasUv.get(dispName);
    if (!nodeBounds.get(dispName) || !uv?.hasUv) {
      errors.push(`Missing blank UV-mapped avionics display quad '${dispName}'`);
    }
  }

  if (errors.length > 0) {
    console.error('Cockpit GLB + TOML gate FAILED:');
    for (const e of errors) console.error(`  - ${e}`);
    process.exit(1);
  }

  const lengthX = maxB[0] - minB[0];
  const heightY = maxB[1] - minB[1];
  const widthZ = maxB[2] - minB[2];

  console.log(`Cockpit GLB + TOML gate PASSED: ${opts.glbPath}`);
  console.log(`  TOML contract:   ${nodeNames.length} / ${nodeNames.length} interactive nodes matched (${opts.tomlPath})`);
  console.log(`  Rest transforms: all ${nodeNames.length} nodes have identity rotation [0,0,0,1], unit scale, matched axes/travel/detents`);
  console.log(
    `  Panel & gauges:  panel_main ${(panelWidth * 1000).toFixed(1)} x ${(panelHeight * 1000).toFixed(1)} mm; 8x 3.125-in (79.4 mm) + 5x 2.25-in (57.2 mm) UV faces + 5 avionics UV quads`,
  );
  console.log(
    `  Cabin bounds:    length X=${lengthX.toFixed(3)} m, height Y=${heightY.toFixed(3)} m, width Z=${widthZ.toFixed(3)} m`,
  );
  console.log(`  Geometry:        ${meshes.length} meshes, ${totalVertices} vertices, ${totalTriangles} triangles`);
}

async function validateAirport(opts) {
  const rawToml = await readFile(opts.layoutPath, 'utf8');
  const patches = [];
  const structures = [];
  let activeObj = null;
  for (const rawLine of rawToml.split(/\r?\n/)) {
    const line = stripInlineComment(rawLine).trim();
    if (!line) continue;
    if (line === '[[pavement_patches]]') {
      activeObj = {};
      patches.push(activeObj);
      continue;
    }
    if (line === '[[structures]]') {
      activeObj = {};
      structures.push(activeObj);
      continue;
    }
    if (line.startsWith('[')) {
      activeObj = null;
      continue;
    }
    if (activeObj) {
      const eq = line.indexOf('=');
      if (eq >= 0) {
        const k = line.slice(0, eq).trim();
        const v = parseTomlValue(line.slice(eq + 1).trim());
        activeObj[k] = v;
      }
    }
  }

  const loaded = await loadGlb(opts.glbPath);
  const scene = inspectScene(loaded);
  const { nodes, meshes, worldTransform, totalTriangles, totalVertices, minB, maxB, nodeBounds } = scene;
  const errors = [];

  if (patches.length < 8) {
    errors.push(`Expected >= 8 pavement_patches in ${opts.layoutPath}, got ${patches.length}`);
  }
  if (structures.length < 6) {
    errors.push(`Expected >= 6 structures in ${opts.layoutPath}, got ${structures.length}`);
  }

  for (const patch of patches) {
    const nodeName = `pavement_${patch.id}`;
    const b = nodeBounds.get(nodeName);
    if (!b) {
      errors.push(`Missing pavement patch mesh '${nodeName}' in ${opts.glbPath}`);
    }
  }

  // Verify articulated airport nodes (`beacon_head` and `windsock_swivel`) in assembled scene
  const nodeByName = new Map();
  nodes.forEach((n, idx) => {
    if (n.name) nodeByName.set(n.name, idx);
  });
  for (const jointName of ['beacon_head', 'windsock_swivel']) {
    const jIdx = nodeByName.get(jointName);
    if (jIdx === undefined) {
      errors.push(`Missing articulated airport joint '${jointName}' in ${opts.glbPath}`);
    } else {
      const { rot } = worldTransform(jIdx);
      const rotErr = Math.hypot(rot[0], rot[1], rot[2], 1 - Math.abs(rot[3]));
      if (rotErr > 1e-5) {
        errors.push(`Airport joint '${jointName}' does not have identity rest rotation: ${JSON.stringify(rot)}`);
      }
    }
  }

  // Validate each standalone kit .glb referenced by layout.toml and verify its placement in kjac_scene.glb
  const outRoot = dirname(resolve(opts.glbPath));
  const declaredIds = new Set(structures.map((st) => st.id));
  const orphanPrefixes = new Set();
  for (const n of nodes) {
    if (n.mesh === undefined || !n.name || !n.name.startsWith('kjac_')) continue;
    const matchesDeclared = [...declaredIds].some((id) => n.name === id || n.name.startsWith(`${id}_`));
    if (!matchesDeclared) {
      const parts = n.name.split('_');
      orphanPrefixes.add(parts.length >= 2 ? `${parts[0]}_${parts[1]}` : n.name);
    }
  }
  for (const orphan of orphanPrefixes) {
    errors.push(
      `Scene GLB contains mesh nodes for '${orphan}' which is not listed in ${opts.layoutPath} (stale preview scene)`,
    );
  }

  let kitTotalTris = 0;
  for (const st of structures) {
    const kitPath = resolve(outRoot, st.kit_glb);
    let kitLoaded;
    try {
      kitLoaded = await loadGlb(kitPath);
    } catch (err) {
      errors.push(`Missing or unreadable kit GLB '${st.kit_glb}' at ${kitPath}: ${err.message}`);
      continue;
    }
    const kitScene = inspectScene(kitLoaded);
    kitTotalTris += kitScene.totalTriangles;
    if (kitScene.totalTriangles < 12) {
      errors.push(`Kit GLB '${st.id}' has too few triangles (${kitScene.totalTriangles})`);
    }
    if (Math.abs(kitScene.minB[1]) > 0.08) {
      errors.push(
        `Kit GLB '${st.id}' ground plane minY=${kitScene.minB[1].toFixed(3)} m is not at y=0.0 m`,
      );
    }

    // Recover structure (along_m, cross_m, heading_local_deg) in the assembled scene GLB and compare to layout.toml
    const refKitIdx = kitScene.nodes.findIndex(
      (n, idx) =>
        !kitScene.parentOf.has(idx) &&
        n.mesh !== undefined &&
        n.name &&
        (n.name === st.id || n.name.startsWith(`${st.id}_`)),
    );
    if (refKitIdx < 0) {
      errors.push(`Kit GLB '${st.id}' has no root mesh node starting with '${st.id}_'`);
      continue;
    }
    const refNodeName = kitScene.nodes[refKitIdx].name;
    const sceneNodeIdx = nodeByName.get(refNodeName);
    if (sceneNodeIdx === undefined) {
      errors.push(`Missing structure mesh node '${refNodeName}' for '${st.id}' in ${opts.glbPath}`);
      continue;
    }
    const kitPrim = kitScene.meshes[kitScene.nodes[refKitIdx].mesh]?.primitives?.[0];
    const scenePrim = meshes[nodes[sceneNodeIdx].mesh]?.primitives?.[0];
    if (kitPrim?.attributes?.POSITION === undefined || scenePrim?.attributes?.POSITION === undefined) {
      errors.push(`Missing POSITION accessor on '${refNodeName}' for '${st.id}'`);
      continue;
    }
    const kitWt = kitScene.worldTransform(refKitIdx);
    const sceneWt = worldTransform(sceneNodeIdx);
    const kitPts = kitScene.readVec3Accessor(kitPrim.attributes.POSITION).map((p) => {
      const rp = quatRotVec(kitWt.rot, p);
      return [kitWt.pos[0] + rp[0], kitWt.pos[1] + rp[1], kitWt.pos[2] + rp[2]];
    });
    const scenePts = scene.readVec3Accessor(scenePrim.attributes.POSITION).map((p) => {
      const rp = quatRotVec(sceneWt.rot, p);
      return [sceneWt.pos[0] + rp[0], sceneWt.pos[1] + rp[1], sceneWt.pos[2] + rp[2]];
    });
    let bestJ = 1;
    let bestDist2 = -1;
    for (let j = 1; j < Math.min(kitPts.length, scenePts.length); j++) {
      const d2 = (kitPts[j][0] - kitPts[0][0]) ** 2 + (kitPts[j][2] - kitPts[0][2]) ** 2;
      if (d2 > bestDist2) {
        bestDist2 = d2;
        bestJ = j;
      }
    }
    if (bestDist2 < 1e-6) {
      errors.push(`Degenerate horizontal vertex span on '${refNodeName}' for '${st.id}'`);
      continue;
    }
    const dx0 = kitPts[bestJ][0] - kitPts[0][0];
    const dz0 = kitPts[bestJ][2] - kitPts[0][2];
    const dx1 = scenePts[bestJ][0] - scenePts[0][0];
    const dz1 = scenePts[bestJ][2] - scenePts[0][2];
    const cosH = (dx0 * dx1 + dz0 * dz1) / bestDist2;
    const sinH = (dx0 * dz1 - dz0 * dx1) / bestDist2;
    const sceneHdg = ((Math.atan2(sinH, cosH) * 180) / Math.PI + 360) % 360;
    const sceneAlong = scenePts[0][0] - (kitPts[0][0] * cosH - kitPts[0][2] * sinH);
    const sceneCross = scenePts[0][2] - (kitPts[0][0] * sinH + kitPts[0][2] * cosH);
    const expHdg = ((st.heading_local_deg % 360) + 360) % 360;
    const hdgErr = Math.abs((((sceneHdg - expHdg) % 360) + 540) % 360 - 180);
    const alongErr = Math.abs(sceneAlong - st.along_m);
    const crossErr = Math.abs(sceneCross - st.cross_m);
    if (alongErr > 0.01 || crossErr > 0.01 || hdgErr > 0.01) {
      errors.push(
        `Structure '${st.id}' in ${basename(opts.glbPath)} is stale vs ${basename(opts.layoutPath)}: ` +
          `scene=(along=${sceneAlong.toFixed(2)}m, cross=${sceneCross.toFixed(2)}m, hdg=${sceneHdg.toFixed(2)}deg) vs ` +
          `layout=(along=${st.along_m.toFixed(2)}m, cross=${st.cross_m.toFixed(2)}m, hdg=${expHdg.toFixed(2)}deg)`,
      );
    }
  }

  if (errors.length > 0) {
    console.error('Airport GLB + Layout gate FAILED:');
    for (const e of errors) console.error(`  - ${e}`);
    process.exit(1);
  }

  console.log(`Airport GLB + Layout gate PASSED: ${opts.glbPath}`);
  console.log(`  Pavement patches: ${patches.length} / ${patches.length} matched (runway, taxiway A, connectors A1..A6, concrete/asphalt aprons)`);
  console.log(`  Kit structures:   ${structures.length} / ${structures.length} standalone kit GLBs & scene transforms verified (${kitTotalTris} kit triangles total)`);
  console.log(`  Articulated:      beacon_head & windsock_swivel at identity rest rotation [0,0,0,1]`);
  console.log(
    `  Scene bounds:     X=[${minB[0].toFixed(1)}, ${maxB[0].toFixed(1)}] m, Y=[${minB[1].toFixed(2)}, ${maxB[1].toFixed(2)}] m, Z=[${minB[2].toFixed(1)}, ${maxB[2].toFixed(1)}] m`,
  );
  console.log(`  Scene geometry:   ${meshes.length} meshes, ${totalVertices} vertices, ${totalTriangles} triangles`);
}

async function validateCommonKit(opts) {
  const { stat } = await import('node:fs/promises');
  const dir = opts.commonKitDir;
  if (!dir) {
    console.error('usage: node assets-src/tools/validate-glb.mjs --common-kit [dir]');
    process.exit(2);
  }
  const MAX_TOTAL_BYTES = 1_500_000;
  const specs = [
    { id: 'common_windsock', triBudget: 600, joint: 'windsock_swivel' },
    { id: 'common_beacon_tower', triBudget: 1200, joint: 'beacon_head' },
    { id: 'common_atc_tower', triBudget: 4500, joint: 'beacon_head' },
    { id: 'common_ga_hangar', triBudget: 2500, joint: null },
    { id: 'common_fuel_farm', triBudget: 1500, joint: null },
    { id: 'common_terminal_bay', triBudget: 3000, joint: null },
  ];
  const errors = [];
  let totalBytes = 0;
  const summary = [];

  for (const spec of specs) {
    const glbPath = resolve(dir, `${spec.id}.glb`);
    let fileStat;
    try {
      fileStat = await stat(glbPath);
    } catch {
      errors.push(`Missing common kit GLB: ${glbPath}`);
      continue;
    }
    totalBytes += fileStat.size;
    let gltf;
    try {
      ({ gltf } = await loadGlb(glbPath));
    } catch (err) {
      errors.push(`${spec.id}.glb: ${err.message}`);
      continue;
    }

    for (const extList of [gltf.extensionsUsed ?? [], gltf.extensionsRequired ?? []]) {
      if (extList.includes('KHR_texture_transform')) {
        errors.push(`${spec.id}.glb: forbidden extension KHR_texture_transform present`);
      }
    }

    const meshes = gltf.meshes ?? [];
    const materials = gltf.materials ?? [];
    const accessors = gltf.accessors ?? [];
    if (meshes.length === 0) errors.push(`${spec.id}.glb: has zero meshes`);
    if (materials.length === 0) errors.push(`${spec.id}.glb: has zero materials`);
    for (let mi = 0; mi < materials.length; mi++) {
      if (!materials[mi].pbrMetallicRoughness) {
        errors.push(`${spec.id}.glb: material ${mi} (${materials[mi].name ?? 'unnamed'}) lacks pbrMetallicRoughness`);
      }
    }

    let tris = 0;
    for (const mesh of meshes) {
      for (const prim of mesh.primitives ?? []) {
        if (prim.material == null || prim.material < 0 || prim.material >= materials.length) {
          errors.push(`${spec.id}.glb: mesh ${mesh.name ?? 'unnamed'} has invalid material index ${prim.material}`);
        }
        if (prim.indices != null) {
          tris += Math.floor((accessors[prim.indices]?.count ?? 0) / 3);
        } else if (prim.attributes?.POSITION != null) {
          tris += Math.floor((accessors[prim.attributes.POSITION]?.count ?? 0) / 3);
        }
      }
    }
    if (tris <= 0 || tris > spec.triBudget) {
      errors.push(`${spec.id}.glb: triangle count ${tris} outside 1..=${spec.triBudget}`);
    }

    if (spec.joint) {
      const node = (gltf.nodes ?? []).find((n) => n.name === spec.joint);
      if (!node) {
        errors.push(`${spec.id}.glb: missing required articulated joint node '${spec.joint}'`);
      } else {
        const rot = node.rotation ?? [0, 0, 0, 1];
        const idRot = [0, 0, 0, 1];
        const rotErr = Math.max(...rot.map((v, i) => Math.abs(v - idRot[i])));
        if (rotErr > 1e-5) {
          errors.push(`${spec.id}.glb: joint '${spec.joint}' rotation ${JSON.stringify(rot)} != identity`);
        }
        const scl = node.scale ?? [1, 1, 1];
        const sclErr = Math.max(...scl.map((v) => Math.abs(v - 1)));
        if (sclErr > 1e-5) {
          errors.push(`${spec.id}.glb: joint '${spec.joint}' scale ${JSON.stringify(scl)} != unit`);
        }
      }
    }

    summary.push(`  ${spec.id}.glb: ${fileStat.size} bytes, ${tris}/${spec.triBudget} tris, ${materials.length} mats${spec.joint ? `, joint=${spec.joint}` : ''}`);
  }

  if (totalBytes > MAX_TOTAL_BYTES) {
    errors.push(`Total common kit size ${totalBytes} bytes exceeds ${MAX_TOTAL_BYTES} byte budget`);
  }

  if (errors.length > 0) {
    console.error('Common kit GLB Gate 6.4 FAILED:');
    for (const e of errors) console.error(`  - ${e}`);
    process.exit(1);
  }

  console.log(`Common kit GLB Gate 6.4 PASSED: ${dir}`);
  for (const line of summary) console.log(line);
  console.log(`  Total: ${totalBytes}/${MAX_TOTAL_BYTES} bytes`);
}

const cli = parseCli(process.argv.slice(2));
if (cli.commonKit) {
  await validateCommonKit(cli);
} else if (!cli.glbPath) {
  console.error(
    'usage: node assets-src/tools/validate-glb.mjs <path/to/model.glb> [--cockpit] [--toml <interaction_map.toml>] [--airport] [--layout <layout.toml>] [--common-kit [dir]] [--lod-of <lod0.glb> --expect-ratio <min:max>]',
  );
  process.exit(2);
} else if (cli.airport) {
  await validateAirport(cli);
} else if (cli.cockpit) {
  await validateCockpit(cli);
} else {
  await validateExterior(cli);
}
