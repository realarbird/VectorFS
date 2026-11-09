# Verification record

Recorded 2026-11-01. The Trainer 180 is an original calibrated engineering model. It has not been validated against flight-test time histories and is not a certified training device.

## Reproduce

```sh
npm ci
npm run verify
npm run scenarios
npm audit --audit-level=moderate
cargo test --manifest-path src-tauri/Cargo.toml --locked
npm run tauri -- build --bundles app
npm run android:sync
cd android
./gradlew --no-daemon assembleDebug
```

Native commands require the prerequisites in `platform.md`. Java 21 is required by Capacitor Filesystem's JVM toolchain. The development machine used Node 24.20.0, Rust 1.99.1, local Eclipse Temurin 21.0.13+9 and Android SDK 36 on an Apple M4 Mac.

## Evidence

- Strict TypeScript, Oxlint, banned-pattern scan, deterministic numerical/flight/system/platform tests and Vite production bundle passed. 131 tests across 14 files pass; no tolerances were widened to hide model errors.
- Numerical checks include layered ISA reference tables, pressure inversion, CAS/TAS conversion, WGS84/pole/dateline round-trips, Earth-rate signs, torque-free conservation, unit quaternions, RK4 fourth-order convergence on smooth analytic problems, timestep halving and six-axis trim residuals below 1e-3 in SI acceleration units.
- Trainer regressions cover stall speeds at flap/bank combinations, stall warning/break response, full-throttle climb, multiple cruise settings, hot/cold/high-altitude cases, takeoff and landing roll, glide, mass/inertia, ground effect, static slope holding, crosswind rollout, uneven touchdown and braking.
- System tests cover PID saturation/capture, recovery from approach power, pause/reset, exact within-runtime replay, rejected corrupt imports, METAR parsing/age/errors, native transport selection/cancellation, persisted cache quotas, snapshot windows and the bounded HTTP service.
- Rust checks/tests and a release macOS `.app` bundle passed. Android `assembleDebug` passed using Java 21. These are local build results. Windows compilation is configured in CI and has not been run on this Mac. CI workflows have not yet run on a remote repository.
- Real terrain/imagery and live METAR were exercised in the in-app browser. A 760-second production-browser autopilot flight finished at 7502 ft against a 7500 ft selection, with finite CSV telemetry and a 91250-tick replay export. The release macOS app also loaded real terrain, advanced physics and opened a live detached instrument window. Active presentation was approximately 58–60 FPS at 1440×900 on this M4 during interactive checks; physics cost was about 0.1–0.3 ms/tick. Paused idle presentation intentionally drops to 4 FPS. These readings are an interactive sample, not a sustained 1080p benchmark or GPU-time measurement.
- The landscape 915×412 layout was inspected using viewport sizing. This does not emulate Pixel 7 GPU, touch hardware, sensors or thermal throttling.

## Native frame time

Measured 2026-11-06 on the Apple M4 (Metal), with a release build and the machine otherwise idle, using `vectorfs --capture-flight <dir> --bench`.
- The view is the chase camera held on the KJAC final at 1600×900.
- The weather is the default's scattered layer (coverage 0.18).
- Each frame's CPU encoding and GPU work are timed in series and waited for: serialized offscreen renderer wall time. The window overlaps the two and also presents, composites and simulates, none of which is timed here, so these are not the window's frame times.
- Since 9 November the bench first renders the held view with the world streaming until nothing is pending for three frames in a row (at most 180 s), so the timed frames neither build terrain nor upload imagery, and records whether it settled under `terrain` in `bench.json`. The figures below predate that: building and uploads still under way, up to 6 ms of mesh building a frame, may be in them.

| Configuration | Mean | p50 | p95 | p99 |
| --- | ---: | ---: | ---: | ---: |
| Everything on | 8.17 ms | 8.12 ms | 8.51 ms | 8.67 ms |
| Clouds off | 6.71 ms | 6.70 ms | 6.92 ms | 7.05 ms |
| Aircraft shadow off | 8.19 ms | 8.17 ms | 8.57 ms | 8.87 ms |
| Temporal anti-aliasing off | 7.41 ms | 7.40 ms | 7.81 ms | 7.96 ms |

So the cloud layer costs about 1.5 ms and temporal anti-aliasing about 0.8 ms; the aircraft shadow is within the run-to-run spread.
- This is one held view, not the plan's 12-shot bench. Overcast, a low view through the layer, and 1080p will cost more.
- Windows is not measured.

### GPU time per pass

`bench.json` also carries `gpu_passes`: each pass's GPU time with everything on, from timestamp queries at its start and end (see `docs/rendering.md`). It has not yet been run on the M4 or any hardware GPU, so there are no per-pass budgets yet.

The only runs so far are on lavapipe (llvmpipe, Linux x86_64 cloud container, four cores, dev build at opt-level 1), 9 November, same view and size, after a 30-second KJAC flight with streamed terrain that replayed exactly. llvmpipe rasterizes on the CPU, so these show the shape of the pipeline, not what a GPU would spend. The table is the run with the terrain settled first (88 frames, 66 s).

