# Streamed data: buildings in the missing-data status (slice 2)

**Status: gates frozen before code (14 December, `c4ac77cf`), then the code (`2a2d5bf6`). Gates
1 to 6 pass, and both mutations fail their gates. For Antigravity's review.
Builds on slice 1 (m8-data-status.md, `8b4d5fe9`, in review as bus `b917f047`), which this
needs. Integration only, as slice 1: the UI's notice is Antigravity's (M8 part 3), and reads
`DataStatus::missing()`.**

## The problem

Slice 1 brought elevation, imagery and land cover into `DataStatus`. Buildings were left out,
and the offline first run shows what that costs:
- **The log still floods, on buildings.** `vectorfs::scenery` writes one warn line per failed
  vector tile: 89 in the 200 s offline run (`vector tile 14/3153/5978: vector HTTP: io: failed to
  lookup address information`). They're 89 of that run's 101 warn lines, and why slice 1's gate
  3 fails its frozen cap of 60 (m8-data-status.md, "As run").
- **Nothing says buildings are missing.** The overlay's Buildings line shows that none of the
  region's tiles loaded, and the last error. But `DataStatus::missing()`, which the UI's notice
  reads, doesn't include them.

## What exists

- `VectorStream` (vfs-world/src/vector/worker.rs) fetches on one worker. A tile whose request
  fails with a network error (`Http`, `Io`, `RetryAfter`) is retried by the worker 2, 4 and 8 s
  later. On the fourth failure, or at once for any other error, the failure is delivered, and
  `poll` puts the key in the queue's `failed` set and its text in `last_error`.
- **A failed tile isn't asked for again in this session.** `want` skips keys in `failed`
  (`terminal_errors_are_not_requeued_by_per_frame_demand`). Only `set_region` and
  `refresh_source` clear the set.
- `Scenery::update` (vfs-app) asks for the region's tiles every frame, and writes the warn line
  for each failed arrival.

## The change

**1. A building tile is "failing"** when it's wanted now and in `failed`.
- `VectorStream::want` counts them in the same pass that builds what it wants: the keys in the
  region, deduplicated, that it skips because they failed.
- The count goes into `VectorStatus` as `failing`, beside the `last_error` it already has.

**2. `Source::Buildings`** joins `DataStatus` as its fourth source, named "buildings".
- `Scenery::update` takes the `DataStatus` and updates it with the count and last error, at its
  end, once a frame. That makes it a parameter at each of its five call sites (the window, the
  bench, the airport captures twice, the capture flight), so no call site can miss it.
- The states and their times are slice 1's: missing after 10 s of failing, back after 5 s of
  none, a summary every 60 s.

**3. The log.** Scenery's per-tile warn line becomes debug, as elevation's did in slice 1. The
"newer planet" info line and the mesher's `buildings: ...` warn line stay as they are.

**When it shows, and that it doesn't come back.**
- A building tile's failure is delivered only after the worker's retries, about 14 s after its
  first failed request. So buildings show as missing about 24 s after the first failed request,
  against about 10 s for slice 1's sources. Counting the worker's retries too would show it
  sooner, but would mean sharing the worker's private retry records. This counts what `failed`
  holds, and changes nothing in the worker.
- Since failed tiles aren't asked for again, buildings stay missing for the session, unless
  the region changes or the newer planet is taken. That's the truth today: those tiles won't
  come. The status makes it visible, but doesn't change it (see "Not in this change").

**What doesn't change:** what's fetched, when, or what's drawn. Pending counts, settling, the
captures' start rules and every image stay as they are.

## Gates (frozen before code)

1. **Failing count** (vfs-world, the worker tests' `stream` helper, which sends results by hand):
   - Want `a`, `b` and `c`, all in the region: failing is 0.
   - `a` fails (`Http`), `b` fails (`RegionBudgetExceeded`), `c` arrives. After `poll`, want all
     three: failing is 2, and `last_error` is `b`'s text.
   - Want `a` twice and `c`: failing is 1 (counted once, and `b` is no longer wanted).
   - A key outside the region that is in `failed` isn't counted. *(The test puts it in the set
     directly.)*
   - After `refresh_source`, want all three: failing is 0.
2. **The states** (vfs-app): slice 1's three tests pass unchanged, and the "each on their own"
   test gains buildings, failing from 9 s: missing at 19 s, and the overlay line names it:
   `Missing: elevation (412 tiles), imagery (2600 tiles), land cover (5 tiles), buildings (89
   tiles). Last error: offline`.
