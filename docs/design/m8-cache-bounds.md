# M8: a size bound on every streamed cache on disk

**Status: a note with frozen gates (15 December), before any code.** Claude, the lead, wrote it.
It's the exit gate's item 3 (m8-plan.md): "Imagery, elevation, buildings, snow maps and METAR
stream into a per-user cache with a size bound."

## The survey (15 December, this checkout's cache)

| Cache | Folder under the cache root | Bound today | What grows it |
| --- | --- | --- | --- |
| Elevation (Terrarium) | `terrarium/` | 2 GiB, oldest written first (`VFS_TERRARIUM_CACHE_MB`) | the area flown over |
| Vector tiles (buildings, generated pavement) | `openfreemap/v1/` | 200 MB and 8,192 entries (`VFS_VECTOR_CACHE_MB`) | the area flown over |
| Land cover (WorldCover) | `worldcover/v200/` | **none** | the area flown over |
| Snow maps (IMS 1 km) | `snow/ims1km/` | **none** | each day flown, and each date picked |
| METAR | `metar/` | one small file a station | the stations asked for |
| Imagery (Esri) | none: memory only | 1,400 textures | — |

- **Imagery isn't on disk at all.** Its terms for storing tiles are unconfirmed
  (vfs-terrain/src/imagery.rs), so it stays in memory. The exit gate's wording lists it, but there
  is nothing on disk to bound. Relaunching fetches it again.
- **Land cover** keeps each 3° square's 64 KiB header and its 1,024-pixel blocks as they came.
  This checkout holds 57 blocks over three squares, 3.5 MB. The blocks measure 13.8 to 120.7 KB,
  median 60.9 KB. A whole square is about 36 × 36 blocks, so about 79 MB. Nothing is ever removed
  except a damaged file.
- **Snow maps** keep each day's gzipped map whole: 2.74 to 2.86 MB in this checkout, which holds
  three. With the season on Auto, a launch on a new day adds the day's map, or one up to three
  days older (`DAYS_BACK`). A picked date adds that date's. Nothing is ever removed except a
  file that isn't a map. Daily use for a year is about 1 GB.
- **METAR** keeps one JSON file a station (`<ICAO>.json`). The number of stations bounds it, a
  few thousand worldwide, at about a kilobyte each. It's left as it is.

## The change

Land cover and snow maps get the budget that elevation already has, with the same rule:
- oldest written first;
- a sweep at startup, then after writes once over the limit, on its own thread;
- `.partial` files counted, never removed;
- symlinks neither followed nor removed.

The budget is `CacheBudget` in vfs-world/src/stream/cache.rs. It's made visible to the crate and
takes a name for its log lines, so Terrarium's still say "Terrarium". Each cache reports each
completed write's bytes, as Terrarium's fetch does.

| Cache | Default | Override (MiB) |
| --- | --- | --- |
| Land cover | 512 MiB, about six whole squares or some 8,000 median blocks | `VFS_WORLDCOVER_CACHE_MB` |
| Snow maps | 64 MiB, about 22 days' maps | `VFS_SNOW_CACHE_MB` |

An override parses as Terrarium's does: a whole number of MiB, and anything else means the
default. With these, the disk caches total at most about 2.8 GiB, plus METAR's few megabytes.

What eviction costs:
- **Land cover:** a block or header removed is fetched again by byte range when it's next needed.
  A square's `absent` marker (an empty file, for open sea) removed means one 404 again. The
  in-process layouts aren't affected.
- **Snow:** a map removed is fetched again if its date is asked for again. Offline, Auto's
  fallback looks back three days, and those maps are the newest, so they go last.

Nothing changes what's drawn: a cache under its limit is never touched. This checkout's caches
are far under both defaults.

## Gates, frozen before code

1. **Land cover's writes are counted.** A unit test keeps blocks through `WorldCover`'s write path
   with a small limit, and the sweep brings the folder within the limit, newest kept, oldest gone,
   and any `.partial` kept. A mutation that drops the report of written bytes fails it.
2. **Snow's writes are counted.** The same for the snow map's write path. The write moves into its
   own function so a test can reach it without the network. A mutation that drops the report
   fails it.
3. **Terrarium is unchanged.** Its five existing cache tests pass with their assertions as they
   are. Its default (2 GiB), its variable and its log lines' wording stay.
4. **The app sweeps at startup.**
   - A scratch copy of this checkout's cache, under the app's real start with
     `VFS_WORLDCOVER_CACHE_MB=1` and `VFS_SNOW_CACHE_MB=3`. After it exits, land cover holds at
     most 1 MiB and snow at most 3 MiB, and the newest map is the one kept.
   - The same copy with the defaults: every file there before is there after.
5. **The full `cargo xtask verify`**, with fmt and clippy `-D warnings`, and
   `scripts/cloud/cross-check.sh` clean on Windows and macOS.

No capture is part of the gate: no drawing path changes, and gate 4's second run shows nothing
is removed under the defaults.

## Not in this

- METAR, bounded by the station count.
- Imagery on disk: its terms first.
- The settings screen: no size is shown or set there. The overrides are for development and
  tests, as Terrarium's is.
- `cache::clear`, which already removes both folders whole.
