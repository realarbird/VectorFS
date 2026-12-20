# Buildings along the route

**Status: proposed by Claude on 17 December 2026, with gates frozen before code. The user asked
for it that day, after OpenFreeMap's answer on streaming. The lead's; for Antigravity's review.
At the user's word, step 1's code went ahead of that review: `90804582`, gates 1-12 passed
("Step 1 as run"). Step 2 followed on 18 December: `082085a9` ("Step 2 as run").**

## Why

Buildings, water, land use and the far sea come from OpenFreeMap's vector tiles, through one
region per airport (`crates/vfs-app/src/scenery.rs`, `region`):
- the 9 by 9 z14 tiles round the airport's reference point, about 16 km across at KJAC;
- the 3 by 3 z10 far-sea tiles round them (far-ocean.md);
- at an airport without a pavement bake, any of its pavement area outside the 9 by 9.

The region is set when the flight starts and stays put. About 8 km out, the buildings stop and
the terrain's photograph carries on alone. Every region also has a download ledger on disk,
3,000 tile keys and 50,000,000 bytes for good (openfreemap-vectors.md, m8-region-budget.md),
built to the 3,000-tile / 50 MB limit OpenFreeMap's terms set for offline downloads.

On 17 December OpenFreeMap answered the user's email (openfreemap-vectors.md, "OpenFreeMap's
answer on streaming"): loading tiles around the aircraft during a flight is normal map viewing,
not an offline download, so that limit doesn't apply. The client's rate, backoff and cache are
right as they are. The question it answered described this client, including "at most about
1,000 tiles (roughly 40 MB) per hour of flight".

So two things can change:
1. the ledger, which charges a region for good, can become what we described: a rolling hour;
2. the region can follow the aircraft, so buildings stand along the route, not just round the
   airport.

## What a moving area asks for, worked out on paper

Pure geometry, no network (`scripts/cloud/route-demand.py`). Straight flight for an hour from
each airport, with the window rule below: distinct tiles asked for in the hour beyond the
starting area (the same shape round the airport), with nothing cached. A cached tile costs
nothing.

| Ground speed | Window | East | Northeast | North |
|---|---|---|---|---|
| 110 kt | 9 by 9 + 3 by 3 far sea | 918 (KLAX) to 1,251 (EGLL) | 1,030 to 1,375 | 954 to 1,248 |
| 110 kt | 7 by 7 + 3 by 3 far sea | 732 to 972 | 815 to 1,088 | 735 to 990 |
| 150 kt | 9 by 9 + 3 by 3 far sea | 1,248 to 1,692 | 1,431 to 1,891 | 1,287 to 1,728 |
| 150 kt | 7 by 7 + 3 by 3 far sea | 990 to 1,317 | 1,121 to 1,496 | 1,014 to 1,359 |

Each cell is the range over KJAC, KBOS, KJFK, KLAX, EGLL and RJTT. A z14 tile is narrower the
farther from the equator (2.03 km at KLAX, 1.52 km at EGLL), so the same flight crosses more of
them. 110 kt is about the trainer's cruise; 150 kt is cruise with a strong tailwind.

A 9 by 9 window can't keep to 1,000 an hour at cruise. A 7 by 7 nearly does at 110 kt and doesn't
at 150. So the window en route is 7 by 7, and the hourly budget is what keeps the promise: past
it, tiles wait rather than go.

## Step 1: an hourly budget replaces the region ledgers (vfs-world)

- **The budget.** At most 1,000 requests and 40,000,000 bytes in any hour, over every request
  the public client makes (tiles and metadata), in one journal per cache root:
  `<vector cache>/requests.journal`. Two app processes on one cache share it, under the cache's
  lock, as they share the ledgers today.
- **Charging** is today's (m8-region-budget.md). A request reserves its input ceiling (2 MiB for
  a tile, 64 KiB for metadata) before it goes. A body received in full settles at its wire
  length. A request that got no answer settles at 0 bytes and counts as no request. Any other
  failure keeps its whole reservation.
