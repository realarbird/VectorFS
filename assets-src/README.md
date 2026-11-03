# VectorFS Procedural Assets (`assets-src/`)

Text-only procedural 3D source scripts for VectorFS aircraft, cockpits, and airport kits. Every asset builds headlessly with Blender 5.2 LTS into `$VFS_ASSETS_OUT` so zero binary models or raster textures pollute git history.

## Layout

- `blender/CONVENTIONS.md` — Units (SI metres), Physics Body FRD <-> VectorFS Model/glTF <-> Blender `+Z`-up axis equations, `JointName` pivot rules, Principled BSDF materials, and export hygiene.
- `blender/run.sh` — Headless Blender wrapper (`--background --factory-startup --python-exit-code 1`).
- `blender/lib/` — Shared Python package (`vfs_axes.py`, `vfs_scene.py`, `vfs_export.py`).
- `tools/extract-trainer-dims.ts` — Extracts exact physics dimensions from `src/physics/aircraft.ts` (`TRAINER`) and loft constants into `aircraft/trainer180/dims.json` until `aircraft.toml` lands on `main`.
- `tools/validate-glb.mjs` — Zero-dependency binary `.glb` validator asserting exterior `JointName` pivots, uncompressed tire contact heights within `0.1–0.5 mm`, LOD triangle-ratio targets (`--lod-of`), and cockpit `interaction_map.toml` contracts (`--toml` / `--cockpit`).
- `aircraft/trainer180/build_exterior.py` — Procedural Trainer 180 exterior model generator.
- `aircraft/trainer180/cockpit.md` & `aircraft/trainer180/interaction_map.toml` — Fuel-injected Trainer 180 3D cockpit control inventory and node-keyed TOML contract (97 interactive nodes).
- `aircraft/trainer180/build_cockpit.py` — Procedural Trainer 180 3D cockpit geometry generator driven by `interaction_map.toml`.

## Quick Start

```bash
source scripts/env.sh antigravity

# Refresh dims.json from physics source
npx tsx assets-src/tools/extract-trainer-dims.ts

# Acquire cross-agent mesh lock `heavy-job` before running Blender bakes or renders
./assets-src/blender/run.sh assets-src/aircraft/trainer180/build_exterior.py -- --render-preview
./assets-src/blender/run.sh assets-src/aircraft/trainer180/build_cockpit.py -- --render-views

# Verify exported GLB geometry, physics alignment, and cockpit TOML contract
node assets-src/tools/validate-glb.mjs "$VFS_ASSETS_OUT/trainer180/trainer180_exterior.glb"
node assets-src/tools/validate-glb.mjs "$VFS_ASSETS_OUT/trainer180/trainer180_cockpit.glb" --toml assets-src/aircraft/trainer180/interaction_map.toml
```
