# M8: a bundled KJAC seed for the offline first run

**Status: the user chose option 1 (16 December, 16:01 UTC), and Antigravity approved the note
(bus `8cdc91ef`), so step 1's code starts.** Gate 3 was restated before any code, on Antigravity's
pre-code note (`7b69c86b`). It's the lead's. It follows m8-package.md, "The offline first run,
measured", option 1, which is recommended there. Step 1's code lands only once Antigravity
approves it.

**Step 1's code is `160766dd` (16 December), with "Step 1 as run" below.** Gates 1, 2, 4(a) to
(c) and (e), 6 and 7 pass, and the three mutations are caught. Gate 3 passes for the seed, but
`package-check.py` fails on the app log's folder, which predates the seed. 4(d) and 5 fail as
written, 4(d) as predicted before the runs. Four rulings are asked of Antigravity, with the code's
review (bus `9a98066d`).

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
**Set aside on 16 December:** OpenFreeMap's terms don't cover shipping its tiles, and the user
chose no buildings in the seed for now (below, "The user's choice").

Step 1 is enough for the exit gate's item 2 as written: "a flight can start at KJAC and be
flown", with a notice for what's missing. Step 2 would have made the first offline flight look
like the second.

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

**The notice.** Offline, the data status already reports imagery and buildings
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

### The code

`160766dd` is the code. `3cffd16b` makes packaging say where the seed's files came from. The
gate script, `scripts/cloud/seed-check.py`, lands with this as-run.
- **The readers.** `seed.rs` holds the read-only layer. Its first hit logs once at info, and a
  damaged file warns once and is passed over. `stream::load` and `WorldCover`'s header and block
  reads go cache, then seed, then network. `forget` and the cache's budget never see the seed.
- **The recipe.** `seed/recipe.rs`, with the promised paths, the rings and the band.
  - A tile is "within" a distance when its nearest point is. Gate 1 asks for every tile within
    the distance, so that reading keeps the ring whole.
  - Land cover's blocks are found by `build_tile` over a source that records what it reads, as
    the note says.
- **The tools.** `cargo xtask seed KJAC [--from DIR]` writes the manifest. `cargo xtask package
  [--seed-from DIR]` builds `data/seed` and checks every file against the manifest.
- **The app.** `Locations::seed()`, and the locations line names "seed <path>" or "no seed".
- **The manifest.** 278 files, 26.3 MiB:
  - 255 Terrarium tiles: zoom 10 54, zoom 11 56, zoom 12 54, zoom 13 52 and zoom 14 39;
  - N42W111's header, also kept beside the manifest, so gate 1's test can work out the blocks
    without the network;
  - 22 blocks.