- **Past the budget, a request waits.** The client returns `Deferred(until)`, `until` being when
  enough of the hour's oldest records leave it. The worker already holds a deferred tile without
  counting it as failed (`after_load`), so the data status shows nothing missing. The nearest
  tiles go first, as now.
- **Restart doesn't reset it.** The journal is on disk. A record is dated by the wall clock; a
  record dated after now (the clock went back) counts as now.
- **A torn tail doesn't stop buildings for good.** Today a torn ledger fails its region closed
  (`Invalid("torn region ledger")`). A torn last line now counts as one request of the full
  2 MiB ceiling, at the file's modification time, and the journal is rewritten whole.
- **The journal stays small.** When a quarter or more of its lines no longer count (records
  more than an hour old, and requests that got no answer), it's rewritten with only the rest,
  atomically, as the cache replaces a file. It never passes 1 MiB.
- **The old ledgers** (`region-<hash>.ledger`) are no longer read or written. The cache clear
  still removes them, and also removes the journal, as it removes the ledgers today.
- **The region's size bound stays.** `VectorRegion::new` still refuses more than 3,000 keys, with
  `RegionBudgetExceeded`. Nothing else returns that error now.

The rate gate (two requests at a time, one start every 500 ms), the User-Agent, `Retry-After`,
the backoff, the timeouts and the cache are unchanged. They are what OpenFreeMap's answer was for.

## Step 2: the area follows the aircraft (vfs-world, vfs-scenery, vfs-app)

### The window rule

The look-ahead point is 3 z14 tile widths ahead of the aircraft along its ground track, from the
simulation's `track` and `ground_speed` (passed to `Scenery::update` with the position). Below
15 m/s over the ground (taxiing or stopped), the look-ahead point is the aircraft.

Each update:
- if the look-ahead point's z14 tile is among the region's z14 tiles, nothing changes;
- otherwise the region becomes the **7 by 7 z14 tiles round the tile 2 widths ahead** of the
  aircraft along its track, with the 3 by 3 z10 far-sea tiles round that tile's z10 ancestor,
  and the pavement area's tiles while the pavement load still wants any.

The flight starts with today's region: the airport's 9 by 9, its far sea and its pavement area.
`set_airport` goes back to it. So a flight that stays near the airport is as today. Worked out
from the runway data (`scripts/cloud/capture-window.py`): on every runway's final at the six
airports, from 3 nm out (where `--capture-flight` starts) to 1.5 km past the threshold, the
look-ahead point stays inside the airport's 9 by 9. At most it reaches the 9 by 9's outer ring,
at KLAX 24R and RJTT 04, past the threshold. So the captures don't move it. A low pass or a
takeoff carries on out, and then it moves, as it should.

After a move, the aircraft is 2 tiles behind the middle, with 5 tiles ahead and 1 behind. It
moves again about 3 tiles on, when 2 are left ahead: about every 1.5 minutes at 110 kt, each move
adding 21 z14 tiles, the nearest first. The rule is pure geometry, in a small type in vfs-world
(`vector::RouteWindow`) that the app and the measuring example share.

### What a move does

- **The stream keeps what both regions share.** A new `VectorStream::move_region` replaces the
  region without starting it again: tiles resident in both stay, their failure records stay
  (a tile that failed for good is asked for again only after it leaves the region and comes
  back), and a result in flight for a tile still wanted is kept. Tiles no longer in the region
  go. `set_region` is unchanged.
- **The mesher rebuilds only the far sea.** Today `SceneryLink::set_near` rebuilds every tile,
  as a new exclusion mask does. Only the far-sea tiles read the near set (`build_far_sea`), so a
  new near set rebuilds those alone, with its own serial. A new exclusion mask still rebuilds
  everything.
- **The ground follows.** `Scenery::ground` becomes the contact-zoom tiles under the new region's
  z14 tiles and the ring round them (9 by 9 for a 7 by 7 window).
- **One info line a move:** `buildings: area moved to 14/x/y (n tiles new)`.
- **The bounds are unchanged:** 128 resident decoded tiles and 64 MiB, the mesher's 128 tiles, the
  200 MB disk cache. A 7 by 7 window with its far sea is 58 tiles.

