# M8 Step 1: Product UI Wiring (`crates/vfs-ui` -> `crates/vfs-app`)

Antigravity, 11 December 2026. Scope and frozen gates written before any code.

`crates/vfs-ui` already implements the five product screens specified in `docs/design/ui.md`
(`InFlightHud`, `PauseMenu`, `HangarHome`, `WorldMapPlanner`, `ControlsCalibration`) and their
`vello 0.11` `OverlayPass` (`UiOverlay<S: FlightSummary>`), but `crates/vfs-app` currently wires
only `vfs_ui::Credits` and `vfs_ui::Tooltip`. This note defines Step 1 of wiring the product UI
into the interactive native window (`crates/vfs-app`) without touching `vfs-sim`, `vfs-core`, or
any headless capture/bench path.

---

## 1. Non-Interference & Ordering

- Touches only `crates/vfs-ui` and `crates/vfs-app` (zero edits to `vfs-sim`, `vfs-core`,
  `vfs-world`, `vfs-render`, or any M7 flight-model code).
- Roles are reversed for this task: Antigravity implements on `antigravity/m8-ui-wiring`, and
  Claude reviews the scope/gates first, then reviews the code before merging.
- No implementation code is written until Claude approves this note and answers the questions in
  Section 6.

---

## 2. Pre-Existing `crates/vfs-ui` Issues Caught During Audit (Fixed in Step 1)

1. **Hardcoded KJAC subtitle in `PauseAction::SectionalMap` (`crates/vfs-ui/src/pause_menu.rs:259`)**:
   `PauseAction::SectionalMap` currently hardcodes `"Inspect KJAC airspace, frequencies, and terrain
   profile"` even when `FlightSummary` is KBOS or another airport. Fix: make the subtitle
   airport-agnostic (`"Inspect airspace, frequencies, and terrain profile"`). (Note: verified that
   `InFlightHud::is_toolbar_visible()` in `in_flight.rs:448` already includes `self.kneeboard_open`,
   keeping both the toolbar and kneeboard visible while the kneeboard is open per `ui.md §5.1`.)
2. **Flight-control key collision (`crates/vfs-ui/src/in_flight.rs:604`)**:
   `InFlightHud::handle_window_event()` binds bare `KeyCode::KeyW` to
   `InFlightAction::OpenWeatherAndTime`, which collides directly with `Key::ThrottleUp` (`W`) in
   `crates/vfs-app/src/main.rs:1692`. Fix: require `Alt+W` (updating `shortcut_badge` from `"W"` to
   `"Alt+W"`), so bare `W` never steals throttle in flight. Verify that every flight control key
   (`Arrow*`, `W`, `S`, `A`, `D`, `Q`, `E`, `B`, `F`, `C`, `Space`) passes through unobstructed
   during `UiScreen::InFlight`.
3. **Interactive handle pattern (`UiOverlayHandle<S>`)**:
   `Renderer::add_overlay(Box<dyn OverlayPass>)` takes ownership of the overlay pass. Mirroring
   `vfs_ui::Tooltip` / `vfs_ui::TooltipHandle` (`crates/vfs-ui/src/tooltip.rs`), add a thin
   `UiOverlayHandle<S>` + `UiOverlayPass<S>` pair sharing `Arc<Mutex<UiOverlayState<S>>>` (keeping
   existing `UiOverlay<S>` and its offscreen capture helpers backwards-compatible) so `Shell` can:
   - forward `WindowEvent`s and receive `Option<UiEventAction>`,
   - advance `tick(dt_seconds)` for the `2.5 s` toolbar auto-hide timer,
   - update `LiveFlightSummary` and live `ControlsCalibration` axis readouts,
   - query `is_modal()` (true on `PauseMenu`, `HangarHome`, `WorldMapPlanner`,
     `ControlsCalibration`) and `wants_pointer()` (true when modal, or when `InFlight` cursor is
     over the visible toolbar or open kneeboard).

---

## 3. What Changes in `crates/vfs-app`

### 3.1 Activation Switch & Headless Capture Isolation

- **Headless captures and benchmarks are untouched by construction**: `--bench-suite`,
  `--capture-flight`, `--capture-airport`, and `--smoke` never instantiate or attach
  `UiOverlayPass`. Every existing bench PNG and capture stays byte-identical.
