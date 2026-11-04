# Native world inputs

`SurfaceSnapshot` is the immutable, pure surface shared by terrain geometry and physics. Tile IO and
METAR IO belong on workers; the simulation thread only receives completed snapshots and `Weather`.

## Airport switching

`ElevationStream::set_airport(&airport)` replaces the active runway patches on the existing stream
and publishes the new surface immediately. It retains the same `WorldTerrain` handle, resident DEM
raster `Arc`s, fetch queue and retry state. Readers holding a snapshot keep the old airport until
they pin another publication. The application should change its selected-airport metadata only
after this call succeeds.

`SurfaceSnapshot::set_runways(&airport.runways)` provides the same replacement for standalone
snapshots. It validates every runway before changing the patch set, updates `patch_hash`, and
advances `revision` once per successful call. An empty slice clears runway patches; invalid input
leaves the entire surface unchanged. Geoid and explicit held display data are retained.
`patch_runway` still appends a single patch and deduplicates reciprocal runway ends.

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
`tools/native-ts/metar.ts` generates only that METAR fixture and records source SHA256 provenance;
existing frozen physics/terrain corpora and tolerances are untouched. Rust fixtures compare every
numeric parser field by IEEE-754 bits. Parser, upstream payload, cache, persistence, staleness and
backoff tests use fixture transports and never access the network.

AWC endpoint and request guidance: <https://aviationweather.gov/data/api/>.

## Terrarium disk budget

`stream::terrarium` keeps completed elevation tiles under `$VFS_CACHE/terrarium`. The default budget
is 2 GiB; `VFS_TERRARIUM_CACHE_MB` overrides it in MiB (`0` evicts completed cache files). Missing,
invalid or overflowing overrides use the default. Startup and over-budget completed writes trigger
background maintenance, coalesced across fetchers using the same directory. Eviction uses oldest
modification time, never changes a resident in-memory surface, and never runs directory walks on
render/sim/fetch callers. `*.partial` bytes count toward usage but the eviction pass never removes
those files; active writes can temporarily keep usage above the cap. Symlinks are not traversed or
removed. Unit tests use temporary directories, explicit mtimes and no network.
