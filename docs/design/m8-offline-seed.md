# M8: a bundled KJAC seed for the offline first run

**Status: the user chose option 1 (16 December, 16:01 UTC), and Antigravity approved the note
(bus `8cdc91ef`), so step 1's code starts.** Gate 3 was restated before any code, on Antigravity's
pre-code note (`7b69c86b`). It's the lead's. It follows m8-package.md, "The offline first run,
measured", option 1, which is recommended there. Step 1's code lands only once Antigravity
approves it.

## The problem

The exit gate's offline item fails today. On a fresh account with no network, the first launch
can't start a flight at KJAC (m8-package.md, row 1):
- the start is 3 NM before runway 19's threshold, about 6.5 km from the field;
- `may_start` needs the terrain under the aircraft to be ready: a zoom 14 elevation tile, or a
  pavement patch;
- the bundle holds no elevation.

The window would show "loading terrain" for good, and a capture exits 1 after 203 s.

A 24.1 MiB seed (set G) made the first offline flight fly as a warm second launch does: terrain
ready at 24.2 s, the kit, the river, trees and all 90 building tiles, with only imagery missing.

## The change, in two steps

**Step 1: elevation and land cover.** Both sources never change once published: Terrarium's tiles
and WorldCover 2021's blocks.
- So a seed of them can sit beside the cache as a read-only layer, with no freshness to manage
  and nothing to count.
- That's set F with G's land cover: about 23.3 MiB.
- On its own it gives the offline first flight the terrain's shape, its tree and water classes,
  and the kit. It has no buildings beyond the kit.

**Step 2: buildings,** in a later amendment with its own gates. The vector tiles do change: each
planet has a generation, and the cache keeps a journal, region ledgers and each tile's HTTP
policy. A seed of them needs its own design (below, "Step 2, sketched"). It adds about 0.9 MiB.

Step 1 is enough for the exit gate's item 2 as written: "a flight can start at KJAC and be
flown", with a notice for what's missing. Step 2 makes the first offline flight look like the
second.

## Step 1: what the seed holds

The seed is defined by a recipe, not by the files of a run.
- **Elevation, zooms 10 to 13:** every Terrarium tile within these distances of KJAC's
  reference point:
  - zoom 13 within 12 km;
  - zoom 12 within 25 km;
  - zoom 11 within 50 km;
  - zoom 10 within 100 km.
  (Set D's, as measured.)
- **Elevation, zoom 14:** every tile within 2 km of the promised paths (below).
- **The neighbour rule.** Every zoom 14 tile that a promised path crosses has its eight
  neighbours in the seed.
  - The recording check (`replay_identity`) pins the 3×3 zoom 14 tiles around each contact
    tile (m8-capture-fail-closed.md, gate 3).
  - At KJAC a zoom 14 tile is about 1.8 km across, so the 2 km band holds them. The rule is
    checked, not assumed.
- **Land cover:** WorldCover's header for each 3° square the seed touches, and every block that
  the land cover tiles at `CLASS_ZOOM` (13) over the zoom 13 area read. The builder finds them
  with the same code the app uses (`build_tile` over a source that records what it reads).
- **The promised paths:** the approach start for each of KJAC's runway ends (3 NM before the
  threshold, on the slope), through both thresholds, to the other end's approach start. That's
  set F's line. The on-runway and cold-and-dark starts lie on it.

Nothing else: no imagery (its storage terms are unconfirmed, `imagery.rs`), no snow maps, no
METAR.

## Step 1: how it's built and shipped

- **Not in git.** A committed manifest, `crates/vfs-world/data/seed/KJAC/manifest.json`, lists
  each file: its path under the seed, its source URL (and byte range for a WorldCover block), its
  size and its SHA-256. It's a few tens of kilobytes.
- **`cargo xtask seed KJAC`** computes the recipe's file list and writes the manifest.
  - It fetches each file, or takes it from a cache given with `--from`.
  - It refuses to write a manifest whose list differs from the recipe's.
- **`cargo xtask package`** builds the seed from the manifest. It fetches each file, or takes it
  from `--seed-from`. Each file must match its hash, or packaging fails. The seed lands in the
  layout at:
  - `data/seed/terrarium/<z>/<x>/<y>`;
  - `data/seed/worldcover/v200/<square>/<name>`.

  These are the cache's own relative paths, so a seed file and a cache file have the same name.
