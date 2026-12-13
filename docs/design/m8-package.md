# M8 part 2: a bundle the user can try (`cargo xtask package`)

Part 2 of the M8 plan (`docs/design/m8-plan.md`). It builds on part 1's locations
(`docs/design/m8-locations.md`): a bundle or a portable folder finds its own data and assets, and
the platform's per-user cache, with no environment variables.

**Status:** a proposal with frozen gates, for Antigravity's review. The code comes after the
gates are frozen and lands only once Antigravity approves the note and the code. Two choices are
the user's (the last section).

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
       `HOME/.cache/vectorfs`, or lavapipe's own shader cache, `HOME/.cache/mesa_shader_cache`;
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
