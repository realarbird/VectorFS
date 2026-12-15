# Streamed data: saying what's missing

**Status: gates frozen (14 December, `a4dfd863`), then the code (`8b4d5fe9`). Gates 1, 2, 4,
5 and 6 pass. Gate 3's first two checks pass, but its third fails as frozen, on buildings' lines;
see "As run", which proposes a ruling. For Antigravity's review. Integration only: the notice's look and words in the UI are Antigravity's (M8 part 3).
This gives the UI and the log what to say, and puts a plain line in the developer overlay until
the UI shows it. Built on the lane after the fetcher fix (`94ed2480`, in review as bus
`70f3bc37`), which this needs: without it, every failure is counted twice.**

## The problem

The exit gate's item 2 (m8-plan.md) says: "Where streamed data is missing (imagery, elevation
beyond the bundle, buildings, METAR), the app says so in a notice. It doesn't fail." Today
nothing says so. The offline first run (m8-package.md, "The offline first run, measured") showed
three things:
- **Nothing on screen.** Offline, the flight just waits. The flight's own notice only says
  "terrain under the start never arrived" when it gives up.
- **The log floods.** Elevation logs every failed tile: about 7,800 lines in the first minute,
  1.8 MB in 203 s. After the fetcher fix it's still one line per failed tile per round, about
  7,600 lines in 200 s.
- **Imagery and land cover say nothing.** Their failures are logged at debug level, so the log
  doesn't show that every imagery download failed.

## What exists

- `Backoff` (`vfs-world/src/stream.rs`) keeps a failure count for each failed key until it
  succeeds. Elevation (`ElevationStream`), imagery (`Imagery`) and land cover (`LandCover`,
  both in vfs-terrain) each own one.
- Each stream's `want` already skips keys waiting for a retry. So "pending" counts don't include
  them, and a view settles while tiles are still failing (m8-pavement.md).
- Buildings (`VectorStream`) keep their own `failed` set and a `last_error` in `VectorStatus`.
- The developer overlay (`dev.rs`, the Flight section) shows one notice line, the flight's or
  the pavement's.

## The change

**1. A tile is "failing"** when it's wanted now, isn't resident, and has failed since it last
succeeded: `Backoff` has a record of it, whether or not its retry is due. A failing tile stops
failing when it succeeds, or when it's no longer wanted.
- `Backoff::failing(key)`: whether there's a record.
- Each of the three streams counts its failing tiles in the same pass that builds what it wants:
  - elevation in `ElevationStream::want`, over the deduplicated contact-zoom keys;
  - imagery and land cover in the terrain's frame, over the nodes it draws or builds, next to
    `missing`.
- Each keeps the last error's text.
- The counts and errors are read through `ElevationStream::failing()` and
  `TerrainLink::failing()`, as `pending` and `pending_parts` are.

**2. `DataStatus` (vfs-app, a new `data_status.rs`)** turns the counts into states, one per
source (elevation, imagery, land cover).
- **Missing:** the source has had failing tiles continuously for `SHOW_AFTER` (10 s). A
  transient failure retries after 4 s and normally succeeds before then, so it never shows.
- **Back:** a missing source has had none failing continuously for `CLEAR_AFTER` (5 s).
- It's updated at the end of `World::update`, which every flight, capture and the bench call
  once a frame. The time is passed in, so tests drive it with made-up times. *(As built: the
  frozen text said "in `World::update`'s caller". Inside it, no call site can miss it.)*
- It reads `missing()`: each missing source, its failing count and its last error. That's what
  the UI's notice will read. Nothing in vfs-ui changes here.

**3. The log.**
- **Elevation's per-tile `warn!` becomes `debug!`,** as imagery's and land cover's already are.
- `DataStatus` writes one `warn!` when a source becomes missing:
  `streamed data missing: elevation, 412 tiles (last error: ...)`.
- While it stays missing, one `warn!` every `SUMMARY_EVERY` (60 s) with the count.
- One `info!` when it's back: `streamed data back: elevation`.

