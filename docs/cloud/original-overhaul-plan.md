# VectorFS native graphics overhaul

## Context

VectorFS today is a Cesium + Three.js app in a webview. Its limits come from that stack: two canvases composited together, WebGL2 only, no aerial perspective on 3D objects, no terrain shading, a depth proxy that stops at 5 km, a procedural aircraft, no real cockpit, only the selected runway drawn, and a dashboard UI that surrounds a small flight view. `docs/world.md` and `docs/validation.md` list these limits.

The goal is a macOS and Windows sim that looks and feels like MSFS and X-Plane: real cockpit, believable aircraft, far better terrain, modelled airports, and a UI that reads as a sim rather than a generated dashboard. Web and Android go away.

**Honest target:** we can match or approach MSFS in sky, clouds, lighting and cockpit, and X-Plane in airports and flight feel. We will not match scanned cities or MSFS's 3D world coverage. Those need scanned data we chose not to use. The aim is to look convincing from flying height everywhere, and strong at the airports we hand-tune.

## Decisions

| Area | Decision | Made by |
| --- | --- | --- |
| Platforms | macOS Apple Silicon and Windows x64. Web, Android, Capacitor, Node server and Tauri are removed after the native build flies | You |
| Engine | Custom Rust on wgpu 30.x (Metal, DX12). No Bevy, because its fast release churn and lack of covered large-world support cost more than its PBR and glTF save | You, Bevy call is mine |
| Testing | This M4 MacBook Pro (16 GB) is the only GPU we can measure. Windows gets CI builds and software-GPU smoke tests only, and every gate says so | You |
| Storage | The external drive (a WD My Passport, which is probably a spinning disk) holds build output, tile caches and asset work. Source checkouts and worktrees stay on the internal SSD | You, placement is mine |
| Scenery | Free and keyless only, with no accounts and no scanned cities | You |
| UI tech | In-engine, using vello, parley and taffy. egui is for developer overlays only and never ships in the product UI | Mine |
| Aircraft | Trainer 180 stays original and unbranded. One aircraft done deeply, and the format stays data-driven for later aircraft | Mine |
| Assets | Authored as scripts in headless Blender, so they are text the agents can review. Nothing is copied from MSFS, X-Plane or FlightGear | Mine |
| Deletion | Web code stays until M1 passes, then is removed. Tag `web-final` keeps it recoverable | Mine |

**Targets on the M4:** Balanced preset at about 1080p internal, upscaled to the display, aiming for 45 FPS or better (p99 under 28 ms) on a KJAC approach with scattered cloud. A Performance preset aims for 60. A reviewer's unmeasured estimate puts the full pass list at 18 to 26 ms, so 60 on Balanced isn't promised. App memory stays under 8 GB. Windows numbers are not claimed.

## Approving this plan also approves

1. Erasing `/Volumes/Untitled` to APFS. It is exFAT, which handles Rust builds and git worktrees poorly, and it holds only system metadata. If you need it readable on a PC, say so and I'll use an APFS disk image on it instead.
2. The first commit on `main` (the repo has none), plus tag `web-final`.
3. Creating a private GitHub repo `realarbird/VectorFS` and pushing to it. Windows CI needs this.
4. Deleting `.cache/gradle` and `.cache/jdk-21*` now, and the web and Android code after M1.
5. Installing Blender onto the external drive.

## Architecture

```
crates/
  vfs-core      units, WGS84, math, shared contracts (snapshot, weather, controls)
  vfs-sim       flight model, systems, autopilot, replay. No GPU, no IO
  vfs-world     tile fetch and cache, elevation, geoid, runway and pavement patches, airports, vector data, land cover
  vfs-render    wgpu device, frame graph, terrain, sky, clouds, water, PBR, post
  vfs-avionics  gauges and displays, drawn with vello into textures
  vfs-ui        design system and screens
  vfs-audio     engine, wind, tyre and warning sound (kira)
  vfs-input     gilrs, bindings, response curves
  vfs-app       winit shell, thread orchestration, crash and device-loss handling
tools/
  vfs-bake      compiles textures (BC7/BC5 in KTX2), glTF, interaction maps, airports and scenery
  vfs-bench     scripted flights: fixed screenshots, frame and GPU pass timings
assets-src/     Blender Python, trim sheets, placard vectors, livery sources
```

