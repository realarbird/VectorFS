# VectorFS Procedural Assets (`assets-src/`)

Text-only procedural 3D source scripts for VectorFS aircraft, cockpits, and airport kits. Every asset builds headlessly with Blender 5.2 LTS into `$VFS_ASSETS_OUT` so zero binary models or raster textures pollute git history.

## Layout

- `blender/CONVENTIONS.md` — Units (SI metres), Physics Body FRD <-> VectorFS Model/glTF <-> Blender `+Z`-up axis equations, `JointName` pivot rules, Principled BSDF materials, and export hygiene.
- `blender/run.sh` — Headless Blender wrapper (`--background --factory-startup --python-exit-code 1`).
- `blender/lib/` — Shared Python package (`vfs_axes.py`, `vfs_scene.py`, `vfs_export.py`).
- `tools/extract-trainer-dims.ts` — Extracts exact physics dimensions from `src/physics/aircraft.ts` (`TRAINER`) and loft constants into `aircraft/trainer180/dims.json` until `aircraft.toml` lands on `main`.
- `tools/validate-glb.mjs` — Zero-dependency binary `.glb` validator asserting all 16 `JointName` pivots, identity rotations, `vfs_axis` vectors, and uncompressed tire contact heights within `0.1–0.5 mm`.
- `aircraft/trainer180/build_exterior.py` — First Trainer 180 exterior blockout (M0).

## Quick Start

```bash
source scripts/env.sh antigravity

# Refresh dims.json from physics source
npx tsx assets-src/tools/extract-trainer-dims.ts

# Acquire cross-agent mesh lock `heavy-job` before running Blender bakes or renders
./assets-src/blender/run.sh assets-src/aircraft/trainer180/build_exterior.py -- --render-preview

# Verify exported GLB geometry and physics alignment
node assets-src/tools/validate-glb.mjs "$VFS_ASSETS_OUT/trainer180/trainer180_exterior.glb"
```