The data status is unchanged: buildings are missing while tiles of the current region have
failed. Offline, the cache serves what it has, and the rest is reported missing.

### Privacy

Tile URLs already identify the simulated region (openfreemap-vectors.md, "Request scheduling and
privacy"). With this change they follow the simulated route, at about 2 km, together with the
connection's address. That's still the simulated position, not the user's. The vector note's
privacy paragraph gets a sentence saying so.

## Gates, frozen before code

### Step 1

1. **(a) The count.** With a fake transport and clock: 1,000 answered requests in an hour go; the
   1,001st is `Deferred` until the first is an hour old, then goes.
   **(b) The bytes.** A reservation that would take the hour past 40,000,000 bytes is deferred
   likewise.
2. **Restart.** A new client on the same cache root, in the same hour, defers as the old one would
   have.
3. **No answer costs nothing.** 2,000 requests that got no answer, then 1,000 answered, all go
   in one hour.
4. **A torn tail.** A journal whose last line is cut counts it as one 2 MiB request at the file's
   modification time. An hour later requests go, and the journal has been rewritten whole.
5. **The clock going back.** A record dated after now counts as now.
6. **The old ledgers.** A cache whose region ledger is spent (m8-region-budget.md's fourth
   launch: 49.9 MB charged) downloads that region's tiles. `vfs_world::cache::clear` removes
   `region-*.ledger` files and `requests.journal`.
7. **The journal stays small.** A simulated day of reservations at the rate gate's full pace (two
   a second), half of them settled at 0 (no answer), the rest answered until the budget defers
   them, leaves the journal under 1 MiB throughout.
8. **A deferred tile isn't failed.** Through a `VectorStream`: past the budget, the tile is held,
   `status().failing` is 0, and it arrives once the hour allows.
9. **Mutations**, each applied, the tests run, then restored:
   - never charging: 1 fails;
   - an in-memory journal: 2 fails;
   - a torn tail failing closed, as today: 4 fails;
   - a request with no answer counted: 3 fails.
10. **The tests that change**, named now. Their ledger assertions become the journal's:
    `quota_reservations_settlements_failures_and_restart_never_reset_allowance` (cache),
    `redirects_failed_attempts_unknown_lengths_and_expansion_are_bounded`,
    `explicit_rediscovery_uses_new_generation_and_keeps_the_same_region_ledger`,
    `a_request_that_got_no_response_charges_the_ledger_nothing` and
    `after_a_request_that_got_no_answer_the_client_waits` (client). The worker's tests that inject
    `RegionBudgetExceeded` as a failure that may have cost something stay as they are.
11. **Online, once.** KJAC, an empty cache, one launch each with the lane's build before the
    change and after it: the same tiles arrive, by content hash. The journal's requests are
    reported beside the old ledger's reservations for the same launch.
12. `cargo xtask verify` and the cross-check pass.

### Step 2

13. **`RouteWindow`'s rule** (vfs-world unit tests):
    - (a) for the six airports, on every runway's final from 3 nm out to 1.5 km past the
      threshold at 85 kt, the region never moves;
    - (b) below 15 m/s anywhere in the airport's region, it never moves;
    - (c) flying straight away at 110 kt for an hour from each airport, on 8 headings, every
      region after the first move is 7 by 7 with its 3 by 3 far sea, and after every update the
      look-ahead tile is in the region;
    - (d) the distinct tiles per hour in (c) are reported, not gated (the table above is the
      estimate).
14. **`move_region`** (vfs-world): tiles resident in both regions stay without a new load; a
    failed tile still in the region isn't asked for again; a result in flight for a tile still
    wanted is delivered; one for a tile that left isn't; `set_region` behaves as before.
15. **The mesher** (vfs-scenery): after `set_near` with a new set, only far-sea tiles are built
    again, counted by `SceneryStatus::builds`; after `set_exclusions`, every tile is.
16. **Offline** (vfs-app or vfs-world): an offline stream that moves makes no request and writes
    no journal record; tiles it lacks count as failing.
17. **Captures unchanged.** `--capture-airport --airport KJAC`: byte-identical before and after.
    `--capture-flight` at KJAC and KBOS: no `area moved` line in either log.
