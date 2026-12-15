# Buildings' region budget: a request that got no answer costs nothing

**Status: gates frozen before code (14 December, `4e97b3dd`), the code (`88cb43db`), and all six
gates passed (15 December, "As run"). A bug fix in vfs-world's vector client, found while running
data status slice 2 (m8-data-status-2.md). For Antigravity's review.**

## The problem, measured

Each airport's buildings come from a region of vector tiles, with a download budget kept in a
ledger on disk (openfreemap-vectors.md): 50,000,000 bytes and 3,000 tile keys, for good.
"Reopening it or changing source generations never resets that ledger." Every request reserves
its input ceiling first: 64 KiB for metadata, 2 MiB for a tile. A response received in full is
settled at its wire length. Anything else keeps the whole reservation: "Conservative charging can
end a chunked-response region early; it must not undercount it."

That includes a request that never reached the server. Offline, every tile attempt asks first for
the metadata, which fails at the DNS lookup. Each failure keeps its 64 KiB. KJAC's offline first
run, measured with the lane's build (`2a2d5bf6`), on one cache folder:

| Launch | Each 200 s offline | Ledger after it | Tiles' errors |
|---|---|---|---|
| 1 | 359 metadata requests, none answered | 23.5 MB, 47.1% | 89 × DNS lookup failed |
| 2 | 359 more | 47.1 MB, 94.1% | 89 × DNS lookup failed |
| 3 | 44 more, then the budget's gone | 49.9 MB, 99.9% | 83 × "region download budget exceeded", 7 × DNS |
| 4, **online** | — | unchanged | **90 × "region download budget exceeded"** |

The fourth launch had a network. Its terrain arrived, and it flew and replayed bit for bit. But
it loaded **0 of 90 building tiles**, and it never will at KJAC from that cache. The exit gate's
item 2 is an offline first run. A user who tries it for 10 minutes, or three times, then goes
online, has no buildings at their home airport for good. Clearing the cache is the only way back.

## The change

**A request that got no response charges nothing.** If a request fails before any byte of a
response arrives, nothing was downloaded. Its reservation is settled at 0 bytes. Every other
failure keeps its whole reservation, as today.

- **Knowing that nothing arrived.** The error alone can't say. A DNS failure is a plain `Io`
  error, the same as a connection reset halfway through a response. So the HTTP transport's agent
  is built with ureq's default connector chain plus one more link. That link wraps each connection
  and notes when any response byte arrives (`await_input` made progress). It's reset before each
  request. Pooled connections keep the wrapper, so they're counted too.
  - If the request fails and nothing arrived, the transport returns a new
    `VectorError::Unreached`. It displays as `vector HTTP: ...`, as today's `Http` does, so the
    log doesn't change.
  - TLS is set up inside the connector chain, before the new link. So a failed handshake also
    returns `Unreached`. An HTTP proxy's own reply to CONNECT doesn't count either.
- **`Client::request`** settles an `Unreached` failure's reservation at 0, then returns the error.
- **The worker** retries `Unreached` as it does `Http`: three times, 2, 4 and 8 s apart.
- The ledger still records each request: a reservation, and its settlement at 0. That's about
  95 bytes per request, 34 KB per 200 s offline (see "Not in this change").

**What doesn't change:** what's fetched or when, what a request that got any answer costs,
the budget's limits, and every image.

## Gates (frozen before code)

1. **The client** (vfs-world, the client tests' fake transport, which can now fail a request as
   `Unreached` or as `Http`):
   - An `Unreached` metadata failure leaves the ledger's charge at 0. The ledger holds one
     reservation and one settlement at 0.
   - The next request is answered: the charge is exactly the metadata's and the tile's wire
     bytes, as if the failure never happened.
   - An `Http` failure (something arrived) still charges the full 64 KiB.
2. **The transport** (vfs-world, the real ureq agent against a local plain-HTTP listener, not
   OpenFreeMap; the approved-URL check is for `Http::get`, so these call the agent's request path
   directly):
   - A port with no listener (connection refused): `Unreached`.
   - A listener that accepts and closes without a byte: `Unreached`.
   - A listener that sends `HTTP/1.1 2` and closes: `Http`, not `Unreached`.
   - A listener that answers `200` with a 5-byte body: the body, with 5 wire bytes.
3. **Offline, then online** (the after build, KJAC `--capture-flight`, one cache folder, as the
   table above):
   - Three 200 s launches offline: the ledger's charge stays 0, and its record count is recorded.
   - Then one launch online: buildings load, all 90 tiles, with no "region download budget
     exceeded" line.
4. **Online, warm:** the KJAC `--capture-flight` on the runtime cache replays bit for bit, and its
   ledger's charge grows by no more than the before build's on the same run.
5. **No image changes:** six KJAC `--capture-airport` shots, byte-identical before and after, after
   a warm-up capture.
6. **The full `cargo xtask verify`** with fmt and clippy `-D warnings`, and
   `scripts/cloud/cross-check.sh` clean on Windows and macOS.

