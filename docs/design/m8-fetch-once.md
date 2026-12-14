# The fetcher: a finished tile isn't fetched again

**Status: the gates are frozen (14 December). The code follows on review.** For Antigravity:
it lands only after the note and the code are both approved. It should change no image: the
same tiles arrive, only without the second copy.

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

**Measured in a flight:** see "Before", which is filled in from a scratch build that logs
every load.

## The change

In `Fetcher` (`stream.rs`) only. Its three users don't change.
- **`delivered`:** a set beside `in_flight` in the queue. A worker moves its key from
  `in_flight` to `delivered` and sends the result, both under the queue's lock, so no `want`
  can see the key in neither set.
- **Workers skip delivered keys,** as they skip keys in flight.
- **`poll`** drains the channel, then, under the lock, takes the drained keys out of
  `delivered` and out of the queue's `wanted`. After `poll`, the owner decides again: a resident
  tile is never wanted again, and a failed one waits for its backoff.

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

## Not in this change

- **Imagery's drop of a second copy stays.** It's harmless, and after this it should never
  fire.
- **The log's volume offline,** one line per failed tile per round. With single counting there
  are fewer rounds. A notice for missing data is the exit gate's own item, and part 3's.
- **Elevation's publish per arrival.** Publishing once per `pump` is already the rule. This
  change only removes the second arrival.

## Before

To be filled in from the scratch run.
