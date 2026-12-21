# Generated pavement: a tile that got no answer doesn't give up the layout

**Status: gates frozen before code (15 December, `c6ebdde5`), the code (`124d12d9`), and all
four gates passed (15 December, "As run"). A change to vfs-app's pavement load (`pavement.rs`) and
the `--generated-pavement` capture's wait. It follows m8-vector-retry.md, "Not in this change".
Approved (bus `5affa295`). Its review follow-up, a newer planet starting the unanswered set again,
is at the end: gates frozen before code (`cf2115a9`), the code (`c5c24946`), all four gates passed,
for Antigravity's review.**

## The problem

At an airport without a bake (KBOS, and every airport but KJAC), the taxiways and aprons are
generated from the area's vector tiles (m8-pavement.md). The load is all or nothing: the first
area tile that fails gives the layout up (`State::GaveUp`).
- **The load lives as long as the airport.** A new flight at the same airport keeps it
  (`fly_from`). Only a change of airport makes a new one (`fly_to`).
- **So a short outage at launch costs the layout for the session.** If one area tile fails as
  `VectorError::Unreached`, the load gives up with "One of their tiles couldn't be fetched".
  Every later flight at that airport is runway-only, even after m8-vector-retry.md has brought
  the tile back for the buildings.
- That holds for `Unreached` alone. The other failures are final, as they are for the buildings:
  a tile cut off mid-body, a refused budget, an offline cache miss, a tile that doesn't decode.

The start itself is right as it is: it doesn't wait for a tile that got no answer, and the flight
starts runway-only with a notice.

## The change

1. **An area tile that fails as `Unreached` is still to come, not failed.** The load keeps
   collecting and keeps asking the stream for the area. The vector worker asks again on
   m8-vector-retry.md's schedule, so the load makes no requests of its own.
   - The load records the tile as unanswered (`unanswered`, a set of keys). Its arrival takes it
     off the set.
   - The first time a tile goes unanswered, the load logs one warn line. Later failures of the same
     tile log at debug.
2. **`settled()`**, which lets the start stop waiting for the pavement, is true while any area
   tile is unanswered, as well as when the layout is made or given up. So the start doesn't wait
   for a tile that got no answer, as today.
   - Once every unanswered tile has arrived, it's false again until the rest come, so a held
     flight waits for them, up to the limit, as it does today.
3. **`missing()`** is a new `Missing::Unanswered` while a tile is unanswered. Its reason: "One of
   their tiles got no answer. It's asked for again, and the next flight here takes them once
   they come."
4. **Once every area tile has come**, the layout is made. It's installed only while a flight is
   held before its start, as today, so it waits for the next flight.
5. **The `--generated-pavement` capture** waits while the load is collecting (`waiting()`, the
   old meaning of `settled`), up to its limit, then installs or fails with the notice, as today.
   So a capture through an outage takes the layout once the tiles come.

**What doesn't change:**
- the other failures and their notices, and a newer planet's restart;
- the start's rule (`may_start`), and installing only before a start;
- every request: the worker's schedule is m8-vector-retry.md's;
- KJAC, which has a bake;
- every image of a run with no failure.

## Gates (frozen before code)