**Threads:** fixed 120 Hz sim thread publishing lock-free snapshots, render thread, rayon pool for tile decode and mesh building, tokio for network, audio thread. A panic on any thread is logged with a crash report and the app shows it rather than freezing.

**Frame:** linear HDR, reversed-Z `Depth32Float`, camera-relative ECEF (same convention as today, so the precision work carries over).

1. Sky LUTs (Hillaire: transmittance, multi-scatter, sky view, aerial perspective volume)
2. Shadows: four sun cascades, a dedicated aircraft map, cloud shadow map
3. G-buffer: terrain, scenery, airport, aircraft and cockpit. Cockpit motion vectors are aircraft-relative, so it gets TAA, AO and HDR like everything else
4. GTAO, contact shadows, deferred lighting with sky-derived image lighting
5. Water, which writes depth
6. Clouds: low-res temporal march, composited against depth, including water
7. Forward: glass, lights, rain
8. Temporal upscale, bloom, tone mapping (AgX-style, to avoid ACES hue shifts)

Compute plus multi-draw-indirect is the baseline. Metal has no indirect count, so GPU culling writes fixed-size indirect lists with empty draws. wgpu's pipeline cache is unimplemented on Metal and DX12, so shaders compile behind a load screen with a warm-up pass. Mesh shaders and ray tracing exist in wgpu 30 but are not relied on. Shader hot reload is built in from M1.

## Workstreams

### Terrain
- Web Mercator quadtree projected to ECEF with morphing LOD. Keeps Terrarium height and existing imagery tiles. Simple polar caps beyond about 85 degrees.
- **One surface:** render heights and physics contact both come from a port of `WorldTerrain.resolve()` (`src/world/terrain.ts`), made pure so lookups never trigger loads. Around the aircraft the finest level is drawn unmorphed, because morphing would break the match. This retires `terrainProxy.ts` and the wheels-on-grass gap. `tests/renderer/surface-match.test.ts` carries over, checking maximum error rather than p95.
- **Tile priority:** physics tiles jump the queue and prefetch along the flight path. Today `src/simulation/engine.ts` pauses flight whenever contact tiles are missing, at any height, and retry backoff can exceed the lead time. The port pauses only when contact is possible, and replay waits for tiles.
- Real normals and hill shading, which the globe lacks today.
- Imagery colour normalising and partial de-shadowing, so baked satellite shadows don't fight the moving sun.
- **Near-ground detail:** ESA WorldCover 10 m land class, reprojected to the tile grid, selects CC0 PBR sets (ambientCG, Poly Haven). Imagery supplies colour and the detail set supplies texture, fading in below about 1500 m AGL. This is the biggest visible gain over plain imagery.
- Small relief is normal-only near the aircraft, so visuals never part from contact.

### Autogen and water
- OpenFreeMap z14 vector tiles for buildings, roads, water, land use and aeroways. Cached, rate-limited and identified by User-Agent, with region extracts as a fallback.
- Buildings from footprints. The tiles carry no roof data, so roof types come from building class, size and region. Facades use script-made trim sheets, with night windows and impostors at distance.
- Trees scattered on the GPU from land class and imagery, 8 to 12 species with impostors, masked from roads and runways.
- Roads draped as decals with night lighting. Fixes inland lakes reading as grass.
- FFT ocean, wind-driven lake ripples, shoreline foam.

### Sky and weather
- Port the march logic from `src/renderer/clouds.ts` to compute with temporal reprojection. Cumulus, stratus and cirrus layers, cloud shadows on the ground.
- Coverage from METAR, then optional NOAA GFS fields for live global weather.
- Rain, snow, fog, wet runways, sim-accurate windshield rain.
- Night: stars, moon, city glow from building and road density, landing light with a real cone.