| Pass | Mean | p95 |
| --- | ---: | ---: |
| G-buffer | 360.1 ms | 399.7 ms |
| Terrain shadow (three cascades) | 223.3 ms | 268.8 ms |
| Occlusion and blur | 67.6 ms | 82.4 ms |
| Clouds (march and composite) | 49.5 ms | 61.9 ms |
| Temporal | 48.5 ms | 57.6 ms |
| Lighting | 27.5 ms | 34.1 ms |
| Bloom (all levels) | 22.6 ms | 27.7 ms |
| Tone mapping | 17.2 ms | 21.2 ms |
| Aerial perspective | 8.0 ms | 10.5 ms |
| Exposure | 5.7 ms | 7.5 ms |
| Sky view | 5.1 ms | 7.2 ms |
| Aircraft shadow | 2.5 ms | 4.1 ms |
| Transparent | 0.9 ms | 1.3 ms |
| Sky irradiance | 0.2 ms | 0.3 ms |
| All passes | 838.6 ms | 915.3 ms |

The frame's wall time in the same run was 882 ms with everything on, 824 ms without clouds, 861 ms without the aircraft shadow, 814 ms without temporal anti-aliasing and 799 ms without occlusion, so the passes are most of it. Terrain geometry dominates here: every terrain node is drawn into the G-buffer and again into the cascades. An earlier run that timed without settling had the same pass times within 1 % but a 922 ms frame, the difference being mesh building still under way. No aircraft model was built in this container.

The bench also times everything on with the scene rendered at two thirds of the size and upscaled (`two_thirds_scale`; see the temporal pass in `docs/rendering.md`). In a later lavapipe run that settled the same way, it took 769 ms a frame against 895 ms at full size, 14 % less. Little for 44 % fewer pixels, because on lavapipe the frame is dominated by terrain geometry in the G-buffer and the cascades, which upscaling does not reduce: level of detail follows the output's size. A GPU limited by pixels rather than vertices should gain more; that needs a hardware run.

With `--stand-in <ms>` the bench first calibrates a stand-in load for passes not written yet (see `docs/rendering.md`). On lavapipe after the same flight, a 100 ms target measured 104 ms after 24 frames of calibration. The M2 gate run on the M4 needs the stand-in budget decided first.

## Standard-condition flight report

Values from `npm run scenarios`, nominal 2550 lb-class loading, ISA, no wind, level dry hard runway. Published reference figures are recorded with page/figure citations in `tests/acceptance/support/reference-c172s.ts`.

| Flight                          | Model result             | Reference                   |
| ------------------------------- | ------------------------ | --------------------------- |
| Sea-level climb, 74 KCAS        | 759 fpm                  | 730 fpm                     |
| 8000 ft climb, 72 KCAS          | 422 fpm                  | 405 fpm at 0 C              |
| 8000 ft cruise, about 124 KTAS  | 2681 RPM, 10.16 US gal/h | 2700 RPM, 10.4 US gal/h     |
| 8000 ft cruise, 112 KTAS        | 2470 RPM, 8.44 US gal/h  | 2500 RPM, 8.6 US gal/h      |
| Short-field takeoff ground roll | 980 ft                   | 960 ft                      |
| Takeoff over 50 ft              | 1713 ft                  | 1630 ft                     |
| Short-field landing ground roll | 545 ft                   | 575 ft                      |
| Glide at 68 KCAS                | 9.32:1                   | About 9.11:1, chart-derived |

The additional envelope rows were initially selected by a separate reviewer. After their errors were inspected and the induction model was revised, they became calibration regressions. They are not independent held-out evidence. `tests/acceptance/README.md` explains the scenario and tolerance history.

## Open release gates

- Imported NASA NESC trajectory fixtures and cross-browser replay tolerance baselines remain outstanding. Existing analytic/framework tests do not replace them.
- The one-pixel occlusion silhouette gate has not been established. Local terrain proxies, runway surface checks and eye-relative camera math are implemented, but distant terrain/cloud intersections and aerial perspective remain limited as detailed in `world.md`. Exterior rendering has not switched to Cesium Model fallback. Additional 3D Tiles scenery is not enabled.
- The procedural trainer is articulated and glTF loading is supported. There is no licensed photorealistic aircraft/airport scenery pack or claim of MSFS/X-Plane visual parity.
- Landing roll starts after the flare. The complete approach/flare landing distance is not a validated acceptance result. Aerodynamic derivatives, inertia, tire friction and propulsion maps include estimated and fitted coefficients.
- Structural damage, aircraft systems failures and calibrated sensor-error models are outside this implementation. Validity flags cover missing/nonfinite/contact-limit state, rather than a full air-data failure simulation.
- Physical HOTAS, multi-monitor hardware, gyroscope permission flows, Android lifecycle, forced GPU-context restoration and sustained Pixel-7-class 720p / M4 1080p targets need device testing. Desktop WebView/display pacing still applies.
- Native packages are local development artifacts, without distribution signing/notarization or store release credentials.

Treat these as explicit release gates. The implemented modules and green regression suite do not make all four proposed milestones independently accepted.