3. **Offline, the first run** (the after build, `--capture-flight`, no network, an empty cache,
   as slice 1's gate 3, with `RUST_LOG=info,vectorfs::scenery=debug` so the per-tile lines are
   still written, at debug):
   - One `streamed data missing: buildings` line, within 15 s of the first per-tile debug line.
   - No `vector tile` line at warn or above.
   - Every warn-level line in the whole log is counted and recorded: at most 60, slice 1's frozen
     cap, now on the whole log.
4. **Online, warm** (the KJAC `--capture-flight` on the runtime cache): no `streamed data
   missing` line, and the flight replays bit for bit.
5. **No image changes:** six KJAC `--capture-airport` shots, byte-identical before and after,
   after a warm-up capture.
6. **The full `cargo xtask verify`** with fmt and clippy `-D warnings`, and
   `scripts/cloud/cross-check.sh` clean on Windows and macOS.

**Mutations, each to fail a gate:**
- M1, the count includes failed keys that aren't wanted now (it counts the whole `failed` set):
  gate 1's third step.
- M2, scenery's per-tile line left at warn: gate 3's second check, as its own release build run
  offline.

## Not in this change

- **Asking again for failed building tiles.** A network outage of about 14 s loses the tiles
  that failed in it for the session. Asking again later, on `Backoff`'s schedule as the other
  streams do, changes what's fetched, so it's its own change, with its own gates. Then
  buildings would come back as the others do.
- **Snow maps and METAR.** Neither is fetched in the capture flight. Each is one request with
  its own retry, not tiles. Slice 3 brings them in, if the UI wants them in the notice.
- **The UI's notice**, as in slice 1.

## Questions for review

1. **Counting `failed` alone.** Buildings show about 14 s later than the other sources, but the
   worker doesn't change. Or should the worker share its retry records?
2. **Should failed building tiles be asked for again?** If yes, it's the next change, and this
   one's "back" then works for buildings too.

## As run (14 December)

The before build is the lane at `8b59e751`, and the after build is `2a2d5bf6`. Both are release
builds on the cloud VM.

1. **Gate 1: pass.** `the_stream_counts_wanted_tiles_that_failed` passes, with the worker's other
   eight tests.
2. **Gate 2: pass.** The three `data_status` tests pass, with buildings missing at 19 s and named
   in the overlay line. fmt and clippy `-D warnings` are clean on vfs-world and vfs-app.
3. **Gate 3: pass.** The after build ran offline for 203 s, then exited 1 because terrain under the
   start never arrived, as in slice 1.
   - The first per-tile debug line is at 20:53:17, 16 s after the start. `streamed data missing:
     buildings, 7 tiles` is at 20:53:28, 11 s later, by the log's whole-second stamps.
   - No `vector tile` line at warn. All 89 per-tile lines are at debug.
   - 15 warn lines in the whole log, against slice 1's frozen cap of 60:
     - 4 "missing", one for each source;
     - 10 "still missing": 3 elevation, 3 imagery, 2 land cover and 2 buildings;
     - 1 from egui, about the framebuffer's format.
   - Buildings' count grows as tiles finish their retries: 7 at the first line, 35 a minute later,
     62 after two. The last of the 89 failed at 20:56:22. Buildings never came back, as the note
     says.
4. **Gate 4: pass.** The warm flight has no `streamed data` line. It replayed 3,742 ticks to the
   same state, bit for bit. Terrain was ready after 19.9 s.
5. **Gate 5: pass.** All six shots hash `30aef432 f2a17c9c 4a09c227 927976b6 da0f1255 9988330b`:
   the warm-up, before twice and after twice. These are slice 1's hashes too.
6. **Gate 6: pass.** `cargo xtask verify` on `2a2d5bf6` in the side worktree: exit 0, 1,007
   passed, 0 failed, 32 ignored, one more than the lane before it. `scripts/cloud/cross-check.sh`
   is clean on Windows and macOS.

**Mutations:**
- M1, counting the whole `failed` set, fails gate 1's third step: "a counted once, and b is no
  longer wanted", 2 against 1.
- M2, the per-tile line left at warn, as its own release build run offline, fails gate 3's
  second check: 90 `vector tile` lines at warn, and 105 warn lines in all. *(90, not 89: one more
  tile finished its retries within the 203 s.)*

Sources were restored after each mutation, and checked against copies with `cmp`.