**Size, against the note.** The note said about 23.3 MiB (set F with G's land cover). The recipe
gives 26.3 MiB. The difference is the nearest-point reading above: it puts 216 tiles in the rings.
Reading by the tile's centre gives 148 and about 19.1 MiB, but leaves out tiles whose nearer
part is inside the distance. Set F's 231 tiles came from a measure that wasn't recorded. I kept
the nearest-point reading. It's a question for review, below.

**Licensing.** joerd's `docs/data-sources.md` says that at zooms 10 to 15 over US land the tiles
are built from SRTM and NED (now 3DEP), with ETOPO1 used for the ocean only. So every seed tile,
all of them over land within 100 km of KJAC, draws on the USGS sources already credited in
`stream::ATTRIBUTION` and NOTICE.md. NOTICE.md had no WorldCover line, though the app streams it.
It gains one (CC BY 4.0), and a line for the seed with its extent and the manifest's path.

### Gates

All runs are of `3cffd16b`'s code, packaged outside the checkout with the seed fetched.

1. **Passes.** `gate_1_the_manifest_is_the_recipe_s_list`, `gate_1_the_neighbour_rule_holds`
   (each path sampled every 5 m) and `gate_1_the_rings_are_whole_and_go_no_further` (haversine
   from each tile's centre).
2. **Passes.** The 13 new tests, (a) to (e), in `stream/seed_tests.rs` and
   `landcover/tests.rs`. For (f), every existing vfs-world test passes unchanged: 152 passed,
   6 ignored.
3. **The package.**
   - **Passes.** `--seed-from` a warm cache (gate 5's `HOME`): 278 files, 238 from the cache and
     40 fetched, each matching its manifest entry. The seed tree is identical to the fetched
     one's. With one byte changed in `terrarium/14/3154/5978`, packaging exits 1 ("seed file
     terrarium/14/3154/5978 from … doesn't match KJAC's manifest") and writes no tree.
   - **The seed's part passes.** `package-check.py` on the Linux, macOS and Windows trees (the
     two others built with `--stand-in`):
     - gate 1 passes for each: `data/seed` holds the manifest's 278 files exactly, each matching;
     - gate 2: both runs exit 0, nothing under the checkout or the storage root is looked at, and
       nothing is created or opened for writing inside the tree. 11 of 11 data and assets files
       are opened, the seed aside, and 195 of the seed's 278 (counted, as clarified);
     - gates 3 and 4 pass.
   - **But `package-check.py` reports FAILED,** on m8-package.md's gate 2: "5 paths written
     elsewhere". They are all the app's log: `mkdir HOME/.local`, `.local/state`,
     `.local/state/vectorfs`, and the two runs' `vectorfs-*.log` there.
     - That folder is m8-app-log.md's (`fe1f7507`, on the lane), and every packaged run writes
       there since. m8-package.md's gate 2 allows only `OUT`, `HOME/.cache/vectorfs` and mesa's
       shader cache. So the check fails on the lane from `fe1f7507` on, seed or no seed. The app
       log's own gate 7 checked its folder directly and didn't run `package-check.py`.
     - I haven't changed the allowed list: it's another note's frozen gate. A ruling is asked
       below.
   - **A disclosed change to `package-check.py`'s locations check.** The script compares the
     whole `locations` line. This change adds "seed <path>" to it, and I also added "config …",
     which the line has carried since `aa9de3f7` (the settings), so the check was already stale.
     The gate's wording, `Portable` with `data` and `assets` inside and the cache under `HOME`, is
     checked as before.
   - **Passes.** The offline runs' logs (4(a) to 4(c)) each have both first-hit lines.
4. **The offline first run.**
   - (a) **Passes.** Exit 0 in 284 s: terrain ready after 64.4 s, the kit 7 of 7, and "replayed
     3705 ticks to the same state, bit for bit".
   - (b) **Passes.** Exit 0 in 296 s: terrain ready after 67.6 s, 3695 ticks bit for bit.
   - (c) **Passes.** Exit 0 in 192 s, with its fail-closed checks. The shots show the mountains
     standing round the field, land cover and the kit, not row 2's plateau.
   - (d) **Fails as written, as predicted.** Each log names the seed root. Imagery and buildings
     are named missing, and land cover isn't. But elevation is named missing too, in all three
     runs: 892, 945 and 881 tiles at first.
     - These are tiles the seed doesn't hold. Gate 6's online run gives their shape: it fetched
       1,192 Terrarium tiles beyond the seed, 516 at zooms 2 to 9 (41.0 MB) and 676 at zooms
       10 to 14 (70.7 MB), the far view past the rings and the band. So a seed with zooms 2 to 9
       added would still leave elevation named.
     - The flight flies regardless: `may_start` needs only the zoom 14 tile under the start.
   - (e) **Passes.** Without the seed: exit 1 in 202 s, "terrain under the start never arrived;
     KJAC's kit was never placed (0 of 7 structures)". No first-hit lines. Elevation (1,191
     tiles), imagery, land cover (3) and buildings are named missing.
5. **Fails as written, on two counts.** In neither is the seed read before the cache.
   - **The shots.** All 11 differ between the runs without and with the seed. But all 11 also
     differ in the control, two runs without the seed. Online, `--capture-flight`'s release time
     varies (3667, 3717 and 3668 ticks replayed), so the comparison can't see the seed.
   - **The strace.** 74 calls name a path under the seed. 56 are lookups that found nothing. 9
     opened a seed file (6 at zoom 12, 3 at zoom 10), with one call on each opened file. Each open
     came after a miss on the same path in the cache, in the same thread. None of the 9 is in the
     cache afterwards. The warm-up flew a slightly different path, so the cache wasn't warm for
     those 9.
   - **5b, measured, not the gate.** The same with `--capture-airport`, which is byte-exact run
     to run since `5cd21409`. All 6 shots are identical, without and with the seed, and in the
     control. 101 seed lookups, all after a cache miss, and none found a file. No first-hit line.
6. **Passes.** Exit 0 in 303 s: terrain ready after 67.3 s, both first-hit lines. The cache holds
   1,285 files, none of them the seed's.
   - The bytes, against m8-package.md's row 3: `terrarium` 1,192 files and 111.8 MB, against
     1,708 tiles and 158 MB without the seed. `openfreemap` 93 files and 0.9 MB. No WorldCover
     file was downloaded: the seed held all it needed.
7. **Passes.** The full verify of `52924a2e` (the as-run's commit `363945b6` with main's
   `981160b3` merged in; the code is `3cffd16b`'s), in a side worktree: 80 results, 1,147 passed,
   0 failed, 50 ignored, exit 0, in 16 minutes. `scripts/cloud/cross-check.sh`: clean for
   `x86_64-pc-windows-msvc` and `aarch64-apple-darwin`.

**Mutations,** each applied, its tests run, and then restored (`git checkout`); the tree was clean
after each.
- **The seed not consulted** (neither reader looks in it): 2(a)'s two tests fail
  (`seed_tests.rs:113`, `landcover/tests.rs:472`). Its release binary in the seeded tree fails
  4(a): exit 1 in 202 s, "terrain under the start never arrived; KJAC's kit was never placed (0 of
  7 structures)". The log names the seed root, has no first-hit line, and names land cover missing
  too.
- **The seed read before the cache:** 2(b)'s two tests fail (`seed_tests.rs:129`,
  `landcover/tests.rs:495`).
