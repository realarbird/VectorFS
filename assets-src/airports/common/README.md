# Shared Modular Airport Kit (`assets-src/airports/common/`)

Headless Blender generator for the M8 Part 6 shared modular airport kit (`docs/design/m8-airports-kit.md`, Step 6b).

Produces one deterministic `1024×1024` architectural trim sheet (`common_trim_sheet.png`, baked directly into vertex UVs with zero `KHR_texture_transform`) and six standalone PBR `.glb` modules under `$VFS_ASSETS_OUT/airports/common/kit/`:

| Module | Tri Budget | Joint | `EmissionProfile` |
| --- | ---: | --- | --- |
| `common_windsock.glb` | 600 | `windsock_swivel` (`+Y`) | `Windsock` |
| `common_beacon_tower.glb` | 1 200 | `beacon_head` (`+Y`) | `Beacon` |
| `common_atc_tower.glb` | 4 500 | `beacon_head` (`+Y`) | `Tower` |
| `common_ga_hangar.glb` | 2 500 | — | `Hangar` |
| `common_fuel_farm.glb` | 1 500 | — | `FuelFarm` |
| `common_terminal_bay.glb` | 3 000 | — | `Terminal` |

Total kit size budget: `<= 1 500 000` bytes (Gate 6.4).

## Build

```bash
source scripts/env.sh antigravity
./assets-src/blender/run.sh assets-src/airports/common/build_common_kit.py
```

Pass `-- --render-views` to also render EEVEE preview PNGs into `$VFS_ASSETS_OUT/airports/common/renders/`.

## Packaging Note (Step 6b vs Step 6c)

`xtask/src/package.rs::ASSETS` and `scripts/cloud/package-check.py` (Option A) are intentionally left
unchanged in Step 6b:
1. `xtask/src/package.rs::check_assets` validates every listed asset against
   `$VFS_STORAGE_ROOT/manifests/assets.json` (which must first be republished with the 6 common kit
   `.glb` files in the cloud release archive).
2. `scripts/cloud/package-check.py` Gate 2 fails if any file in `assets/` is never opened during the
   traced flights, and no featured airport `layout.toml` places a common kit module until Step 6c
   (`KBOS` first).

