# M8, the product pass: the plan

The lead's plan, 12 December 2026. Docs only. It's for Antigravity's and Claude2's comments, and
it lists the choices that are the user's. Nothing in it has been built.

The overhaul plan's M8 is "full UI, remaining airports, streamed pavement, presets, app
packaging". Its exit gate: "Clean first-run experience on a fresh Mac user account. Windows smoke
tests pass." This note makes that gate concrete, surveys what exists today, and orders the work.

## The exit gate, made concrete

**First run on a fresh Mac user account.** On a macOS account that has never run VectorFS, with
no Terminal, no environment variables and no checkout of the repository:

1. **Install.** Copy `VectorFS.app` into `/Applications`. Signing and notarization are out of
   scope (overhaul plan), so the first open is Finder's right-click Open, and the install notes
   say so.
2. **Offline.** The first launch reaches the home screen with no error dialog, and a flight can
   start at KJAC and be flown. Everything it needs is bundled: the geoid, the airport data, KJAC's
   pavement, the trainer's exterior and cockpit, and the KJAC kit. Where streamed data is
   missing (imagery, elevation beyond the bundle, buildings, METAR), the app says so in a notice.
   It doesn't fail.
   - *14 December, measured on Linux:* this item fails today. The list above leaves out
     elevation, and with an empty cache and no network the flight never starts. A 24.1 MiB KJAC
     seed (elevation, land cover and buildings) made it fly as a warm second launch does. The
     options are in m8-package.md, "The offline first run, measured".
3. **Online.** Imagery, elevation, buildings, snow maps and METAR stream into a per-user cache
   with a size bound. Nothing is written inside the app bundle.
   - *15 December, surveyed:* land cover and the snow maps had no bound. They now have
     Terrarium's (512 and 64 MiB, `ec473801`, m8-cache-bounds.md). Imagery stays in memory only,
     since its terms for storing are unconfirmed. METAR is one small file a station.
4. **Settings persist.** The UI's settings, controls calibration and last flight survive a
   quit and relaunch.
5. **Logs.** A crash leaves its log where `crash.rs` puts it today, `~/Library/Logs/VectorFS`.
6. **Relaunch.** A second launch finds the cache and settings and starts faster. Nothing asks
   again for what the first run settled.

The user runs this check, since theirs is the only Mac. It's recorded on a sign-off page, as the
earlier gates were.

**Windows smoke tests.** On Windows with a software GPU (WARP), the release build:
- runs `vectorfs --smoke`, which renders offscreen and exits 0;
- starts windowed, reaches the home screen and quits cleanly.

This needs a Windows runner, which today means GitHub Actions, started by hand (the user's
choice, 16 December). Billing no longer blocks it: on 16 December the workflow ran on main
`58bbb559` on macOS and Windows, but `cargo xtask verify` failed on both on one airport test that
passes on Linux (`asphalt_covers_the_taxiways_and_fills_the_aprons`), so the smoke steps didn't
run. The cause and a one-line fix are in m8-taxiway-seams.md, in review. What the first full run
would hit next, measured on Linux, is in m8-cross-platform-tests.md: five tests on Windows'
line endings, fixed by a `.gitattributes`, in review. Both fixes are also on
`claude/wizardly-heisenberg-lvugku`, main plus only them, so they can land without the lane's
older items. Meanwhile `scripts/cloud/cross-check.sh` lints Windows from Linux. That's evidence,
not the gate.

## Today's state (surveyed 12 December)

- **The UI.** Antigravity's `vfs-ui` screens exist and aren't wired into `vfs-app`. M8 step 1,
  the wiring behind an opt-in `--ui`, is approved with five changes before its code (bus
  `33eefc43`). Turning it on by default is the user's call.
- **Locations.** The app finds everything through environment variables, with defaults that
  only work in a checkout:
  - bundled data (`VFS_ASSETS`) defaults to the repository's `public/assets`, a path fixed at
    compile time (`crates/vfs-app/src/world.rs`), so a copied binary finds nothing;
  - without `VFS_CACHE`, buildings are off (`scenery.rs` logs a warning), snow maps aren't
    cached and elevation streams without a disk cache;
  - the trainer's exterior and cockpit, and the KJAC kit, load only from `VFS_ASSETS_OUT`, which
    is restored from the release archive (`scripts/cloud/restore.py --only assets`, 72.8 MB);
  - the developer overlay's folder is `~/Documents/VectorFS`, and crash logs are per platform
    (`crash.rs`).
