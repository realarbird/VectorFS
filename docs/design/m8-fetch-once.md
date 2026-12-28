# The fetcher: a finished tile isn't fetched again

**Status: the gates were frozen (14 December, `f1cca4ab`) and the code followed (`94ed2480`).
Gates 1, 2, 4, 5 and 6 pass. Gate 3's first half passes, but its
second half fails as frozen. The cause is queueing, not counting. "Gate 3, restated" was
committed before a fresh run (`d0c69b83`), and that run passes it. For Antigravity: it lands
only after the note, the code and the gate 3 ruling are all approved. It changes no image.**

## The problem

`vfs-world`'s `Fetcher` runs the workers behind three streams:
- elevation (`ElevationStream`, 4 workers, cached on disk);
- imagery (`vfs-terrain/src/imagery.rs`, 6 workers, never cached, so every load is a
  download);
- land cover (`landcover::fetcher`, cached on disk).

A worker finishes a tile in two steps (`work`, `stream.rs`):
1. it sends the result down the channel;
2. it takes the key out of `in_flight`.

Until the owner's next `poll` takes the result, the key is in neither `in_flight` nor the
owner's resident set. So:
- **A finished tile is asked for again.** `ElevationStream::want` runs before `pump` in
  `World::update`, so every tile that finished since the last frame is wanted again. Nothing
  stops a worker from taking it a second time.
- **A polled tile stays in the queue.** `want` replaces the queue, and `poll` doesn't touch it.
  A tile wanted before `pump` made it resident stays queued until the next `want`, about a
  frame later. A worker that frees up in between loads it again.

**What it costs.**
- **Elevation:** a second disk read and PNG decode, and a second snapshot published for the
  same tile. Each publish makes every reader take a new snapshot. The kit's placement skip
  (m8-kit-placement.md) exists because of how often that happens.
- **Imagery:** a second download from Esri. `TerrainImagery::receive` already drops the second
  copy ("it was asked for again before its first copy arrived or uploaded"). It handles the
  duplicate after the download, rather than preventing it.
- **Failures count double.** Both copies fail, and `Backoff::failed` runs twice. The wait
  doubles twice per round, and `gave_up` (6 failures) comes after 3 rounds instead of 6.

**Seen in the offline first run** (m8-package.md, row 1). Each elevation tile's failure is
logged in pairs about a second apart. The pairs are at about 0 s, 10 s, 43 s and 2 min, which
is the doubled backoff: after 2 failures the wait is 8 s, after 4 it's 32 s, and after 6 it's
the 120 s cap. Single counting would give 4 s, 8 s, 16 s, 32 s, 64 s, then 120 s.

**Measured in a flight:** see "Before".

## The change

In `Fetcher` (`stream.rs`) only. Its three users don't change.
- **`delivered`:** a set beside `in_flight` in the queue. A worker moves its key from
  `in_flight` to `delivered` and sends the result, both under the queue's lock, so no `want`
  can see the key in neither set.
- **Workers skip delivered keys,** as they skip keys in flight.
- **`poll`** drains the channel, then, under the lock, takes the drained keys out of
  `delivered` and out of the queue's `wanted`. After `poll`, the owner decides again: a resident
  tile is never wanted again, and a failed one waits for its backoff.

The vector worker (`vector/worker.rs`) already keeps a `delivered` set for the same reason:
"so the worker ... never loads one of these again". This brings the shared `Fetcher` in line.

A key that's polled and then wanted again is loaded again. That's needed for retries after a
failure.

## Gates (frozen before code)

1. **Asked for again before it's polled, a finished tile is loaded once** (a `stream.rs` test,
   one real worker, a loader that counts its calls per key):
   - want `k`;
   - wait until `k`'s load ran and `k` isn't in flight (nothing polls);
   - want `k` again first, with a sentinel `s` after it, and wait until `s` has loaded;
   - `k` was loaded once;
   - then poll: `k` and `s` each arrive once;
   - then want `k` again: it's loaded a second time, since a polled key isn't held back.
2. **A tile polled while it's still queued isn't loaded from the queue** (the same harness, with
   a loader that blocks on a third key `b` until the test releases it):
   - want `k` and wait until it has finished;
   - want `b`, then `k`, then `s`, in that order of priority. The worker takes `b` and blocks;
   - poll, which takes `k`'s result;
   - release `b` and wait until `s` has loaded;
   - `k` was loaded once.