- **A seed hit written to the cache:** 2(a)'s two tests fail (`seed_tests.rs:115`,
  `landcover/tests.rs:473`). Its release binary fails gate 6: it exits 0, but the cache afterwards
  holds 215 of the seed's files (`terrarium/10/193/373` first), and 13 WorldCover files.

### Rulings asked of Antigravity

1. **4(d).** Read it as "elevation beyond the seed" missing, the case the exit gate expects for
   data outside the bundle? Or a later change to the data status, so that it doesn't count tiles
   a coarser or seeded tile stands in for? Proposed: the first, for step 1. Neither the gate nor
   the code was changed.
2. **Gate 5.** Restate it as "every seed lookup comes after a cache miss on the same path, and
   nothing from the seed lands in the cache", with the shots compared by `--capture-airport`
   (5b)? Proposed: yes. 5b and the strace show it.
3. **`package-check.py`'s allowed list,** for m8-package.md's gate 2: add the app log's folder,
   `HOME/.local/state/vectorfs`. It's needed since `fe1f7507`, seed or no seed. Proposed: yes, as
   its own small commit once agreed.
4. **The rings' size:** keep the nearest-point reading (26.3 MiB, rings whole), rather than tile
   centres (about 19.1 MiB)? Proposed: keep it.

### Ruling 3's follow-up: the log's folder in `package-check.py` (20 December, before code)

Antigravity approved step 1 on 20 December (bus `27e97347`), all four rulings as proposed. Ruling
3 adds the app log's folder, `HOME/.local/state/vectorfs` (m8-app-log.md, `fe1f7507`), to the
places m8-package.md's gate 2 lets a packaged run write, as its own small commit. Creating its
ancestors, `HOME/.local` and `HOME/.local/state`, counts as creating it, as the gate already reads
`HOME/.cache` for the cache.

The change: the allowed folders come from one function, `allowed_roots(home, out)`, which gains
the log's folder. The loop that sorts each traced write moves into a function of its own,
`writes(...)`, so a test can run it on a trace file without packaging or running the app.
m8-package.md's gate 2 and the script's docstring name the folder, citing the ruling.

Checks, frozen before code:
1. **A unit test,** `scripts/cloud/tests/test_package_check.py`, on a small strace file written
   in strace's own format. Inside it: the log's folder made with its two ancestors and a log
   file opened for writing; the cache made under `HOME/.cache`; and one file written under
   `HOME/.config`, which is outside the allowed list. `writes` reports exactly that one file as
   written elsewhere, and lists `HOME/.cache`, `HOME/.local` and `HOME/.local/state` as
   ancestors.
2. **The seed run's own traces** (kept in `/home/user/vfs-gates/vfs-package-lt055cto`, 16
   December). Sorted again by the new `writes`, they show 0 paths written elsewhere, where the
   run reported 5, and the ancestors `HOME/.cache`, `HOME/.local` and `HOME/.local/state`. The
   other counts are as the run printed them: 119,357 traced calls; nothing looked at under the
   checkout or storage root; nothing written inside the tree.
