# OpenFreeMap KJAC MVT fixtures: the whole pavement area

Vendored by Claude (VectorFS lead) on 2026-12-13 for M8 part 5, streamed pavement
(`docs/design/m8-pavement.md`). No live HTTP runs in the tests.

- Source: https://tiles.openfreemap.org/planet/20261122_124456_pt/14/{x}/{y}.pbf
- Access: 2026-12-13, about 02:10 UTC. The bytes equal the app's cached copies of the same
  generation (fingerprint `0d6c0060f370a3cceb3a155ca10c9b107a843e26e23174bc73174d1f31b7a45d`).
- XYZ: z14, x 3151-3153, y 5980-5983: the 12 tiles over Jackson Hole's runway and 1.5 km past
  it (`vfs_world::pavement::area`). Tiles 14/3152/5981 and 14/3152/5982 hold the taxiways and
  aprons; the others hold the rest of the aerodrome and the area the generator must see whole.
- Files: `14-{x}-{y}.pbf`, uncompressed MVT protobuf, 74,359 bytes in all. SHA-256:

```
73075aff7a76a2d84ead74a2d91b7293bb0fff4506df9ce3504d7e42b33695a7  14-3151-5980.pbf
103d110ff9e668fae357608f0857765c17f8f02e2cf54990b8f262546f65e26c  14-3151-5981.pbf
97e872e5b9d81f3a44f6258e6dfece491156c02874a18876cd47bd5530b7f6d4  14-3151-5982.pbf
ed0914d2555a042d5ffe3ffcfece289baa45eaeb62ec1ec64738964ca58a40a7  14-3151-5983.pbf
0361b4b6c8d3b8e02de93ae48977028a2c44b76921571e89c7d421504e9fd697  14-3152-5980.pbf
c55bf6fdbb3d97289414d0c1ac192cbdf5a583b7c439b69c45704a3888f5e9ec  14-3152-5981.pbf
7a0e04e7de8c8a03fe12b1128d0da329a184d133562dec5d8f78ae1df3d32c76  14-3152-5982.pbf
2516e899c3d3a6635a5b4178a5738b2c661ffde8755c0e945a5fddf353a32b04  14-3152-5983.pbf
38d3881f344d04243ca3e902f3bb57b24771dc3651adf64d215765c57c6ef365  14-3153-5980.pbf
5df896e0a2823e25d17341809de8a15bda75aabe9d54f4ea6e4b260a23198a61  14-3153-5981.pbf
a37ed9355d772e45c89c9d7d6c246d07aa6af4526ae188fe21d8cf073042e327  14-3153-5982.pbf
6ccbb9ede8c83b515106b88298e39ea561396f8646843fbf2e603f1e51e4fb19  14-3153-5983.pbf
```

- © [OpenStreetMap contributors](https://www.openstreetmap.org/copyright),
  [OpenMapTiles](https://openmaptiles.org/), tiles by [OpenFreeMap](https://openfreemap.org/).
- OpenStreetMap data is available under the [Open Database License 1.0](https://opendatacommons.org/licenses/odbl/1-0/).
  These small tile extracts are unchanged; they are data, not MIT-licensed application code.
- Tests identify the bytes by SHA-256, not by the source URL, which a later generation replaces.
