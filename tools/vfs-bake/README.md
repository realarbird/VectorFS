# vfs-bake

Offline CPU asset compilation for the native macOS and Windows renderer. Tests and
bakes need no GPU, Blender, Node, network service or API key. Raster/model outputs belong
under `$VFS_ASSETS_OUT`, outside git. Offline pavement databases are committed separately because
they define deterministic contact and replay behavior; their OSM license stays with the data.

```bash
source scripts/env.sh codex
cargo run -p vfs-bake -- texture --kind color source.png "$VFS_ASSETS_OUT/material/color.ktx2"
cargo run -p vfs-bake -- texture --kind normal normal.png "$VFS_ASSETS_OUT/material/normal.ktx2"
cargo run -p vfs-bake -- detail --config assets-src/terrain/detail.toml --sources "$VFS_ASSETS_OUT/sources/ambientcg" "$VFS_ASSETS_OUT/terrain/detail.ktx2"
cargo run -p vfs-bake -- gltf --interaction-map assets-src/aircraft/trainer180/interaction_map.toml source.glb "$VFS_ASSETS_OUT/trainer180/cockpit.glb"
```

`detail` bakes the terrain's near-ground detail texture from the CC0 material sets
`assets-src/terrain/detail.toml` lists (see `assets-src/terrain/README.md`), reading each set's
`<asset>/<asset>_1K-JPG_Color.jpg` and `_NormalGL.jpg` under `--sources`. Both must be square and a
whole multiple of 512 across. Each becomes a 512-pixel layer of an uncompressed `R8G8B8A8_UNORM`
KTX2 array with every mip, in the list's order: red is the colour's linear luminance over its mean
(the set's structure, not its colour), green and blue the normal's x and y (east and north, the
image's right and up), all stored so that 128 means no change (a byte over 128 is the ratio, that
less one the normal component). Source normals decode with 128 as zero. Mips average the ratios
and the normals, made unit again. `vfs.layers` in the metadata names the layers.

`texture` reads one PNG frame (expanded grayscale, RGB, RGBA or indexed data;
16-bit samples are reduced to 8-bit). Colour pixels are interpreted as sRGB with
straight alpha. Mips use area-weighted linear-light filtering and alpha weighting,
then return to straight sRGB. Embedded ICC profiles are not converted. Normal maps
use linear tangent-space RGB in the positive-Z hemisphere: vectors are normalized,
filtered and normalized again; BC5 stores XY and the renderer reconstructs positive
Z. No Y-axis flip is applied. Normal alpha is ignored.

Every mip down to 1x1 is stored. Non-power-of-two dimensions keep all edge texels;
4x4 compression padding repeats edge pixels without changing the logical dimensions.
Colour uses `BC7_SRGB_BLOCK` (alpha-basic CPU preset); normals use `BC5_UNORM_BLOCK`.
The KTX2 container has a format-matched DFD, 16-byte level alignment, smallest-mip-first
storage, sorted metadata and explicit top-left `rd` orientation. There is no
supercompression. See the [Khronos KTX2 specification](https://registry.khronos.org/KTX/specs/2.0/ktxspec.v2.html).
Inputs are limited to 256 MiB, texture dimensions to 16384 per axis and 64 megapixels.

`gltf` accepts binary glTF 2.0 (`.glb`) with an embedded BIN chunk and embedded/data-URI images. External image files are
rejected so moving the output cannot lose its resources. After validation
it copies the exact input bytes, preserving unknown chunks, extensions, material
metadata and custom attributes. It does not optimize meshes, repack images or change
texture references. Separate KTX2 outputs are ready for a future renderer ingestion
path; this command does not rewrite embedded PNGs to KTX2.

The gate ports the interaction rules from `assets-src/tools/validate-glb.mjs`:
unique required control names; unit scales and valid acyclic TRS trees; identity
world rest rotations; Trainer 180 cabin pivot bounds; domain/channel/zone/motion/gesture
extras; Model-space axes and travel tolerances; detents and angles; enum spring
membership; SI system units; follower links and inversion rules; and the four yoke
and pedal mechanical parent relationships. The node map is parsed from TOML directly.
The full asset validator continues to own mesh dimensions, hinge/tire geometry,
instrument cutout sizes, LOD ratios and airport layout checks. Run that validator on
source and copied assets as part of asset acceptance.

Outputs are published by same-directory temporary file and rename after validation.
An invalid input leaves an existing output intact. Errors return a nonzero exit code.

## Dependencies and checks

The approved pins satisfy the 14-day release-age rule as checked on 2026-11-03:

- [block_compression 0.10.1](https://crates.io/crates/block_compression/0.10.1), MIT,
  published 2026-10-11. Only `bc15` and `bc7` are enabled; optional wgpu and half are
  disabled. Version 0.11.0 was published 2026-10-24 and was too new.
- [ktx2 0.5.0](https://crates.io/crates/ktx2/0.5.0), Apache-2.0,
  published 2026-04-19. Its reader checks the produced container and CPU tests inspect
  its header, DFD, level indexes and compressed blocks.

Both are build-tool dependencies; neither is linked into the app. PNG, TOML,
serde_json and anyhow reuse the existing workspace dependencies.

```bash
cargo test -p vfs-bake --locked --offline
cargo clippy -p vfs-bake --all-targets --locked --offline -- -D warnings
```

Tests cover linear-light/alpha/odd-edge filtering, normal direction filtering,
CPU BC7/BC5 decoding, KTX2 layout and repeatability, the complete 97-control map,
malformed containers/trees and contract violations, and command-line byte-preserving
pass-through with failure atomicity.

## Airport pavement

`vfs-bake pavement --source osm.json --config airport.json output.json` accepts a local,
geometry-complete OSM extract and explicit airport configuration. It preserves closed apron
multipolygon members and holes and generates inferred-width centreline corridor descriptors.
The runtime evaluates round joins/caps analytically. One outer ring per apron relation is supported;
open members or multiple outers require explicit source preparation and fail this bake.

Accepted inputs are bounded to 8 MiB source and 64 KiB configuration, 512 features and 65,536
coordinates. The output contains source/config SHA256 and sorts features by source type/ID.
Unknown config fields, ineffective overrides, unsupported surfaces and incomplete geometry fail.
No HTTP or clock participates. The pinned KJAC inputs, command, assumptions, provenance and ODbL
notice are in `crates/vfs-world/data/pavement/KJAC/README.md`; a test requires a byte-identical rebake.
