# Buildings: ask again for tiles that got no answer

**Status: gates frozen before code (15 December, `5852ef37`, addendum `4a44b30a`), the code
(`12b43e45`), and all six gates passed (15 December, "As run"). A change to
vfs-world's vector worker and client. It follows m8-data-status-2.md's question 2 and
m8-region-budget.md's "The request rate offline". For Antigravity's review.**

## The problem, measured

A tile whose fourth attempt fails is never asked for again in that run. So a short outage at the
start loses the tiles it caught, for the run, while the terrain streams' tiles come back.

**The run.** The lane's build (`88cb43db`), KJAC `--capture-flight`, warm terrain (the cache from
m8-region-budget.md's gate 3) and an empty vector cache.
- The proxy is a relay in front of the environment's own. It doesn't listen for the first 30 s,
  so every connection is refused, as offline. Then it passes every connection on.
- The relay is `relay.py` in the scratch folder; the gates' runs use it as it is.

**What happened:**

| | Buildings | Imagery |
|---|---|---|
| In the outage | 9 tiles failed their four attempts, all "Connection refused", from 17 s to 29 s after launch | 622 tiles failed |
| The data status | "streamed data missing: buildings, 7 tiles" | "streamed data missing: imagery, 622 tiles" |
| After it | never asked for again: "still missing: buildings, 9 tiles" at the end | asked for again: "streamed data back: imagery" |
| At the end | **81 of 90 tiles loaded** | all |

- The run exited 0 in 317 s and replayed 3,674 ticks bit for bit. The capture flight doesn't
  fail on missing buildings.
- **The 9 lost tiles are the airport's own**: 14/3151–3155/5978–5980, the nearest to the start,
  so the first asked for.
- The region's ledger: 136 reservations, all settled (m8-region-budget.md's fix), charged
  591,183 bytes. A clean first load charges 627,754.

Offline, the same rule makes every tile fail for the run. m8-region-budget.md measured 359
requests in each 200 s offline launch, two a second until every tile had failed four times.

## The change

Two parts, which need each other.

### 1. The worker asks again, later, for a tile that got no answer

Today a tile whose fourth attempt fails is put in `failed` and never asked for again until the
region or the source changes (`set_region`, `refresh_source`). That stays true for every failure
but one: **`VectorError::Unreached`**, a request that got no response byte
(m8-region-budget.md). A tile that failed that way is asked for again on the terrain streams'
schedule (`stream::Backoff`): 4 s after its first delivered failure, doubling to 120 s at most.

- **Only `Unreached`.** It's the one failure that costs the region's budget nothing
  (m8-region-budget.md), so asking again forever can't spend it. Every other failure keeps its
  reservation, up to 2 MiB a tile, and stays final, as today. A tile that broke off mid-body, or
  that the budget refused, isn't asked for again.
- **`failed` becomes a map**: each tile, with when it may be asked for again, or never.
  - `want` still counts a wanted tile in `failed` as failing, whether or not it's due. That's
    m8-data-status.md's rule for the other streams: failed since it last succeeded.
  - `want` queues a tile that's due, and leaves one that isn't, as today's `failed` does.
  - `poll` removes a tile from `failed` when it arrives, and records a failure's next time.
  - The worker's own three retries, 2, 4 and 8 s apart, stay as they are within each try.
- **The time** comes from `WallClock`, as the worker's other times do. `want` and `poll` take it
  through `want_at` and `poll_at`, so the tests can give it.

### 2. The client waits after a request that got no answer

Asking again forever needs a limit on the requests offline. Without one, each later try makes
four requests a tile, and 89 tiles' tries would keep the host gate's two requests a second busy
for as long as the app runs, each a DNS lookup and two ledger records.

- **After a request that got no answer**, the client sends no request for a while: 2 s after the
  first, doubling to 30 s at most while they keep failing that way. Any other outcome (a
  response, or a failure after a byte arrived) ends the wait.
- **A load in the wait fails at once** with the last `Unreached` error's text, before the rate
  gate and before any reservation: no request, no ledger record. The worker counts it as an
  attempt, as it counts any `Unreached`. So offline, tiles fail in about 14 s rather than one
  every half second, and the data status names them sooner.
