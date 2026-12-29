# M5: OpenFreeMap vector tiles in vfs-world

Approved by Claude on 3 November 2026, with 200 MB disk and 128-tile resident defaults.
Implemented in `crates/vfs-world/src/vector`; renderer integration remains a later M5 task.
The original research and alternatives are retained below. Frozen physics fixtures are unchanged.

## Source and scope

Add a CPU-only z14 scenery stream for buildings, water, landuse and aeroways. Its immutable decoded
tiles are separate from `SurfaceSnapshot`: vector arrivals neither replace DEM data nor change
physics, runway contact, recording compatibility or `WorldTerrain.revision`. Rendering and scenery
mesh generation follow separately in M5.

Discover the tile template through `https://tiles.openfreemap.org/planet/latest`. The live TileJSON
checked today reports maxzoom 14, OpenMapTiles schema version 3.16.0, and this template:

```
https://tiles.openfreemap.org/planet/20261101_080013_pt/{z}/{x}/{y}.pbf
```

That date is an observation, not a hardcoded endpoint. Validate the returned template against the
fixed HTTPS host and planet path before using it. Higher render zooms request their z14 ancestor;
coarser overview requests remain outside this first client. Clamp/wrap tile selection through the
existing validated XYZ `TileKey` rules, never through string interpolation of unvalidated input.