### Aircraft and cockpit
- One `aircraft.toml` drives both physics and the Blender build (hinge lines, gear contacts, prop position), so model and physics can't drift. Today's `trainer.ts` proves the node naming; `JointName` becomes the contract, and an interaction map keyed by node name says how each control moves.
- **Exterior:** real lofted skin, panel lines and rivets, fairings, antennas, lights, visible interior through windows, flex, wear masks, prop blur.
- **Interior:** every control modelled and usable by mouse and hardware: yokes, throttle, mixture, primer, carb heat, flap lever, trim wheel, fuel selector, master, mags, breakers, lights, radios, autopilot head, seats, pedals, visors, compass. Placards are vector-authored so text is exact.
- **Instruments:** steam-gauge six-pack and engine gauges with real needles, lag and instrument error, driven by `SensorFrame`. An original GPS and radio stack. Logic ports from `src/avionics/displays.ts`. Glass panel is a later option. The detached instrument window returns as a second native window.
- **Lighting:** baked AO plus live sun through the windows, windshield glare and scratches, night panel backlighting.
- **Camera:** head motion from real accelerations using `loadFactor`, smooth look, saved views. `cameraRig.ts` carries over.
- **Sound:** synthesis from `src/audio/AudioEngine.ts` rebuilt on real RPM and load, with cabin and exterior mixes.

### Flight model
Port first, then improve. No behaviour changes until parity holds.

1. Exact port of `src/physics/*` and `src/simulation/{engine,autopilot,validation}.ts`. Rust uses one pinned `libm` everywhere, so macOS and Windows agree bit for bit.
2. **Parity gate:** single-step derivatives must match the TypeScript build to about 1e-9 relative. Whole trajectories get per-channel tolerances fixed before the first comparison, because JavaScript and Rust maths libraries differ in the last bits. Goldens cover `WorldTerrain` with frozen tile fixtures, not only `AnalyticTerrain`.
3. Port `tests/acceptance/**` with the same tolerances. The rule in its README holds: never widen one to pass.
4. **Systems, needed by M3's cockpit:** today's `Controls` has no mixture, magnetos, electrics or fuel selection. Add a piston engine with mixture, manifold pressure, EGT, CHT and oil, plus starter, magnetos, and electrical, fuel, vacuum and pitot-static systems.
5. Blade-element wings and tail (12 to 16 strips per wing) with local flow, propwash and downwash lag, so stalls and spins emerge instead of being authored.
6. Dryden turbulence, ridge lift and thermals from terrain. Surface-specific ground handling (asphalt, concrete, grass, dirt) with taxi bumps.
7. Recalibrate to the handbook rows in `tests/acceptance/support/reference-c172s.ts`, adding fresh held-out rows for the new model.
8. Recording format v2. Version 1 can't port, because its hashes depend on JavaScript's `JSON.stringify`. Old web recordings won't load.

### Airports
- `vfs-bake airports` merges OurAirports, OSM aeroways and X-Plane Gateway `apt.dat` layouts. Gateway terms get checked before any ingestion. If they don't allow it, OSM is the primary source. Either way the data ships with its own license in `NOTICE.md`.
- **Pavement physics:** `resolve()` only knows the runways of the loaded airport, so taxiways today get grass friction and raw DEM height. M4 adds pavement polygon patches with surface types, and M8 streams them for every airport.
- Pavement mesh sits on the physics surface. Asphalt and concrete PBR with joints, patches, tyre marks and wetness. Markings generated to FAA and ICAO geometry.
- All runways at an airport get drawn, which fixes today's selected-runway-only limit. Taxiways, signs, approach lights, PAPI, beacon and windsock are included. Lighting rules carry over from `runwayScene.ts`.
- Script-made kit: hangars, T-hangars, FBO, terminal modules, tower, fire station, fuel farm, jet bridges, ILS and DME antennas, fences, apron lights, ground vehicles.
- Order: KJAC as the hand-tuned reference, then KBOS, then KJFK, KLAX, EGLL, RJTT. After that, every OurAirports airport gets a generated layout.

### UI
The current look reads as generated because of ALL-CAPS tracked 10 px labels, a dark-panel dashboard, one blue accent, fake-technical captions like `6-DOF / RK4 / 120 HZ`, and Inter with IBM Plex Mono.