- **Interactive window activation**: Controlled by Q1 below (proposed: opt-in `--ui` switch in
  Step 1, mirroring `--m7-ground` / `--m7-wind`, so existing default interactive workflows stay
  unchanged until user UI sign-off; or default-on starting on `UiScreen::InFlight` with pointer
  idle so the opening frame is 100% unobstructed 3D world).
- **Overlay stacking order** in `Shell::open`:
  1. `Credits`
  2. `Tooltip` (cockpit control tooltip; suppressed while `ui.is_modal()` or `ui.wants_pointer()`)
  3. `UiOverlayPass<LiveFlightSummary>` (product UI, post-tonemap display space)
  4. `DevOverlay` (`egui`, toggled by `Backquote`, always on top when opened)

### 3.2 `LiveFlightSummary` (Zero Hardcoded Sample Strings)

Implement `LiveFlightSummary: vfs_ui::FlightSummary` in a new module `crates/vfs-app/src/ui.rs`
populated purely from the live `SimulationSnapshot`, `world.airport`, active runway id, `Weather`,
and active aircraft model:

- `altitude_ft`: `sensors.altitude_indicated * 3.280_839_895` (`m -> ft`).
- `altitude_agl_ft`: `sensors.altitude_agl.max(0.0) * 3.280_839_895`.
- `ias_kt`: `sensors.ias * 1.943_844_492` (`m/s -> kt`).
- `airspeed_regime`: `"IAS · Ground"` if `state.contact_mode`, `"IAS · Approach"` if flaps
  deployed or below `85 KIAS`, else `"IAS · Cruise"`.
- `heading_mag_deg` / `track_true_deg`: `sensors.heading` / `sensors.track` normalized to `[0, 360)`.
- `fuel_remaining_gal` & `endurance_hm`: from `state.fuel` (`kg / 0.72` -> L -> US gal) and
  current `systems.engine.fuel_flow_kg_s` (bounded gracefully when stopped/idle, e.g. `(0, 0)` if
  fuel empty).
- `wind_dir_deg`, `wind_speed_kt`, `wind_crosswind_note`: from `Weather` (or `FlightModelFrame.wind`
  gust readout when `--m7-wind` is active) resolved against the active runway heading (`"X kt L/R-Xwind Rwy NN"`, or `"Calm"` when `< 1 kt`).
- `altimeter_inhg`: `weather.qnh / 33.863_89`.
- `scenario_title` / `scenario_subtitle`: derived from `world.airport.name`, `aircraft.name`,
  active runway id, and whether cold-and-dark or approach start (plus M7 ground/wind model label if
  enabled).
- `pause_clock_text`: formatted UTC clock from `sensors.utc` (`HH:MMZ`).
- `coordinates_text`: formatted lat/lon from `sensors.location` (`DD°MM.M'N/S DDD°MM.M'E/W`).
- `destination_icao_and_name`, `destination_elev_ft`, `destination_runway_label`,
  `destination_runway_length_ft`, `destination_runway_width_ft`: directly from `world.airport` and
  the matching `Runway` (`m -> ft`).
- `destination_runway_surface`: `"Asphalt"`.
- `destination_tower_mhz` / `destination_atis_mhz`: `"—"` when not present in `Airport` (never
  leaking KJAC frequencies onto KBOS or other airports).
- `build_footer_version`: `format!("VectorFS {}", env!("CARGO_PKG_VERSION"))`.

### 3.3 Event Priority & Modal Lifecycle

In `Shell::window_event`:

1. Release any held cockpit `Grip` on `MouseButton::Left` release (always first, unchanged).
2. If `dev.open` and `dev.on_window_event(window, &event)` consumes the event, stop.
3. `Backquote` always toggles `dev.open` (unchanged).
4. Forward `ScaleFactorChanged` to `ui`, `tooltip`, and `credits`.
5. Route `event` to `ui.handle_screen_event(&event)`:
   - Whenever `ui` transitions from `InFlight` into any modal screen (`PauseMenu`, `HangarHome`,
     `WorldMapPlanner`, `ControlsCalibration`):
     - call `self.input.release_all()`, `self.let_go()`, and `flight.set_held(true)` (remembering
       whether the user had manually paused via `Space` so resuming from `PauseMenu` restores the
       prior hold state cleanly without clobbering `waiting_for_terrain`).
   - Whenever `ui` transitions back to `InFlight`:
     - restore `flight.set_held(prior_held)` (if not `waiting_for_terrain`).
   - While `ui.is_modal()` is true, consume all pointer and flight-key events so cockpit clicks,
     chase drag, and keyboard flight controls never fire behind a modal sheet.
   - While on `UiScreen::InFlight`:
     - pointer clicks/moves over the visible toolbar or open kneeboard (`ui.wants_pointer()`) do
       not start cockpit grips, chase drags, or show cockpit tooltips;
     - all other pointer events and all flight keys (`Arrow*`, `W/S/A/D/Q/E/B/F/C/Space`) pass
       through to cockpit/flight control handling unchanged.