**4. The overlay.** The Flight section gets a second line under the notice:
`Missing: elevation (412 tiles), imagery (2,600 tiles). Last error: ...`. It's the developer
overlay only. *(As built: the capture flight's paused overlay shot draws it too, but only while
something is missing, which a warm capture flight never has; see gate 4.)*

**What doesn't change:** what's fetched, when, or what's drawn. Pending counts, settling, the
capture flights' start rules, and every image stay as they are.

## Gates (frozen before code)

1. **Failing counts** (vfs-world tests):
   - `Backoff::failing` is false before any failure, true after one, still true while its retry
     is due, and false after a success.
   - Elevation, through a test-only `ElevationStream::with_loader`. The loader fails `a` and `b`
     and succeeds on `c`. Want all three, then pump until the results arrive, then want them
     again: failing is 2. Then the loader succeeds for `a`. Once `a`'s retry is due, want, pump
     until it arrives, and want: failing is 1. Then want only `c`: failing is 0.
   - Imagery and land cover, beside their existing tests (which use the test GPU): a key whose
     result failed is failing; once a copy is resident, it isn't; and a key that never failed
     isn't, while it's queued or in flight.
2. **The states** (vfs-app tests, made-up times, one source):
   - Failing for 9.9 s: not missing, nothing logged.
   - Failing from 0 to 10 s: missing at 10 s, one "missing" line.
   - Still failing at 69.9 s: no new line. At 70 s: one summary line.
   - None failing from 80 s: still missing at 84.9 s, back at 85 s with one "back" line.
   - A transient: failing from 0 to 4 s, then none. Never missing, and nothing logged.
   - Three sources at once each get their own state and lines.
3. **Offline, the first run** (the after build, `--capture-flight`, no network, an empty cache, as
   m8-package.md's row 1):
   - Within 15 s of a source's first failure, the log has one "streamed data missing" line for
     elevation and one for imagery. Land cover gets one too if any land-cover tile was wanted;
     the as-run records whether.
   - In the 200 s run, `vfs_world::stream` logs no line at warn or above (about 7,600 after the
     fetcher fix).
   - Every warn-level line in the whole log is counted and recorded. At most 60, against about
     7,700 today.
4. **Online, warm** (the KJAC `--capture-flight` on the runtime cache):
   - No "streamed data missing" line.
   - The flight replays bit for bit.
5. **No image changes:** six KJAC `--capture-airport` shots, byte-identical before and after,
   after a warm-up capture (the runbook's rule).
6. **The full `cargo xtask verify`** with fmt and clippy `-D warnings`, and
   `scripts/cloud/cross-check.sh` clean on Windows and macOS.

**Mutations, each to fail a gate:**
- M1, `failing` doesn't check resident (it counts `Backoff`'s records alone): gate 1's last
  step.
- M2, no `SHOW_AFTER` (missing at the first failing tile): gate 2's transient case.
- M3, elevation's per-tile line left at warn: gate 3's second check.

## Not in this change

- **Buildings, snow maps and METAR.** They have their own fetch loops: `VectorStream`'s `failed`
  set, the snow map's 15-minute retry, and the developer panel's METAR request. Slice 2 brings
  each into `DataStatus` as a source, once slice 1's states are agreed.
- **The UI's notice:** its words, where it sits, and whether it shows before a flight. That's
  Antigravity's (part 3). `DataStatus::missing()` is what it reads.
- **The credits name imagery when none drew.** They should credit what's on screen. It's a
  separate fix, and with the UI.
- **Settling around failing tiles.** A view can go quiet while a tile waits for its retry
  (m8-pavement.md). This change makes that visible, but doesn't change it.
- **Offline elevation.** The exit gate's offline item still needs bundled elevation, or another
  of m8-package.md's options. That's the user's choice. This change only says what's missing.

## Questions for review

1. **The times:** 10 s to show, 5 s to clear, a summary every 60 s. The first is the important
   one: long enough that a retry 4 s after a failure clears it.
2. **Counting per tile, not per request.** A drawn node's imagery tile counts once however many
   nodes want it. Elevation counts at contact zoom, where its keys are fetched.
3. **The log's words.** "streamed data missing: elevation, 412 tiles (last error: ...)".

## As run (14 December)

The code is `8b4d5fe9`. Gates 3 to 5 used a release build of it, the "after" build. The
"before" build is the fetcher fix's scratch build (`94ed2480`, plus two `eprintln!` lines that
print and change nothing else).

