# VectorFS Procedural Assets (`assets-src/`)

Text-only procedural 3D source scripts for VectorFS aircraft, cockpits, and airport kits. Every asset builds headlessly with Blender 5.2 LTS into `$VFS_ASSETS_OUT` so zero binary models or raster textures pollute git history.

## Layout

- `blender/CONVENTIONS.md` — Units (SI metres), Physics Body FRD <-> VectorFS Model/glTF <-> Blender `+Z`-up axis equations, `JointName` pivot rules, Principled BSDF materials, and export hygiene.
- `blender/run.sh` — Headless Blender wrapper (`--background --factory-startup --python-exit-code 1`).
- `blender/lib/` — Shared Python package (`vfs_axes.py`, `vfs_scene.py`, `vfs_export.py`).
- `aircraft/trainer180/dims.json` — The physics dimensions (`TRAINER`) and loft constants, extracted from the TypeScript definition by `tools/extract-trainer-dims.ts` until `aircraft.toml` lands on `main`. That script was removed with the web build in M8 part 8 (docs/design/m8-web-retire.md). It runs from a checkout of `a30c6a97`, the removal's parent and the last commit with both the generators and the TypeScript, which is the `web-final` tag's byte for byte.
- `tools/validate-glb.mjs` — Zero-dependency binary `.glb` validator asserting exterior `JointName` pivots, uncompressed tire contact heights within `0.1–0.5 mm`, LOD triangle-ratio targets (`--lod-of`), cockpit `interaction_map.toml` contracts (`--toml` / `--cockpit`), and airport kit/layout contracts (`--airport --layout`).
- `aircraft/trainer180/build_exterior.py` — Procedural Trainer 180 exterior model generator (`LOD0`, `LOD1`, `LOD2`).
- `aircraft/trainer180/cockpit.md` & `aircraft/trainer180/interaction_map.toml` — Fuel-injected Trainer 180 3D cockpit control inventory and node-keyed TOML contract (97 interactive nodes).
- `aircraft/trainer180/build_cockpit.py` & `aircraft/trainer180/cockpit_placards.py` — Procedural Trainer 180 3D cockpit generator with live `cockpit-atlas-2048.png` gauge/display UV mapping, silkscreen placards (`cockpit_placards.png`), coated glass lenses, and floodlighting.
- `airports/KJAC/layout.toml` & `airports/KJAC/build_kjac.py` — Reference Airport (`KJAC` Jackson Hole Airport, WY) building layout contract and headless Blender builder exporting the standalone modular kit `.glb` assets (`kit/kjac_*.glb`) plus a flat-plane preview assembly `kjac_scene.glb`.
  - **Placement & runtime loading (`vfs-airport::kit` + `vfs-app::kit`) vs preview scene:** `vfs-airport::kit` (`place_kit` / `place_kjac_kit`) anchors the 7 standalone `kit/kjac_*.glb` structures in `layout.toml` (`kjac_papi4` is omitted because `vfs-airport::geometry` renders the procedural PAPI) onto `vfs-world` terrain and authoritative OSM `pavement.json`. `vfs-app::kit::AirportKit` loads those 7 kit `.glb` files from `$VFS_ASSETS_OUT/airports/KJAC/kit/` in both the interactive window and `--capture-flight`, keeps structures hidden while terrain is `Stale`, and re-places them as streamed elevation refines from `Parent` to `Dem`/`Patched`. `kjac_scene.glb` and `[[pavement_patches]]` are preview-only artifacts not loaded by the native app; any pre-existing `kit/kjac_taxiway_signs.glb` (whose `build_kjac.py` source renders the `19-01` + `A4` legend for `A4@01/19` instead of `A | A1`) and `kjac_scene.glb` baked before those updates are stale until rebuilt with Blender (`build_kjac.py`), and `validate-glb.mjs --airport --layout` will flag a stale `kjac_scene.glb`.

- `terrain/detail.toml`, `terrain/fetch_detail.py` & `terrain/README.md` — The CC0 ambientCG material sets behind the terrain's near-ground detail, pinned by hash, fetched into `$VFS_ASSETS_OUT/sources/ambientcg/` and baked by `vfs-bake detail` into `$VFS_ASSETS_OUT/terrain/detail.ktx2`. Not Blender: downloaded CC0 rasters, used only for their structure.

## Quick Start

```bash
source scripts/env.sh antigravity

# dims.json is changed by hand now. The script that wrote it is gone (above), and run from an old
# checkout it would leave out `gearV2`, version 2's wheels.

# Acquire the Git-backed `heavy-job` lease before Blender (docs/cloud/COORDINATION.md)
./assets-src/blender/run.sh assets-src/aircraft/trainer180/build_exterior.py -- --render-preview
# The same airplane on version 2's wheels (docs/design/m7-new-legs-in-the-app.md), beside it as _v2:
./assets-src/blender/run.sh assets-src/aircraft/trainer180/build_exterior.py -- --wheels 2
./assets-src/blender/run.sh assets-src/aircraft/trainer180/build_cockpit.py -- --render-views
./assets-src/blender/run.sh assets-src/airports/KJAC/build_kjac.py -- --render-views

# Verify exported GLB geometry, physics alignment, cockpit TOML, and airport layout contracts
node assets-src/tools/validate-glb.mjs "$VFS_ASSETS_OUT/trainer180/trainer180_exterior.glb"
node assets-src/tools/validate-glb.mjs "$VFS_ASSETS_OUT/trainer180/trainer180_exterior_v2.glb" --wheels 2
node assets-src/tools/validate-glb.mjs "$VFS_ASSETS_OUT/trainer180/trainer180_cockpit.glb" --cockpit --toml assets-src/aircraft/trainer180/interaction_map.toml
node assets-src/tools/validate-glb.mjs "$VFS_ASSETS_OUT/airports/KJAC/kjac_scene.glb" --airport --layout assets-src/airports/KJAC/layout.toml
```
