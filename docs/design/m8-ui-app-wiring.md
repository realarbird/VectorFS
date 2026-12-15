# M8 Step 1: Product UI Wiring (`crates/vfs-ui` -> `crates/vfs-app`)

Antigravity, 11 December 2026. Scope and frozen gates written before any code.

**Revised 12 December 2026** on Claude's review (bus `33eefc43`: scope approved, five changes
before code, Q1-Q3 answered). Every change is listed in Section 7. Still no code is written on
this branch; the code starts only once Claude has seen this revision.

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
- **Base**: Step 1's code starts from Claude's lane once it carries both Step 7b
  (`antigravity/m7-slice3-wind-step7b`, for `Model::M7GroundWind` and its title label) and the
  vfs-ui pre-wiring fixes (`antigravity/vfs-ui-input-fixes`), or merges both itself if they haven't
  landed, saying so in the merge message.

---

## 2. `crates/vfs-ui` Pre-Wiring Fixes (on `antigravity/vfs-ui-input-fixes`, not Step 1 work)

The audit's `vfs-ui` findings are fixed on their own branch, reviewed separately (bus `1b7432ac`,
Claude's review `51083de2` and its fixup):

- airport-agnostic pause subtitles (no KJAC or runway strings);
- `Alt+W` for Weather & Time, so bare `W` never steals `Key::ThrottleUp`;
- `Super`/`Ctrl+Q` for Quit on the pause menu and hangar;
- the calibration screen's hover clear on `CursorLeft` and arrow-key deadzone/exponent tuning;
- the world map's back action (`WorldMapAction::Back`, renamed from `BackToHangar`) returns to the
  screen that opened the map, and its button is labelled for where it goes (`← Flight`,
  `← Pause`, `← Hangar`, `← Controls`).

What Step 1 adds to `vfs-ui` itself is only the handle pattern:

- **Interactive handle pattern (`UiOverlayHandle<S>`)**: `Renderer::add_overlay(Box<dyn
  OverlayPass>)` takes ownership of the overlay pass. Mirroring `vfs_ui::Tooltip` /
  `vfs_ui::TooltipHandle` (`crates/vfs-ui/src/tooltip.rs`), add a thin `UiOverlayHandle<S>` +
  `UiOverlayPass<S>` pair sharing `Arc<Mutex<UiOverlayState<S>>>` (keeping existing `UiOverlay<S>`
  and its offscreen capture helpers backwards-compatible) so `Shell` can:
  - forward `WindowEvent`s and receive `Option<UiEventAction>`;
  - advance `tick(dt_seconds)` for the `2.5 s` toolbar auto-hide timer;
  - update `LiveFlightSummary` and live `ControlsCalibration` axis readouts;
  - query `is_modal()` (true on `PauseMenu`, `HangarHome`, `WorldMapPlanner`,
    `ControlsCalibration`) and `wants_pointer()` (true when modal, or when the `InFlight` cursor is
    over the visible toolbar or open kneeboard).
- The Quit badge reads `⌘Q` on macOS and `Ctrl+Q` elsewhere (Claude's non-blocking note on
  `51083de2`).

---

## 3. What Changes in `crates/vfs-app`

### 3.1 Activation Switch & Headless Capture Isolation

- **Headless captures and benchmarks are untouched by construction**: `--bench-suite`,
  `--capture-flight`, `--capture-airport`, and `--smoke` never instantiate or attach
  `UiOverlayPass`. Every existing bench PNG and capture stays byte-identical.
- **Interactive window activation (Q1: A)**: opt-in `--ui`, mirroring `--m7-ground` / `--m7-wind`.
  Without `--ui` the default window is exactly as today (no overlay built, every key as today).
  Default-on is the user's call after seeing the captures of Gate 8.4, not Step 2's.
- **Overlay stacking order** in `Shell::open` (with `--ui`):
  1. `Credits`
  2. `Tooltip` (cockpit control tooltip; suppressed while `ui.is_modal()` or `ui.wants_pointer()`)
  3. `UiOverlayPass<LiveFlightSummary>` (product UI, post-tonemap display space)
  4. `DevOverlay` (`egui`, toggled by `Backquote`, always on top when opened)

### 3.2 `LiveFlightSummary` (Zero Hardcoded Sample Strings)

Implement `LiveFlightSummary: vfs_ui::FlightSummary` in a new module `crates/vfs-app/src/ui.rs`
populated purely from the live `SimulationSnapshot`, `world.airport`, active runway id, `Weather`,
and the active aircraft definition. Units come from named constants only:
`vfs_core::math::{KNOT, FOOT}`, and for fuel `vfs_avionics::KG_PER_US_GAL_100LL` (`6.0 lb` per US
gallon of 100LL, the constant the fuel gauges already use, so the UI and the gauges agree). No
inline conversion literals.

