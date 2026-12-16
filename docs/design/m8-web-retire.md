# M8 part 8: retiring the web build (a survey for the user's call)

**Status: the user chose option 1, remove it all, generators included (16 December, 16:01
UTC).** The commit follows under the gates below, and lands only once Antigravity approves it.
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