### 3.4 Wired Screen Actions

| Screen | Action | Wired Behavior in `Shell` |
| --- | --- | --- |
| `InFlight` | `SelectCamera(Cockpit)` | Switch `in_cockpit = true` (if cockpit built), reset look/head, `let_go()` |
| `InFlight` | `SelectCamera(Exterior)` | Switch `in_cockpit = false`, `let_go()` |
| `InFlight` | `SelectCamera(FlyBy \| Free)` | Explicit log/status notice ("camera mode not yet implemented"); keep current camera |
| `InFlight` | `ToggleKneeboard(_)` | Handled inside `InFlightHud`; stays visible after toolbar auto-hide |
| `InFlight` | `ToggleChecklistItem(_, _)` | Handled inside `InFlightHud` |
| `InFlight` | `ToggleMute(muted)` | Mute/unmute `Speaker` cleanly (add mute flag in `Shell`, gating `speaker.set(...)` with `active && !muted`) |
| `InFlight` | `OpenWeatherAndTime` | Opens `DevOverlay` if available (or logs status notice; full native weather popover is Step 2) |
| `InFlight` | `OpenSectionalMap` | Transitions to `WorldMapPlanner`, holds sim |
| `InFlight` | `PauseSimulation` | Transitions to `PauseMenu`, holds sim |
| `PauseMenu` | `ResumeFlight` | Returns to `InFlight`, releases sim hold |
| `PauseMenu` | `RestartApproach` | Restarts current airport + runway via `fly_from`, returns to `InFlight` |
| `PauseMenu` | `SectionalMap` | Transitions to `WorldMapPlanner` |
| `PauseMenu` | `ControlsAndCalibration` | Transitions to `ControlsCalibration` |
| `PauseMenu` | `EndFlightToHangar` | Transitions to `HangarHome`, holds sim |
| `PauseMenu` | `WeatherAndTime` | Opens `DevOverlay` (or logs notice; Step 2 builds native popover) |
| `PauseMenu` | `QuitToDesktop` | `event_loop.exit()` |
| `HangarHome` | `FlyNow` | Returns to `InFlight`, resumes sim |
| `HangarHome` | `PlanFlightOnMap` | Transitions to `WorldMapPlanner` |
| `HangarHome` | `ControlsAxesAndCalibration` | Transitions to `ControlsCalibration` |
| `HangarHome` | `QuitToDesktop` | `event_loop.exit()` |
| `HangarHome` | `WeightFuelAndPreflight \| TrafficPatternsAndApproaches \| GraphicsAudioAndScenery` | Explicit notice (Step 2 sub-sheets); no silent no-op |
| `WorldMapPlanner` | `LaunchFlight(state)` | Applies cold-and-dark vs runway vs 3 nm final start via `fly_at` / `fly_from` for active airport (or KJAC/KDIJ per Q3), transitions to `InFlight` |
| `WorldMapPlanner` | `BackToHangar` | Transitions to `HangarHome` |
| `ControlsCalibration` | `Back` | Returns to `previous_screen` |
| `ControlsCalibration` | `ResetDefaults` | Resets `self.input.mapping.deadzone` / `.curve` to `AxisMapping::default()` |
| `ControlsCalibration` | Live axis telemetry & curve sync | Feeds live `pad` axis values from `Controllers::pad()` into `ControlsCalibration` each frame and syncs `deadzone` / `curve` back to `self.input.mapping.checked()` |

---

## 4. Frozen Gates (Defined Before Any Code)

1. **Gate 8.1 — Zero impact on captures, benchmarks, and existing tests**:
   - All existing `vfs-app` tests pass unchanged.
   - Warm-cache A/B/A Lavapipe `--bench-suite --frames 1` (`before -> after -> before`) produces
     **12/12 byte-identical** PNGs (or within `before1` vs `before2` noise on any non-deterministic
     shot).