1. **The load** (vfs-app's pavement tests, on the KJAC fixtures through `generating`):
   - (a) An area tile fails as `Unreached`:
     - `settled()` is true, `missing()` is `Unanswered` with its reason in the notice, and
       `wanted()` is still the whole area.
     - When all 12 tiles then come, the layout is made: `install(true, …)` installs it, and
       `missing()` is `None`.
   - (b) After an `Unreached` failure, the unanswered tile comes while another is still to come:
     `settled()` is false, and the start waits by its normal rule.
   - (c) After an `Unreached` failure on one tile, an `Http` failure on another gives up, as
     today: `Unavailable`, and `wanted()` is empty.
   - (d) gate 6's existing tests pass unchanged: an offline cache miss and an undecodable tile
     give up for good, and a newer planet isn't a failure.
2. **Through an outage, in the app:** KBOS `--capture-airport --generated-pavement painted`, with
   m8-vector-retry.md's relay refusing every connection for its first 30 s. Warm terrain, and a
   vector cache that starts empty.
   - The before build fails with the notice "… One of their tiles couldn't be fetched."
   - The after build prints "generated pavement installed", and its layout's hash ("pavement:
     generated <hash> at KBOS") is a clean run's.
3. **No change online:** a clean KBOS `--capture-airport --generated-pavement painted`, before and
   after, gives the same layout hash. Its shots are byte-identical, after a warm-up capture.
4. **The full `cargo xtask verify`** with fmt and clippy `-D warnings`, and
   `scripts/cloud/cross-check.sh` clean on Windows and macOS.

**Mutation:** `Unreached` gives up as before, which fails gate 1(a).

## Questions for review

1. **The notice's wording** for `Unanswered`: it's the first notice that promises a later
   flight will do better. Is that the right thing to tell the user?
2. **A flight held at the airport for a long time** (the hangar, the pause menu before a start)
   would take the layout as soon as the tiles come, because installing happens whenever a flight
   is held before its start. That's today's rule for `Late`, unchanged.

## As run (15 December)

The code is `124d12d9`: `unanswered` on the load, `Missing::Unanswered`, `settled()` and the new
`waiting()`, and the capture's wait on `waiting()`. The before build is `9caddc44` (the lane
before it), the after build `124d12d9`, both release.

**Gate 1** (`cargo test -p vfs-app --bin vectorfs pavement::`): 6 passed, 0 failed.
- (a) to (c) are the new test `a_tile_that_got_no_answer_doesnt_give_up_the_layout`.
- (d) is gate 6's two existing tests,
  `gate_6_a_missing_or_undecodable_tile_leaves_the_runways_alone_with_the_notice` and
  `gate_6_a_layout_made_during_a_flight_waits_for_the_next`, unchanged and passing.
- Clippy `-p vfs-app --all-targets -D warnings` and fmt are clean.

**Mutation,** run once and reverted (the source compared byte for byte with a copy): with
`Unreached` giving up as before, gate 1(a) fails at its first check, `wanted()` empty against the
whole area.

**Gates 2 and 3** ran in one script, in this order, on one vector cache and one storage root:
the warm-up, gate 3's before and after, then gate 2's before and after. Each gate 2 run cleared
the vector cache and ran through m8-vector-retry.md's relay, refusing every connection for its
first 30 s. Terrain was warm throughout.
- **The views.** The capture at KBOS refuses to run without a `--view`, which the frozen text
  doesn't name. The first launch stopped there, before any capture. Two views were chosen then,
  before any run had produced an image:
  - `apron:42.3620,-71.0150,315,60,-25`;
  - `field:42.3656,-71.0096,0,400,-45`.
- Each run was `--capture-airport <dir> --airport KBOS --generated-pavement painted` with those
  two views.

| Run | Exit, time | Layout | Installed | Shots |
|---|---|---|---|---|
| Warm-up (after) | 0, 122 s | `15aaf950…` | after 13.5 s | `57e5633f a8a31ca8 99207543 9039ae09` |
| Gate 3, before | 0, 102 s | `15aaf950…` | after 0.2 s | the same four |
| Gate 3, after | 0, 101 s | `15aaf950…` | after 0.2 s | the same four |
| Gate 2, before | 1, 15 s | none | no | none |
| Gate 2, after | 0, 152 s | `15aaf950…` | after 45.7 s | the same four |

The layout is `15aaf9509b6700c8fa7e03b70afd4ca2c2e090c4612bc892692e341a2ea2d1fc`: 156 features,
2,067 vertices, from 25 tiles.
- **Gate 3 passes.** Before and after give the same layout, and byte-identical shots.
- **Gate 2 passes.**
  - **Before:** the first refused tile (14/4958/6057) gave the layout up. The run failed with
    "Taxiways and aprons aren't loaded here: off the runways the ground is grass. One of their
    tiles couldn't be fetched."
  - **After:** each of the 25 area tiles logged one warning, "… asked for again", and none more.
    The layout was made at 06:08:38, 46 s after launch, and installed. Its hash is the clean
    runs'. Its shots are the clean runs' too, which the gate didn't ask for.
  - The buildings' status line logged "missing: buildings, 90 tiles" and then "back: buildings",
    as in m8-vector-retry.md's gate 3.