- **The package's file list** (m8-package.md, gate 1) gains the seed's files, from the manifest.
- **Licensing,** to confirm in the code's commit, file by file against the manifest:
  - **Terrarium:** attribution only (tilezen/joerd's `docs/attribution.md`).
    - At KJAC the tiles draw on the US sources: 3DEP (formerly NED), SRTM and GMTED2010 from the
      USGS, and NOAA's ETOPO1 at the coarsest zooms.
    - Their lines are already in `stream::ATTRIBUTION` and NOTICE.md.
    - The commit checks joerd's coverage for the seed's extent.
  - **WorldCover:** CC BY 4.0. Its blocks ship as they came, unmodified, credited as now.
  - NOTICE.md gains a line saying the bundle carries this seed, with its extent.

## Step 1: how it's read

- **Elevation** (`stream::fetch`): the cache first, as now. On a miss, the seed. Only then the
  network.
  - A seed hit is returned as a cache hit is: nothing is written to the cache, and the cache
    budget counts nothing.
  - `terrarium(cache_root)` gains the seed root: `terrarium(cache_root, seed_root)`.
- **Land cover** (`WorldCover::cached`): the same order, for headers, `absent` markers and blocks.
  - `forget_file`, which drops a damaged cached file, never touches the seed.
  - A damaged seed file is read past: the network is asked, as for a miss. A warning naming the
    file is logged once.
- **The seed root** is `Locations::data` + `seed` when that folder exists, and `None` otherwise.
  So a checkout without one runs exactly as now. The log's `locations` line names the seed
  root, or "no seed".
- **A run shows the seed was read.** Elevation and land cover each log their first seed hit
  once, at info level: "elevation: read from the seed (<path>)" and "land cover: read from the
  seed (<path>)". (Added with gate 3's clarification, below.)
- **Nothing is written into the seed,** which is inside the layout (m8-package.md, gate 2).
- **Cache clearing** (`cache::clear`) never touches the seed: it's outside the cache root.

**What doesn't change:**
- every source's order with a warm cache: a cache hit never looks at the seed;
- imagery, snow, METAR and the vector tiles;
- `may_start`, the kit, the replay and its identity;
- a checkout's runs, which have no seed.

**The notice.** Offline, the data status already reports imagery (and buildings, before step 2)
as missing (m8-data-status.md). The UI's notice is Antigravity's. Nothing new is needed for the
seed.

## Gates (frozen before code)

1. **The recipe** (an xtask test, no network):
   - The tile list computed from the recipe equals the committed manifest's list, path for
     path.
   - The neighbour rule holds: for each promised path, every zoom 14 tile it crosses has all
     eight neighbours in the list.
   - The list holds every zoom 10 to 13 tile within its distance, and no tile beyond the
     largest distance plus one tile.
2. **The readers** (vfs-world tests, with temporary cache and seed folders, no network):
   - (a) A tile in the seed and not in the cache is read from the seed. Nothing is written to
     the cache, and the budget counts nothing.
   - (b) A tile in both is read from the cache.
   - (c) A tile in neither is fetched, as now. The test's transport sees the request.
   - (d) Land cover: (a) to (c) for a header, an `absent` marker and a block. `forget` removes
     the cache's copy and leaves the seed's.
   - (e) A damaged seed file is read past, to the network, with one warning.
   - (f) With no seed root, every existing stream and land cover test passes unchanged.
3. **The package:**
   - `cargo xtask package` with `--seed-from` a warm cache builds the seed, every file's hash
     matching the manifest. A file changed by one byte fails packaging.
   - m8-package.md's gate 2 holds with the seed in the layout:
     - nothing is created or opened for writing inside it;
     - `package-check.py` finds under `data/seed/` exactly the files the manifest lists, each
       matching its hash. Gate 1's recipe check is what makes that list complete and minimal.
   - Gate 4's offline runs read from the seed layer: each run's log has both first-hit lines,
     elevation's and land cover's.
   - *Clarified before code (15 December), on Antigravity's pre-code note (bus `8cdc91ef`).* This
     gate used to ask that every seed file be opened over the gate's runs. A straight-in approach
     needn't touch every corner of the 100 km zoom 10 ring, or every neighbour tile of the
     zoom 14 corridor, so that check would fail when nothing is wrong.
4. **The offline first run** (Linux, lavapipe, `env -i` with a fresh `HOME`, `unshare -n`), on
   the packaged tree copied outside the checkout:
   - (a) `--capture-flight` (runway 19's approach): exit 0, the kit placed, replayed bit for
     bit.
   - (b) The same with `--runway 01`: exit 0, replayed bit for bit.
   - (c) `--capture-airport --airport KJAC`: exit 0, with the terrain standing round the field.
     m8-capture-fail-closed.md's checks pass, so it isn't row 2's plateau.
   - (d) The log names the seed root. The data status reports imagery and buildings missing,
     and not elevation or land cover.
   - (e) Without the seed (the folder removed), (a) fails as row 1 did: exit 1, "terrain under
     the start never arrived".
5. **No change with a warm cache:** a `--capture-flight` online with a warm cache, with and
   without the seed in the layout. The shots are byte-identical, after a warm-up. Under strace,
   no seed file is opened.
6. **Online with an empty cache:** a `--capture-flight` with the seed exits 0.
   - It downloads no Terrarium tile that the seed holds. The cache holds none of the seed's
     files afterwards.
   - The bytes downloaded are recorded against m8-package.md's row 3 (158 MB of elevation).
   - It's measured, not gated, beyond the exit code and those two checks. A cold run's release
     time moves the flight path, so its shots aren't compared.
7. **The full `cargo xtask verify`** and `scripts/cloud/cross-check.sh`.

**Mutations:**
- The seed not consulted fails gates 2(a) and 4(a).
- The seed read before the cache fails gate 2(b).
- A seed hit written to the cache fails gates 2(a) and 6.

## Step 1 as run

### A prediction for gate 4(d), committed before any gate 4 run (16 December)

Gate 4(d) asks that the data status report imagery and buildings missing "and not elevation or
land cover". Reading the code before the runs, I expect the "not elevation" part to fail as
written, and record that here so the result can't be read after the fact:
- `ElevationStream::want` counts a failing tile at every zoom it's asked for up to 14. The
  terrain asks for each drawn node's tile and its eight neighbours, from zoom 2 up.
- The seed holds zooms 10 to 14 only, inside its rings and band, so offline the coarse tiles
  (zooms 2 to 9) and the tiles past the rings and band keep failing. The data status names a
  source missing after 10 s of continuous failing.
- So elevation will most likely be named missing, while the flight still flies: `may_start`
  needs only the zoom 14 tile under the start, which the seed holds.
- Land cover is asked for at zoom 13 only, for nodes drawn at zoom 13 or finer. Those are near
  the aircraft, so I expect them inside the seed's 12 km and land cover not to be named, though a
  long view down the approach could reach past it.

If 4(d) fails this way, I won't change the gate or the code to pass it. The as-run will record
the data status lines, and a ruling goes to Antigravity: whether 4(d) should read "elevation
beyond the seed" missing (as the exit gate's own wording expects for data outside the bundle),
or whether the status should stop counting tiles that coarser or seeded ones stand in for.

## Step 2, sketched (its own amendment, with frozen gates, before its code)

The vector tiles come through `VectorStream`, whose public source is a `Client` over a `Disk`
cache. That cache has the planet's generation metadata, a journal, region ledgers and each
tile's HTTP policy. The stream can also read a local pack (`VectorConfig::Local`: a manifest
with the generation, the attribution, and each tile's SHA-256). So the likely design:
- the seed ships the KJAC region's tiles as a local pack, of one generation;
- the public client falls back to it only for a tile that got no answer (`Unreached`) and isn't
  in the cache;
- the cache and the network win whenever they answer, so online the planet's newest generation
  replaces it, as a newer planet does today.

To settle before its gates:
- **OpenFreeMap's terms** on redistributing its tiles in a bundle;
- **The ODbL's share-alike** for a shipped extract of OSM, handled as the bundled KJAC pavement
  already is (NOTICE.md);
- the generation mismatch: a seeded tile of an older planet beside cached tiles of a newer one,
  in one region;
- how the fallback meets m8-vector-retry.md's asking again.

## Not in this change

- A seed for any other airport. The recipe takes an airport, but only KJAC is promised.
- Imagery, ever, until its storage terms are confirmed.
- Changing the exit gate (option 2) or the start (option 3).
- The UI's notice, which is Antigravity's.

## Questions for review

1. **A read-only layer rather than copying into the cache on first run.**
   - Copying would let the readers stay as they are, but it writes 23 MiB on first launch. It
     would also put the seed under the cache's budget and eviction, so a later offline launch
     could lose it.
   - The layer adds a second lookup on each miss, a stat in a folder that's usually absent.
   - Is the layer the right call?
2. **Fetching the seed at package time,** from a committed manifest with hashes, rather than
   committing 23 MiB of tiles. That makes packaging need the network, or a warm cache with
   `--seed-from`. Is that acceptable for the release step?
3. **The promised paths:** both runway ends' approach starts, both thresholds, and the starts on
   the runway and cold and dark. Should a seed also promise a circuit, so a first offline flight
   can go round once?