- **Cache hits aren't affected.** The wait is in `Client::request`, which a tile served from the
  cache never reaches.
- **The cap**, 30 s rather than the tiles' 120 s, bounds how long after the network comes back
  the first request goes: at most 30 s, then each tile at its own next time, at most 120 s.

**Another note's test.** m8-region-budget.md's gate 1 test loads again at once after its
`Unreached` failure. In the wait, that load would fail without a request, so the test moves its
clock 2 s on first. Its assertions don't change.

**What doesn't change:** what's fetched online, every request that gets an answer, the budget's
rules, the worker's retries within a try, the terrain streams, and every image.

## Gates (frozen before code)

1. **The worker** (vfs-world's worker tests, through `want_at` and `poll_at`):
   - (a) A tile delivered as `Unreached` at t is counted failing.
     - `want_at` before t + 4 s doesn't queue it. At t + 4 s it queues it, and still counts it
       failing.
     - Delivered as `Unreached` again at t′, its next time is t′ + 8 s.
     - When it arrives, it's resident and the failing count is 0.
   - (b) Consecutive `Unreached` deliveries wait 4, 8, 16, 32, 64, 120 and 120 s:
     `stream::Backoff`'s schedule.
   - (c) A tile delivered as `Http`, `Io`, `RetryAfter`, `RegionBudgetExceeded` or `Invalid` is
     counted failing, and `want_at` an hour later doesn't queue it.
   - (d) `set_region` and `refresh_source` still clear every failure.
2. **The client** (the client tests' fake transport and clock):
   - (a) After an `Unreached` at t, a request at t + 1,999 ms doesn't reach the transport, adds no
     ledger record, and fails as `Unreached` with the first failure's text.
   - (b) At t + 2,000 ms it reaches the transport.
   - (c) Consecutive `Unreached` failures wait 2, 4, 8, 16, 30 and 30 s.
   - (d) A response ends the wait, and so does a failure after a byte arrived (`Http`): the next
     request reaches the transport at once.
   - (e) During the wait, a fresh tile in the cache still loads.
3. **No answer, then online, in one run.** The KJAC `--capture-flight`, with the proxy refusing
   every connection for its first 30 s and then passing them on. Warm terrain, and a vector cache
   that starts empty.
   - The before build loaded 81 of 90 ("The problem, measured").
   - The after build:
     - exits 0 and replays bit for bit;
     - logs "Buildings: 90 of 90 tiles loaded";
     - every reservation in the region's ledger is settled, none left at its ceiling.
4. **Offline, then online, on one cache:** m8-region-budget.md's gate 3, again, with the after
   build.
   - Three 200 s launches offline: the charge stays 0, each launch makes at most 20 requests
     (ledger reservations), and each logs "streamed data missing: buildings".
   - Before this change each launch made 359.
   - Then one launch online: 90 of 90 tiles.
5. **No change online:**
   - the warm KJAC `--capture-flight` on the runtime cache replays bit for bit and leaves its
     ledgers unchanged;
   - six KJAC `--capture-airport` shots are byte-identical before and after, after a warm-up
     capture.
6. **The full `cargo xtask verify`** with fmt and clippy `-D warnings`, and
   `scripts/cloud/cross-check.sh` clean on Windows and macOS.

**Mutations, each to fail a gate:**
- M1, asking again after any failure: gate 1(c).
- M2, no wait in the client: gate 2(a).
- M3, `want` not counting a due tile as failing: gate 1(a).

## Not in this change

- **The pavement load** (m8-pavement.md) still gives up when a tile it needs fails. Asked for
  again, that tile can come back for the buildings, but the pavement stays as it settled.
  (Since taken up for a tile that got no answer: m8-pavement-retry.md.)
- **Other failures stay final**, as today: a response cut off after its first byte, a refused
  budget, a bad tile.
- **Ledgers already spent** (m8-region-budget.md): unchanged.

## Questions for review

1. **`Unreached` only.** Other failures stay final because asking again would charge the budget.
   Should a cut-off response (`Http` with a byte heard) be asked for again a few times more?
2. **The client's wait** is per client, so per stream. There's one vector stream today.

## As run (15 December)

The code is `12b43e45`: `stream::retry_wait` (Backoff's schedule, shared), the worker's `failed`
map with `Again::{At, Never}`, `want_at` and `poll_at`, and the client's `Unanswered` wait. The
before build is `88cb43db`, the after build `12b43e45`, both release.

**Gates 1 and 2** (`cargo test -p vfs-world --lib vector`): 47 passed, 0 failed, 1 ignored. The
new tests are `a_tile_that_got_no_answer_is_asked_for_again_later` (gate 1, (a) to (d)) and
`after_a_request_that_got_no_answer_the_client_waits` (gate 2, (a) to (e)). All of vfs-world
passed (132, 2, 2, 9 and 22, 0 failed); clippy `-D warnings` and fmt clean.
- m8-region-budget.md's gate 1 test moves its clock 2 s on before its second load, as the
  addendum says; its assertions are unchanged, and it passes.

**Mutations,** each run once and reverted (the sources compared byte for byte with copies):

| Mutation | Fails | How |
|---|---|---|
| M1, ask again after any failure | gate 1(c) | "vector HTTP: connection reset: not asked for again", left 1, right 0 |
| M2, no wait in the client | gate 2(a) | its first case |
| M3, a due tile not counted failing | gate 1(a) | "still failing while it's asked for again": 0 against 1 |

**Gate 3, no answer then online:** the after build, the relay refusing for its first 30 s.

| | Before (`88cb43db`, "The problem, measured") | After (`12b43e45`) |
|---|---|---|
| Exit, time | 0, 317 s | 0, 324 s |
| Replay | 3,674 ticks bit for bit | 3,686 ticks bit for bit |
| Tiles failed in the outage | 9 | 90, every one, each once ("Connection refused") |
| The data status | "missing: buildings, 7 tiles", then "still missing: buildings, 9 tiles" | "missing: buildings, 90 tiles" at 27 s, "back: buildings" at 93 s |
| Buildings at the end | 81 of 90 | **90 of 90** |
| The region's ledger | 136 reservations, charged 591,183 | 96 reservations, charged 627,754, unsettled 0 |

- After the change every tile fails in the outage, not 9: once the first request goes
  unanswered, the client's wait fails the rest at once. They all came back about a minute after
  the network did. The status cleared 93 s after launch.
- 627,754 bytes is a clean first load's charge, so nothing was charged twice.

**Gate 4, offline then online, one cache** (empty at the start):

| Launch | Exit, time | Reservations (this launch) | Charged | "streamed data missing: buildings" |
|---|---|---|---|---|
| Offline 1 | 1, 231 s | 9 | 0 | 1 line, 90 tiles |
| Offline 2 | 1, 202 s | 9 | 0 | 1 line, 90 tiles |
| Offline 3 | 1, 202 s | 9 | 0 | 1 line, 90 tiles |
| Online | 0, 347 s | 92 | 627,754 | (none; 90 of 90 tiles loaded, replay bit for bit, no budget lines) |

- Before this change each offline launch made 359 (m8-region-budget.md's gate 3). Nine is what
  the client's wait allows in a launch: 2, 4, 8, 16 and 30 s, then a request every 30 s.
- The first run of this gate was cut off by a restart of the machine after two offline
  launches (9 and 9 reservations, the same). It was run again whole, on a fresh cache; the
  table is the second run.

**Gate 5, no change online:**
- The warm KJAC `--capture-flight` on the runtime cache exited 0 in 325 s and replayed 3,755
  ticks bit for bit. Both ledgers were the same before and after: region-d960bfc2, 92
  reservations, 5,894,988 bytes; region-cee00e77, 92 reservations, 627,754 bytes.
- The six KJAC `--capture-airport` shots, a warm-up with the before build, then before, after,
  before, after: `30aef432 f2a17c9c 4a09c227 927976b6 da0f1255 9988330b` in all five runs, the
  same as m8-region-budget.md's.

**Gate 6:** the full `cargo xtask verify` on `49d0a138` (the code with the handoff on top) exited
0 in 1,190 s: 1,011 passed, 0 failed, 32 ignored. That's two more than `d01b359f`'s 1,009, the two
new tests. `scripts/cloud/cross-check.sh` is clean on Windows and macOS, on the same tree with
only docs added.

**Found, not this change's:** the developer overlay's Buildings line keeps the stream's last
error after every tile has come back: gate 3's after run ends "Buildings: 90 of 90 tiles loaded,
… vector HTTP: io: Connection refused (os error 111)". The worker clears `last_error` only when
the region or the source changes. Before this change a failed tile stayed failed, so the error
was always current; now it can be stale. A follow-up: show it only while a tile is failing.

## Follow-up: the stale last error (gates frozen before code, 15 December)

**The change.** When a tile arrives and no tile is left in `failed`, the worker clears
`last_error`. Until then it keeps the last failure's text, as today.
- `VectorStatus.last_error` then means: the last failure's text, while any tile is still failed.
  The overlay's Buildings line, the capture log's copy of it and the data status all read it.
- `failing` counts the wanted tiles in `failed`, so while it's above 0, `failed` isn't empty and
  the error isn't cleared. The data status, which shows the error only while tiles are failing,
  doesn't change.
- A setup failure (the cache folder or the local pack won't open) sets the error and ends the
  worker before any tile can arrive, so it's never cleared.
- Nothing drawn changes: the line is only printed.

**Gates:**
1. **The worker** (vfs-world's worker tests, through `poll_at`):
   - (a) A tile delivered as `Unreached` sets `last_error`. When it arrives, with no other tile
     in `failed`, `last_error` is `None`.
   - (b) With a second tile failed for good (`Http`), the first tile's arrival leaves
     `last_error` as it was.
2. **The outage run:** gate 3's run, with this build. It ends "Buildings: 90 of 90 tiles loaded",
   with no error text after the counts, and logs "streamed data back: buildings".
3. **The full `cargo xtask verify`** and the cross-check.

**Mutation:** no clearing, which fails gate 1(a).

### The follow-up as run (15 December)

The code is `9caddc44`.
- **Gate 1** passes: `the_last_error_clears_when_no_tile_is_left_failed`, (a) and (b). There are
  48 vector tests, all passing. fmt and clippy `-D warnings` are clean on vfs-world.
  - The test's first run failed on an extra check at the end of (b), not on a gate assertion.
    It read `failing` before a `want`, but the stream counts `failing` only in `want`, so it read
    2. The check now runs after a `want` and reads 1. Gate 1's assertions on `last_error` passed
    in that first run.
- **The mutation** (no clearing) fails gate 1(a): "cleared once no tile is failed". The source
  was restored and compared byte for byte.
- **Gate 2**, the outage run with this build:
  - exit 0 in 324 s, and 3,725 ticks replayed bit for bit;
  - "Buildings: 90 of 90 tiles loaded, 67 drawn (57 far off) in 9.4 MiB, 291 streetlamps, 205653
    trees.", with no error text after the counts (the change's own run ended "… vector HTTP:
    io: Connection refused (os error 111)");
  - "streamed data back: buildings" logged, and the ledger charged 627,754 with nothing
    unsettled.
- **Gate 3:** the full `cargo xtask verify` on `9caddc44` exited 0 in 759 s: 1,012 passed, 0
  failed, 32 ignored, one more than `49d0a138`'s 1,011, the new test. The cross-check is clean on
  Windows and macOS, rechecking vfs-world and every crate that depends on it.

So the follow-up's three gates pass, and its mutation fails.

## Review polish: Antigravity's two findings (gates frozen before code, 15 December)

Antigravity approved the change (bus `703061ec`) with two non-blocking findings, both read
against the code and both real.

1. **The worker's inner retry count outlives the tile's delivery.** `run()` keeps
   `retries[(epoch, key)] = (attempt, until)` for the inner tries (2, 4 and 8 s, then the
   failure is delivered). Only the loop's `retain` drops an entry, when its tile is no longer
   wanted, and it runs only while the worker waits for work.
   - A delivered failure leaves `wanted` at the next `want_at` until it's due again (4 s at
     least). Normally the worker's wait sees it gone and drops the entry.
   - If the worker is in one slow load of another tile through that whole window (a connect
     timeout, a big tile), it never sees the tile gone. The tile is back in `wanted` when it
     looks, so the entry survives with `attempt` 4.
   - That tile's next try then gets one inner attempt instead of four. `attempt` is a `u8`
     added to without a check, so every such try adds one, and a debug build would panic
     after about 250.
2. **`Client::refresh_source` leaves the wait in place.** An explicit refresh (a newer planet
   accepted) clears the generation and its checks but not `unanswered`. So during a wait of up
   to 30 s the refresh's first request fails at once, as the last one did, with no request made.

**The change:**
1. **The worker.** The decision after a load moves out of `run()` into a function of the
   retries map, the load's result and the time, with no other change to the schedule.
   - It returns when to try again, or that the result goes out.
   - When the result goes out, success or a final failure, the tile's entry is removed.
   - `attempt` is added to with `saturating_add`.
   - `run()` calls it where the code is today. `retain` stays as it is, for tiles no longer
     wanted.
2. **The client.** `refresh_source` also clears `unanswered`. The refresh's requests go out at
   once. If they get no answer, the wait starts again from 2 s. A refresh is rare: once per
   newer planet, which a response must have reported.

**What doesn't change:**
- a tile's inner schedule from its first failure: 2, 4 and 8 s, then delivered;
- `Deferred` (the rate gate) and `RetryAfter`, as today;
- the outer schedule (`stream::retry_wait`), the client's wait outside a refresh, and every
  ledger record.

**Gates:**
1. **The worker's decision** (vfs-world's worker tests, called directly):
   - (a) A tile that gets no answer four times in a row is held 2, 4 and 8 s from each failure,
     then goes out.
   - (b) After it went out, its next failure is held 2 s again, not sent out. No `retain` runs
     between the two.
   - (c) `Deferred(until)` holds until `until` and keeps the count. `RetryAfter(until)` holds
     until the later of the backoff and `until`.
   - (d) 300 failures in a row, with nothing else between them, don't panic in the test build,
     and every fourth goes out.
   - (e) A success after two failures goes out and removes the entry.
2. **The client** (vfs-world's client tests):
   - After a request that got no answer, `refresh_source()` lets the next load's request reach
     the transport at once.
   - Without the refresh, a load in the wait still fails with no request (gate 2(a), unchanged).
3. **The full `cargo xtask verify`** and the cross-check.

No app run: a run with no slow load during a failed tile's wait, and no refresh, makes the same
requests as before. Gate 3's run can't make that window happen on cue.

**Mutations:**
- M1, the entry not removed when the result goes out: fails gate 1(b).
- M2, `refresh_source` not clearing the wait: fails gate 2.

### The review polish as run (15 December)

The gates are `694494c9` and the code `0888fbcf`: `after_load` and the `Retries` map in
worker.rs, and the clearing in `Client::refresh_source`.
- **Gate 1** passes: `the_inner_tries_end_when_the_result_goes_out`, (a) to (e).
- **Gate 2** passes: `a_refresh_ends_the_wait`. Gate 2(a)'s test,
  `after_a_request_that_got_no_answer_the_client_waits`, is unchanged and passes.
- There are 50 vector tests, all passing. fmt and clippy `-D warnings` are clean on vfs-world.
- **Mutations,** each run once and reverted (the sources compared byte for byte with copies):
  - M1, no removal, fails gate 1(b): "held 2 s again", left `None`, right `Some(1022000)`;
  - M2, no clearing, fails gate 2: the load after the refresh fails as `Unreached`.
- **Gate 3:** the full `cargo xtask verify` on `0888fbcf` exited 0 in 777 s: 1,097 passed, 0
  failed, 50 ignored. That's two more than the lane before it (`668afa22`, 1,095), the two new
  tests. The cross-check is clean on Windows and macOS, rechecking vfs-world and every crate
  that depends on it.

So the polish's three gates pass, and both mutations fail.