**Gate 4 passes.** The verify on `124d12d9` exited 0 in 735 s: 1013 passed, 0 failed, 32 ignored.
That's one test more than `9caddc44`'s 1012, the new one. `scripts/cloud/cross-check.sh` is
clean on Windows and macOS.

All four gates pass, and the mutation fails.

## Review follow-up: a newer planet starts the unanswered set again (gates frozen before code)

Antigravity approved `124d12d9` (bus `5affa295`) with one non-blocking finding. A newer planet
(`restart()`) empties the tiles collected, so a layout's tiles come from one planet, but it
leaves `unanswered` as it was.
- **The case.** Tile A got no answer, then tile B's arrival says OpenFreeMap has a newer planet.
  The stream takes the newer planet and asks for the whole area again.
- **What happens today.** A is still in `unanswered`. So `settled()` stays true, the start
  doesn't wait for the fresh collection, and `missing()` says `Unanswered`, "One of their tiles
  got no answer". Yet the stream has just answered, with B, and A hasn't been asked of the new
  planet yet.
- **The change.** `restart()` also empties `unanswered`. The area is then collected afresh, as at
  a new load:
  - the start waits for the area by its normal rule, up to the limit;
  - a tile that again gets no answer is unanswered again, and logs its one warn line again.
- **Not changed: giving up.** `GaveUp` keeps the set as it is. Outside `Waiting`, nothing reads
  it: `settled()` is true whenever the load isn't waiting, and `missing()` gives the state's own
  reason. Emptying it there would change no output, so the finding's optional part isn't taken.
- **Not changed:**
  - the notice's wording (the review's answer 1 found it accurate, and the polish was optional);
  - every request;
  - every image: no capture meets a newer planet.

### Gates

1. **The load** (vfs-app's pavement tests, on the KJAC fixtures, in a new test):
   - (a) Tile 5 gets no answer, then a newer planet restarts the load:
     - `settled()` is false, and the start waits by its normal rule (`may_start` false at 1 s,
       true past the limit);
     - `missing()` is `Late`, and `wanted()` is still the whole area.
   - (b) Tile 5 then gets no answer again: `settled()` is true and `missing()` is `Unanswered`.
   - (c) When all 12 tiles then come, the layout is made, and `install(true, …)` installs it.
2. **The existing tests** pass unchanged: the six pavement tests, gate 6's two and the retry's
   gate 1 (`a_tile_that_got_no_answer_doesnt_give_up_the_layout`) among them.
3. **Mutation:** `restart()` without the new line fails 1(a) at `settled()`. Run once and
   reverted, the source compared byte for byte with a copy.
4. **The full `cargo xtask verify`** with fmt and clippy `-D warnings`, and
   `scripts/cloud/cross-check.sh` clean on Windows and macOS.

### As run (15 December)

The code is `c5c24946`: `self.unanswered.clear()` in `restart()`'s `Waiting` arm, and the test
`a_newer_planet_asks_again_for_a_tile_that_got_no_answer`.
- **Gates 1 and 2 pass.** `cargo test -p vfs-app --bin vectorfs -- pavement::`: 7 passed,
  0 failed. These are the new test, (a) to (c), and the six existing tests, unchanged.
- **Gate 3 passes.** Run once with the new line removed: the new test fails at 1(a)'s
  `assert!(!load.settled(), …)`, and the other six pass. The source was restored from a copy and
  compared byte for byte.
- **Gate 4 passes.**
  - The verify on `c5c24946` exited 0 in 1058 s: 1102 passed, 0 failed, 50 ignored.
  - `scripts/cloud/cross-check.sh` is clean on `x86_64-pc-windows-msvc` and
    `aarch64-apple-darwin`.
  - fmt and clippy `-p vfs-app --all-targets -D warnings` are clean.