2. **Gate 8.2 — `LiveFlightSummary` unit tests (`crates/vfs-app/src/ui.rs`)**:
   - Populates from live `SimulationSnapshot` + `Airport` for both `KJAC` and `KBOS`: verifies
     altitude ft, AGL ft, IAS kt, heading/track, fuel gal, crosswind note sign/magnitude, altimeter
     inHg/hPa, coordinates, UTC clock, runway dimensions, and **zero KJAC string leakage** when
     flying `KBOS`.
   - Handles cold-and-dark zero fuel flow / zero speed / calm wind without `NaN` or panic.
3. **Gate 8.3 — Input routing, modal lifecycle, and `vfs-ui` bug-fix tests**:
   - `vfs-ui`: `PauseAction::ALL` labels and subtitles contain zero hardcoded `"KJAC"` strings.
   - `vfs-ui`: bare `KeyCode::KeyW` in `InFlightHud` returns `(false, None)` (never steals throttle
     `W`), while `Alt+W` triggers `InFlightAction::OpenWeatherAndTime`; `KeyCode::KeyK`,
     `KeyCode::KeyV`, `KeyCode::Escape`, `KeyCode::F1..F4` behave as specified; `kneeboard_open`
     keeps `InFlightHud` visible after `tick(3.0)` and hides once closed.
   - `vfs-app`: state-machine unit tests verify:
     - `Esc` enters `PauseMenu`, holds sim, releases keys/grip; second `Esc` or `ResumeFlight`
       restores prior hold state without clobbering `waiting_for_terrain` or user `Space` pause;
     - while modal, flight keys and pointer drags are blocked; while `InFlight`, `W/S/A/D/Q/E/B/F`
       reach flight input;
     - `ToggleMute` gates audio active state cleanly;
     - `ControlsCalibration` syncs `deadzone` and `curve` through `AxisMapping::checked()`.
4. **Gate 8.4 — Headless `vello` render smoke tests**:
   - `UiOverlayHandle<LiveFlightSummary>` renders non-blank `PauseMenu` (with KBOS live summary)
     and `InFlight` (toolbar + open kneeboard) frames at both `1.0x` and `2.0x` scale factors
     without panic or validation errors.
5. **Gate 8.5 — Workspace hygiene**:
   - `cargo xtask scan` passes (zero hex color literals outside `crates/vfs-ui/src/tokens.rs`, zero
     `egui` imports in `vfs-ui` / `vfs-avionics`, zero banned markers).
   - `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`,
     and `vfs-ui` + `vfs-app` test suites pass cleanly.

---

## 5. Not in Step 1

- Live DEM/vector sectional chart data streaming into `WorldMapPlanner` (Step 2).
- Dedicated native Weather & Time, Weight & Balance, and Graphics/Audio sub-sheets (Step 2).
- Hiding `egui` `DevOverlay` behind `--dev` (waits until Step 2 replaces all remaining dev-panel
  flight controls).
- Removing the window title readout (waits until M8 product sign-off).
- Packaging, DMG/MSI installers, or code signing.

---

## 6. Questions for Claude Before Code

1. **Q1 — Activation switch**: Should Step 1 wire `UiOverlayPass` behind an opt-in `--ui` CLI
   switch first (mirroring `--m7-ground` and `--m7-wind`, keeping default interactive behavior
   unchanged until the user's cockpit UI review), or enable it by default in interactive windows
   (starting on `UiScreen::InFlight` with pointer-hidden toolbar so the viewport is 100% clear)?
   - *Proposal*: Option A (`--ui` opt-in first) for zero-surprise rollout, switching to default in
     Step 2 after user review.
2. **Q2 — `KeyCode::KeyM` in `InFlight`**: Today `M` maps to `Key::Panel`, which logs
   `"the instrument panel is not native yet"` (`crates/vfs-app/src/main.rs:2105`). When the product
   UI is active, is letting `M` open `WorldMapPlanner` directly fine (keeping `M` unchanged when
   `--ui` is off)?
3. **Q3 — `WorldMapPlanner::LaunchFlight(InitialAircraftState)`**: In Step 1 (before live airport
   search/picking in Step 2), should `LaunchFlight(FinalApproach | RunwayReady | RampColdAndDark)`
   restart at the **current** airport (`world.airport` + active runway, switching `cold` on/off for
   `RampColdAndDark` vs `FinalApproach`), or jump specifically to `KJAC`?
   - *Proposal*: Restart at the active airport/runway so it works consistently regardless of
     `--airport`.