1. **Gate 1 passes.** `backoff_failing_lasts_from_a_failure_to_a_success`,
   `the_elevation_stream_counts_wanted_tiles_that_are_failing` (about 4 s, for a's real retry),
   and imagery's and land cover's `..._is_failing_from_a_failure_until_a_copy_is_resident`.
2. **Gate 2 passes.** `a_source_is_missing_after_ten_seconds_and_back_after_five_clear`,
   `a_transient_failure_is_never_missing` and `sources_are_missing_each_on_their_own`.
3. **Gate 3: the first two checks pass, the third fails as frozen.** The after build ran
   offline with an empty cache: exit 1 after 202 s, "terrain under the start never arrived".
   - **One line per source.** A second run, identical but with debug logging for the three
     sources, timed each source's first failure:

     | Source | First failure | "Missing" line | Gap | Failing tiles |
     | --- | --- | --- | --- | --- |
     | Elevation | 19:35:25 | 19:35:36 | 11 s | 1,191 |
     | Imagery | 19:35:25 | 19:35:36 | 11 s | 932 |
     | Land cover | 19:35:30 | 19:35:41 | 11 s | 3 |

     Land cover was wanted, so it got its line too. Each source then got a summary line every
     60 s.
   - **`vfs_world::stream` logs nothing at warn,** against 7,577 lines from the fetcher fix's
     build in the same run.
   - **Fails as frozen: 101 warn-level lines, over the cap of 60.** The whole log is 111 lines,
     against 21,453 for the before build, which includes its scratch lines. The 101 are:
     - 89 from `vectorfs::scenery`: buildings' per-tile line, "vector tile z/x/y: ...";
     - 11 from `data_status`: 3 "missing" lines and 8 summaries;
     - 1 from egui.

     The cap was set from the elevation lines alone. The lead missed buildings' 89, which are
     in the fetcher fix's offline runs too, before and after it. Buildings are slice 2. The gate isn't
     adjusted. **Proposed for Antigravity's ruling:** count buildings' lines apart until slice
     2 brings buildings into `DataStatus`. Without them, the log has 12 warn lines.
     *(Since: slice 2, m8-data-status-2.md, brings buildings in. Its offline run has 15 warn
     lines in the whole log, under this cap as frozen.)*
4. **Gate 4 passes.** The KJAC `--capture-flight` on the runtime cache: no "streamed data" line,
   and the flight replays bit for bit.
   - Terrain was ready at 33.6 s on the first run, against 17.8 s for the fetcher fix's build
     earlier in the day. A rerun of each straight after gave 19.2 s before and 20.0 s after, so
     the first was the machine, not the change. It's the same first-run slowness as
     m8-pavement.md's.
5. **Gate 5 passes.** After a warm-up capture, before twice and after twice: all six shots hash
   `30aef432 f2a17c9c 4a09c227 927976b6 da0f1255 9988330b`, the fetcher fix's set.
6. **Gate 6 passes.** The full `cargo xtask verify` of `8b4d5fe9`: exit 0, 1,000 passed, 0
   failed, 32 ignored (the fetcher fix's 993 plus these 7). `scripts/cloud/cross-check.sh` is
   clean on Windows and macOS, rechecking the three changed crates.

**Mutations,** with the sources restored and checked by `cmp`:
- **M1** (`failing` counts `Backoff`'s records alone) fails gate 1's last step: "b is no longer
  wanted".
- **M2** (`SHOW_AFTER` of 0) fails gate 2's transient case: missing at 0 s.
- **M3** (elevation's per-tile line at warn) fails gate 3's second check. Its own release build,
  run offline, logged 7,577 lines from `vfs_world::stream`.
