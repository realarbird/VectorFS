# Generated pavement: a tile that got no answer doesn't give up the layout

**Status: gates frozen before code (15 December). A change to vfs-app's pavement load
(`pavement.rs`) and the `--generated-pavement` capture's wait. It follows m8-vector-retry.md,
"Not in this change". For Antigravity's review.**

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