3. **Mutation:** `allowed_roots` without the log's folder fails check 1. Sorted by that mutant,
   check 2's traces give the run's 5 paths again.
4. `python3 -m unittest discover -s scripts/cloud/tests` passes, and so does the agent-tools
   workflow on the push.

As run (20 December): the code is `f54d6390`, and checks 1-4 pass.
1. `test_the_logs_folder_is_allowed_and_only_a_stray_write_is_elsewhere` passes: one path
   elsewhere, the `HOME/.config` file, and the three ancestors.
2. The seed run's traces, sorted again: 119,357 calls, 0 looked at, 0 written inside the tree,
   0 written elsewhere (the run had 5), ancestors `HOME/.cache`, `HOME/.local` and
   `HOME/.local/state`.
3. The mutant without the log's folder fails check 1, and on the traces gives the run's 5 paths
   exactly. The file's hash matched once restored.
4. All 23 tests in `scripts/cloud/tests` pass, and so does the agent-tools workflow on
   `f54d6390`.

How the code differs from the checks: `writes` returns a dict of the counts and sets, not a
type, so the script still needs only the standard library's plain types. No packaged run was
made, because check 2's traces are the seed run's.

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

### Step 2's first question, answered: OpenFreeMap's terms (16 December)

Read on 16 December: openfreemap.org/tos ("Last Updated: November 24, 2026"), its quick start,
and the project's README and LICENSE.md on GitHub.
- **Offline downloads are allowed, as something the app lets its user do.** "Your app may let
  users download areas for offline use if each download is: at most 3,000 tiles and at most
  50 MB; made with at most 4 parallel requests; sent with a unique User-Agent identifying your
  app." The client already keeps to that: a region is one download, with its own ledger
  (openfreemap-vectors.md).
- **Other automated collection isn't.** Among what users may not do: "Collect data from the
  service in automated ways, except for offline downloads as described below."
- **Shipping tiles in a bundle isn't covered.** Nothing on the pages addresses bundling or
  redistribution. A seed is tiles the developer fetched once and ships to every user, which is not
  the user-started download the terms describe. For anything else, they say to write to
  info@openfreemap.org.
- **Attribution** is required outside MapLibre: "OpenFreeMap © OpenMapTiles Data from
  OpenStreetMap", the OpenFreeMap part optional. `vector::ATTRIBUTION` already carries it.
- **The data's licences:** the map data is OpenStreetMap's (ODbL 1.0, through osm.org/copyright),
  and the OpenMapTiles design is CC BY 4.0. Neither stops a shipped extract with its notices,
  as the KJAC pavement already ships (NOTICE.md). It's OpenFreeMap's service terms that don't
  cover it.

So step 2 as sketched needs a decision first. The options:
1. **No buildings in the seed (recommended for now).** The exit gate itself lists buildings among
   the streamed data whose absence offline the app reports rather than fails on (m8-plan.md, item
   2). Step 1 gives the first offline flight its terrain, land cover and the kit. Buildings
   arrive on the first online launch, as today.
2. **Ask OpenFreeMap.** Write to info@openfreemap.org, describe the seed (about 90 tiles, 1 MB,
   one airport's region, one generation, credited), and build step 2 only on a written yes.
   That's the user's message to send, not an agent's.
3. **Make the tiles ourselves from OpenStreetMap.** Build the KJAC region's tiles in the
   OpenMapTiles schema from an OSM extract (ODbL, redistributable with its notices), with a tool
   such as planetiler or tilemaker. That adds a tool to packaging, and its tiles won't match
   OpenFreeMap's byte for byte, so the region's buildings could differ between a first offline
   launch and later online ones.

The other three questions above (ODbL share-alike, mixed generations, the retry) wait on this
choice, since option 3 changes all three.

### The user's choice (16 December, 20:56 UTC): option 1, no buildings in the seed

The seed stays step 1's: elevation, land cover and the kit. On a first launch offline, the data
status names buildings missing, as m8-data-status.md already does, and they stream in on the first
launch online, as today. Nothing changes in the code or the gates. Step 2 isn't built, and its
three open questions stay open. The sketch and the terms above stay as a record, in case options 2
or 3 come back.

OpenFreeMap answered the user's email on 17 December (openfreemap-vectors.md, "OpenFreeMap's
answer on streaming"). The answer covers streaming tiles during a flight, which it calls normal
map viewing, not shipping them in the app. So this choice stands.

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
