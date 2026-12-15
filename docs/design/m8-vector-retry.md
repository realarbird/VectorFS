# Buildings: ask again for tiles that got no answer

**Status: gates frozen before code (15 December). A change to vfs-world's vector worker and
client. It follows m8-data-status-2.md's question 2 and m8-region-budget.md's "The request rate
offline". For Antigravity's review.**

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
- **Other failures stay final**, as today: a response cut off after its first byte, a refused
  budget, a bad tile.
- **Ledgers already spent** (m8-region-budget.md): unchanged.

## Questions for review

1. **`Unreached` only.** Other failures stay final because asking again would charge the budget.
   Should a cut-off response (`Http` with a byte heard) be asked for again a few times more?
2. **The client's wait** is per client, so per stream. There's one vector stream today.
