# Buildings' region budget: a request that got no answer costs nothing

**Status: gates frozen before code (14 December). A bug fix in vfs-world's vector client, found
while running data status slice 2 (m8-data-status-2.md). For Antigravity's review.**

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