The [current public-service terms](https://openfreemap.org/tos/) allow bounded offline downloads:
3,000 tiles or 50 MB per download, no more than four concurrent requests, and an application-specific
User-Agent. The [quick start](https://openfreemap.org/quick_start/) repeats these conditions. Enforce
**both** quantity ceilings conservatively. A bounded `VectorRegion` is one explicit download;
evicting files, restarting workers or encountering errors never resets its download ledger.
Initial app integration can request a finite airport region, such as a 9 by 9 tile footprint,
and fetch only currently wanted keys within it. Return `RegionBudgetExceeded` when exhausted;
never split an oversized region into hidden successive downloads. Larger coverage uses an
independently supplied local region pack or a separately approved source.

### OpenFreeMap's answer on streaming (17 December 2026)

The user asked OpenFreeMap by email (3 November, again on 9 November and 16 December) whether
loading tiles around the aircraft during a flight is normal map viewing, or an offline download
under the 3,000-tile / 50 MB limit. The question described this client: the User-Agent
`VectorFS/<version>`, at most 2 requests at a time and 2 starts a second, `Retry-After` honoured
with backoff, a 200 MB disk cache, and at most about 1,000 tiles (about 40 MB) an hour of flight.
It offered a lower rate, a cap per session, or heavy users running their own instance.

OpenFreeMap's founder replied on 17 December (02:16 UTC), paraphrased: it's normal map viewing,
not an offline download, so the 3,000-tile / 50 MB limit doesn't apply. The setup described (a
unique User-Agent, 2 parallel requests, backoff, a disk cache) is right, and no lower rate or cap
per session is needed. The earlier emails had gone to spam.

What it changes, and what it doesn't:
- **Nothing in the code yet.** The client still treats each region as one bounded download with
  its ledger (above; m8-region-budget.md). That's now stricter than the provider asks. Loosening
  it, and streaming buildings along the route beyond the airport's region, is proposed in
  buildings-along-the-route.md (17 December, the user's ask), with frozen gates, for review.
- **The answer is for the client as described.** A change that makes it heavier (more parallel
  requests, a faster start rate, no backoff, a smaller cache, another User-Agent) gets asked
  again first.
- **It covers the app, not our scripts.** A survey's own downloads are the automated collecting that the terms forbid (docs/cloud/COORDINATION.md, 28 December).
- **It covers streaming, not shipping tiles in the app.** The offline seed still has no buildings
  (m8-offline-seed.md, the user's choice of 16 December).

OpenFreeMap's [publisher documentation](https://github.com/hyperknot/openfreemap#tile-versions)
says missing version URLs can serve the latest tiles. A dated URL therefore is not proof of
immutable content. Cache the resolved template and source metadata with each generation, refresh
the latest TileJSON when its HTTP freshness expires (capped at one hour), and verify a
generation's TileJSON still names that generation before filling misses in that interval. If it has rolled forward, stop refilling that generation and expose
`SourceGenerationChanged`; keep its already validated cached tiles. Do not silently relabel a
fallback response as frozen old data. Body hashes identify actual bytes; reproducible fixtures
and local packs are pinned by hash rather than by a public URL alone.

## Decoder choice and exact pins

Recommend `prost` for protobuf and a small, explicitly bounded MVT command decoder in vfs-world.
Keep the MVT 2.1 wire structs private and checked in, based on the
[upstream schema](https://github.com/mapbox/vector-tile-spec/blob/master/2.1/vector_tile.proto),
with its license and provenance retained. Normal builds need neither `protoc` nor `prost-build`.
This choice leaves layer selection, numeric validation and allocation budgets under our control;
it does require our own tests for MVT geometry commands and polygon grouping.

Proposed direct dependencies:

```toml
prost = { version = "=0.14.4", default-features = false, features = ["std"] }
prost-derive = "=0.14.4"
```

Use `#[derive(prost_derive::Message)]` so the macro dependency is pinned directly; the runtime's
optional derive feature stays off. Retain Prost's recursion guard. Its
[feature configuration](https://github.com/tokio-rs/prost/blob/v0.14.4/prost/Cargo.toml) supports
this split.

| Package | Exact version | Published UTC, registry checked 2026-11-03 | License / minimum Rust |
| --- | --- | --- | --- |
| [prost](https://crates.io/api/v1/crates/prost/0.14.4) | 0.14.4 | 2026-06-07 10:13:40 | Apache-2.0 / 1.85 |
| [prost-derive](https://crates.io/api/v1/crates/prost-derive/0.14.4) | 0.14.4 | 2026-06-07 10:13:30 | Apache-2.0 / 1.85 |
| [itertools](https://crates.io/api/v1/crates/itertools/0.14.0), new macro transitive | 0.14.0 in lockfile | 2024-12-31 12:32:06 | MIT OR Apache-2.0 / 1.63 |

All three exceed the 14-day rule and are not yanked. `bytes` 1.12.1 and the macro support crates
already exist in our lockfile. Audit the actual lockfile diff and publication ages again when
resolving; retain existing eligible versions where compatible. Reuse approved `ureq =3.4.2`,
`serde_json`, `sha2`, `chrono` and `thiserror`. No new network stack, async runtime or GIS projection
library is proposed.

Alternatives checked: [mvt-reader 2.5.0](https://crates.io/api/v1/crates/mvt-reader/2.5.0) was published
2026-09-06 and already decodes MVT geometry into geo-types. It is a valid alternative if Claude
prefers less geometry code, but we would still need independent pre-decode resource limits and
schema validation; it adds geo-types/num-traits and enables Prost's derive dependency indirectly.
[geozero 0.15.1](https://crates.io/api/v1/crates/geozero/0.15.1) is broader than this four-layer client.
Neither alternative is needed for this proposal. The age rule excludes neither one.

## Plain Rust data and validation

Expose `VectorTile` with its XYZ key, source generation, content SHA-256 and typed collections.
Coordinates remain signed tile-local integers with each layer's declared extent; projection to
camera-relative ECEF belongs to the renderer. Keep optional feature IDs as `Option<u64>`, without
converting them through f64 or assuming they are global OSM IDs. An absent ID can use a tile-local
ordinal, scoped by generation and layer.

| Collection | Geometry | Retained attributes |
| --- | --- | --- |
| Buildings | polygons with exterior rings and holes | `render_height`, `render_min_height` as optional finite metres; `hide_3d`; optional `colour` |
| Water | polygons | `class`, `intermittent`, optional `brunnel` |
| Landuse | polygons | `class` |
| Aeroways | points, line strings or polygons | `class`, optional `ref` |

These fields come from the [OpenMapTiles schema](https://openmaptiles.org/docs/schema/) and today's
TileJSON. Building heights are approximations supplied by the dataset, not surveyed measurements;
missing or unusable heights remain absent. Preserve unknown class strings. Landcover is a future
optional collection, not silently combined with landuse. Aeroway geometry never overrides the
OurAirports runway elevations or widths used by contact physics.

Use an enum such as `Points`, `Lines` and `Polygons`, with `Polygon { exterior, holes }`. Follow the
[MVT 2.1 specification](https://github.com/mapbox/vector-tile-spec/tree/master/2.1) for command order,
zigzag deltas, ring closure and winding in the Y-down coordinate frame. Keep buffered vertices
outside the tile interior; do not clamp them and destroy topology. Multiple exterior rings form
separate polygons. Scene assembly later owns interior clipping and border ownership.

Decode outer protobuf messages with layers/features/values as opaque length-delimited payloads
first. Check counts and select the four layers before materializing individual features and
attributes. This avoids constructing all POI/label features just to discard them. Use checked
coordinate arithmetic and a single bounded decode worker. Unknown layers and fields are skipped;
structural or resource violations fail the tile. UNKNOWN geometry, zero-area rings and
geometry mismatches from schema drift drop just that feature, counted in `VectorTile.dropped_features`.
Reject invalid tag-pair indexes, ambiguous Value variants, missing required layer metadata,
unsupported requested-layer versions, invalid command streams and integer overflow.

Proposed limits, to be exercised at boundaries in tests:

| Resource | Limit / behavior |
| --- | --- |
| TileJSON body | 64 KiB |
| Tile response input | 2 MiB before HTTP content decompression |
| Decoded PBF body | 4 MiB after decompression |
| Layers / selected-layer features | 64 / 65,536 each |
| Keys / values per selected layer | 4,096 / 65,536 |
| String / tags per feature | 4 KiB per string / 128 tag pairs |
| Emitted coordinates per tile | 524,288; checked while appending |
| Extent / coordinate magnitude | positive extent at most 2^20; absolute coordinates at most 16 extents |
| Decoded resident tiles | 128 tiles and 64 MiB accounted payload, whichever fills first |
| Completed-result channel | 2 tiles; backpressure on the worker |

Counts are ceilings, not reservation sizes. Reject a limit violation without partially publishing
the tile. Measure decoder peak allocation on adversarial empty-message fixtures before accepting
the implementation; the 64 MiB resident budget does not claim to bound temporary decode storage
or already pinned consumer Arcs. Track those separately and keep only one decode in flight.

## Request scheduling and privacy

A dedicated `VectorStream` has `want`, nonblocking bounded `poll`, status and shutdown operations.
Use a replaceable priority list, bounded to the active region; deduplicate by generation/key and
skip resident or in-flight work. An obsolete result may enter the cache but cannot appear in the
current region's published tile map. Cache IO, protobuf and geometry decoding stay off render and
simulation threads. Do not reuse `Fetcher` unchanged: its queue/results and HTTP/cache behavior
currently lack the vector client's required bounds and response metadata.

Use at most two simultaneous HTTP requests and a process-wide public-host gate with one start
every 500 ms, including metadata and retries. This is our conservative rate, not a claimed
publisher request-per-second limit. Honor `Retry-After` for 429/503, apply a shared host cooldown,
and otherwise use bounded exponential retry. Cancel superseded queued work; do not retry an
expired generation or exhaust a region's quota by looping on failures. Time out requests after
15 seconds. Reject redirects rather than following them to an unapproved host.

Send `User-Agent: VectorFS/0.2.0` using the built package version, a format Accept header, and
ordinary HTTP cache validators. Send no cookies, authorization, referrer, device/account ID,
recordings, aircraft state, exact aircraft coordinates or machine paths. Tile URLs necessarily
identify the requested simulated map region; the provider also sees the connection's source IP.
Once the region follows the aircraft (buildings-along-the-route.md), they follow the simulated
route, to about 2 km. That is still the simulated position, not the user's.
Do not describe public requests as anonymous. The
[published privacy policy](https://openfreemap.org/privacy/) also permits IP-bearing error/security
logs. A local-pack mode makes no network calls.

Important existing-library detail: in
[ureq 3.4.2's body reader](https://github.com/algesten/ureq/blob/3.4.2/src/body/mod.rs), the configured
body limit is inside the content decompressor. Apply that input limit **and** an outer bounded
read for expanded output; `read_to_vec` with only the input limit is insufficient for gzip.
Charge each attempt's verified wire Content-Length when HTTP framing guarantees it; otherwise
reserve/charge its full input ceiling. Include failed attempts, metadata and in-flight reservations
in the region ledger. Stop before exceeding either 3,000 tile keys or 50,000,000 charged bytes.
Conservative charging can end a chunked-response region early; it must not undercount it.

## Disk cache and source generations

Layout:

```
$VFS_CACHE/openfreemap/v1/<dataset-fingerprint>/14/<x>/<y>.vft
```

The fingerprint hashes the validated canonical metadata URL and resolved template, never an
unvalidated remote string used as a path. Each file is one bounded envelope containing schema
version, key, source/generation, body hash, receipt/validation time, ETag/Last-Modified, cache
policy and decoded PBF bytes. Validate envelope and hash on read; corrupt entries are misses,
not resident tiles. Return valid empty tiles distinctly from failures.

Default completed plus temporary cache budget: **200,000,000 bytes and 8,192 tile entries**, across
all generations. `VFS_VECTOR_CACHE_MB` overrides bytes in MiB, like the Terrarium cache setting. Explicit
configuration may lower these limits. Reserve space and evict
oldest-use eligible entries on the IO worker before a write, including an old file being replaced
and its temporary replacement in accounting. Use unique same-directory temporary names and atomic
replacement with a Windows-safe tested strategy. Startup removes only demonstrably abandoned
owned partials, never active writers; reject symlinks/path escapes. No directory walks or eviction
on the render/sim caller. Keep per-root shared accounting and serialize competing writers.

Respect `no-store` and validation requirements, persist bounded validators, and never treat a
network failure as fresh data. After restart or offline, a hash-validated cached generation may be
served as explicitly cached data, except entries requiring online validation. No hidden fallback to another provider. A separate read-only
region-pack interface can load manifest-listed XYZ PBF files with hashes and attribution from
local disk; it needs no SQLite/PMTiles dependency initially and never auto-downloads a planet.

The public download quota, disk occupancy and decoded RAM budget are separate counters. Cache
hits spend no request quota. Disk eviction never permits more network downloading in the same
bounded region. Consumer pinning cannot make a file immune to disk-budget enforcement.

## Fixture and acceptance plan

One public tile was fetched for design research, with the specified User-Agent and no parallel
requests. Claude approved vendoring it; it is now in `crates/vfs-world/tests/fixtures/vector`:

- URL: `https://tiles.openfreemap.org/planet/20261101_080013_pt/14/4960/6059.pbf`
- XYZ: 14/4960/6059, near KBOS; body size 41,611 bytes, uncompressed response.
- SHA-256: `bb1b81b2460c38672e9e8271c2fa5c3bac3bc533200b44501549a2674cf587fd`.
- Wire-field inspection: building 2 polygons, water 1 polygon, landuse 2 polygons; aeroway 117
  features comprising 21 points, 94 lines and 2 polygons. All these layers declare extent 4096,
  version 2. This is not yet a full geometry-validation result.
- Scratch manifest: `/Volumes/VectorFS/design-research/openfreemap/fixture-research.json`.

Implementation tests vendor the verified PBF with its source, access date, hash and
[OpenStreetMap/OpenMapTiles attribution](https://github.com/hyperknot/openfreemap#attribution).
Retain applicable data-license notices when distributing the fixture or region packs. Tests run
without live HTTP. Rendered scenery and captures must carry source attribution; a native renderer
will not add MapLibre's attribution automatically.

Test groups:

1. Real KBOS fixture: the four layer counts and geometry kinds, selected independently inspected
   attributes/vertices, finite heights and exact 64-bit IDs. Hash drift fails visibly.
2. Synthetic MVT cases: holes and multiple polygons, buffered negative coordinates, non-4096
   extents, each scalar Value variant, missing IDs, unknown fields/layers, empty tiles, and every
   structural/count/overflow failure above. Include resource-amplification and gzip expansion cases.
3. Injected transport and clock: exact headers, fixed host, rate/concurrency gates, same-key
   coalescing, changed-region results, Retry-After, failures, timeouts, generation rollover and
   download-ledger persistence. No wall-clock sleeps or internet in tests.
4. Temporary disk cache: atomic replacement and interrupted writes on macOS/Windows, checksums,
   validators/304, no-store, strict byte/count accounting including partials, concurrent writers,
   eviction/restart and symlink rejection. Verify local-pack mode invokes no transport.

Run the normal fmt/scan/Clippy/workspace checks when implementing. Before renderer integration,
measure real fixture decode time and peak memory; do not infer frame-time savings from isolated
parser timing. Water meshes, building extrusion, trees, roads, navigation and collision are later
work, not capabilities of this client.

Community cross-check: [Gavin Ding's city-streaming report](https://dev.to/gavinding/driving-a-real-shenzhen-in-the-browser-osm-data-tiles-and-stutter-fixes-2fh4)
kept courtyard holes and moved geometry work off the main thread; it supports retaining topology
and worker-owned preparation here. It is a different engine and supplies no VectorFS performance
guarantee. Community search also found offline-serving examples; service permissions and package
facts above rely on upstream sources, not those examples' licensing or performance claims.

## Implementation boundary

`VectorStream` owns one IO/decode worker, a result channel capped at eight (the worker loads on
while results wait there), and nonblocking `want`/`poll` operations. There is one active request per stream and at most two across public
streams. `VectorRegion::around` selects up to 81 z14 tiles, wrapping X and omitting polar Y rows.
The public configuration uses the existing `VFS_CACHE` directory supplied by its caller; local
packs use manifest-listed uncompressed PBFs and never construct a network client.

Every request reserves its full input ceiling in an append-only, synchronized journal before
transport. A successful framed response with Content-Length can settle to that verified wire
length; unknown framing, interrupted and failed transport retain the full charge. Torn journals
fail closed. Eviction and source rediscovery never delete these region journals. Rate-gate deferrals
spend no quota. HTTP/IO/service failures have at most four attempts, then per-frame demand cannot
requeue that key until an explicit region/source reset; the persistent allowance still applies.

Generation and latest TileJSON checks are shared across misses until their HTTP freshness
expires, capped at one hour and reset on explicit rediscovery. Split Cache-Control field lines
are combined before parsing. A rate-gate deferral resumes already completed metadata validation
for that request, including zero-age metadata, rather than creating a refetch loop. `SourceGenerationChanged` stops that key. `refresh_source` explicitly
accepts rediscovery, clears resident scenery and rejects old results through an epoch, without
resetting quota. Cached/previous-generation files remain hash-identified. This mitigates the
publisher's fallback behavior; a public URL alone still cannot guarantee immutable data between
metadata validation and a tile response. Use local packs for reproducibility.

Startup trims old owned tile files and removes only recognized abandoned partials under the same
cross-process root lock used by readers and writers. Budgets count old+temporary replacement
bytes. On Windows the destination must be removed before rename; the root lock isolates readers,
and interruption in that gap produces a cache miss. Append-only quota files have no replacement
gap. Disk limits cover file payload bytes, including ledgers/metadata/partials, not filesystem
allocation overhead. An 81-tile region of the KBOS fixture stays resident on disk and across reopen;
very large expanded tiles can still reach the explicit byte cap before the entry cap.

`decoded_bytes` counts owned capacities and strings. It excludes allocator overhead, temporary
wire decode allocations, queued results and consumer-pinned old Arcs; it is not a process-RSS cap.
No mesh generation, GPU upload, physics publication or automatic app network access is included.

## Measured CPU evidence (M4, 3 November 2026 local time)

The initial `9c270af` final `cargo xtask verify` passed: 160 tests across 28 executables plus doc tests, including
28 offline vector tests. The frozen physics fixtures and tolerances were unchanged. The disk
regression keeps 81 copies of the representative KBOS tile across a reopen, under 4,000,000 bytes.
This is a synthetic whole-region cache test, not a download of 81 distinct public tiles.

For the verified debug test executable (workspace opt-level 1), a single observed KBOS decode
was 234.792 microseconds, retaining 67,805 accounted bytes with the seven-byte test generation
label. Source-fingerprint labels add their own string storage. This is a CPU parser observation,
not a renderer frame-time or Windows performance claim.

Separate `/usr/bin/time -l` test processes measured maximum resident set sizes of 3.000 MiB
for the scalar/empty baseline, 4.875 MiB for 65,536 opaque empty features and then 65,536 empty
Values (131,090-byte inputs), and 3.438 MiB for KBOS. These are whole test-process RSS readings,
including harness/input storage; their differences are not exact allocator peaks. They exercise
empty-message amplification and do not establish a universal worst-case process-memory bound.
Consumer-pinned tiles, queued results, the cache body and temporary wire decode coexist with
resident payload. Windows-specific cache replacement still needs native Windows CI execution.

## Review follow-up

Metadata validation now shares HTTP freshness across misses, capped at one hour and reset by
rediscovery. The zero-age case resumes a validation through a rate-gate deferral for at most
15 seconds, cancels that continuation when demand changes, and clears it after a tile attempt.
Tests cover ten distinct misses with exactly one generation request, expiry, rediscovery,
zero-age progress, and both orders of split Cache-Control field lines.

UNKNOWN geometry, zero-area rings and layer geometry mismatches skip only the feature and
increment `VectorTile.dropped_features`; valid neighbours and original feature ordinals remain.
Structural errors, missing required fields, bad tag indexes, overflow and resource limits still
fail the tile. Dropped known geometries do not refund their consumed coordinate budget.

A manual measurement of the actual Rust cache inventory on the external drive, with 8,192
freshly created 32-byte entry files, took 17.169, 13.329, 12.906, 13.143 and 12.770 ms. Metadata
was warm; this does not measure cold or spinning-disk latency. No index change was made at
these timings (the review's suggested threshold was about 50 ms). Reproduce with
`cargo test -p vfs-world --lib vector::cache::tests::measure_full_cache_inventory_walk -- --ignored --exact --nocapture`
after sourcing the lane environment; the benchmark is excluded from ordinary verification.

The review follow-up passes `cargo xtask verify` on M4: 171 tests across 28 executables plus
doc tests, including all 35 vector tests. The one manual inventory benchmark is ignored by
ordinary verification and passed separately. No frozen physics fixtures or tolerances changed.