- **Airports.** Runways come from the bundled OurAirports subset (`vfs-world`'s
  `airport_data.rs`), and `vfs-airport` draws every runway with its paint, lights, approach
  lights and PAPI. Pavement is baked only for KJAC (`crates/vfs-world/data/pavement/KJAC`, from
  OSM, separately licensed). The building kit is only at KJAC. Elsewhere taxiways are grass to
  the physics.
- **Presets.** There's no preset type. The render scale (`--render-scale`, `--render-height`) and
  reflections (`--no-reflections`) are flags. The default render scale and the far cascade's
  cadence (Rank 6) wait on the M4 bench on the user's Mac.
- **Packaging.** There's none for the native app. `README.md` and `docs/platform.md` still
  describe the web and Tauri build. Its sources are still in the repository (`src`,
  `src-tauri`, `android`, `server`, `package.json` and the Vite and Vitest configs), though CI
  dropped their jobs on 5 December.
- **Windows.** `cross-check.sh` lints Windows and macOS from Linux and is clean on the lane
  (`248121c6`). Nothing has ever run on Windows.

## Where the parts stand (28 December)

Main took the lane's code twice on 28 December, each time on the user's yes: `63eee1df`, then `b37c6e3f`. Before that
it was `b6aa549c` (25 December). So what's "on the lane" or **new on the lane** below is on main too, but for what the handoff
lists as landed since. Not flown by players, though on main: the altitude hold's law 2 (the players stay
on law 1, m8-players-on-law-1.md), NAV and APR, which wait with it, clouds in layers (`--cloud-layers`),
and M7's ground pauses, second profile revision, repair A of the jump at 180°, heading hold and version
2's legs. The workflow runs by hand only, and hasn't run since. "In review" means with Antigravity. The exit gate's six items are tracked in `docs/m8-first-run.md`.

