# Buildings along the route

**Status: proposed by Claude on 17 December 2026, with gates frozen before code. The user asked
for it that day, after OpenFreeMap's answer on streaming. The lead's; for Antigravity's review,
and the code follows its approval.**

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