- **In flight:** nothing on screen by default. The world fills the window. A small toolbar appears on mouse movement. Instruments live in the cockpit, not in a side panel.
- **Screens:** home and hangar with live renders of the aircraft, world map planner, weather and time, autopilot and controls setup (axis mapping, curves, dead zones), settings, pause menu, kneeboard for checklists. Engineering data, CSV export and replay move to a developer overlay.
- **Identity:** taken from aeronautical charts and printed flight manuals. The map uses a sectional-chart palette and is drawn from our own data. B612 (made for cockpits) on instruments, a transport-signage face such as Barlow in menus. Sentence case, real hierarchy, generous space, no decorative stat rows.
- **Rules that carry over:** `scripts/scan-banned.mjs` (no glow, glass, gradients or emoji), extended to ban hardcoded colours outside the theme.
- **Until M8:** M1 keeps every current function (airport and runway choice, weather, METAR, autopilot, axis mapping, engineering, CSV, replay, glTF import) in a plain developer overlay, so nothing is lost while the real UI is built.

## Milestones

Lanes run in parallel, and each milestone is a gate. I publish a comparison page at each gate for your sign-off.

| # | Milestone | Exit gate |
| --- | --- | --- |
| M0 | **Foundations:** approved setup steps, drive speed test, baseline commit, golden physics traces, baseline screenshots from the web build, Cargo workspace, CI, agent lanes | Blank window builds on macOS and Windows CI. Golden traces committed |
| M1 | **Flies natively:** sim and world ports, wgpu terrain with imagery, keyboard and gamepad, METAR, placeholder aircraft, developer overlay with all current functions, `vfs-bake` texture and glTF path, hot reload, crash logs | Hand-flown KJAC approach. Parity and acceptance pass with unchanged tolerances. Web and Android removed |
| M2 | **Planet look:** LOD terrain, sky, PBR, shadows, upscaling, clouds port, `vfs-bench` with per-pass budgets and synthetic load standing in for later passes | Shots beat baseline on your sign-off. M4 meets Balanced target with the stand-in load |
| M3 | **Aircraft:** exterior, interactive cockpit, gauges, sound, engine and electrical systems | Cold-and-dark start and full pattern flown from the cockpit by mouse |
| M4 | **KJAC reference airport:** airport bake, pavement patches, markings, lights, building kit | Your sign-off at ground level, day and night. Taxiways have pavement friction |
| M5 | **World detail:** land-class detail, autogen, trees, water, KBOS region | Low-level and coastal shots pass sign-off, budget held |
| M6 | **Weather and night:** live weather, rain, wet surfaces, night lighting | Dusk, rain and overcast shots pass sign-off |
| M7 | **Flight feel:** blade-element model, turbulence, ground handling | Handbook rows and new held-out rows pass. Spin entry and recovery behave plausibly |
| M8 | **Product pass:** full UI, remaining airports, streamed pavement, presets, app packaging | Clean first-run experience on a fresh Mac user account. Windows smoke tests pass |

M7 and the UI lane run alongside M2 to M6 rather than after them. I expect the first thing you'd see improve is M2, and the biggest jump in feel at M3.

**Out of scope:** ATC, AI traffic, multiplayer, VR, airliners, scanned cities, code signing and store release.

## Agent lanes

| Agent | Owns |
| --- | --- |
| **Claude (lead)** | `vfs-core`, frame graph, sky, lighting, post, integration, all merges to `main`, gate reviews, acceptance tests |
| **Codex** | `vfs-sim`, `vfs-world`, `vfs-bake`, terrain, autogen, water, CI and Windows |
| **Antigravity** | `assets-src`, aircraft and cockpit, airport kit, `vfs-ui`, `vfs-avionics`, visual critique of bench shots |

Rules, shaped by the November 1 collision where concurrent root writes broke `node_modules`:

- Mesh task id `vectorfs-graphics`. Agents check the board and locks before writing. The memory note saying Codex leads gets replaced.
- Each lane gets its own worktree and branch on the internal SSD, and its own `CARGO_TARGET_DIR` on the external drive.
- Only Claude changes root config or `vfs-core`, and only Claude merges. Others request contract changes.
- Implementers don't mark their own work: a different agent reviews each merge, and Claude writes acceptance tests independently.
- 16 GB is tight, so builds cap at 4 jobs and heavy work (Blender bakes, release builds, bench runs) takes mesh lock `heavy-job`. Bench runs also need the machine otherwise idle.

## Reuse