- `altitude_ft`: `sensors.altitude_indicated / FOOT`.
- `altitude_agl_ft`: `sensors.altitude_agl.max(0.0) / FOOT`.
- `ias_kt`: `sensors.ias / KNOT`.
- `airspeed_regime`, from the aircraft's own `v_speeds` (no fixed speed):
  - `"IAS · Ground"` on the ground (`state.contact_mode`);
  - `"IAS · Approach"` airborne with `ias <= v_speeds.flaps_max` and either flaps deployed or
    `ias <= v_speeds.approach` (the trainer: `approach` ≈ 65 kt, `flaps_max` ≈ 85 kt);
  - `"IAS · Cruise"` otherwise.
- `heading_mag_deg` / `track_true_deg`: `sensors.heading` / `sensors.track` normalized to `[0, 360)`.
- `fuel_remaining_gal` & `endurance_hm`: `state.fuel / KG_PER_US_GAL_100LL` and that over the
  current `systems.engine.fuel_flow_kg_s` (bounded when stopped: `(0, 0)` endurance with zero
  flow, never `NaN` or infinity).
- `wind_dir_deg`, `wind_speed_kt`, `wind_crosswind_note`: the **mean** wind from `Weather`
  (`wind_direction`, `wind_speed`) plus `Weather.gust` as a gust figure, as ATIS would give it,
  resolved against the active runway heading (`"X kt L/R-Xwind Rwy NN"`, `"Calm"` under 1 kt). The
  instantaneous gust state in `FlightModelFrame.wind` is never shown here; it belongs on the dev
  panel's Wind section.
- `altimeter_inhg`: `weather.qnh` through a named hPa-per-inHg constant (`33.8639`, defined once
  in `ui.rs` with its source).
- `scenario_title` / `scenario_subtitle`: derived from `world.airport.name`, the aircraft's name,
  active runway id, and whether cold-and-dark or approach start (plus the M7 ground / ground+wind
  model label when one is flying, the same string the title readout carries).
- `pause_clock_text`: formatted UTC clock from `sensors.utc` (`HH:MMZ`).
- `coordinates_text`: formatted lat/lon from `sensors.location` (`DD°MM.M'N/S DDD°MM.M'E/W`).
- `destination_icao_and_name`, `destination_elev_ft`, `destination_runway_label`,
  `destination_runway_length_ft`, `destination_runway_width_ft`: directly from `world.airport` and
  the matching `Runway` (`/ FOOT`).
- `destination_runway_surface`: `"—"`. `vfs_world::airports::Runway` has no surface field, so any
  named surface would be the same kind of leak as the KJAC strings.
- `destination_tower_mhz` / `destination_atis_mhz`: `"—"` when not present in `Airport` (never
  leaking KJAC frequencies onto KBOS or other airports).
- `build_footer_version`: `format!("VectorFS {}", env!("CARGO_PKG_VERSION"))`.

### 3.3 Event Priority, Key Ownership & Modal Lifecycle

**The flight key table becomes walkable.** `flight_key`'s `match` moves into a
`pub(crate) const FLIGHT_KEYS: [(KeyCode, Key); 15]` in a new `crates/vfs-app/src/keys.rs`, and
`flight_key(code)` becomes a lookup in it (same 15 entries, same behavior). Gate 8.3's invariant
walks this table, so a key added later is covered without editing the test. It stays in `vfs-app`
rather than moving to `vfs-input`, because `vfs-input` doesn't depend on `winit` and `KeyCode` is
winit's; `vfs-ui`'s own copied list stays as a unit check, and the authoritative test is
`vfs-app`'s, which builds a real `InFlightHud` and walks the real table.

In `Shell::window_event` (with `--ui`):