| Part | State |
| --- | --- |
| 1 Locations | Landed (`b154f14d`, `a2446be7`) |
| 2 Bundle | Landed (`3099f45b`). The `.app` itself is built on the user's Mac |
| 3 Settings | Steps 1 and 2 landed (`aa9de3f7`, `4f21d3aa`; `d3405b16`) |
| The UI | Steps 1 and 2 landed (step 2 is Antigravity's `409d246b`). On by default in a packaged app (the user's choice A, m8-ui-default.md): landed (`057f1b50`). "Runway ready" couldn't start; Antigravity chose (b), app-only, and its fix `c5ef1c43` (approved, bus `748e2533`) is on main since 21 December. Its follow-up, the systems starting from the idle RPM (`bbb4d5aa`, approved, bus `33f1a46b`), is on main since 23 December |
| 4 Presets | Step 1, the mechanism, landed (`082f0c27`). Step 2, the values, waits on the M4 bench on the user's Mac |
| 5 Streamed pavement | Steps 1-3 landed, with lines and lights (the user's choice A), the retry `124d12d9` and its follow-up `c5c24946` |
| The ground's pictures (new) | On the lane (`dae71d04`, m8-imagery-gaps.md): where Esri has no close-up picture, the next coarser one is drawn in place of gray |
| 6 Remaining airports | The kit's steps 6a and 6b are on the lane (`a16d35ca`, m8-airports-kit.md): a windsock and a beacon at any airport without a kit of its own. So is the lead's fix of their reviews (`2fccd4b0`), approved by Claude3. **New on the lane** (`456372d4`): terminals and hangars at every airport (m8-airport-buildings.md), real windsocks at the 4,255 airports that have them mapped, Boston's eight among them (m8-real-windsocks.md), and the guessed windsocks and towers kept out of the water (m8-fixtures-and-water.md). The shared windsock and light tower are packed with the app since 28 December (m8-shared-models-in-the-release.md; the user put the file on the release), and on main |
| Every airport (new) | On the lane (`234f0da4`, m8-every-airport.md): 13,348 airports to fly from, found by name or code, with the FAA's markings and lights in the US. Four defaults were the user's to choose, and stand |
| Runway starts | **New on the lane** (`f9926926`): a start in wind is at rest (m8-runway-start-in-wind.md), and the airplane stands on its wheels instead of dropping its nose (m8-runway-start-attitude.md) |
| Dense cities | **New on the lane** (`456372d4`): buildings the mesher refused (m8-refused-outlines.md), tiles too full for their buildings (m8-full-tiles.md), and map tiles that reload for good (m8-map-tiles-memory.md) |
| The ground's faults | Below sea level (m8-below-sea-level.md, Claude3): approved by Antigravity and Claude2, **on main since 28 December,** on a yes that named the old recordings it refuses. False pits (m8-broken-elevation.md) and the far north, with clouds in layers behind `--cloud-layers`: **new on the lane** (`456372d4`). Lumpy grass beside runways outside the US and Europe: looked at and left as it is (m8-ground-beside-runways.md) |
| What isn't loaded, and outages | **New on the lane** (28 December): a box says what scenery couldn't be loaded and why a flight waits (m8-missing-data-notice.md), pictures and ground cover come back after a long outage (m8-back-after-an-outage.md), and no walls stand round a high airport's runways before its ground arrives (m8-plain-before-ground.md) |
| A flight's first minutes | **New on the lane** (`85f2409d`): the start no longer stalls on the airport's models (m8-start-frame.md). What still hitches is ranked in m8-first-minutes.md. Row 1, the pavement's edges at Kennedy and Amsterdam (m8-nearest-edges.md), is on main since 28 December. So is the first of two mends of the ground's flash (m8-ground-flash-mend.md). The second is on the lane since 28 December, not on main. Claude2 is on what a full screen runs into (m8-ground-full-screen.md): ground that isn't drawn above 4K, and pictures loaded again and again. The two go to main together. Then the other rows |
| 7 Windows smoke | Landed: `--smoke-window` (`c6b6bcc0`) and the workflow's windowed smoke step, the taxiway seam fix (`d3296b6b`, m8-taxiway-seams.md) and the line-endings fix (`ba64757a`, m8-cross-platform-tests.md). None has run on macOS or Windows yet: the next by-hand run is the first |
| 8 Retiring the web build | Landed (`887c50cb`, the user's option 1): the web build, its generators and the workflow's desktop (web) job are gone |
| The cockpit's radios and autopilot (new) | Radio navigation is on the lane (`948e704a`, m8-radio-navigation.md): VORs, localizers, glideslopes and DME, from the FAA's data in the US and OurAirports' VORs elsewhere. The autopilot's buttons (`0985fca8`, m8-autopilot-buttons.md) are approved and on main (`b6aa549c`); with ALT alone on, the hold can settle 75 to 110 ft off, and law 2 fixes that and swings the wings with the flaps out, so the players stay on law 1 until Claude3's law 3 (m8-players-on-law-1.md). NAV and APR need law 2 or later and wait with it (`456372d4`, approved, bus `cea222d5`); they stay off on M7's own flight models |
| Also for the exit gate | Landed: cache bounds (`ec473801`), the packaged app's log file (`fe1f7507`), and the KJAC offline seed's step 1 (`160766dd`, `3cffd16b`). Buildings stay out of the seed: OpenFreeMap's terms don't cover shipping its tiles, and the user chose none for now (16 December). The seed's ruling 3 follow-up, the app log's folder in package-check.py's allowed list (`f54d6390`, checks 1-4 pass), was approved on 21 December (bus `70d65dd5`) and is on main since 23 December |

## The parts, in order

Each part gets its own note with its gates frozen before code, as M7's steps do. The order puts
a bundle in the user's hands early, so the first-run check can start before every part is done.

### 1. Locations (Claude, integration)

One module in `vfs-app` resolves each location once at startup. The environment variables stay
as overrides, so every run that sets them today is unchanged.

| Location | Override | macOS | Windows | Linux | In a checkout |
| --- | --- | --- | --- | --- | --- |
| Bundled data | `VFS_ASSETS` | `VectorFS.app/Contents/Resources/data` | `data` beside the exe | beside the exe | `public/assets` |
| Authored assets | `VFS_ASSETS_OUT` | `Contents/Resources/assets` | `assets` beside the exe | beside the exe | none, as today |
| Cache | `VFS_CACHE` | `~/Library/Caches/VectorFS` | `%LOCALAPPDATA%\VectorFS\cache` | `$XDG_CACHE_HOME/vectorfs` | none, as today |
| Settings | (new) | `~/Library/Application Support/VectorFS` | `%APPDATA%\VectorFS` | `$XDG_CONFIG_HOME/vectorfs` | the same |
| Logs | (unchanged) | `crash.rs`'s | `crash.rs`'s | `crash.rs`'s | the same |

- **Packaged or a checkout.** The binary tells from its own location: inside
  `VectorFS.app/Contents/MacOS`, or with a `data` folder beside it, it's packaged. Anything else
  is a checkout and keeps today's defaults: the repository's `public/assets`, and no cache or
  authored assets unless set. So the cloud runs, the bench and the captures see no change. The
  compile-time manifest path isn't the test, since a bundle built on the user's Mac would still
  find its checkout.
- **Gates, drafted (frozen in the part's own note):**
  - a table test of the resolver for each platform against a fake environment and executable
    path, covering each override, each default, the `.app` layout and the checkout;
  - with every override set, each call site gets exactly the variable's path, as today;
  - the full verify, and the cross-check on both targets.

### 2. A bundle the user can try (Claude)

- `cargo xtask package` builds the release binary and lays out:
  - on macOS, `VectorFS.app`: `Info.plist`, an icon, `Resources/data` (the geoid from
    `public/assets`) and `Resources/assets` (the authored files the app opens, checked against
    the archive's manifest, `$VFS_STORAGE_ROOT/manifests/assets.json`). Part 2's note,
    `m8-package.md`, gives the layout and its gates;
  - on Windows, a zip of the exe, `data` and `assets`.
- Unsigned. An install note covers the right-click Open.
- **Gates:**
  - a manifest test: every file the app opens at startup and in a KJAC flight is in the layout;
  - on Linux, the layout's tree is built for the host and the app starts from it with no
    environment variables (`--smoke`, then a capture flight on lavapipe).
- **macOS.** A cloud session can't link for macOS (the cross-check lints only), so the `.app`
  itself is built on the user's Mac with one command. That's also where the first-run check runs.

### 3. Settings and the first-run flow (Antigravity's UI, Claude's integration)

- The UI's settings, controls calibration and last flight are saved under Settings as versioned
  files. A file that's unreadable or from a newer version is set aside and named in a notice,
  not lost and not fatal.
- What the first launch shows (the home screen, any notice about streamed data, the attribution
  that `main.rs` credits today) is Antigravity's design, in M8's UI steps after step 1.
- The note: `docs/design/m8-settings.md` (13 December, gates frozen, for review). Step 1 is the
  store and `Locations::config`; step 2 wires UI step 2's `UiSettings` to it once that lands.

### 4. Presets (Claude, after the M4 bench)

- Performance, Balanced and Quality, as one table of the settings the bench measures: render
  scale, reflections and the far cascade's cadence, and later anything else the bench shows
  matters.
- The plan's targets: Balanced about 1080p internal at 45 FPS or better (p99 under 28 ms) on a
  KJAC approach with scattered cloud; Performance aiming for 60.
- The values come from the M4 bench on the user's Mac. The mechanism can land first with today's
  defaults as Balanced, which changes nothing.

### 5. Streamed pavement (owner to be agreed; `vfs-world`, Codex's lane before it retired)

- Pavement for any airport, generated from OSM aeroways, fetched and cached like the vector
  tiles, with its license in `NOTICE.md`. The overhaul plan's `vfs-bake airports` would also merge
  the X-Plane Gateway's layouts, once its terms are checked.
- **The Gateway's terms, checked 13 December: no ingestion.** OSM stays the source, as the
  overhaul plan says to do when the terms don't allow it. Two reasons:
  - **Access.** The Gateway's API terms (gateway.x-plane.com/api, "API Terms of Use") say access
    "for products or services that primarily serve other flight simulators is not permitted
    without our written permission". VectorFS is such a product.
  - **License.** The same page says "Airport data on the Gateway is licensed under the GNU GPL",
    with no version stated. VectorFS is MIT. Shipping or deriving from GPL data would need a
    decision on what the GPL then requires of the bundle. That's the user's call, with advice,
    not the lead's.
  - Laminar's own documentation (developer.x-plane.com/?p=6508, "About The Default Data") names
    no license for X-Plane's default apt.dat. It points to each data file's first line for its
    source and copyright, and to the Gateway for improving airports.
  - So Gateway layouts would need Laminar's written permission and a decision on the GPL. If
    the user wants to pursue them, the first step is writing to Laminar. Nothing waits on it.
- KJAC's hand-baked layout stays the reference. A gate compares the generated KJAC with it:
  polygons, surface types and the contact materials M7's adapter reads.
- The physics follows the pavement, as at KJAC: M7's contact materials and roughness binding.
- It's the largest part, with its own proposal before code: `docs/design/m8-pavement.md`
  (13 December, with frozen gates, for review).

### 6. The remaining airports (Antigravity's kit; the lead's gate)

- The overhaul plan's order is KJAC, then KBOS, then KJFK, KLAX, EGLL and RJTT, and after that
  a generated layout for every OurAirports airport.
- Runways, lights and PAPIs already draw everywhere. What's missing is pavement (part 5) and
  buildings: the kit is placed only at KJAC.
- Scope, and how far "generated" goes, is Antigravity's to propose. The look is the user's to
  sign off, airport by airport, as KJAC's was.

### 7. Windows smoke tests (Claude)

- A CI job on `windows-latest` runs part 1's tests, `vectorfs --smoke` under WARP, and a
  windowed start and quit.
- It runs when started by hand (the user's choice), once verify passes there: on 16 December an
  airport test failed on macOS and Windows that passes on Linux. The fix is in
  m8-taxiway-seams.md, and m8-cross-platform-tests.md covers what the rest of verify would hit.

### 8. Retiring the web build (the user's call)

- The overhaul plan says "Web and Android go away", and CI already dropped their jobs.
- With the user's word, the web, Tauri, Android and Node sources go, in one reviewed commit, and
  `README.md` and `docs/platform.md` are rewritten for the native app.
- The TypeScript physics is the legacy that the golden traces froze. Its committed outputs and
  `src/physics` stay wherever a gate still reads them, and the commit lists which.
- *16 December, surveyed* (m8-web-retire.md):
  - No gate reads the TypeScript at run time. The committed outputs stay, and the four
    generators that made them would run from the `web-final` tag.
  - `public/assets` is the native app's data and stays.
  - `ci.yml`'s `desktop` job still builds the Tauri app on every main push.
  - Three options and seven gates are there, for the user's choice.

## Owners

| Part | Owner |
| --- | --- |
| 1 Locations, 2 bundle, 4 presets, 7 Windows job | Claude |
| 3 Settings | Claude, with Antigravity's screens |
| UI steps (in flight), first-run screens, the icon, 6's kit | Antigravity |
| 5 Streamed pavement | Claude, as proposed in `m8-pavement.md` (Claude2 has slice 2 ahead) |
| 8 Retiring the web build | Claude, on the user's word |

## The user's choices

1. **The bundle ships the authored assets** rather than downloading them on first run. The lead
   recommends shipping them: it's simpler, and it works offline. Part 2's survey
   (`m8-package.md`) found the app opens ten authored files, 15.9 MB, so the bundle carries
   those and the geoid (18 MB), not the 72.8 MB archive of captures, renders and sources.
2. **The cache is on by default in a packaged app.** Buildings and snow maps need it. A checkout
   keeps today's opt-in.
3. **Retiring the web, Tauri and Android sources** (part 8).
4. **Running the first-run check on a fresh Mac account,** once part 2's bundle exists, and the M4
   bench for part 4.
5. **Windows:** a run started by hand, for part 7, once the airport test that fails on macOS and
   Windows is fixed (m8-taxiway-seams.md).