**Mutations, each to fail a gate:**
- M1, every transport failure settled at 0: gate 2's third case, which must not be `Unreached`.
  (Gate 2 calls the classification, so M1 settles every failure by classifying every failure
  `Unreached`.)
- M2, `Unreached` not settled (today's charge): gate 1's first case.

## As run (14 and 15 December)

The code is `88cb43db`. Before is the lane's build at `2a2d5bf6` (slice 2's code), after is
`88cb43db`, both release builds; the commits between them change docs alone. All gates passed,
and each mutation failed its gate.

1. **The client:** `a_request_that_got_no_response_charges_the_ledger_nothing` passes.
   - The `Unreached` run's ledger holds one reservation of 64 KiB and its settlement at 0, and
     its charge is 0.
   - The gate's wording counts one metadata request, but a cold load makes two (the
     generation's, then the latest-planet check), then the tile. So "as if the failure never
     happened" is checked against a clean run on the same replies: the next load's charge equals
     the clean run's, which is 2 × the metadata's wire bytes + the tile's.
   - The `Http` run charges the full 64 KiB.
2. **The transport:** `the_agent_tells_a_request_that_got_no_response` passes, on all four
   listeners. The vector module's tests: 45 passed, 0 failed, 1 ignored.
3. **Offline, then online**, on one new cache folder:

   | Launch | Exit, time | Ledger after it | Tiles' errors |
   |---|---|---|---|
   | 1, offline | 1, 202 s | 718 records, 359 reservations, **charged 0** | 89 × DNS lookup failed |
   | 2, offline | 1, 202 s | 1,436 records, 718 reservations, **charged 0** | 89 × DNS lookup failed |
   | 3, offline | 1, 202 s | 2,150 records, 1,075 reservations, **charged 0** | 87 × DNS lookup failed |
   | 4, online | 0, 298 s | 2,334 records, 1,167 reservations, charged 627,754 | none |

   - The fourth launch logged "Buildings: 90 of 90 tiles loaded", and no "region download budget
     exceeded" line.
   - Its 627,754 bytes over 92 requests is exactly what the runtime cache's own ledger for the
     same region (`region-cee00e77`) charged for its first load, which had never been offline.
   - Launch 3's two missing tile errors were still in their retries when the 200 s ran out.
   - The ledger file is 97,003 bytes after the four launches, about 83 bytes a request, a little
     under the estimate above.
4. **Online, warm**, on the runtime cache:
   - Before: exit 0, replayed 3,788 ticks to the same state, bit for bit, charge +0.
   - After: exit 0, replayed 3,754 ticks bit for bit, charge +0.
   - Both ledgers in that cache (`region-d960bfc2` at 5,894,988 and `region-cee00e77` at
     627,754, 92 reservations each) were unchanged by both runs. Their tiles were all cached,
     so neither build sent a request: on a warm cache the gate can show only that nothing
     regressed. Gate 3's fourth launch is where a charge was compared.
   - The first try of this gate's script stopped on the cache's two ledgers (its arithmetic
     expected one). It was rerun, summing them, before and after in turn.
5. **No image changes:** the six KJAC `--capture-airport` shots hash `30aef432 f2a17c9c 4a09c227
   927976b6 da0f1255 9988330b` (first 8 hex digits) in all five runs: the warm-up, before twice
   and after twice.
6. **The full verify** on the lane head `d01b359f` (the code plus a docs commit): exit 0 in 1,213 s,
   1,009 passed, 0 failed, 32 ignored, with fmt and clippy `-D warnings`.
   `scripts/cloud/cross-check.sh` is clean on Windows and macOS.

**Mutations**, each run once and the source restored and checked with `cmp`:
- M1 (every failure classified `Unreached`): gate 2 failed on its third case, the listener that
  sends part of a status line.
- M2 (`Unreached` not settled): gate 1 failed on its first case, left 65536, right 0.

fmt and clippy `-D warnings` are clean on vfs-world.

## Not in this change

- **Ledgers already spent.** A ledger an offline run has already charged stays charged. Nobody
  outside this project runs the app yet, so only development caches have them. Clearing the
  cache clears them.
- **The request rate offline.** Offline, the client asks for the metadata about twice a second
  (the host gate's 500 ms), once per tile attempt. Each attempt now costs nothing from the budget,
  but adds two records to the ledger. The ledger is read whole, up to 8 MiB, which this would fill
  after about 13 hours offline in all. A backoff on the metadata after a failure would end both.
  That's its own change, with the retries of failed building tiles (m8-data-status-2.md, "Not in
  this change").
- **The design note's rule.** openfreemap-vectors.md says to include failed attempts in the
  ledger, and this keeps them there, at what they downloaded. If the review agrees, that note
  gains a line saying so.

## Questions for review

1. **"Nothing arrived" as the test for charging 0.** It's exact for what we download from the
   server. The request we sent, a few hundred bytes, was never charged, as today.
2. **A new error variant** rather than a flag beside `Http`. It keeps the retry rules and the
   pavement's "unavailable" reading unchanged (`Missing::of`'s catch-all).
