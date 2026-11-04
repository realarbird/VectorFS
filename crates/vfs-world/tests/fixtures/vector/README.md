# OpenFreeMap KBOS MVT fixture

Vendored with Claude's approval on 2026-11-03. No live HTTP runs in the tests.

- Source: https://tiles.openfreemap.org/planet/20261101_080013_pt/14/4960/6059.pbf
- Access: 2026-11-03, approximately 22:48 UTC; User-Agent `VectorFS/0.2.0`.
- XYZ: 14/4960/6059, near Boston Logan airport.
- File: `kbos-14-4960-6059.pbf`, 41,611 bytes, uncompressed MVT protobuf.
- SHA-256: `bb1b81b2460c38672e9e8271c2fa5c3bac3bc533200b44501549a2674cf587fd`.
- © [OpenStreetMap contributors](https://www.openstreetmap.org/copyright),
  [OpenMapTiles](https://openmaptiles.org/), tiles by [OpenFreeMap](https://openfreemap.org/).
- OpenStreetMap data is available under the [Open Database License 1.0](https://opendatacommons.org/licenses/odbl/1-0/).
  See the [ODbL legal text](https://opendatacommons.org/licenses/odbl/1-0/index.html).
  This small tile extract is unchanged; it is data, not MIT-licensed application code.
- Dataset generation URLs are not immutable: missing generations can fall back to latest.
  Tests identify the actual bytes by SHA-256, not just this source URL.

Independent wire inspection before implementation found 2 building polygons, 1 water polygon,
2 landuse polygons and 117 aeroway features (21 points, 94 lines, 2 polygons), all extent 4096,
MVT version 2. Feature/vertex assertions in `vector/decode/tests.rs` retain independent checks:
building 295302100 starts at (-64,1867), height 5 m; building 295181542 has height 15 m;
aeroway 48241142 has ref `15R/33L` and starts at (8,562); landuse ID 15330439290 and water
class `ocean` are preserved. These data heights are approximations, never contact physics.

The height Value fields use sint64 zigzag: raw values 10 and 30 decode to 5 m and 15 m.
