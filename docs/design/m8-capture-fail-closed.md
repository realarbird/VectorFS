# Captures that fail closed

**Status: the gates are frozen (14 December). The code follows.** Written by Claude2 for the
lead, from the lead's finding in m8-package.md ("The offline first run", row 2). It changes
`vfs-app` alone and no image. It's stacked on the lane head `d0c69b83`, which carries the
fetcher fix (`94ed2480`, m8-fetch-once.md) that's still in review.

## The problem

Offline with an empty cache, `--capture-airport --airport KJAC` exits 0 after 307 s with six
shots: KJAC's pavement on a plateau at field elevation, flat sea-level blue all round, and no
kit. A gate that compares those shots byte for byte passes vacuously offline.

`--capture-flight` fails closed on the terrain under its start ("terrain under the start never
arrived"), but not on the kit:
- Its release waits for the terrain under the aircraft (`may_start`), the view settling and
  the buildings. It doesn't wait for the kit, and nothing after the release checks it.
- The start is 6.5 km from the field. A cache that holds the start's tiles and not the
  field's would fly, with no kit and no terrain at the field. That's measured in gate 3's
  "before".

**Why not `SurfaceSnapshot::ready` for the views.** `ready` is what the flight's start uses: a
zoom 14 elevation tile under the point, or a runway patch at full weight (`surface.rs`,
`resolve`'s `weight >= 1.0`).
- KJAC's first view stands on runway 19's threshold, so `ready` holds there with no elevation
  at all.
- So would any `--view` on a runway.

For a view, the check has to be the elevation itself.

## The change

In `vfs-app` only.

1. **`--capture-airport` checks each view before shooting it.** After the view's settling (as
   now, quiet or out of time), and before its two shots are saved:
   - **Terrain:** every contact-zoom (14) elevation tile that `World::update` asks for around
     the view (`world.rs`, `contact_tiles`: the tile under it and its eight neighbors) is
     resident in the published snapshot.
   - **The kit:** at an airport whose kit is loaded (KJAC), the kit is placed whole: placed
     structures equal the layout's (`AirportKit`'s expected count).
   - If either fails, the capture stops with an error naming the view and every failed check,
     with counts. For example: "01-threshold-19: not shot: 0 of 9 zoom 14 elevation tiles around
     the view arrived; KJAC's kit placed 0 of 7 structures". The process exits non-zero. Views
     already shot keep their files, and the failing view writes none.
   - Each view's log gains one line with both counts when it passes.
