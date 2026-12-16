# VectorFS Blender Pipeline Conventions

All 3D aircraft, cockpit controls, and airport building-kit assets in VectorFS are authored as deterministic Python scripts executed headlessly by Blender 5.2 LTS (`assets-src/blender/run.sh`). Generated binary files (`.glb`, `.blend`, `.ktx2`, preview `.png` renders) are written exclusively to `$VFS_ASSETS_OUT` and never committed to git.

---

## 1. Units and Scale

- **Length unit:** SI metres (`1.0` Blender unit = `1.0 m`, `scene.unit_settings.system = 'METRIC'`, `scale_length = 1.0`).
- **Angles:** Radians in Python math and `vfs_*` custom metadata; degrees only where Blender's UI properties require them.
- **Object transforms:** Every mesh and pivot object must maintain `scale = (1.0, 1.0, 1.0)`. Never leave unapplied scale on an object.

---

## 2. Coordinate Frames and glTF Export Mapping

VectorFS connects three right-handed coordinate systems. Converting through `lib/vfs_axes.py` keeps physics contact points, aerodynamic hinge lines, and exported glTF nodes aligned to sub-millimetre precision:

| Frame | +X | +Y | +Z | Where Used |
| --- | --- | --- | --- | --- |
| **Physics Body (`FRD`)** | Forward | Right | Down | `vfs-sim`'s `TRAINER` (`crates/vfs-sim/src/aircraft.rs`), future `aircraft.toml` (`gear`, `surfaces`, `cg`) |
| **VectorFS Model & glTF 2.0** | Forward | Up | Right | `vfs-model`, `vfs-render`, glTF `+Y` up (`bodyToModel(x, y, z) = (x, -z, y)`) |
| **Blender Authoring (`+Z` up)** | Forward | **Left** | Up | Blender scene (`model_to_blender(x, y, z) = (x, -z, y)`, `body_to_blender(x, y, z) = (x, -y, -z)`) |

### Why `+Y` is Left in Blender

Blender's glTF 2.0 exporter (`export_yup=True`) applies a `-90°` rotation about `+X`:

```text
(x_gltf, y_gltf, z_gltf) = (x_blender, z_blender, -y_blender)
```

Substituting `model_to_blender(x_m, y_m, z_m) = (x_m, -z_m, y_m)` yields:

```text
(x_gltf, y_gltf, z_gltf) = (x_m, y_m, -(-z_m)) = (x_m, y_m, z_m)
```

Both `body_to_blender` (`det = +1`, `180°` roll around `+X`) and `model_to_blender` (`det = +1`, `+90°` roll around `+X`) are proper rotations with no reflection, so triangle winding and outward normals are preserved without flipping.

### Model Origin

- `(0, 0, 0)` is the **aircraft body datum** (dry center of gravity in `TRAINER` / `aircraft.toml`).
- For ground buildings and airport props, `(0, 0, 0)` sits at the footprint center on the finished ground plane (`y_model = 0`), with the primary facade or front door facing `+X`.

---

## 3. Articulated Joints and Pivot Rules

### 3.1 `JointName` Contract

Aircraft exterior and cockpit joints use exact node names matching `JointName` in `crates/vfs-model/src/joints.rs` (and the interaction map in `aircraft.toml`):

- Control surfaces: `aileronLeft`, `aileronRight`, `flapLeft`, `flapRight`, `elevator`, `trimTab` (child of `elevator`), `rudder`
- Propulsion: `propeller`
- Landing gear:
  - Nose hierarchy: `noseOleo` -> `noseSteer` -> `wheelNose`
  - Left main hierarchy: `gearLeft` -> `wheelLeft`
  - Right main hierarchy: `gearRight` -> `wheelRight`
- Cabin controls (M0 blockout; expanded in M3): `yoke`

### 3.2 Identity Rotation on Joint Pivots

Every joint pivot Empty must be authored with **Blender rotation `(0, 0, 0)` and scale `(1, 1, 1)`** at its exact hinge origin or uncompressed wheel axle center:

- Because `C * I * C^-1 = I` under Blender's `+Y`-up glTF transform, every exported joint node in the `.glb` receives an **identity quaternion `[0, 0, 0, 1]`** and exact Model-space `translation`.
- Consequently, each joint node's local `(X, Y, Z)` axes equal VectorFS Model `(Forward, Up, Right)` axes. Any structural sweep, dihedral, or strut cant is baked into the child mesh vertices (relative to the pivot origin) and recorded as a unit Model-space vector in the node's `vfs_axis` custom property.
- **Gear ground contact rule:** `gear.position` is the **uncompressed axle center**. At zero oleo/leaf deflection, the tire mesh bottom vertex lies at `y_model = axle_y_model - gear.radius`.

### 3.3 Custom Metadata (`extras`) Hygiene

- Joint nodes carry JSON-serializable custom properties (`vfs_axis: [ax, ay, az]`, `vfs_joint_kind: "revolute" | "prismatic" | "compound"`).
- Every float stored on a Blender ID property must be checked with `math.isfinite()` before export. Blender 5.2 LTS raises `Out of range float values are not JSON compliant: inf` when `export_extras=True` encounters a non-finite property.

---

## 4. Materials, Collections, and LODs

- **Materials:** Standard Blender `Principled BSDF` nodes only (Base Color, Metallic, Roughness, Alpha/Transmission where needed, and Emission for light lenses). Use shared semantic slot names (`paint_fuselage`, `paint_wing`, `paint_trim_navy`, `paint_trim_rust`, `metal_bare`, `rubber_tire`, `glass_canopy`, `cabin_dark`, `cabin_seat`, `prop_blade`, `emissive_*`).
- **Collections & Visibility:** Export always runs with `use_visible=True`. Any temporary boolean cutter or construction curve must either be removed before export or placed in an excluded/hidden helper collection so hidden geometry never inflates triangle counts.
- **LOD Naming:** Multi-LOD assets append `_lod0` (close-up), `_lod1` (mid-range), `_lod2` (far/apron) to mesh object names or export separate per-LOD `.glb` bundles as configured by `vfs-bake`.
- **Provenance:** All geometry, trim sheets, liveries, and placards are authored from scratch in code. Nothing may be imported or traced from MSFS, X-Plane, FlightGear, or third-party commercial add-ons.

---

## 5. Running and Validating

```bash
source scripts/env.sh antigravity

# 1. The physics + loft specification is the committed aircraft/trainer180/dims.json (until
#    aircraft.toml lands). Its extractor left with the web build; see assets-src/README.md.

# 2. Acquire mesh lock `heavy-job`, run headless Blender build + optional EEVEE preview
./assets-src/blender/run.sh assets-src/aircraft/trainer180/build_exterior.py -- --render-preview

# 3. Validate exported .glb joint names, transforms, axle contact heights, and bounds
node assets-src/tools/validate-glb.mjs "$VFS_ASSETS_OUT/trainer180/trainer180_exterior.glb"
```