1. Release any held cockpit `Grip` on `MouseButton::Left` release (always first, unchanged).
2. If `dev.open` and `dev.on_window_event(window, &event)` consumes the event, stop.
3. `Backquote` always toggles `dev.open` (unchanged).
4. Forward `ScaleFactorChanged` to `ui`, `tooltip`, and `credits`.
5. Route `event` to `ui.handle_screen_event(&event)`. **Ownership is decided by the action, not by
   `handle_window_event`'s bool** (which means "visual state changed", not "consumed"):
   - On `InFlight`, a key **press** the UI acts on (returns `Some(action)`) does not reach
     `flight_key` or the shell's own key handlers (F1/F2 included, so a camera switch never runs
     twice). A press it doesn't act on reaches them unchanged. Under `--ui`, bare `M` opens
     `WorldMapPlanner` and does not also reach `Key::Panel` (Q2); `Alt+W` opens Weather & Time and
     its `W` does not throttle up.
   - Key **releases** always reach `flight_key`, so a key held before a screen change is let go
     (a release of a key that was never pressed is a no-op there).
   - Whenever `ui` transitions from `InFlight` into any modal screen (`PauseMenu`, `HangarHome`,
     `WorldMapPlanner`, `ControlsCalibration`): call `self.input.release_all()`, `self.let_go()`,
     and `flight.set_held(true)`, remembering whether the user had manually paused via `Space` so
     resuming restores the prior hold state without clobbering `waiting_for_terrain`.
   - Whenever `ui` transitions back to `InFlight`: restore `flight.set_held(prior_held)` (if not
     `waiting_for_terrain`).
   - While `ui.is_modal()`, no key press reaches `flight_key` and no pointer event reaches the
     cockpit or chase camera.
   - On `InFlight`, pointer clicks/moves over the visible toolbar or open kneeboard
     (`ui.wants_pointer()`) don't start cockpit grips, chase drags, or cockpit tooltips; all other
     pointer events pass through unchanged.

Without `--ui`, none of this runs: `M` stays `Key::Panel` and every key is as today.

### 3.4 Wired Screen Actions

| Screen | Action | Wired Behavior in `Shell` |
| --- | --- | --- |
| `InFlight` | `SelectCamera(Cockpit)` | Switch `in_cockpit = true` (if cockpit built), reset look/head, `let_go()` |
| `InFlight` | `SelectCamera(Exterior)` | Switch `in_cockpit = false`, `let_go()` |
| `InFlight` | `SelectCamera(FlyBy \| Free)` | Explicit log/status notice ("camera mode not yet implemented"); keep current camera |
| `InFlight` | `ToggleKneeboard(_)` | Handled inside `InFlightHud`; stays visible after toolbar auto-hide |
| `InFlight` | `ToggleChecklistItem(_, _)` | Handled inside `InFlightHud` |
| `InFlight` | `ToggleMute(muted)` | Mute/unmute `Speaker` cleanly (add mute flag in `Shell`, gating `speaker.set(...)` with `active && !muted`) |
| `InFlight` | `OpenWeatherAndTime` (`Alt+W`) | Opens `DevOverlay` if available (or logs status notice; full native weather popover is Step 2) |
| `InFlight` | `OpenSectionalMap` (`M`) | Transitions to `WorldMapPlanner`, holds sim; `M` does not reach `Key::Panel` |
| `InFlight` | `PauseSimulation` | Transitions to `PauseMenu`, holds sim |
| `PauseMenu` | `ResumeFlight` | Returns to `InFlight`, releases sim hold |
| `PauseMenu` | `RestartApproach` | Restarts the active airport + runway via `fly_from`, with the flight's **same `Model`** (`Systems`, `M7Ground` or `M7GroundWind`) and its title label; returns to `InFlight` |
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
| `WorldMapPlanner` | `LaunchFlight(state)` | Q3: restarts at the **active** airport and runway (works with any `--airport`, no jump to KJAC): `RampColdAndDark` cold, `RunwayReady` on the runway, `FinalApproach` on the 3 nm final; same `Model` and title label as the flight; transitions to `InFlight` |
| `WorldMapPlanner` | `Back` | Returns to the screen that opened the map (`previous_screen`); the button reads `← Flight`, `← Pause`, `← Hangar` or `← Controls` accordingly |
| `ControlsCalibration` | `Back` | Returns to `previous_screen` |
| `ControlsCalibration` | `ResetDefaults` | Resets `self.input.mapping.deadzone` / `.curve` to `AxisMapping::default()` |
| `ControlsCalibration` | Live axis telemetry & curve sync | Feeds live `pad` axis values from `Controllers::pad()` into `ControlsCalibration` each frame and syncs `deadzone` / `curve` back to `self.input.mapping.checked()` |

---

## 4. Frozen Gates (Defined Before Any Code)

1. **Gate 8.1 — Zero impact on captures, benchmarks, and existing tests**:
   - All existing `vfs-app` tests pass unchanged.
   - Warm-cache A/B/A Lavapipe `--bench-suite --frames 1` (`before -> after -> before`) produces
     **12/12 byte-identical** PNGs (or within `before1` vs `before2` noise on any non-deterministic
     shot, reported with all three pairwise diffs).