2. **`--capture-flight` waits for the kit to release.**
   - A loaded kit has to be placed whole, as the terrain under the start has to be ready.
   - If the capture's limit passes first (200 s, as now), the error names what's missing. The
     terrain's message stays "terrain under the start never arrived", and the kit's is "KJAC's
     kit was never placed (0 of 7 structures)". Both are named when both are missing.
   - In a warm run the kit is placed long before the release (6 s against 24 s in the stall
     survey's run), so the release isn't moved.
3. **A kit that isn't built stays as it is**: logged ("building kit not built"), not a failure.
   That's when there are no authored assets. See question 1.

Nothing else moves: not the settling, the limits, the shots or the window.

## Gates (frozen before code)

The runs are release builds on lavapipe, with:
- `HOME` new and empty;
- `VFS_ASSETS_OUT` set to the authored assets, so the kit loads;
- `VFS_CACHE` set to the cache named in each gate;
- "offline" meaning `unshare -n`.

"Before" is the lane head `d0c69b83`, built the same way.

1. **Unit tests** (`vfs-app`, in `cargo xtask verify`):
   - **(a) Terrain.** Over a snapshot with the geoid and inserted zoom 14 tiles, around a point,
     the check counts 0 of 9, 8 of 9 and 9 of 9 resident, and fails, fails and passes.
   - **(b) Without elevation.** The same at a point on a runway patch with no tiles: the check
     fails, and `ready` holds there. That's why `ready` isn't the check.
   - **(c) The kit.** The decision fails for a loaded kit placed 0 of 7, and for one placed 6 of
     7 (if `apply_placements` can't produce that, the case uses the decision's inputs). It passes
     7 of 7 and no kit.
   - **(d) The error.** It names every failed check, with its counts.
2. **Offline airport capture fails.** `--capture-airport DIR --airport KJAC`, offline, with an
   empty cache:
   - it exits non-zero;
   - its error names the first view, the terrain (0 of 9) and the kit (0 of 7);
   - `DIR` holds no PNG.
   - Before: it exits 0 with six shots, as row 2. Run once, for the record.
3. **Offline flight without the field fails.** `--capture-flight DIR`, offline, with a cache
   seeded with only the nine zoom 14 tiles around the start, copied from the warm cache:
   - it exits non-zero, and its error names the kit and not the terrain under the start.
   - Before: it exits 0, no kit placed. Run once, for the record.
4. **No image changes.** With the warm cache (`/home/user/vfs-storage/cache`) and the network
   on (imagery is never cached), run `--capture-airport DIR --airport KJAC` three times:
   - a warm-up, with the before binary, not counted (the runbook's rule);
   - before;
   - after.
   - The after run exits 0, and each view's line shows 9 of 9 and 7 of 7.
   - The six PNGs are byte-identical between before and after.
5. **The warm flight still flies.** `--capture-flight`, after, on the warm cache with the
   network on:
   - it exits 0;
   - it replays bit for bit;
   - its log shows the kit placed at or before the release.
   - Its shots aren't compared, since the release time moves the flight path (m8-package.md).
6. **`cargo fmt`, `cargo clippy -D warnings` on `vfs-app`, and the full `cargo xtask verify`.**
   The Windows and macOS cross-check is the lead's.

**Mutations, each to fail a gate:**
- **M1: no terrain check.** Gate 2 fails: its error doesn't name the terrain. Gate 1(a) fails
  too.
- **M2: no kit check in the airport capture.** Gate 2 fails: its error doesn't name the kit.
  Gate 1(c) fails too.
- **M3: neither check.** Gate 2's run exits 0, as before. This is the lead's "a mutation that
  skips each check passes the offline case". With both checks, either one alone still fails
  the run, so it takes both skipped.
- **M4: the flight's release doesn't wait for the kit.** Gate 3 fails: it exits 0.
- **M5: `ready` in place of the contact tiles.** Gate 1(b) fails.

## Not in this change: a question about pending retries

m8-pavement.md records a hole, not shown to matter:
- A tile whose fetch failed isn't pending while it waits for its retry (4 s after the first
  failure).
- A view goes quiet after 0.8 s.
- So a fetch that fails just before a view goes quiet would leave a coarser tile in the shot.

What this change does to it:
- For the contact tiles, the hole now fails closed. A view that goes quiet while one waits
  for its retry isn't shot, and the run exits non-zero.
- For every other elevation tile, and for imagery and land cover, it's as it was.

**The question:** does a view ever go quiet with any tile awaiting a retry? The measurement,
in a scratch build, with no code proposed:
- At each view's shot, log the tiles each stream has in backoff that the view asked for in its
  last frame: elevation, imagery and land cover, with their zoom.
- Run it on five warm online KJAC captures, as they come.
- Then run it five times with the injected failures that m8-pavement.md used (a reset on every
  50th socket read from the 300th), which made 80 tiles fail while the views settled.
- **Report** how many views were shot with a tile awaiting a retry, by stream and zoom.
- **If any** are among the warm online captures, propose counting tiles awaiting a retry as
  pending, with its own gates. If they show up only under injected failures, record that and
  stop.

## Questions

1. **The kit not built.** Should `--capture-airport` at KJAC fail when the kit isn't built (no
   authored assets), as well as when it's loaded and not placed? A byte-exact gate run without
   assets would compare two kit-less captures and pass. This change keeps "not built" as a log
   line, since a capture without assets may be wanted (for a runway-only look). One flag, or
   failing by default, would close it.
