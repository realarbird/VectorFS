# Native world inputs

`SurfaceSnapshot` is the immutable, pure surface shared by terrain geometry and physics. Tile IO and
METAR IO belong on workers; the simulation thread only receives completed snapshots and `Weather`.

## Height-only samples

`SurfaceSnapshot::sample_height` gives the heights and quality `TerrainSampler::sample` gives at a
point, by the same resolve, rules and held fallback, without the surface normal (four more
resolves) or the tile and patch names (two strings). Scenery meshing samples every footprint
corner, lamp, tree and road point and uses it; physics keeps `sample`.
`sample_height_matches_sample_bit_for_bit_in_every_mode` (tests/surface_golden.rs) checks the two
agree bit for bit over the frozen terrain cases and sweeps over KJAC's and KBOS's runways, with
runway-only and pavement patches, with and without a held fallback, in every quality.

## Airport switching

`ElevationStream::set_airport(&airport)` replaces the active runway and offline pavement patches on the existing stream
and publishes the new surface immediately. It retains the same `WorldTerrain` handle, resident DEM
raster `Arc`s, fetch queue and retry state. Readers holding a snapshot keep the old airport until
they pin another publication. The application should change its selected-airport metadata only
after this call succeeds.

`SurfaceSnapshot::set_airport(&airport)` performs the same atomic replacement on standalone
snapshots, retaining DEM, geoid and held display data. Invalid runway or pavement metadata leaves
the entire snapshot unchanged; a successful replacement advances the revision once.

`SurfaceSnapshot::set_runways(&runways)` deliberately selects the legacy runway-only surface and
clears pavement. An empty set clears all patches. `patch_runway` still appends one runway and
deduplicates reciprocal endpoints. Existing no-pavement numeric/hash paths remain compatible with
the frozen surface and replay fixtures.

KJAC also loads the separately licensed, offline OSM pavement database in
[data/pavement/KJAC](data/pavement/KJAC/README.md): 31 configured round taxiway corridors, two apron
polygons and the original apron hole. Widths default to 20 m and are explicitly inferred; untagged
surface assumptions are recorded too. Physics and terrain use a common runway height reference;
runways take priority. Geometry/configuration identity participates in `patch_hash` and replay
identity. The bake performs no network access and sampling performs no IO. Other airports retain
their runway-only surface.

Mesh caches must account for changed `patch_hash` as well as DEM source changes: replacing an
airport can change sampled heights without changing any resident raster or its source zoom.

## METAR

`metar::parse_metar(raw, base_weather, now_ms, station_elevation_msl)` ports the original decoder.
`now_ms` is an explicit UTC Unix timestamp in milliseconds. `observation.weather` can be assigned to
`EnvironmentSnapshot::weather` without changing the simulation contract. Wind/gust and visibility
are in metres/second and metres; wind direction is degrees true, QNH is hPa, temperature delta is K,
and cloud base is in metres using the original decoder's station-relative conversion. Individual
cloud layers retain their amount and AGL base separately. `dewpoint` retains the original parser's
Celsius value as observation metadata.

`metar::MetarCache::new(cache_root.join("metar"))` provides blocking keyless AWC requests. Call
`lookup(station, now_ms)` on an IO worker, then `report.observation(base, now_ms, elevation_msl)`.
Only a strict four-character uppercase ICAO station and the fixed JSON format enter the request.
The User-Agent is `VectorFS/<package version>`, redirects are disabled, the timeout is eight
seconds, and response bodies are limited to 64 KiB. The cache serves reports for five minutes and
may return a marked stale fallback for up to six hours. It reuses `stream::Backoff` for failures.
Observation age (90-minute threshold) and cached-fetch age are tracked separately; cache hits never
refresh the report's fetch timestamp. A missing report returns an error or the explicit stale
fallback. The client does not invent clear weather or mutate the simulator.