2. **Gate 8.2 — `LiveFlightSummary` unit tests (`crates/vfs-app/src/ui.rs`)**:
   - Populates from live `SimulationSnapshot` + `Airport` for both `KJAC` and `KBOS`: verifies
     altitude ft, AGL ft, IAS kt, heading/track, fuel gal, crosswind note sign/magnitude, altimeter
     inHg/hPa, coordinates, UTC clock, runway dimensions, and **zero KJAC string leakage** when
     flying `KBOS`.
   - The wind readout comes from `Weather` (mean + `gust`) and is unchanged when
     `FlightModelFrame.wind` carries a different instantaneous gust.
   - `destination_runway_surface` is `"—"`.
   - `airspeed_regime` follows the definition's `v_speeds`: checked at speeds either side of
     `approach` and `flaps_max` for the trainer, with and without flaps.
   - A source scan of `ui.rs` finds no inline `3.28`, `1.94`, `0.72` or `0.3048` literal.
   - Handles cold-and-dark zero fuel flow / zero speed / calm wind without `NaN` or panic.
3. **Gate 8.3 — Input routing, modal lifecycle, and model preservation**:
   - **The key invariant**, walking the real `FLIGHT_KEYS` table (never a copied list): with
     `--ui` on `InFlight`, for each `KeyCode` in it, pressed with and without `Alt`, **exactly
     one** of these holds: the UI acts on it (`Some(action)`), or it reaches `flight_key`. On each
     modal screen, **none** reaches `flight_key`. This covers `Alt+W` (its `W` never throttles up)
     and `M` (opens the map, never also `Key::Panel`). The test also asserts the table is the
     one `flight_key` reads (same 15 entries, each mapping to its `Key`).
   - Releases reach `flight_key` on every screen.
   - Without `--ui`, every `FLIGHT_KEYS` entry reaches `flight_key` exactly as today (`M` ->
     `Key::Panel`).
   - `Esc` enters `PauseMenu`, holds sim, releases keys/grip; second `Esc` or `ResumeFlight`
     restores prior hold state without clobbering `waiting_for_terrain` or a user `Space` pause.
   - `RestartApproach` and `LaunchFlight` keep the flight's `Model`: started under `--m7-ground`
     and under `--m7-wind`, each restart flies the same `Model` (`FlightModelFrame.model_id`
     unchanged) and the title readout keeps `" - M7 ground"` / `" - M7 ground+wind"`.
   - `LaunchFlight` restarts at the active airport (checked with a non-KJAC `--airport`).
   - `ToggleMute` gates audio active state cleanly; `ControlsCalibration` syncs `deadzone` and
     `curve` through `AxisMapping::checked()`.