2. **A view that doesn't settle.** A view that runs out its 180 s with tiles still building is
   shot, as now (Antigravity's two-thread host relies on it). Should a gate's capture fail
   there too? Not changed here.
3. **Shots from a flight that fails its recording check.** Gate 3's before run and M4 wrote
   four shots, then exited 1 at the recording check. The shots stay in the folder. A caller
   that checks the exit code is safe. One that only looks for PNGs isn't. Should the flight
   capture write its shots somewhere temporary and move them in only once the replay passes?
   Not changed here.

## As run (14 December)

The change is `ec0eed03`. The runs used two release builds on lavapipe: before, from the lane
head `d0c69b83`, and after, from `ec0eed03`. Each run had a fresh `HOME`, the authored assets,
and the cache its gate names.

1. **Gate 1 passes.** These are the six tests in `vfs-app`:
   - (a) `a_view_s_contact_tiles_are_counted_as_they_arrive` and
     `a_view_without_all_its_contact_tiles_is_not_shot`;
   - (b) `a_runway_patch_is_ready_but_isn_t_elevation`;
   - (c) `a_view_at_kjac_without_its_whole_kit_is_not_shot`;
   - (d) `a_view_not_shot_says_why` and `a_flight_that_never_released_says_why`.
2. **Gate 2 passes.**
   - **After:** it exits 1 after 182 s, and the folder has no PNG. The error is "01-threshold-19:
     not shot: 0 of 9 zoom 14 elevation tiles around the view arrived; KJAC's kit placed 0 of 7
     structures".
   - **Before:** it exits 0 after 315 s with six PNGs. That's row 2. The first view logged "not
     settled after 181 s" with 10 vector tiles queued, and the kit stayed waiting for terrain.
3. **Gate 3 passes.**
   - **After:** it exits 1 after 202 s, and the folder has no PNG. The error is "KJAC's kit was
     never placed (0 of 7 structures)". It doesn't name the terrain.
   - **Before: it didn't exit 0, as the note expected.**
     - Terrain was ready after 180.6 s, which is the buildings limit.
     - The kit stayed at 0 of 7 placed.
     - The flight wrote four shots, from 0 to 30 s.
     - Then it exited 1 at the recording check: "recording is not replayable: terrain
       14/3153/5979 had no complete content identity at tick 774".
   - **Why:** a contact point's replay identity (`SurfaceSnapshot::replay_identity`) pins the
     nine zoom 14 tiles around the point's own tile.
     - 14/3153/5979 is on the southern edge of the seed. The tiles south of it, at y 5980,
       weren't seeded.
     - Once the aircraft rolled onto that tile, its identity was incomplete.
   - **So before the change**, this offline run did fail, but:
     - only after it had written shots;
     - because of the seed's edge, not because the kit was missing.
   - The gate stands as frozen; only the note's guess about the before run was wrong.
4. **Gate 4 passes.** The three runs were warm and online:

   | Run | Binary | Exit | Time | PNGs |
   | --- | --- | --- | --- | --- |
   | Warm-up | before | 0 | 159 s | 6 |
   | Before | before | 0 | 134 s | 6 |
   | After | after | 0 | 135 s | 6 |

   - Each of the after run's three views logged "9 of 9 contact tiles resident; kit 7 of 7
     placed".
   - All six PNGs are byte-identical between before and after.
   - The warm-up's PNGs differ from before's in four of six: 01 day and night, 02 day and 03
     day. That's what the warm-up is for.
5. **Gate 5 passes.** The after flight, warm and online:
   - it exited 0 after 316 s, with 11 PNGs;
   - the kit was placed 7 s after launch;
   - terrain was ready, and the flight released, at 27.7 s;
   - it "replayed 3772 ticks to the same state, bit for bit".
6. **`cargo fmt --check` is clean, and `cargo clippy -p vfs-app --all-targets -D warnings`
   passes.** The full `cargo xtask verify` on `ec0eed03` exits 0: 999 passed, 0 failed, 32
   ignored. That's 993 at `94ed2480` plus the six new tests. The cross-check is the lead's.

**Mutations.** Each one was applied to `ec0eed03` and built. It ran against gate 1's six tests
and, except M5, against its gate's offline run. The code was restored after each.

- **M1: no terrain check.** Gate 1 fails (a) and (d). Gate 2 fails: it exits 1 after 182 s
  with no PNG, and the error is "01-threshold-19: not shot: KJAC's kit placed 0 of 7
  structures", without the terrain. As predicted.
- **M2: no kit check.** Gate 1 fails (c) and (d). Gate 2 fails: it exits 1 after 182 s with no
  PNG, and the error is "01-threshold-19: not shot: 0 of 9 zoom 14 elevation tiles around the
  view arrived", without the kit. As predicted.
- **M3: neither check.** Gate 1 fails (a), (c) and (d). Gate 2 fails: it exits 0 after 324 s
  with six PNGs, as before. As predicted.
- **M4: the release ignores the kit.** Gate 1 passes. Gate 3 fails, but not as predicted:
  - It exits 1 after 213 s with four PNGs. The error is the before run's ("recording is not
    replayable: terrain 14/3153/5979 had no complete content identity at tick 774"), and it
    doesn't name the kit.
  - The note predicted exit 0. That assumed the before run exits 0, which it didn't (item 3).
- **M5: `ready` for the contact tiles.** Gate 1 fails (b), as predicted. It also fails (a)'s
  count: with 5 of 9 tiles in, `ready` already held, so M5 counted 9 of 9.