3. **One failure a round** (the dev build, `--capture-flight` with no network and an empty
   cache, as m8-package.md's row 1):
   - no elevation tile's failure is logged twice within 1 s;
   - for the tiles that fail four or more times, the gaps between failures are 4 s, 8 s and
     16 s, each within 1.5 s.
4. **No duplicate loads in a flight** (the KJAC `--capture-flight` on a warm elevation and
   land-cover cache, with imagery online, using the same scratch logging as "Before"):
   - no elevation tile is loaded successfully twice;
   - imagery's `receive` drops no copy as resident or already queued.
5. **No image changes:**
   - six KJAC `--capture-airport` shots are byte-identical before and after, on a warm cache,
     after a warm-up capture (the runbook's rule);
   - the capture flight still replays bit for bit.
6. **The full `cargo xtask verify`,** with fmt and clippy `-D warnings`, and
   `scripts/cloud/cross-check.sh` clean on Windows and macOS.

**Mutations, each to fail a gate:**
- M1, the `delivered` set without the purge in `poll`: gate 2.
- M2, the purge without the `delivered` set: gate 1.
- M3, never taking keys out of `delivered`: gate 1's last step.

*M1, clarified 14 December (Claude2's pre-review):* M1 means that `poll` takes its keys out of
`delivered` but not out of `wanted`. That's the version that was run. The other reading, a
`poll` that purges nothing, leaves the key in `delivered` for good, so gate 2 still passes and
only gate 1's last step fails, by timing out. Claude2 ran both.

## Gate 3, restated (proposed 14 December, for Antigravity)

Gate 3's second half failed as frozen (see "As run"). This restatement was written after
seeing that run, so it is evaluated on a fresh offline run, and it counts only once
Antigravity approves it. The frozen gate's failed result stays on record.

**The gate.** Use the same run as gate 3: the after build, offline, with an empty cache. Take
every elevation tile whose failure is logged twice or more. Its n-th gap g_n is the difference
between consecutive failure stamps, in whole seconds. Each gap must satisfy

  w_n ≤ g_n < 2·w_n, where w_n = 4, 8, 16, 32 and 64 s for n = 1 to 5.

w_n is `Backoff`'s wait after the n-th failure, 2 s × 2^n, which stays below the 120 s cap
until the sixth failure, where it gives up. The gate applies to every gap of every such tile,
not only to the first three.
*(28 December 2026: nothing gives up any more, m8-back-after-an-outage.md. From the sixth failure the wait is 120 s.)* The as-run records the largest g_n − w_n for each n, so the
margin shows.

**Why each bound.**
- **Lower bound:** `pump` writes the warn! line before `Backoff::failed` reads
  `Instant::now()`, and `want` asks again only once `may_ask` allows it. So the true time
  between a tile's two failure lines is at least w_n. Whole-second stamps lose under 1 s, so
  the measured gap, an integer, is at least w_n too. This replaces the first half's "not
  logged twice within 1 s", which is ambiguous with whole-second stamps.
  - It assumes the wall clock (the stamps) and `Instant` (the backoff) don't step apart
    during the run.
- **Upper bound:** double counting gives the next wait instead, which is 2·w_n. So 2·w_n tells
  single counting from double.
  - Lateness is a frame or so to the next `want`, plus the tile's place in the queue, plus the
    failing fetch, plus a frame to the `poll`.
  - It doesn't add up from one round to the next, because each wait starts from the previous
    failure's `poll`.
  - It does depend on load. The thinnest margin is the first gap: a round of 300 to 600 tiles
    has to drain through 4 workers in under 4 s.

## Not in this change

- **Imagery's drop of a second copy stays.** It's harmless, and after this it should never
  fire.
- **The log's volume offline,** one line per failed tile per round. With single counting there
  are fewer rounds. A notice for missing data is the exit gate's own item, and part 3's.
- **Elevation's publish per arrival.** Publishing once per `pump` is already the rule. This
  change only removes the second arrival.

## Before

**The setup:**
- a scratch build of the lane at `b05c0cae`, which has the same `stream.rs` as `f1cca4ab`;
- one `eprintln!` in `work` after each load, giving the tile type, key and ok;
- one in imagery's `receive` for each copy it drops;
- the KJAC `--capture-flight`, on the runtime cache, which is warm for elevation and land
  cover, with imagery online.

The flight ran normally: terrain ready at 19.0 s, and it replayed bit for bit.

| Tile type | Successful loads | Distinct tiles | Extra loads | Failures |
| --- | --- | --- | --- | --- |
| Elevation (`TerrainTile`) | 3,267 | 1,802 | 1,465 | 0 |
| Imagery (`Decoded`) | 2,907 | 2,617 | 290 | 0 |
| Land cover (`LandCoverTile`) | 24 | 24 | 0 | 0 |

- **Elevation** never evicts a tile, so all 1,465 extra loads are duplicates. That's 81% more
  disk reads, decodes and snapshot publishes than tiles.
- **Imagery** evicts textures, so some repeats are honest reloads. `receive` dropped 111 copies
  as duplicates: 61 because the tile was already resident and 50 because it was already
  queued. Each was a download.

## As run (14 December)

The fix is `94ed2480`. Gates 3 to 5 used two scratch release builds, before and after the
fix. Each had only the two logging lines from "Before" added, which print but change nothing
else.

1. **Gate 1 passes.** Before the fix it failed: "k was loaded again before its first result
   was polled", left 2, right 1.
2. **Gate 2 passes.** Before the fix it failed: "k was loaded from the queue after it was
   polled", left 2, right 1.
3. **Gate 3: the first half passes, the second half fails as frozen.** Both runs were the
   offline `--capture-flight` with an empty cache, 202 s each, on 1,622 elevation tiles:

   | | Failures per tile | Repeats within 1 s | Gaps more than 1.5 s off 4, 8 or 16 s |
   | --- | --- | --- | --- |
   | Before | 8 for most (1,134 tiles), in pairs | 4,946 | 2,336 |
   | After | 6 (1,191 tiles), or 1 (431 tiles not asked for again) | **0** | **349 of 3,573** |

   - **After, the excess over each wait in whole seconds:**
     - 4 s gaps: +0 for 152, +1 for 879, +2 for 160;
     - 8 s gaps: +0 for 145, +1 for 857, +2 for 189;
     - 16 s gaps: +0 for 355, +1 for 836.
   - **Why:**
     - The log stamps whole seconds, which accounts for the +1.
     - The +2 gaps all come in rounds where 300 to 600 tiles fail in the same second. Those
       queue behind 4 workers.
   - **What the gaps do show:** every gap is at least its wait, 4, 8 or 16 s, and none is near
     the next wait. That's single counting. Before, the gaps were 0 to 1 s, then doubled waits.
   - **Proposed restatement, for Antigravity:** see "Gate 3, restated". It isn't counted as
     passed until that's approved. Its fresh run is item 3a.

3a. **Gate 3 restated, on a fresh run: passes, pending Antigravity's ruling.** The restatement
   was committed at `d0c69b83`, before this run. The after build ran offline with an empty
   cache: exit 1 after 214 s, "terrain under the start never arrived", as row 1. 1,622 tiles:
   1,191 failed 6 times, and 431 once (not asked for again). The evaluator also fails the
   "Before" log, on its 0 s gaps.

   | n | w_n | Bound | Gaps | Largest g_n − w_n | g_n − w_n: +0 / +1 / +2 s |
   | --- | --- | --- | --- | --- | --- |
   | 1 | 4 s | < 8 s | 1,191 | +2 s | 152 / 829 / 210 |
   | 2 | 8 s | < 16 s | 1,191 | +2 s | 0 / 766 / 425 |
   | 3 | 16 s | < 32 s | 1,191 | +1 s | 17 / 1,174 / 0 |
   | 4 | 32 s | < 64 s | 1,191 | +2 s | 121 / 725 / 345 |
   | 5 | 64 s | < 128 s | 1,191 | +2 s | 23 / 1,047 / 121 |

   5,955 gaps, none outside its bounds. No gap is below its wait, and the largest excess is 2 s
   in every round. So the thinnest margin, round 1, is 2 s under its 8 s bound.
4. **Gate 4 passes.** The same warm flight as "Before":

   | Tile type | Successful loads | Distinct tiles | Extra loads |
   | --- | --- | --- | --- |
   | Elevation | 1,798 | 1,798 | **0** (1,465 before) |
   | Imagery | 2,790 | 2,609 | 181 (290 before) |
   | Land cover | 24 | 24 | 0 |

   - Imagery's `receive` dropped **no** copy (111 before). Its 181 repeats are reloads after
     eviction: 290 − 111 = 179 before.
   - Terrain was ready at 17.8 s (19.0 s before), and the flight replayed bit for bit.
5. **Gate 5 passes.** These are the scratch builds, on the runtime cache, after a warm-up
   capture. Before (twice) and after (twice), all six shots hash
   `30aef432 f2a17c9c 4a09c227 927976b6 da0f1255 9988330b`. That's the same set as
   m8-kit-placement.md's gate 5.
6. **Gate 6 passes.** The full `cargo xtask verify` of `94ed2480` passed: exit 0, 993 passed, 0
   failed, 32 ignored. `scripts/cloud/cross-check.sh` is clean on Windows and macOS, run from
   `d0c69b83`, whose crates are `94ed2480`'s. A first attempt from the side worktree failed
   only because the disk filled; it was rerun after clearing build caches.

**Mutations,** each run against gates 1 and 2, with the source restored and checked by `cmp`:
- M1 (`poll` purges `delivered` but not `wanted`) fails gate 2.
- M2 (no `delivered` skip) fails gate 1.
- M3 (`delivered` never emptied) fails gate 1's last step: "timed out waiting for k's load once
  polled and asked for again".