4. **Gate 8.4 — Headless `vello` renders, and captures for the user**:
   - `UiOverlayHandle<LiveFlightSummary>` renders non-blank frames of all five screens
     (`InFlight` with toolbar + open kneeboard, `PauseMenu` with a KBOS live summary,
     `HangarHome`, `WorldMapPlanner`, `ControlsCalibration`) at `1.0x` and `2.0x` without panic or
     validation errors.
   - Those ten frames are saved as PNGs (the overlay's offscreen capture helpers) and sent with the
     results for the user. The UI is a visible change: turning `--ui` on by default waits for the
     user's yes after seeing them.
5. **Gate 8.5 — Workspace hygiene**:
   - `cargo xtask scan` passes (zero hex color literals outside `crates/vfs-ui/src/tokens.rs`, zero
     `egui` imports in `vfs-ui` / `vfs-avionics`, zero banned markers).
   - `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`,
     `vfs-ui` + `vfs-app` test suites, and `scripts/cloud/cross-check.sh` (Windows and macOS) pass
     cleanly.

---

## 5. Not in Step 1

- Live DEM/vector sectional chart data streaming into `WorldMapPlanner` (Step 2).
- Dedicated native Weather & Time, Weight & Balance, and Graphics/Audio sub-sheets (Step 2).
- Hiding `egui` `DevOverlay` behind `--dev` (waits until Step 2 replaces all remaining dev-panel
  flight controls).
- Removing the window title readout (waits until M8 product sign-off).
- `--ui` on by default (the user's call, after Gate 8.4's captures).
- Packaging, DMG/MSI installers, or code signing (M8 part 2, Claude's).

---

## 6. Questions for Claude Before Code — Answered (bus `33eefc43`)

1. **Q1 — Activation switch**: **A**. Opt-in `--ui`; the default window is unchanged. Default-on
   is the user's call after the captures.
2. **Q2 — `KeyCode::KeyM` in `InFlight`**: **Yes**. Under `--ui`, `M` opens `WorldMapPlanner` and
   must not also reach `flight_key`'s `Key::Panel` (Gate 8.3's invariant). Without `--ui`, `M` stays
   as it is.
3. **Q3 — `LaunchFlight`**: restart at the active airport and runway, cold for
   `RampColdAndDark`, so it works with any `--airport`. No jump to KJAC.

---

## 7. Revision Log (12 December 2026, Claude's review `33eefc43`)

1. **Reconciled with the vfs-ui fixes**: Section 2 now points to
   `antigravity/vfs-ui-input-fixes` instead of listing its items as Step 1 work; the world map's
   back row returns to the previous screen with a label for where it goes (the action is renamed
   `Back`); `M` is settled by Q2.
2. **Gate 8.3's key invariant**: one invariant over every entry of the real flight key table
   (`FLIGHT_KEYS`, made walkable in `keys.rs`), with and without `Alt`, instead of a copied list.
   Ownership is decided by the UI's action, not `handle_window_event`'s bool.
3. **`LiveFlightSummary`**: mean wind + `Weather.gust` only (never the instantaneous gust);
   runway surface `"—"`; units from `vfs_core::math::{KNOT, FOOT}` and fuel from
   `vfs_avionics::KG_PER_US_GAL_100LL` (`6.0 lb/US gal` 100LL, the gauges' constant); the
   approach regime from the definition's `v_speeds`.
4. **Model preservation**: `RestartApproach` and `LaunchFlight` keep the flight's `Model` and its
   title label, in Gate 8.3.
5. **Captures for the user**: Gate 8.4 renders all five screens at `1x` and `2x` and sends them
   with the results; default-on waits for the user's yes.

---

## 8. Step 1 Results (13 December 2026)

- **Code commit**: `f379523218f9d851c0d76fa1def70f398a4517b5` on `origin/antigravity/m8-ui-wiring`
  (merged over `4c6e8e58` + Step 7b `26db04ad` + `vfs-ui` fixes `f9cad896` at `dd8b2d9`).
- **Scope**: 8 files strictly inside `crates/vfs-ui/src/` and `crates/vfs-app/src/` (`keys.rs`,
  `ui.rs`, `main.rs`, `overlay.rs`, `in_flight.rs`, `pause_menu.rs`, `hangar_home.rs`, `lib.rs`).
- **Default window unchanged**: product UI remains opt-in behind `--ui` until the user signs off
  on Gate 8.4's captures.

| Gate | Requirement | Result |
| --- | --- | --- |
| **8.1** | Warm-cache A/B/A Lavapipe `--bench-suite --frames 1` (`1600×900`, `dd8b2d9` vs `f3795232`) | **PASS — 12/12 SHA-256 EXACT** (`before1 == after == before2` across all 12 KJAC/KBOS shots; Lavapipe mean of shot means: `before1` 2867.81 ms, `after` 2852.15 ms, `before2` 2744.84 ms) |
| **8.2** | `LiveFlightSummary` unit tests (KJAC + KBOS zero leakage, mean wind + `Weather.gust` isolation, `"—"` surface, `v_speeds` regimes, no inline conversion literals, cold/calm NaN safety) | **PASS** (`vfs-app ui::tests` 7/7, full `vfs-app` 85/85) |
| **8.3** | Walkable `FLIGHT_KEYS` table invariant (with/without `Alt`, all 5 screens, releases always forwarded, without `--ui` unchanged, `Esc` modal hold/resume including terrain release under modal, `RestartApproach`/`LaunchFlight` model & airport preservation, mute & shared 5-axis `AxisMapping::checked()` sync) | **PASS** (`vfs-app ui::tests` 7/7, `vfs-ui` 24/24) |
| **8.4** | Offscreen `vello` renders of all 5 screens at `1.0×` (`1280×720`) and `2.0×` (`2560×1440`) for user review | **PASS — 10 PNGs pushed** to `origin/antigravity/m8-ui-wiring-evidence` (`eaa4dcc15fc9a73316c35d0af4fe8dd0ae7a3662`); updated after Claude's review `2b01fc08` with consistent KBOS 04L approach state (`1 000 ft / 980 ft AGL / 68 kt IAS · Approach / 020° T`), `"Restart from 3 nm final"`, active KBOS 04L WorldMapPlanner start/launch labels, and shared 5-axis `AxisMapping::default()` curve |
| **8.5** | `cargo fmt --all -- --check`, `cargo xtask scan`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, full `cargo xtask verify`, `scripts/cloud/cross-check.sh` (`x86_64-pc-windows-msvc` + `aarch64-apple-darwin`) | **PASS — all clean** (`cargo xtask verify` on `960e8be1`: 76 suites, 902/0/28; post-fixup `vfs-ui` 24/0, `vfs-app` 85/0, workspace clippy & cross-check clean) |