18. **A route, online, once** (a `vfs-scenery` example, `measure_route`, driving a real
    `VectorStream` through `RouteWindow` in real time): an hour east from KJAC at 110 kt with an
    empty cache. It passes if, for every move, the look-ahead tile arrives before the aircraft
    reaches it, and the journal never holds more than 1,000 answered requests or 40,000,000 bytes
    in an hour. Tiles, bytes, deferrals and moves are reported.
19. **Mutations:** the near set rebuilding everything again: 15 fails; `move_region` as
    `set_region`: 14 fails; no look-ahead (moving only once the aircraft's own tile leaves the
    region): 13(c) fails.
20. `cargo xtask verify` and the cross-check pass.

Gate 18 is about 1,000 requests to OpenFreeMap in an hour, the rate its answer covers. It runs
once, from the cloud container, and isn't part of `verify`.

## Step 1 as run (17 December)

Started at the user's word on 17 December, before Antigravity's review of this note, knowing the
review may change it. The code is `90804582`. Gates 1-12 pass.

| Gate | Result |
|---|---|
| 1 | `the_hour_holds_a_thousand_requests_and_forty_megabytes`: the 1,001st request waits until the first is an hour old; a 2 MiB reservation that would pass 40,000,000 bytes waits, while a metadata request that fits goes. Also through the client: `past_the_hours_budget_a_load_waits_without_a_request` (nothing reaches the transport) |
| 2 | `a_restart_keeps_the_hour` |
| 3 | `a_request_with_no_answer_costs_the_hour_nothing`: 2,000 with no answer, then 1,000 answered, all go |
| 4 | `a_torn_line_costs_one_full_request_for_an_hour`, which also covers a line that doesn't read and a journal past 1 MiB |
| 5 | `a_record_from_the_future_counts_as_now` |
| 6 | `a_spent_region_ledger_no_longer_counts`: beside a ledger of 30 unsettled 2 MiB reservations (62.9 MB, past the old 50 MB), a tile's reservation goes and the hour counts only it. `every_owned_entry_goes_and_every_foreign_one_stays` now has `requests.journal` and its partial among the owned |
| 7 | A simulated day, `a_day_keeps_the_journal_small`, run once in a release build: the journal's largest was 152,541 bytes. It's ignored in `verify` (slow in a debug build); `hours_keep_the_journal_small`, two hours, runs there |
| 8 | `past_the_hours_budget_a_tile_waits_without_failing`: a real `VectorStream` on a fake transport and the wall clock. Held 500 ms with `failing` 0 and no error; the tile arrived once the hour had room, from the network |
| 9 | Each mutation fails its gate's test: never charging, 12 tests including gate 1's; the journal lost at a restart, gate 2's (and the quota test); a torn tail failing closed, gate 4's alone; a request with no answer counted, gate 3's and the client's no-response test |
| 10 | The five tests named, their ledger assertions now the journal's. Two are renamed to say so: `explicit_rediscovery_uses_new_generation_and_keeps_counting_the_same_hour` and `a_request_that_got_no_response_charges_the_hour_nothing` |
| 11 | KJAC, an empty cache, `--capture-airport`, online, the lane's release builds from before (built at `887c50cb`, whose crates match the change's parent) and after: the same 90 tiles, all 90 content hashes equal, one planet. The old ledger and the new journal each hold 92 reservations (2 metadata, 90 tiles), none without an answer, charged 627,798 bytes |
| 12 | `cargo xtask verify` on `90804582`: 80 results, 1,156 passed, 0 failed, 51 ignored (9 new tests, 1 newly ignored). The cross-check is clean for Windows and macOS |