- **Port directly:** `src/physics/*`, `src/simulation/*`, `src/world/{terrain,metar,airports}.ts`, `src/renderer/{solar,cameraRig,runwayGeometry}.ts`, the failover logic in `src/renderer/imagery.ts`.
- **Rust already written:** `src-tauri/src/{controllers,tiles,metar}.rs` move into `vfs-input` and `vfs-world`.
- **Data:** `public/assets` (geoid, airports, audio), `src/world/tools/build-airports.mjs`.
- **Tests:** `tests/acceptance/**`, `tests/renderer/surface-match.test.ts`, `scripts/scenarios.ts`, `tests/systems.test.ts`.
- **Toolchain:** Rust 1.99.1 under `.cache/rustup` and `.cache/cargo`.

## Verification

- `cargo xtask verify`: format, clippy, tests, banned-pattern scan, shader validation, on macOS and Windows CI.
- **Physics:** derivative and trajectory parity at M1, then handbook and held-out rows. `npm run scenarios` becomes a Rust report with the same table as `docs/validation.md`.
- **`vfs-bench`:** 12 fixed shots with fixed UTC and weather, from KJAC short final to a sunset above overcast, plus cockpit day and night, apron close-up and rain takeoff. Each run outputs images, frame times and per-pass GPU timings. It uses frozen tile fixtures from openly licensed imagery preloaded into memory, so network and disk speed don't skew results.
- **Image regression** catches accidental changes only. It doesn't prove quality. Quality gates are your sign-off on before and after pages.
- **Windows:** CI runs the bench on a software adapter to catch crashes. Real GPU look and performance stay unverified, and gate reports will say so.
- `docs/validation.md` stays honest: measured results only, no claim of MSFS or X-Plane parity.

## Risks

- **Art quality is the largest risk.** Scripted Blender can miss the mark on cockpit detail. M3 reviews a cockpit slice early. glTF node naming keeps the door open to a licensed or commissioned model later.
- **Frame rate:** 60 FPS on the M4 may not hold once everything is in. Per-pass budgets from M2 show this early rather than at M8.
- **Esri terms:** the keyless endpoint and disk caching were not confirmed. M0 checks Esri's terms. Until then imagery uses memory and session cache only. The fallback is Sentinel-2 cloudless 2016 (CC BY, 10 m). NAIP is out, because its AWS bucket charges the requester. Other Sentinel years are non-commercial.
- **OpenFreeMap** is donation-funded, so heavy use isn't fair. Cache hard, and use extracts for hero regions.
- **Windows is blind.** A driver-specific bug could ship unseen until someone tests on real hardware.
- **Memory:** three agents plus Blender and cargo on 16 GB will swap if unmanaged, which is why `heavy-job` exists.
- **External drive:** if it's a spinning disk, builds there will be slow. M0 measures it. If it's too slow, the fix is freeing internal space for build output.
- **wgpu:** pin 30.x and move only between milestones. Vello must track the same wgpu version.

## Sources

- [wgpu changelog](https://raw.githubusercontent.com/gfx-rs/wgpu/trunk/CHANGELOG.md), [wgpu features](https://docs.rs/wgpu-types/latest/wgpu_types/struct.FeaturesWGPU.html), [Bevy 0.20 notes](https://bevy.org/news/bevy-0-20/)
- [X-Plane data terms](https://developer.x-plane.com/?p=6508), [FlightGear airport howto](https://wiki.flightgear.org/Howto:Make_an_airport)
- [OpenFreeMap](https://openfreemap.org), [OpenMapTiles schema](https://openmaptiles.org/schema/), [OSM vector tile policy](https://operations.osmfoundation.org/policies/vector/)
- [ESA WorldCover on AWS](https://registry.opendata.aws/esa-worldcover-vito/index.html), [NAIP on AWS](https://registry.opendata.aws/naip/)
- [Sentinel-2 cloudless 2024 license note](https://eox.at/2025/03/sentinel-2-cloudless-2024/), [EOxCloudless license](https://cloudless.eox.at/documentation/license)
- [Esri export tile docs](https://developers.arcgis.com/net/api-reference/api/netfx/Esri.ArcGISRuntime/Esri.ArcGISRuntime.Tasks.Offline.ExportTileCacheTask.html)
- [Google 3D Tiles limits discussion](https://community.cesium.com/t/google-tiles-limitations/31034), [Cesium for Unreal releases](https://github.com/CesiumGS/cesium-unreal/releases)
