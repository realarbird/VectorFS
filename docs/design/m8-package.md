# M8 part 2: a bundle the user can try (`cargo xtask package`)

Part 2 of the M8 plan (`docs/design/m8-plan.md`). It builds on part 1's locations
(`docs/design/m8-locations.md`): a bundle or a portable folder finds its own data and assets, and
the platform's per-user cache, with no environment variables.

**Status:** landed on main (16 December, in the fast-forward to `58bbb559`). Antigravity
approved the note and the code (`3099f45b`) in bus `890b8de5`, once part 1's Windows test fix
(`a2446be7`, bus `828f021f`) was in. Two choices are the user's (the last section).

## What the app opens (surveyed 12 December, the lane at `631c6f64` with part 1)

**Bundled data.** From `public/assets` the native app reads only the geoid,
`geoid-egm96-15.pgm` (2.1 MB, `world.rs`). The rest of what it needs is compiled in:
- the airport list (`vfs-world`'s generated `airport_data.rs`);
- KJAC's pavement (`vfs-world/data/pavement/KJAC`) and markings, its kit layout, and the
  trainer's interaction map;
- the star catalogue and the B612 and Barlow fonts.

The airport CSV and the GPWS WAVs in `public/assets` serve the web build only. No native code
reads them.

**Authored assets: 15.9 MB in 10 files.** None of the models refers to an outside file (no
external image or buffer URIs).

| File | Size |
| --- | --- |
| `trainer180/trainer180_exterior.glb` | 3.15 MB |
| `trainer180/trainer180_cockpit.glb` | 0.82 MB |
| `airports/KJAC/kit/`, the seven structures `layout.toml` places | 0.72 MB |
| `terrain/detail.ktx2` | 11.19 MB |

- **The release archive isn't the bundle.** The r2 archive holds 86 files (78.2 MB): captures,
  renders and `.blend` sources, besides the nine models above. The plan's 72.8 MB (choice 1)
  counted the archive. The bundle needs 18 MB in all, with the geoid.
- **`kjac_papi4.glb` stays out.** The kit folder holds it, but `layout.toml` leaves it out of
  placement, since `vfs-airport` draws the PAPI itself, so the app never opens it. (Corrected
  before any code: the note's first commit, `8692699f`, counted it as an eighth structure.)
- **`detail.ktx2` isn't in the archive.** `vfs-bake` bakes it from ambientCG's CC0 sets, each
  pinned by its zip's size and SHA-256 (`assets-src/terrain/README.md`). Without it the terrain
  falls back to its procedural detail alone.
- **Shader hot reload** reads the source tree only with `--hot-shaders`. A bundle doesn't pass
  it.

## The layout

One list in xtask names every file the layout holds, with its source:

- **`data/`**: `geoid-egm96-15.pgm`, from `public/assets`.
- **`assets/`**: the ten files above, from the authored assets folder (`$VFS_ASSETS_OUT`, as
  `scripts/env.sh` sets it).
- **`licenses/`**:
  - `LICENSE` and `NOTICE.md`;
  - the fonts' `B612-OFL.txt` and `Barlow-OFL.txt`;
  - the pavement's `LICENSE.txt` (ODbL);
  - `geoid-NOTICE.txt` and `airports-NOTICE.txt`;
  - fdlibm's `LICENSE-V8` and `LICENSE-RUST-MIT`;
  - `THIRD-PARTY.txt`, generated from `cargo metadata`. It lists each crate linked into the
    release binary for the target, with its license expression and the text of each
    `LICENSE*`, `COPYING*` or `NOTICE*` file it ships.
- **`PACKAGE-MANIFEST.json`**: every file's path, size, SHA-256 and source.

On each platform:
- **macOS: `VectorFS.app`.**
  - `Contents/Info.plist`, `Contents/MacOS/vectorfs`, and `Contents/Resources/` with `data`,
    `assets`, `licenses` and `VectorFS.icns`.
  - The plist's keys:
    - `CFBundleExecutable` is `vectorfs` and `CFBundlePackageType` is `APPL`;
    - `CFBundleIdentifier` is the user's choice (below);
    - `CFBundleShortVersionString` is the workspace version (0.2.0);
    - `LSMinimumSystemVersion` is 11.0, the first macOS on Apple silicon;
    - `NSHighResolutionCapable` is true.
  - The bundle is signed ad hoc (`codesign --force --deep --sign -`). That isn't Developer ID
    signing or notarization, which stay out of scope. Apple silicon runs only signed code, and an
    ad hoc signature serves. Signing the whole bundle also seals the plist and resources, which
    are added after the link.
- **Windows: `VectorFS-windows.zip`,** holding `VectorFS\` with `vectorfs.exe`, `data`, `assets`
  and `licenses`.
- **Linux: `VectorFS/`,** with `vectorfs`, `data`, `assets` and `licenses`. It's part 1's
  portable install, and it's what the cloud gates run.

The icons move from `src-tauri/icons` to `assets-src/app/` (`icon.icns`, `icon.ico`,
`icon.png`), since part 8 retires `src-tauri`.

## The command

`cargo xtask package [--out DIR]` (default `target/package`):

1. Builds `cargo build --release --locked -p vfs-app`.
2. Checks the authored assets:
   - each model against its SHA-256 in the archive's manifest, which `restore.py` writes to
     `$VFS_STORAGE_ROOT/manifests/assets.json`. A missing manifest, a missing file or a
     mismatch fails, naming the file and `scripts/cloud/restore.py --only assets`.
   - `detail.ktx2`: when it's missing, the command runs the two pinned steps the terrain README
     gives (`fetch_detail.py`, then `vfs-bake detail`), so the Mac needs one command. Its
     SHA-256 goes into `PACKAGE-MANIFEST.json`.
3. Lays out the host's tree, writes `PACKAGE-MANIFEST.json` and, on macOS, signs ad hoc. On
   Windows it zips.

`--platform macos|windows|linux` lays out another platform's tree around a stand-in binary, for
the gates. That tree isn't for use.

**Install notes** (`docs/install.md`):
- the one command on the Mac, and copying `VectorFS.app` into `/Applications`;
- that an app built on the same Mac opens normally, and a copied or downloaded one needs
  Finder's right-click Open once;
- where the cache (`~/Library/Caches/VectorFS`) and the crash logs (`~/Library/Logs/VectorFS`)
  are;
- how to remove it all.

## Gates (frozen before code)

1. **The layout's tree, on Linux, for all three platforms** (an xtask test, no GPU):
   - each platform's file list equals the frozen list above, path for path;
   - the macOS tree's `Info.plist` parses as XML and holds the keys above with their values;
   - every file's SHA-256 in `PACKAGE-MANIFEST.json` matches the file.
2. **Nothing outside the layout is read, and everything in it is used** (Linux, lavapipe):
   - **The run.** The Linux tree is copied to a temporary folder outside the checkout. Its
     `vectorfs` runs under `env -i`, with `HOME` a fresh temporary folder, `PATH`, and only
     the variables lavapipe needs (named in the commit message). It runs under
     `strace -f -e trace=%file`, first with `--smoke`, then with `--capture-flight OUT` (KJAC,
     the afternoon).
   - **It passes when:**
     - both runs exit 0;
     - no path under the checkout or under `$VFS_STORAGE_ROOT` is looked at (no open, stat or
       access, whether it succeeds or not);
     - every file in the layout's `data` and `assets` is opened at least once over the two
       runs;
     - nothing is created or opened for writing inside the layout;
     - outside `/dev` and `/proc`, every path created or opened for writing is under `OUT`,
       `HOME/.cache/vectorfs`, or lavapipe's own shader cache, `HOME/.cache/mesa_shader_cache`
       (and, since 20 December, the app log's folder, `HOME/.local/state/vectorfs`: the log came
       with m8-app-log.md, and m8-offline-seed.md's ruling 3, bus `27e97347`, added it);
     - the log's `locations` line names `Portable`, with `data` and `assets` inside the layout
       and the cache under the temporary `HOME`.
3. **Offline smoke.** The same `--smoke` run, in a network namespace with no network
   (`unshare -n`), exits 0.
4. **`THIRD-PARTY.txt`** names every package linked into the release binary for the host
   target, and no other. That's the normal dependencies reachable from `vfs-app` in
   `cargo metadata --filter-platform`'s resolved graph, without dev and build dependencies,
   proc-macro crates and workspace members. The commit message lists the packages that ship no
   license file. Those are named with their SPDX expression alone.
5. **The full `cargo xtask verify`,** with fmt and clippy `-D warnings` on xtask, and
   `scripts/cloud/cross-check.sh` clean on Windows and macOS.

**Measured, not gated:** the capture flight with no network. Its result goes in the commit
message. The exit gate's offline item, a notice rather than a failure, is checked on the Mac by
the first-run check. If the capture flight waits forever for tiles, that's a finding for part 3
or its own fix, not part 2's.

**On the Mac:** the `.app` itself is built and opened there, since a cloud session can't link
for macOS. That's the user's first-run check (the plan's choice 4), after part 2 lands.

## The offline first run, measured (14 December)

Part 2's offline flight above ran on a cache that one online flight had filled. This is the
first run with an empty cache. The setup:
- `cargo xtask package` built the tree at the lane's `0088ffa9`;
- the tree was copied outside the checkout;
- each run had only `HOME` (new and empty) and `PATH` in its environment;
- rendering was on lavapipe (llvmpipe);
- "no network" means `unshare -n`.

Measurement only: no code changed.

| Run | Network | Cache | Result |
| --- | --- | --- | --- |
| 1. `--capture-flight` | none | empty | **Exit 1 after 203 s:** "terrain under the start never arrived". No shots. The kit waits for terrain under the terminal throughout. |
| 2. `--capture-airport --airport KJAC` | none | empty | **Exit 0 after 307 s, six shots.** They show KJAC's pavement on a plateau at field elevation, flat sea-level blue all round, and no kit. Nothing says data is missing. |
| 3. `--capture-flight` | on | empty | **Exit 0 after 328 s.** Terrain ready at 54.5 s, kit placed 8 s in, replayed bit for bit. Downloaded 158 MB of elevation (1,708 tiles, zoom 2 to 14), 1.2 MB of buildings and 0.5 MB of land cover. |
| 4. `--capture-flight` | on | row 3's | **Exit 0,** terrain ready at 22.0 s. |
| 5. `--capture-flight` | none | row 3's | **Exit 0,** terrain ready at 22.8 s. River, trees and buildings come from the cache. There's no imagery, which is never cached because its storage terms are unconfirmed (`imagery.rs`). |

**Why the first offline flight can't start.**
- `may_start` needs the terrain under the aircraft to be `ready`: a zoom 14 elevation tile, or
  a pavement patch, under it.
- The start is 3 NM before runway 19's threshold, about 6.5 km from the field, where no patch
  reaches.
- No elevation ships. The plan's list of what the exit gate bundles leaves it out, and the
  bundle holds only the geoid.
- The window makes the same test with no time limit. By the code, it would show "waiting for
  terrain" for good. That isn't run here, since the window needs a display.

**Seeding the cache, offline.** Each run starts from a fresh `HOME` whose cache holds only the
set listed, copied from row 3's cache, and makes the first offline `--capture-flight`.

| Set | Holds | Size | Result |
| --- | --- | --- | --- |
| E | zoom 14 within 3 km of the field | 16 tiles, 1.2 MiB | Kit placed in 6 s, but the flight never starts (exit 1, 202 s). |
| D | zoom 14 within 6 km; 13 within 12 km; 12 within 25 km; 11 within 50 km; 10 within 100 km | 246 tiles, 24.0 MiB | The same: the start's tile is just past 6 km. |
| F | D's zooms 10 to 13, and zoom 14 within 2 km of a line from runway 01's start, through both thresholds, to runway 19's start | 231 tiles, 22.7 MiB | **Flies:** exit 0, kit placed, replayed bit for bit. The terrain's shape is right out to the Tetons, but there's no imagery, river, trees or buildings. |
| G | F, with row 3's land cover (0.58 MiB) and buildings (0.87 MiB) caches | 24.1 MiB | **Flies like row 5:** exit 0, terrain ready at 24.2 s, all 90 building tiles, the river and trees, and the kit. Only imagery is missing. Its shots differ from row 5's in detail, since the release time moves the flight path. |

- F's "terrain ready after 180.2 s" is the capture's 180 s limit for buildings, which never
  settle without a network.
- The window doesn't wait for buildings. By the code, it starts 15 s in (`LOADING_LIMIT`) once
  the terrain under the aircraft is ready.

**Licensing, to confirm before any code.**
- Terrarium's sources ask for attribution only (tilezen/joerd's `attribution.md`). Its lines
  are already in `stream::ATTRIBUTION` and NOTICE.md, so shipping tiles looks allowed.
- Land cover is CC BY 4.0 and already credited.
- The buildings are OpenStreetMap data (ODbL) through OpenFreeMap, as the bundled KJAC pavement
  already is.
- Imagery stays out.

**What the exit gate needs: options.**
1. **Ship a KJAC seed (recommended).** Set G, 24.1 MiB, goes in the bundle's `data`. It's read
   as a read-only layer under the cache, or copied into the cache on first run. The first
   offline flight then looks like row 5, as G's run shows. That needs:
   - a note with frozen gates;
   - code in vfs-world, vfs-app and xtask;
   - a notice that imagery needs the network.

   *Since (15 December):* the note is written, with its gates frozen, pending the user's choice:
   m8-offline-seed.md. Its step 1 is elevation and land cover (about 23.3 MiB), read as a
   read-only layer under the cache. Its step 2, buildings, is sketched for a later amendment.

   *Found since (Claude2, m8-capture-fail-closed.md, gate 3):* the recording check
   (`replay_identity`) pins the 3×3 zoom 14 tiles around each contact tile. A seed whose zoom 14
   tiles stop at a flight's edge fails it as the flight passes the edge: "terrain 14/3153/5979
   had no complete content identity". So the seed must hold every contact tile's eight
   neighbours along any flight it promises, not only the tiles under it. G's 2 km band holds a
   tile either side at KJAC, where a zoom 14 tile is about 1.8 km across, and G's run passed
   the check. A seed note checks that for every start it ships.
2. **Change the exit gate.** The first launch needs the network once, and the offline item is
   checked on the second launch, which passes already (row 5).
3. **Start the first offline flight on the runway,** where the pavement patch makes the ground
   ready. Untested. The patches blend into terrain that wouldn't be there, so it would likely
   look like row 2.

**Found on the way, whichever option is chosen.**
- **No notice.** The exit gate asks for a notice when streamed data is missing. Offline, the
  user gets none, while the log fills with failed fetches: about 7,800 lines in the first
  minute, 1.8 MB in 203 s. Most elevation tiles (1,145 of 1,622) fail eight times in 200 s: in
  four pairs a second apart, at about 0 s, 10 s, 43 s and 2 min.
  - *Since, in review:* the double counting is fixed (m8-fetch-once.md). The app now says once
    which source is missing, and the log is 111 lines in 200 s (m8-data-status.md). The UI's
    notice is Antigravity's.
- **The airport capture passes without terrain.** `--capture-airport` exits 0 with row 2's
  shots. A gate built on it should fail when the terrain or the kit isn't there.
  - *Since, in review:* it fails closed, by Claude2 (m8-capture-fail-closed.md).
- **The credits name imagery even when there is none.**
- **The Linux binary is 187 MB.** Of that, 157 MB is the debug info from `debug =
  "line-tables-only"`.
  - `strip --strip-debug` takes it to 39 MB. Crash backtraces (`crash.rs`) keep function names
    but lose file and line.
  - A full `strip` takes it to 31 MB.
  - The Mac binary isn't measured here.
  - *Since, measured (14 December, a test program with the release profile's debug setting):*
    std's backtrace keeps function names after `strip --strip-debug`. With
    `objcopy --only-keep-debug` writing a `.debug` file and `objcopy --add-gnu-debuglink`
    pointing the stripped binary at it, the backtrace has file and line again whenever that file
    is beside the binary. So a Linux tree could ship at 39 MB and keep its `.debug` apart, at no
    cost to crash reports. Linux isn't a shipped platform in M8, so this waits.
  - *For the shipped platforms, to check on their machines:* the bundle copies neither the Mac
    build's `.dSYM` nor the Windows build's `vectorfs.pdb`. On a Mac, the binary's symbol table
    should still name functions. On Windows, a report without the PDB may name none. Part 7's
    Windows smoke test should look at a crash report, and decide whether the zip ships the PDB.

## Not in part 2

- The settings and the first-run flow (part 3), presets (part 4) and other airports' data
  (parts 5 and 6).
- Developer ID signing, notarization, an installer, a DMG and auto-update.
- Shipping the web build's files (the airport CSV, the WAVs and the web fonts).
- A Windows build. The layout code is tested on Linux; the zip is first built on Windows
  (part 7).

## The user's choices

1. **The bundle identifier.** Proposed: `io.github.<owner>.vectorfs`, after the repository's
   GitHub owner, the form GitHub-hosted projects use when they own no domain. Any reverse-DNS
   name works for an unsigned app. It names the app's identity to macOS, so it shouldn't change
   later.
2. **The plan's choice 1 is now 18 MB, not 72.8 MB:** the bundle ships the ten authored files
   and the geoid, not the archive.