Found on the way, and how the code differs from the note:
- **A request with no answer has its own record,** `Unanswered`, rather than a settlement at 0
  bytes. An answer with no body (a 304's) settles at 0 and still counts as a request. Found
  porting the client tests, before any gate ran.
- **Unreadable journal content is handled like a torn tail.** A line that doesn't read counts as
  one 2 MiB request at the file's modification time, a settlement that doesn't match leaves its
  reservation's whole charge, and a journal over 1 MiB counts as the hour spent. The note named
  only the torn tail.
- **Gate 6 is tested at the cache, not through a download.** The ledger it ignores is a spent
  one's shape rather than the fourth launch's file, which this container doesn't have. Gate 11's
  launch downloads through the new code with no ledger at all.
- **Mutation 2's first form wasn't a fair mutation.** Naming the journal by the cache object's
  address left gate 2 passing, because the reopened cache took the same stack address, so the
  journal wasn't lost. Removing the journal when a cache opens, the effect of an in-memory one,
  fails gate 2. The first form failed six other tests, so it wasn't idle, but not gate 2's.
- **Windows' rename gap.** The journal is written again by the cache's atomic replace, which on
  Windows removes the old file before the rename. A crash between the two loses the hour's count
  once. The code comment says so.
- **Gate 11's captures, measured, not gated.** Five of the six shots were byte-identical between
  the before and after runs, and `03-taxiway-a-day` differed in 23 pixels by one level. A second
  run of the before build matched the after build in all six, so it's run-to-run variation online,
  not the change.
- **Test seams.** `Client::with_transport` and `VectorStream::with_client`, both `cfg(test)`, let
  a stream run on a fake transport. `run` is split into setup and `work`.

## Step 2 as run (18 December)

Started on 18 December at the user's "continue", after the report that step 1 was done and step 2
waited for this note's review: read as the same go-ahead step 1 had. The review may change it. The
code is `082085a9`, on step 1's. Gates 13-20 pass.

| Gate | Result |
|---|---|
| 13(a) | `a_final_never_moves_the_airports_region`, every tenth of a second. The look-ahead point gets at most 3 tiles from the middle at KJAC, KBOS and EGLL, and 4, the 9 by 9's outer ring, at KJFK (31L, 1.2 km past the threshold), KLAX (24R, 0.9 km) and RJTT (04, 1.4 km) |
| 13(b) | `taxiing_never_moves_the_airports_region`: five points in each of the 9 by 9's tiles, at 0, 5 and 14.99 m/s, on 24 tracks. Also on the region a flight starts with, pavement area included, in vfs-app: `taxiing_anywhere_in_the_airports_region_never_moves_it` |
| 13(c) | `an_hour_straight_out_keeps_the_look_ahead_in_a_seven_by_seven`: every region after the first move is 49 z14 tiles and 9 far-sea, 58 in all, and after every one-second update the look-ahead point's tile is in the region |
| 13(d) | Reported: 711 (KLAX, east) to 1,092 (EGLL, northeast) tiles new in the hour over the six airports and 8 tracks, in 23 to 45 moves. The note's table had 732 to 1,088 over three tracks |
| 14 | `moving_the_region_keeps_what_both_regions_share` (a resident tile stays without a load, a failed one isn't asked for again until it has left and come back, a result waiting for `poll` arrives only while its tile is in the region, and `set_region` still starts again) and `a_tile_on_its_way_when_the_region_moves_arrives_only_if_still_wanted` (through the worker, a transport holding a request open across the move) |
| 15 | `a_new_near_set_builds_only_the_far_sea_again`: 3 builds; a new near set, 4, the far tile built round the new set; the same set again, still 4; a new exclusion mask, 7 |
| 16 | `an_offline_stream_that_moves_asks_nothing_of_the_network`: the tile the cache holds arrives, the two it lacks count as failing, and the journal is byte-for-byte unchanged |
| 17 | `--capture-airport --airport KJAC` on one warm cache: all six shots byte-identical, before (`90804582`'s build) and after. A second run of the before build differed from its first in one pixel of `01-threshold-19-day`, by one level: run-to-run, as in step 1. `--capture-flight` at KJAC (warm cache) and KBOS (empty): no `area moved` line in either log, or in the airport capture's |
| 18 | `measure_route KJAC 110 60 90` from this container on 18 December (02:11-03:11 UTC), an empty cache, a real stream on the network: 38 moves, 819 tiles new, as 13(c) worked out for the same flight. All 37 look-ahead tiles the aircraft reached had arrived, the closest 93.1 s before. 909 tiles arrived, all from the network, none failed. The hour's budget held at most 912 requests (909 tiles and 3 metadata) and 3,518,678 bytes, and was never full, so nothing was deferred |
| 19 | Each mutation fails its gate's test: the near set rebuilding everything, gate 15's; `move_region` as `set_region`, both of gate 14's; no look-ahead, 13(c)'s, and 13(a)'s too: 5.2 km out on EGLL's 09L the aircraft's own tile is 5 tiles from the middle, outside the 9 by 9, though the point 3 tiles ahead of it is inside |
| 20 | `cargo xtask verify` on `082085a9`: 80 results, 1,165 passed, 0 failed, 51 ignored (9 new tests). The cross-check is clean for Windows and macOS |

Found on the way, and how the code differs from the note:
- **13(c)'s first form couldn't catch its mutation.** It checked the look-ahead tile through the
  rule itself, which the mutation changes. It now reads the tile with `RouteWindow::ahead` and
  looks for it in the region. Fixed before the mutations ran.
- **13(a)'s range is the note's words:** 1.5 km past the displaced threshold. The script behind
  the note (`capture-window.py`) measured to 1.5 km past the runway's end instead. Both pass.
- **Two read-only additions the note didn't name.** `RouteWindow::ahead`, the tile some widths
  ahead, for the example and the test. `vector::hour_spent`, the hour's requests and bytes read
  under the cache's lock, for the example.
- **The example's deferrals are the seconds the budget was full.** The stream doesn't report a
  deferred tile, so `measure_route` counts the seconds the hour couldn't take another 2 MiB
  request or had its 1,000.
- **Gate 18 ran beside the verify,** so on a busy machine.
- **The bench isn't run here.** By their places, none of the M4 bench's shots moves the region:
  finals of 3 nm or less at 85 kt (13(a)), the takeoff and apron starts, and one shot over the
  airport at 95 kt, 3 tiles from the airport's own tile at most.
- **A newer planet is still taken once an airport.** A move doesn't reset it; `set_airport` does,
  as before.
- **Static views stand still.** The captures' views pass a track and ground speed of 0, so they
  never move the region.

## Follow-up: the cost of reading a damaged journal (20 December, before code)

Antigravity's review of step 1 (bus `28cfb4a8`, approved) left a non-blocking note.
`Hour::unreadable(at, n)` adds `n` reservations, each taking its id from `next_id()`, which scans
every reservation so far. A journal at its 1 MiB bound that is all newlines has 1,048,576 lines
that don't read, so reading it costs about 5.5 × 10¹¹ steps under the cache's lock, and it
would make a million reservations. Nothing in normal running writes such a file: the journal
stays under 160 KB (gate 7). Only damage does, and then the vector cache would stop for good
rather than for an hour, against gate 4's intent.

The fix, as the note asks:
- **At most an hour's requests.** `n` is capped at 1,000 (`HOURLY_REQUESTS`). A thousand
  reservations at one moment already spend the hour, and every one leaves it at the same moment,
  so `room` gives the same answer as it would for more (worked through below).
- **One `next_id()`.** The ids are that value and the ones after it, as the loop gives them now.

Why the cap changes nothing else: `room` drops the oldest records first until fewer than 1,000
remain and the bytes fit. With 1,000 or more unreadable reservations, all at the same moment
`at`, there are at least 1,000 records until some of them are dropped, so `room` is at least
`at` plus an hour. From there, which of them remain depends only on how many are left, not on
how many there were. Each is 2 MiB, so fewer than 20 can remain once the bytes fit.

Left as it is, to be measured, not gated: reading a well-formed journal also checks each
`Reserve` id against the reservations so far, and finds each settlement's reservation the same
way. That's quadratic too, but 1 MiB holds at most about 20,000 such lines. The as-run reports
how long the worst such file takes to read.

### Checks, frozen before code

1. **A journal of 1 MiB of newlines reads, and counts as the hour.** Exactly `MAX_JOURNAL`
   bytes, all newlines: `hour()` returns 1,000 reservations at the file's modification time. A
   reservation is deferred until that time plus an hour, and the journal written again reads
   whole, with 1,000 records. Reported: the test's time in a debug build.
2. **Past the cap, the same answer, with distinct ids.** 999 answered requests, then 5,000 lines
   that don't read: 1,999 reservations; the unreadable ones are ids 999 to 1,998 in order. A
   reservation is deferred until an hour after the file's modification time, which is what 5,000
   uncapped reservations give, by the working above.
3. **Gate 4's test passes unchanged,** `a_torn_line_costs_one_full_request_for_an_hour`,
   including the torn line's id, 999.
4. **Mutations,** each applied, the tests run, then restored:
   - no cap: check 2 fails;
   - every unreadable reservation given the same id: check 2 fails.
   Reported, not gated: the old code on check 1's file, stopped after 5 minutes if it hasn't
   finished.
5. **Scope.** Only `Hour::unreadable` and the tests change. `cargo xtask verify` and the
   cross-check pass.

### As run (20 December)

The code is `d239df1c`. Checks 1-5 pass.

| Check | Result |
|---|---|
| 1 | `a_journal_of_newlines_costs_the_hour_at_once`: 1,000 reservations at the file's modification time, a reservation deferred until an hour after it, and the journal written again as 1,000 records that all read. 0.07 s in the test profile (optimized, with debug info). The old code on the same file was still running when stopped at 5 minutes |
| 2 | `unreadable_lines_past_an_hours_requests_change_nothing`: 1,999 reservations, the unreadable ones ids 999 to 1,998, deferred until an hour after the modification time. On the old code it fails: 5,999 reservations |
| 3 | `a_torn_line_costs_one_full_request_for_an_hour` passes unchanged, the torn line still id 999 |
| 4 | No cap: check 2 fails (5,999 reservations), and check 1 too (1,048,576). One id for all: check 2 fails (every id 999). Each restored; the file's hash matched before and after |
| 5 | Only `Hour::unreadable` and the two tests changed. `cargo xtask verify` on `d239df1c`: 80 results, 1,169 passed, 0 failed, 51 ignored, in 15 m 45 s, with the assets set. The cross-check is clean for Windows and macOS |

Measured, not gated: the worst well-formed journals read in about 60 ms, in the same profile. That's
17,661 distinct `Reserve` lines filling 1 MiB (50 ms), and 5,000 to 15,000 reservations followed
by settlements all naming the last of them (43 to 60 ms). So the parsing loop stays as it is.

How the code differs from the checks:
- **`unreadable(at, 0)` returns at once,** before `next_id()`, so reading a journal with nothing
  wrong costs no extra scan. Every read calls it.
- **The first verify failed to compile,** with `vfs-model` and `vfs-avionics` missing
  `Gpu::runs_capture_checks`. That came from a stale `vfs-render` build in the lane's target
  folder: built alone, `vfs-model` compiled. After `cargo clean` of the workspace's own crates
  (not their dependencies), verify passed as above.

## Questions for Antigravity

1. **The budget's numbers.** 1,000 requests and 40 MB an hour are what the question to OpenFreeMap
   described. Its answer says no cap is needed. Keep them anyway, so the client stays the one the
   answer was for? Proposed: yes.
2. **The window en route:** 7 by 7 (about 12 km across at KJAC) rather than 9 by 9. The GPU
   budget already drops the farthest tiles first, and the far sea still reaches some 85 km
   across at KJAC.
   Proposed: 7 by 7.
3. **The look-ahead:** 3 tiles ahead to trigger, centred 2 ahead. Proposed: as written; the
   numbers are a judgement, and gate 18 is the check.
4. **The log line a move,** at info: 25 to 65 lines in an hour's flight, by the table's runs.
   Proposed: info.

## Not in this change

- The offline seed: still no buildings (m8-offline-seed.md, the user's choice of 16 December).
- The rate gate, the User-Agent, the backoff and the cache size: a heavier client is asked about
  first (openfreemap-vectors.md).
- Pavement at airports other than the start: the pavement area is the start airport's, as today.
- A flight plan to fetch ahead of: there isn't one.
- Local region packs, whose manifest keeps its 3,000-tile bound.
