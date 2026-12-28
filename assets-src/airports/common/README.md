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

## Packaging

A player's copy gets two of the six, `common_windsock.glb` and `common_beacon_tower.glb`, since those are
the ones the app places (`xtask/src/package.rs::ASSETS`). All six are in the release's archive
`vectorfs-shared-models-r1.tar.gz`, made by `scripts/cloud/pack-assets.py` and restored beside the other
authored assets (docs/design/m8-shared-models-in-the-release.md).

