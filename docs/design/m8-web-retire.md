# M8 part 8: retiring the web build (a survey for the user's call)

**Status: the user chose option 1, remove it all, generators included (16 December, 16:01
UTC).** The commit follows under the gates below, and lands only once Antigravity approves it.
Files the survey missed, and where each goes, are under "Found before the commit", written
before any file was removed. The commit is `887c50cb`, as run below: gates 1, 4, 5, 6 and 7
pass, gate 2 passes for the data, and gate 3 fails only on the app log's folder, as the seed's
did. It's in review.
The survey as written before the choice follows. Part 8 was the user's call
(m8-plan.md: "With the user's word, the web, Tauri, Android and Node sources go, in one reviewed
commit"). This note lists what that commit would remove and what has to stay. It also lists the
gates that would be frozen before it. It's written so the choice can be made with the facts in
front of it.

## In short

- **No gate reads the TypeScript at run time.**
  - The Rust tests port the TypeScript acceptance suite (`crates/vfs-sim/tests/acceptance.rs`)
    and compare against committed traces. They never open a `.ts` file.
  - The one exception reads a label, not a file: `metar_golden.rs` asserts that the fixture's
    `source` field says `src/world/metar.ts`.
- **The committed outputs stay**: the golden traces, the METAR fixture, `airport_data.rs` and the
  trainer's `dims.json`.
- **Four generators made those outputs from the TypeScript.** They can only run where `src/`
  exists. After a removal they'd run from a checkout of the `web-final` tag, which keeps the
  baseline. The baseline the traces name, `e5dd2c4c`, is an ancestor of `web-final`
  (`0a90ffcb`).
- **`public/assets` stays.** Despite its web-era name, it's the native app's bundled data: the
  geoid, the airport list and the callout audio. `cargo xtask package`, `vfs-world` and the
  `vfs-sim` tests read it. Moving it is a separate change, not part 8.
- **CI still builds the Tauri app.** `ci.yml`'s `desktop` job builds it on macOS and Windows on
  every push to main. It hasn't run only because Actions is billing-blocked. On macOS it would
  spend minutes at 10 times the Linux rate.

## What would go

| Path | Files | Size | What it is |
| --- | --- | --- | --- |
| `src/` | 43 | 332 KB | The TypeScript app: renderer, UI, input, audio, avionics, and the legacy physics (`src/physics`) |
| `src-tauri/` | 62 | 885 KB | The Tauri desktop shell (excluded from the Cargo workspace) |
| `android/` | 53 | 287 KB | The Capacitor Android shell |
| `server/` | 4 | 16 KB | The Node static and METAR server |
| `tests/` | 19 | 116 KB | The TypeScript tests: acceptance, physics, platform, renderer |
| root files | 10 | 142 KB | `package.json`, `package-lock.json` (136 KB), `index.html`, `tsconfig.json`, `vite.config.ts`, `vitest.config.ts`, `capacitor.config.ts`, `.oxlintrc.json`, `.prettierrc.json`, `.prettierignore` |
| `scripts/` | 2 | 4 KB | `scenarios.ts` (`npm run scenarios`) and `scan-banned.mjs` (`npm run verify`) |
| `public/licenses/` | 4 | 67 KB | Cesium, Three.js, Inter and IBM Plex Mono. The native app uses none of them: its fonts are B612 and Barlow, vendored and credited in `crates/vfs-ui/fonts/` |
| CI | | | `ci.yml`'s `desktop` job (npm, Tauri, macOS and Windows) |

The generators, if the user chooses option 1 below:

| Path | Reads | Its committed output |
| --- | --- | --- |
| `tools/golden-ts/record.ts`, `aircraft.ts`, `encoding.ts`, `math-edges.ts`, `png.ts`, `terrain.ts` | `src/physics`, `src/simulation`, `src/world`, `tests/acceptance/support` | `crates/vfs-sim/tests/golden/cases/*` and the manifest |
| `tools/native-ts/airports.ts`, `metar.ts` | `src/world/airportData.ts`, `src/world/metar.ts` | `crates/vfs-world/src/airport_data.rs`, the METAR fixture |
| `assets-src/tools/extract-trainer-dims.ts` | `src/physics/aircraft.ts` | `assets-src/aircraft/trainer180/dims.json` (until an `aircraft.toml` exists; none does yet) |

## What stays, and why

- **`public/assets`:** the native app's bundled data (above).
- **`crates/vfs-sim/tests/golden`:** the traces the port is checked against. Its manifest names
  each TypeScript source by SHA-256, so the provenance doesn't depend on the files being in the
  tree. Its README gains one line: re-recording runs from a `web-final` checkout.
- **`tools/golden-ts/portable-reference.py` and `v8-reference.cc`:** the fdlibm oracle's
  independent rebuild, which `crates/vfs-core/src/fdlibm/README.md` points to. Neither is
  TypeScript, and neither needs `src/`.
- **`docs/baseline/web-final`** (14 files, 2.1 MB): the record of the web baseline.
- **The handbook rows.** The M7 notes cite `tests/acceptance/support/reference-c172s.ts` as the
  home of the handbook's rows: flight-model-m7.md, m7-calibration.md and m7-strip-profile.md.
  Its `POH`, `HELD_OUT` and `TOLERANCE` are ported one to one into
  `crates/vfs-sim/tests/acceptance.rs` (`reference_c172s::poh`, `held_out`, `tolerance`), which
  the Rust tests read. So the rows survive a removal. Before it, those three notes would be
  updated to cite the Rust module. The module already names each figure and page. The
  handbook's edition, in the TypeScript's `source` field ("Cessna 172S Information Manual, Rev.
  5, 19 July 2004"), would move into it.
  Slice 4's calibration reads these rows, so its note is the one that matters most. The
  tolerances' reasons live in `tests/acceptance/README.md`, so they'd move with the rows
  (m7-calibration-policy.md cites them).
- **History:** the design notes, handoffs, coordination logs and the overhaul plan mention npm
  and `src/`. They're records and stay as written.

## What would be rewritten

- `README.md` (64 lines): today it's the web build's (Node 24, `npm ci`, `npm run dev`). It'd
  describe the native app: `cargo xtask verify`, `cargo run -p vfs-app`, `cargo xtask package`,
  and `docs/install.md` for a Mac.
- `docs/platform.md` (203 lines) and `docs/validation.md` (132 lines): their web and Tauri parts.
- `AGENTS.md`: "preserve Cargo/npm lockfiles" becomes Cargo's alone.
- `NOTICE.md`: the Cesium, Three.js, Inter and IBM Plex Mono lines go with `public/licenses`.
- `Cargo.toml`: `exclude = ["src-tauri"]` goes.
- `.gitignore`: `node_modules`, `dist/` and `src-tauri/target/` go.
- `scripts/cloud/bootstrap.sh`: its optional `npm ci` goes.
- `ci.yml`: the `desktop` job goes, and the header comment is updated.
- The READMEs of the generators' outputs (golden, `vfs-world`, `assets-src`) each name the
  `web-final` checkout as where their generator now runs.

## Options

1. **Remove it all, generators included (the lead's recommendation).** One commit. The traces,
   fixtures and `dims.json` stay as committed. Re-recording runs from `web-final`, which is how
   it would be done anyway: the traces are frozen against that baseline, and the golden README
   says never to update them to hide a port error.
2. **Remove the apps, keep the oracle.** As option 1, but `src/physics`, `src/simulation`,
   `src/world`, `tests/acceptance/support`, the generators, and a trimmed `package.json` for `tsx`
   stay. That's about 40 files kept so the generators run from main. It keeps Node in the
   project for tools that, by the golden rule, shouldn't need to run again.
3. **Not now.** The tree stays as it is. Only the `desktop` CI job is worth removing on its own,
   so a main push can't spend macOS minutes building an app that isn't shipped.

## Found before the commit (16 December, before any file was removed)

Preparing the commit turned up files the survey above missed. The gates are unchanged. What
follows only settles where each file goes, so that gate 6's search has an answer for it.
- **Docs that describe only the web build.** They move to `docs/baseline/web-final/`, the web
  baseline's record, which stays. Each gets a first line saying what it describes and that the
  code is at the `web-final` tag:
  - `docs/platform.md`: all of it is web, Tauri, Android and Node. The survey planned to rewrite
    "its web and Tauri parts", but it has no other parts;
  - `docs/architecture.md`: the TypeScript physics worker;
  - `docs/world.md`: `src/world` and `src/renderer`;
  - `docs/verification.json`: the web build's 1 November record;
  - `docs/validation.md`'s web record (its "Reproduce", "Evidence", the `npm run scenarios`
    flight report and the open release gates, all of 1 November), as
    `verification-2026-11-01.md`. `docs/validation.md` keeps its native sections (frame time,
    the passes, the twelve-shot suite), under a native "Reproduce".
- **`docs/coefficients.md` stays,** since it's the ledger for the Rust port of the same
  definition (`crates/vfs-sim/src/aircraft.rs`, `TRAINER`). Its first line names the Rust file,
  and the TypeScript as `web-final`'s.
- **Live pointers into `src/`** are reworded to name the TypeScript file at `web-final`, without
  the `src/` path, or to name the Rust equivalent:
  - provenance comments in three Rust sources (`vfs-world`'s `metar.rs`, `vfs-avionics`'
    `palette.rs` and `displays.rs`). They're comments only, and no test file is touched;
  - `assets-src/blender/CONVENTIONS.md` and `assets-src/aircraft/trainer180/cockpit.md`, which
    cite TypeScript files as the source of a convention.
- **Records that keep their `src/` paths,** as "What stays" lists: the generated
  `airport_data.rs` and `dims.json`, the METAR fixture and its test's label, the golden manifest,
  and `crates/vfs-sim/tests/acceptance.rs` (a test, so unchanged; its comments cite the
  TypeScript suite's file names, none of which gate 6 searches for).
- **The handbook rows' notes.** As planned above, the M7 notes that cite
  `reference-c172s.ts` (and the policy note, which cites `tests/acceptance/README.md`) are
  pointed at the Rust module. `tests/acceptance/README.md` moves to
  `crates/vfs-sim/tests/acceptance.md`, beside the module, with the handbook's edition. The
  edition goes there rather than into `acceptance.rs`, so that no Rust test file changes (gate 1).
- **`.claude/launch.json`** goes: its only configuration starts the web dev server with npm.
- **`assets-src/tools/validate-glb.mjs` stays.** It's a zero-dependency Node script that checks
  the authored GLBs against `dims.json` and the interaction map, not part of the web build, and
  `assets-src/README.md` and the Blender conventions use it. So Node stays for that one tool.
- **Where the generators run after the removal.** The survey said "from a checkout of the
  `web-final` tag". But none of the four generators is in that tag: they were written after it,
  on the native lane. The TypeScript they read hasn't changed since: `git diff web-final` on
  `src`, `tests`, `package.json` and `scripts/scenarios.ts` is empty at `cfe75e91`. So the
  generators' READMEs name the removal's parent, `cfe75e91`, as the last commit with both, and
  say its TypeScript is `web-final`'s byte for byte. (`web-final` is an annotated tag, `e5dd2c4c`,
  on the commit `0a90ffcb`.)
- **Gate 6's search** takes its terms as words, so `vite` doesn't match `viterna` in
  `strips/gate4.rs`. The as-run lists every remaining match.
- **Gate 3 can't pass as written until the package-check ruling.** `package-check.py` reports
  the app log's folder, `HOME/.local/state/vectorfs`, as written outside its allowed list. That's
  since `fe1f7507`, with or without this commit (m8-offline-seed.md's as-run, ruling 3, bus
  `9a98066d`). The as-run will show it as the only failure, as the seed's did.

## Gates, frozen before the commit (if the user chooses 1 or 2)

1. `cargo xtask verify` passes, with the same passed, failed and ignored counts as the parent
   commit. No Rust test is changed.
2. The golden manifest, cases and tolerances are byte-identical (`git diff --stat` on
   `crates/vfs-sim/tests/golden` is empty).
3. `cargo xtask package` builds, and `scripts/cloud/package-check.py` passes on the result.
4. `scripts/cloud/cross-check.sh` is clean for Windows and macOS.
5. `scripts/cloud/smoke-window.sh` passes: the windowed start and quit.
6. A search of the tree for the removed paths (`src/`, `src-tauri`, `android/`, `server/`,
   `npm`, `package.json`, `vite`, `vitest`, `tauri`) finds them only in the records listed under
   "What stays", and in the generators' READMEs where they name `web-final`.
7. The commit message lists what a gate still reads (the golden traces and the METAR fixture's
   label) and where the generators now run.

Antigravity reviews the commit before it lands.

## As run (16 December)

The commit is `887c50cb`, on the lane, on its parent `a30c6a97`. It removes 206 files and moves 5
(237 changed, 31,305 lines out). Its message lists what was removed, moved and rewritten.

One detail differs from "Found before the commit": that section names `cfe75e91` as the removal's
parent. Committing that section's own last paragraph made the parent `a30c6a97`. The READMEs and
the records name `a30c6a97`, and both commits hold the same TypeScript and generators.

1. **Passes.** The full verify of `887c50cb`: 80 results, 1,147 passed, 0 failed, 50 ignored,
   exit 0. That's the parent's code's count (`52924a2e`, the same code: 1,147/0/50). No Rust test
   changed. Three Rust sources changed, in comments only (`metar.rs`, `palette.rs`,
   `displays.rs`). The Tauri shell's own Rust went with it, as planned: its 7 tests (`metar.rs` 4,
   `tiles.rs` 3) were outside the workspace and never in verify's count.
2. **Passes for the data, with the README line the note plans.** The manifest, the 37 cases and
   `tolerances.json` are byte-identical to the parent's. `git diff --stat` on the folder isn't
   empty, though: it shows the README, which gained the line "What stays" asks for (where the
   recorder runs now; 4 lines with the rewrap). The gate's wording and the note's plan disagree
   there, and I followed the plan.
3. **The package builds; `package-check.py` fails only on the app log's folder.**
   - `cargo xtask package` built the Linux tree (301 files, the seed's 278 from `--seed-from`),
     and the macOS and Windows trees with `--stand-in` (303 and 301 files). All exit 0.
   - `package-check.py` on the three: gate 1 passes for each, and gates 3 and 4 pass. Gate 2:
     both runs exit 0, nothing under the checkout or the storage root is looked at, nothing is
     written inside the tree, and 11 of 11 data and assets files are opened. It reports FAILED on
     "5 paths written elsewhere", the same five as on the seed's runs: the app log's folder
     `HOME/.local/state/vectorfs` and its two files, which m8-package.md's allowed list predates
     (since `fe1f7507`). That's ruling 3 asked in the seed's review (bus `9a98066d`). This commit
     doesn't change it.
4. **Passes.** `scripts/cloud/cross-check.sh`: clean for `x86_64-pc-windows-msvc` and
   `aarch64-apple-darwin`.
5. **Passes, on the third run.** `scripts/cloud/smoke-window.sh` with the packaged tree's binary:
   exit 0, one smoke-window line ("FirstRun drawn in 3 frames, 8.7 s after launch"), crash
   reports 0 before and 0 after, 0.1 s from the line to the exit. The two runs before it failed
   on this container, not on the commit:
   - **First, exit 1 with no output.** The script counts crash reports with `find` in
     `$HOME/.local/state/vectorfs`, under `set -euo pipefail`. When that folder doesn't exist,
     `find` fails, the count's command substitution fails, and the script exits 1 before it
     starts the app. A fresh `HOME` shows it on its own: exit 1, no output, nothing launched.
     The app-log as-run's runs passed because `--smoke` had made the folder first. The later
     runs made the folder first, empty, which doesn't change the count the gate checks. The fix
     (count 0 for a missing folder) is a one-line change to the script, proposed for review, not
     made here.
   - **Second, exit 101.** This fresh container lacked `libxkbcommon-x11`, which the script
     names as a prerequisite. The app's crash report says so ("Library libxkbcommon-x11.so could
     not be loaded"). After `apt-get install libxkbcommon-x11-0`, the third run passed.
6. **Passes, with the matches listed.** The search, its terms taken as words, and `src/`,
   `android/` and `server/` only where they start a path (so `crates/x/src/` doesn't count), over
   the tree outside the records "What stays" names (the design notes, coordination logs,
   handoffs, the overhaul plan and `docs/baseline`):
   - records "What stays" lists: the golden manifest (20 source paths), `airport_data.rs`,
     `dims.json`, the METAR fixture and its test's label;
   - the generators' READMEs where they name `web-final`: the golden README ("No npm install is
     needed", beside where the recorder runs now);
   - three that aren't the web build's paths: `vfs-app/Cargo.toml`'s `path = "src/main.rs"`, and
     V8's own source paths in `fdlibm/oracle.rs` and `LICENSE-V8`.
7. **Passes.** The commit message lists what a gate still reads (the golden traces, manifest and
   tolerances; the METAR fixture's label; the generators' outputs) and where the generators run
   now (`a30c6a97`, and why not `web-final`).

**For review:** the two disclosures above (gate 2's README line, and gate 5's container and
script), the scope settled before the commit, and the one-line fix to `smoke-window.sh`.
