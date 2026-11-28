# Terrain detail materials

The terrain's near-ground detail (vfs-terrain, `terrain.wgsl`) takes the structure of real ground
from CC0 material sets, one for each kind of ground ESA WorldCover maps (vfs-world's `landcover`):
grass, forest floor, dirt and stones, dry soil, fine gravel, stony ground, snow and moss.
`detail.toml` lists them in layer order, each an ambientCG set pinned by its zip's size and SHA-256,
with the WorldCover classes it stands for. They are CC0 1.0 (https://docs.ambientcg.com/license/):
no attribution is required. Only each set's colour and OpenGL normal images are used, and only for
their structure; the imagery keeps the ground's colour.

Nothing here is committed but the list: the images go under `$VFS_ASSETS_OUT`, outside git.

```bash
python3 -I assets-src/terrain/fetch_detail.py "$VFS_ASSETS_OUT/sources/ambientcg"
cargo run --locked -p vfs-bake -- detail --config assets-src/terrain/detail.toml \
  --sources "$VFS_ASSETS_OUT/sources/ambientcg" "$VFS_ASSETS_OUT/terrain/detail.ktx2"
```

The fetch downloads each 1K JPG zip once (some 80 MB in all), refuses one whose size or hash
differs from the pin, and extracts only its `_Color.jpg` and `_NormalGL.jpg`; the zips also hold
Blender and USD files, which are never opened. The bake makes an 11 MB texture of 512-pixel layers
(vfs-bake's README). Without it the terrain falls back to its procedural detail alone.

The forest floor is Ground077 (needle litter, for the Rockies' conifers); Ground078 was tried
first and is 2 to 1, which the bake refuses since it could not tile as a square.