The TypeScript parser's rounding, cloud-base ceiling, token recognition and date normalization are
preserved for M1 parity, including its existing missing-dewpoint token boundary behavior. New
fixtures in `tests/fixtures/metar.json` record all four original weather tests plus edge cases.
`tools/native-ts/metar.ts` generates only that METAR fixture and records source SHA256 provenance
(it and `tools/native-ts/airports.ts`, which generated `airport_data.rs`, were removed with the web
build in M8 part 8 (docs/design/m8-web-retire.md); they run from a checkout of `a30c6a97`, the
removal's parent and the last commit with both them and the TypeScript, which is the `web-final`
tag's byte for byte.); existing frozen physics/terrain corpora and tolerances are untouched. Rust
fixtures compare every numeric parser field by IEEE-754 bits. Parser, upstream payload, cache,
persistence, staleness and backoff tests use fixture transports and never access the network.

AWC endpoint and request guidance: <https://aviationweather.gov/data/api/>.

## Mended elevation

`TerrainTile::from_png` decodes a Terrarium PNG bit for bit; the fixtures' manifest pins its
heights. The elevation stream loads with `TerrainTile::from_png_mended`, which mends them first
(`tiles::mend`): a height no ground has (under -11 500 m or over 9 000 m, so Terrarium's black and
white pixels, -32 768 and 32 767 m) and a needle (further from the median of its kept neighbours
than 300 m, or three pixel widths where that is more, so nothing from zoom 6 or so down) are
dropped, and each dropped pixel takes the mean of its kept neighbours, ring by ring inwards. A
pixel with fewer than three kept neighbours is judged against the kept pixels two or three away,
and the passes repeat until nothing more drops, so a cluster is peeled from its edges in. A
zoom-12 tile 77 km north of KBOS came with a block of black and white pixels, 27 by 29, whose
32 km column stood on KBOS's horizon in every capture; zoom-10 tiles round Boston hold needles of
600 to 1 700 m, and a zoom-14 tile in Boston Harbor pits 5 to 11 km deep. Of the 4 903 tiles
cached round KBOS and KJAC, 212 are mended (1 831 pixels, most of them in that block), at about
1.1 ms a tile against some 1.3 ms to decode it. Of the fixtures' 104 tiles, exactly three pixels
change, one in each of three zoom-8 tiles, all of them needles of 1 300 to 4 700 m (one of 6 512 m
in Wyoming, whose highest peak is 4 209 m); the Tetons' peaks don't.

## Terrarium disk budget

`stream::terrarium` keeps completed elevation tiles under `$VFS_CACHE/terrarium`. The default budget
is 2 GiB; `VFS_TERRARIUM_CACHE_MB` overrides it in MiB (`0` evicts completed cache files). Missing,
invalid or overflowing overrides use the default. Startup and over-budget completed writes trigger
background maintenance, coalesced across fetchers using the same directory. Eviction uses oldest
modification time, never changes a resident in-memory surface, and never runs directory walks on
render/sim/fetch callers. `*.partial` bytes count toward usage but the eviction pass never removes
those files; active writes can temporarily keep usage above the cap. Symlinks are not traversed or
removed. Unit tests use temporary directories, explicit mtimes and no network.

## Land cover (M5)

`vfs_world::landcover` reads ESA WorldCover 2021 v200 (10 m, worldwide, CC BY 4.0: show
`landcover::ATTRIBUTION` wherever it is used) for the near-ground detail the imagery lacks. Each
3 by 3 degree square is a cloud-optimised GeoTIFF on AWS open data (some 100 MB), read by HTTP
byte range: its first 64 KB for the layout (`Cog::parse`, which asks for more when the block
table runs past them), then only the 1024-pixel Deflate blocks a tile needs, each some 20 to
150 KB. The header and blocks are cached as they came under `VFS_CACHE/worldcover/v200/<square>/`,
and a square with no map (open sea, which S3 answers with 404) as an empty `absent` file; any other refusal, a 403 included, is a failure retried with backoff, never remembered. `build_tile` makes a Web Mercator
tile at `CLASS_ZOOM` 13, `CLASS_SIZE` 256 pixels across (some 14 m a pixel at Jackson Hole), each
pixel the class at its centre, across squares where a tile straddles them; `fetcher` runs it on
`Fetcher` workers (`Fetcher::with_loader`). Only 8-bit Deflate little-endian TIFFs georeferenced by
a tie point and pixel scale are accepted. The tests build such files in memory; the ignored
`jackson_hole_is_grass_with_its_airport_built_up` reads the real one (under a second).

## CPU vector scenery (M5)

`vfs_world::vector` provides a separate OpenFreeMap z14 client for buildings, water, landuse and
all three aeroway geometry kinds. `VectorConfig::public(cache_root, region)` reads
`VFS_VECTOR_CACHE_MB` (MiB); its default is 200,000,000 bytes and 8,192 disk entries. An explicit
`VectorRegion::around(center)` contains up to 81 keys. `VectorRegion::around_with_far_sea(center)`
adds the 3 by 3 z10 tiles round them (`FAR_SEA_ZOOM`), whose water layer alone is decoded, for the
open sea past them (docs/design/far-ocean.md): 90 keys, one download with its own ledger. Zoom 10
is the only other zoom a region, the cache, a local pack or an approved tile URL takes; any finer
key stands for its z14 ancestor. `want` replaces/coalesces demand within it,
and `poll` nonblockingly returns at most eight arrivals. Decode, HTTP, cache IO and eviction happen
on one worker, which loads the next tile as soon as it has handed one to the result channel (up
to eight wait there), not once a poll takes it, so a slow frame doesn't hold scenery to a tile a
frame. Resident payload is capped at 128 tiles /64 MiB; consumer-pinned Arcs and temporary
decode storage are additional memory. `status()` reports queue/residency and the last error.

```rust,ignore
use vfs_world::vector::{VectorConfig, VectorRegion, VectorStream};
// center is a validated z14 TileKey; cache_root is the application's VFS_CACHE PathBuf.
let mut vectors = VectorStream::new(VectorConfig::public(cache_root, VectorRegion::around(center)?)?)?;
vectors.want([(center, 1.0)]);
for arrival in vectors.poll() {
    let tile = arrival.result?; // immutable CPU geometry, in signed tile-local coordinates
    // Queue renderer-owned projection/mesh generation; preserve polygon holes and tile extent.
}
```

Public requests use only the fixed HTTPS host, `VectorFS/<package version>` UA, format Accept
and cache validators. They are capped at two process-wide and one start per 500 ms, include
metadata/retries in a persistent 3,000-key /50,000,000-byte region ledger, reject redirects, honor
Retry-After and stop after four failed transport/service attempts. `SourceGenerationChanged`
requires an explicit `refresh_source()` and new `want`; that clears published scenery without
resetting quota. Ordinary `set_region()` also rejects old results by epoch. Cache hits spend no
request quota. `VectorConfig::Public { offline: true, .. }` serves explicitly cached data without
network, while still refusing entries that require online validation. Resident entries carry the
same HTTP reuse deadline, so expired memory entries return to the worker for validation. `no-store` results are
returned for immediate consumption and enter neither disk nor the resident map.

`VectorConfig::Local { directory, region }` opens a read-only pack on the same worker, never
constructing an HTTP client. Its `manifest.json` has `generation`, `attribution` and a `tiles`
array of `{ "key": { "z":14, "x":4960, "y":6059 }, "sha256":"..." }`; files are derived as
`14/4960/6059.pbf`. Paths/keys, body hashes, size limits and symlinks are validated. The pack
manifest is at most 1 MiB /3,000 tiles. No automatic planet/PMTiles download occurs.

Keep `vector::ATTRIBUTION` visible wherever public-source scenery is rendered. The checked-in
KBOS fixture and MVT schema have source/license records in `NOTICE.md` and adjacent files.
Vectors never change `WorldTerrain`, DEM data, runway contact, simulation revisions or recording
compatibility. This commit supplies data, not water meshes, building extrusion or GPU uploads.
See `docs/design/openfreemap-vectors.md` for protocol, quotas, memory accounting and limitations.

Verified-length settlement currently relies on ureq's enabled default `gzip` feature:
OpenFreeMap's gzip HTTP/1.1 responses provide Content-Length, while its identity responses may
be chunked. Keep gzip enabled; unknown/chunked framing conservatively retains the full input
reservation. Limits still apply to both compressed input and decompressed output. All split
Cache-Control field lines are combined before freshness and storage policy are parsed.
Generation and latest TileJSON validation is shared across misses for its HTTP freshness interval,
capped at one hour and reset by explicit source rediscovery. Fresh metadata is not refetched per key.

Recoverable feature issues do not blank a tile: UNKNOWN geometry, zero-area rings and valid
non-polygon geometry in polygon-only layers are skipped and counted in `VectorTile.dropped_features`.
Command/count, tag-index, required-field, overflow and resource-limit violations still fail the tile.
