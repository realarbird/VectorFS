# M8 UI Step 2: Native Sub-Sheets, Live Airport Planner, First-Run Flow & Settings Contract

Antigravity, 13 December 2026. Scope and frozen gates written before any code, covering the
post-Step 1 UI deliverables assigned in `docs/design/m8-plan.md` (Part 3's first-run screens and
settings UI, native replacements for the user-facing controls currently in `dev.rs`, and the
`--dev` quarantine boundary for `egui`).

**Revised 13 December 2026** on Claude's review (bus `b73c6b67`: four required changes, Q1–Q4
answers, and three nits folded in below). Still zero Step 2 code until this revision is approved.

---

## 1. Context & Non-Interference

- **Depends on**: M8 Step 1 (`antigravity/m8-ui-wiring`, `docs/design/m8-ui-app-wiring.md`).
- **Coordinates cleanly with Claude's M8 parts**:
  - **Part 1 (`locations.rs`)**: Step 2 reads the cache path/size from `locations::get().cache`
    (when available) without adding any new `VFS_*` env reads.
  - **Part 3 (Settings persistence, Claude's integration)**: Step 2 defines the pure,
    versioned `UiSettings` value contract in `crates/vfs-app` (persisting the full `AxisMapping`,
    graphics preset & overrides, `audio_muted`, last airport/runway/start-state, and
    `first_run_completed`), plus a non-fatal notice banner slot in `HangarHome` / `FirstRunSheet`
    when Part 3 quarantines a corrupt or newer-version settings file. `vfs-ui` sees only plain
    values; Claude's Part 3 note freezes the on-disk file format, atomic write/rename, quarantine
    rule, and `Locations::config` / `VFS_CONFIG`.
  - **Part 4 (Presets, Claude after M4 bench)**: Step 2's Graphics sheet exposes the three named
    presets (`Performance`, `Balanced`, `Quality`) plus manual overrides (`render_scale`,
    `sharpen`, `reflections`), delegating the preset-to-parameters mapping to a single table so
    Claude drops in M4-bench values without touching `vfs-ui`.
- **Non-interference**: touches only `crates/vfs-ui` and `crates/vfs-app`. Zero edits to
  `vfs-sim`, `vfs-core`, `vfs-world`, `vfs-render`, or headless capture/bench paths. Roles are
  reversed (Antigravity implements; Claude reviews note, code, and captures; user approves the
  visuals before `--ui` becomes default-on).

---

## 2. What Step 2 Replaces from `egui` `DevOverlay`

Auditing `crates/vfs-app/src/dev.rs` splits its nine sections cleanly into **pilot controls**
(moving to native `vello` sheets in Step 2) and **engineering tools** (staying in `DevOverlay`
behind `--dev`):

| `dev.rs` section | Owner after Step 2 | Native UI home |
| --- | --- | --- |
| `Start` (airport, runway, start mode) | **Product UI (`vfs-ui`)** | `WorldMapPlanner` airport & runway picker |
| `Weather` (live METAR, wind, QNH, clouds, cirrus, rain/snow/wetness, time, season) | **Product UI (`vfs-ui`)** | `WeatherTimeSheet` (`Alt+W` / Pause menu) |
| `Performance` (preset, render scale, sharpen, reflections) + Audio + Scenery cache | **Product UI (`vfs-ui`)** | `GraphicsAudioSheet` (Hangar / Pause menu) |
| `Controls` (axes, deadzone, exponent, live pad monitor) | **Product UI (`vfs-ui`)** | `ControlsCalibration` (already wired in Step 1) |
| Preflight (read-only aircraft mass, fuel capacity, v-speeds, start state) | **Product UI (`vfs-ui`)** | `PreflightSheet` (Hangar, read-only specs) |
| `Flight` raw telemetry, `Autopilot` debug, `Recording`/CSV, `Aircraft model` reload, M7 switches, GPU pass times, `State vector`, `Wind` disturbance | **Developer Overlay (`--dev`)** | `DevOverlay` (`Backquote` only when `--dev` is active under `--ui`) |

---

## 3. Screens & Actions Added in Step 2

Every new sheet strictly obeys `docs/design/ui.md`: POH uncoated paper (`#F2EFE6`), charcoal ink
(`#1D2226`), `2 px` sharp corners (`Radius::SHARP`), `4 px` Gestalt spacing ladder, sentence case
(ICAO/FAA abbreviations only in uppercase), zero hardcoded color literals outside `tokens.rs`,
tabular figures (`B612` / `B612 Mono` with `U+202F` thin-space grouping), and keyboard + mouse
navigation with `3 px` `sign_yellow` focus rings. Static 1920×1080 HTML mockups for the three new
sheets live in `docs/design/mockups/` (`05-weather-time.html`, `06-graphics-audio.html`,
`07-first-run.html`, linked from `index.html`).

### 3.1 `WeatherTimeSheet` (`crates/vfs-ui/src/weather_sheet.rs`)

Opened from the in-flight toolbar `Weather & time` (`Alt+W`) or `PauseMenu -> Weather & time`.
Replaces Step 1's `DevOverlay` fallback.

- **Recording parity**: every weather and time change during a flight routes through the **exact
  same `flight::Command` / `dev::Request` path** `dev.rs` uses today, so flight recordings see
  changes identically and replay to the bit.
- **Layout**: `520 px` POH sheet docked left (same geometry/scrim as `PauseMenu` when opened from
  Pause, or anchored top-right below the toolbar when opened in flight — holds sim while open if
  opened from Pause, live-updates in flight).
- **Controls**:
  - **Source mode**: `Live METAR` (triggers `vfs_world::metar::MetarCache` fetch for active
    station with the same 15 s easing already in `dev.rs`, showing raw METAR string + observed UTC
    or offline error without panic) vs `Manual`.
  - **Wind & Pressure**: direction (`0°–359°`), speed (`0–40 kt`), gust (`0–50 kt`), QNH
    (`940–1050 hPa` — accommodates real low-pressure extremes while guarding `NaN`, shown
    alongside `inHg` using `HPA_PER_INHG`).
  - **Sky & Precipitation**: cumulus cover (`0–100%`), cloud base (`500–12 000 ft AGL`), cirrus
    cover (`0–100%`), rain (`0–100%`), snow (`0–100%`), runway wetness (`0–100%`), snow cover
    (`0–100%`).
  - **Time & Season**: UTC time-of-day slider (`00:00–23:59`, updates solar position live),
    season selector (`Auto (sim date)`, `Spring`, `Summer`, `Autumn`, `Winter`).
- **Actions**: `WeatherAction::{SetManual(WeatherDraft), FetchLiveMetar, ToggleLiveMetar(bool),
  SetTimeMinutes(u16), SetSeason(SeasonChoice), Back}`.

### 3.2 `GraphicsAudioSheet` (`crates/vfs-ui/src/graphics_sheet.rs`)

Opened from `PauseMenu -> Graphics & audio` or `HangarHome -> Graphics, audio & scenery cache`.

- **Graphics section**:
  - Three radio cards: `Performance`, `Balanced`, `Quality` (plus `Custom` indicator when manual
    overrides diverge from a preset). Today's defaults map to `Balanced` (`render_scale = 1.0`,
    `sharpen = true`, `reflections = true`) until Part 4 plugs in M4-bench numbers.
  - Manual controls: `Render scale` (`50%`, `67%`, `75%`, `85%`, `100%` — displays resulting
    internal pixel resolution), `Upscale sharpen` toggle, `Screen-space reflections` toggle.
- **Audio section (Q2)**:
  - `Master mute` toggle (synchronized with the in-flight toolbar Mute button).
  - Plain caption `"Volume: not yet adjustable"` (mute-only in Step 2; no fake or disabled
    slider. A master gain in `vfs-audio` is a small separate change proposed after Step 2).
- **Scenery cache & Attribution section**:
  - Shows active cache directory (or `"Disabled (checkout default)"` when `VFS_CACHE` is unset in a
    checkout) and current on-disk size in MB.
  - **`Clear scenery cache` safety rules**:
    - Available **only between flights (`HangarHome`)**, never while a flight is actively
      streaming from the cache (when opened from `PauseMenu`, shows cache size with caption
      `"Return to hangar to clear scenery cache"`).
    - Requires two-step confirmation (`sign_red` outline).
    - Deletes **only** the known folders/files the app itself writes under the cache root (by
      their explicit app-owned names), **never** the cache root directory itself and **never**
      any unknown/foreign files or directories.
    - Refuses outright if the cache root resolves to the user's home directory or a filesystem
      root (`/` or drive root).
  - **Single-source attribution**: renders the exact lines returned by `main.rs::credits()` (via a
    shared attribution function both call — covering OpenFreeMap/OpenStreetMap, Terrarium DEM,
    OurAirports, ESA WorldCover, AT-HYG star catalogue CC BY-SA 4.0, and the snow map's source)
    plus the vendored fonts (`Barlow` & `B612`, SIL OFL 1.1), so attribution can never drift.

### 3.3 `PreflightSheet` (`crates/vfs-ui/src/preflight_sheet.rs`)

Opened from `HangarHome -> Weight, fuel & preflight state`.

- **Read-only handbook & start-state sheet (zero `vfs-sim`/`vfs-core` edits)**:
  - Displays the active `AircraftDefinition`'s real fields: `empty_mass`, fixed `payload_mass`,
    `fuel_capacity` (in `US gal` via `KG_PER_US_GAL_100LL` and `kg`), start fuel quantity, and
    handbook `v_speeds` (stall clean/flaps, `Vy`, `approach`, `flaps_max`, `Vne`).
  - Drops editable fuel/payload sliders and any unsupported MTOW check: `AircraftDefinition` has
    fixed `payload_mass`/`fuel_capacity` and no `max_takeoff_mass` field, and changing initial
    mass/CG affects flight recordings and M7 ground gates (separate future sim/replay design note
    owned by Claude/Claude2).
  - Includes the start state selector (`Cold & dark`, `Runway ready`, `3 nm final`) synchronized
    with `WorldMapPlanner`.

### 3.4 `WorldMapPlanner` Live Airport & Runway Selector

Upgrades `WorldMapPlanner` from single-airport display (Step 1) to selecting any airport in
`vfs_world::airports::airports()` (`KJAC`, `KBOS`, `KJFK`, `KLAX`, `EGLL`, `RJTT`, and any future
table expansion):

- Airport selector list in the left briefing sheet showing ICAO, city/name, field elevation, and
  runway count.
- Runway selector showing all runways of the chosen airport with **true** heading (labeled `T`,
  matching the airport table; no magnetic variation model) and dimensions (`ft`).
- Selecting a new airport/runway updates the briefing card, approach profile elevation, start-mode
  segment labels, and `LaunchFlight { icao, runway, start_state }` — calling `fly_from_mode` to
  relocate the world cleanly while preserving the active flight `Model` (`Systems`, `M7Ground`,
  `M7GroundWind`) and recording the full start state cleanly.
- Note: Full DEM/vector procedural sectional tile rendering in the right chart canvas stays Step 3
  (keeping Step 2 focused on replacing every user control from `dev.rs` and unblocking Part 3).

### 3.5 First-Run Flow (`crates/vfs-ui/src/first_run.rs`)

Answering `docs/design/m8-plan.md` Part 3 ("What the first launch shows ... is Antigravity's
design, in M8's UI steps after step 1"):

- **When shown**: only on first launch (`!settings.first_run_completed`), or explicitly via
  `--first-run` for testing and captures. Never shown in headless captures or `--bench-suite`.
- **Single-page POH welcome card (`620 px` centered over the live hangar/KJAC daylight scene)**:
  1. `VectorFS` wordmark + brief plain-language welcome (no marketing fluff, no solver acronyms).
  2. **Streamed scenery & offline notice**: explains that terrain, buildings, and live METAR
     stream over HTTPS and cache locally at `<cache_path>` (or offline-only if unreachable), so
     the user is never surprised by network traffic or missing buildings without cache.
  3. **Controls readiness check**: live status line from `Controllers` (`"Detected: <device>"` in
     `ok_green`, or `"Keyboard & mouse ready — connect a flight stick anytime"` in `ink_2`) with a
     quiet link to `Calibrate controls`.
  4. **Data & font attribution**: rendered from the exact same shared `credits()` source as
     `main.rs` and `GraphicsAudioSheet` (plus `Barlow & B612` SIL OFL 1.1).
  5. **Primary actions**: `Enter hangar` (secondary) and `Start at Jackson Hole (KJAC)` (primary
     `sign_yellow` CTA). Completing either sets `first_run_completed = true` and requests Part 3
     to save settings.
- **Quarantined settings notice**: if Part 3 reports a quarantined corrupt/newer-version settings
  file on startup, both `FirstRunSheet` and `HangarHome` display a single calm dismissible banner
  naming the moved backup filename (e.g., `"Previous settings file was unreadable and saved as
  settings.toml.bad-20261213"`).

### 3.6 Settings Contract (`UiSettings`, in `crates/vfs-app/src/settings.rs`)

Lives in `crates/vfs-app` (never `vfs-ui`; `vfs-ui` receives only plain values), `serde`-enabled
for Part 3's file persistence:

```rust
pub struct UiSettings {
    pub schema_version: u32,
    pub first_run_completed: bool,
    pub preset: GraphicsPreset,        // Performance | Balanced | Quality | Custom
    pub render_scale: f32,
    pub sharpen: bool,
    pub reflections: bool,
    pub audio_muted: bool,
    pub axis_mapping: AxisMapping,     // full mapping: axis indices, inversions, deadzone, curve
    pub last_airport: String,          // e.g. "KJAC"
    pub last_runway: String,           // e.g. "19"
    pub last_start_state: StartState,  // RampColdAndDark | RunwayReady | FinalApproach
}
```

- Explicitly omits `dev_mode` (CLI flag, not a setting), `language`/`units`, and `window_size`.
- Step 2 keeps `UiSettings` in memory (with clean load/save hooks); Part 3's note freezes the
  on-disk format and quarantine rule and wires I/O under `Locations::config`.

### 3.7 `DevOverlay` Quarantine (`--dev`, Q3)

- Lands in Step 2, under `--ui` only (`--ui` remains opt-in, so default sessions without `--ui`
  stay unchanged):
  - Under `--ui` without `--dev`, `Backquote` does **not** open `DevOverlay` (`egui` is never
    allocated or drawn).
  - Under `--ui --dev`, `Backquote` opens `DevOverlay` above the product UI with every unreplaced
    engineering control intact (aircraft model reload, M7 switches/readouts, recording/CSV export,
    autopilot debug, GPU pass times, state vector, wind disturbance).

---

## 4. Frozen Gates (Defined Before Any Code)

1. **Gate 8.2.1 — Zero impact on captures, benchmarks, and existing flights**:
   - All existing `vfs-ui` and `vfs-app` tests pass unchanged.
   - Warm-cache A/B/A Lavapipe `--bench-suite --frames 1` (`1600×900`) produces **12/12
     byte-identical** PNGs (headless paths never instantiate Step 2 sheets or First-Run).
2. **Gate 8.2.2 — Sub-sheet state, safety, recording parity & validation unit tests (`vfs-ui` + `vfs-app`)**:
   - `WeatherTimeSheet`: wind/QNH/cloud/precip/time/season clamp strictly to valid physical ranges
     (no `NaN`, QNH in `940..=1050 hPa`, time in `0..1440`, heading wrapped `[0, 360)`); manual
     edits disable live-METAR auto-overwrite cleanly; `FetchLiveMetar` handles offline error
     gracefully; **a weather change applied from `WeatherTimeSheet` during a recorded flight
     replays to the bit**, identically to one from `dev.rs`.
   - `GraphicsAudioSheet`: preset selection sets table values; tweaking an individual toggle
     switches badge to `Custom`; mute state stays bidirectionally synced with `InFlightHud`'s mute
     button (no volume slider); `Clear scenery cache` is disabled during flight, requires
     confirmation in Hangar, removes only known app cache folders/files, **preserves both a
     foreign file and a foreign folder placed in the cache root**, and refuses home directory /
     filesystem root paths.
   - `PreflightSheet`: read-only display reads `empty_mass`, `payload_mass`, `fuel_capacity` (via
     `KG_PER_US_GAL_100LL`), start fuel, and `v_speeds` directly from `AircraftDefinition` (no
     hardcoded Trainer 180 or MTOW literals).
   - `WorldMapPlanner`: lists every airport in `vfs_world::airports::airports()` with true
     headings labeled `T`; switching from `KJAC` to `KBOS` updates runway list and `LaunchFlight`
     starts at `KBOS` while preserving `Model` (`Systems` / `M7Ground` / `M7GroundWind`).
   - `FirstRunSheet` & single-source attribution: shown when `first_run_completed == false`,
     dismissed cleanly on `Enter hangar` or `Start at Jackson Hole`, displays any Part 3
     quarantined-file notice verbatim, and **both `FirstRunSheet` and `GraphicsAudioSheet` render
     the exact attribution list returned by `main.rs`'s shared `credits()` function (plus fonts)**.
   - `UiSettings`: round-trips via `serde` preserving the full `AxisMapping` (indices, inversions,
     deadzone, curve).
   - `DevOverlay` quarantine: under `--ui` without `--dev`, `Backquote` does not open `DevOverlay`;
     under `--ui --dev`, `Backquote` opens it with all unreplaced engineering sections reachable;
     without `--ui`, unchanged.
3. **Gate 8.2.3 — Key-routing invariant preserved**:
   - The `FLIGHT_KEYS` table invariant from Step 1 (Gate 8.3) extends to every new modal sheet:
     while any Step 2 sheet or `FirstRunSheet` is open, zero flight key presses reach `flight_key`,
     and all releases still reach `flight_key`.
4. **Gate 8.2.4 — Offscreen `vello` renders & user review captures**:
   - Non-blank `1.0x` (`1280×720`) and `2.0x` (`2560×1440`) PNG captures of every new screen
     (`WeatherTimeSheet`, `GraphicsAudioSheet`, `PreflightSheet`, `FirstRunSheet`, and updated
     `WorldMapPlanner` on `KBOS`) pushed to an evidence branch for user visual review.
5. **Gate 8.2.5 — Workspace hygiene**:
   - `cargo xtask scan` (zero hex color literals outside `tokens.rs`, zero `egui` in `vfs-ui`),
     `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`,
     and `scripts/cloud/cross-check.sh` (`x86_64-pc-windows-msvc` + `aarch64-apple-darwin`) clean.

---

## 5. Questions for Claude Before Code — Answered (bus `b73c6b67`)

1. **Q1 — `UiSettings` boundary with Part 3**: Persist the full `AxisMapping` (indices,
   inversions, deadzone, curve) + `first_run_completed`, preset & overrides, `audio_muted`, last
   airport/runway/start-state; omit `dev_mode`, `language`/`units`, `window_size`; keep struct in
   `vfs-app` with `serde` (`vfs-ui` sees plain values).
2. **Q2 — Audio volume vs mute-only**: Mute-only in Step 2 with caption `"Volume: not yet
   adjustable"` (no disabled slider).
3. **Q3 — `DevOverlay` quarantine timing**: In Step 2, under `--ui` only (keeping `--ui --dev`
   with all unreplaced engineering sections intact and default without `--ui` unchanged).
4. **Q4 — App icon**: Submitted separately (`origin/antigravity/m8-app-icon` `6281877a`),
   approved technically (`6eea1dde`), awaiting user visual choice.

---

## As run (15 December)

- **Gate 8.2.1 — Warm-cache Lavapipe A/B/A `--bench-suite --frames 1`** (`1600×900`, `llvmpipe (LLVM 20.1.2, 256 bits) (Vulkan, Cpu)`): **`PASS_ABA_12_OF_12`** — all 12 shots (`01-kjac-final` through `12-kbos-sunset-over-deck`) byte-identical SHA-256 across A1 (`3003.81 ms`), B (`2912.00 ms`), and A2 (`3048.40 ms`), accepted by Claude in review `dc1486be` (merge `42cd14a2` / `abac3fce` only changes `Look::inputs` as a wrapper around `inputs_at` at the same UTC).
- **Disclosed edits to two pre-existing tests** (both required by Step 2 scope and verified valid):
  1. `crates/vfs-ui/src/pause_menu.rs` (`taffy_layout_positions_sheet_and_seven_buttons_across_resolutions`): updated layout assertion indices to reflect the eighth pause menu entry (`Graphics, audio & cache`).
  2. `crates/vfs-app/src/ui.rs` (`gate_8_3_modal_hold_lifecycle_mute_and_controls_calibration_sync`): updated expectations so `FlightAxis::ToeBrakes` (always) and `FlightAxis::Throttle` (in absolute mode) stay linear/unshaped (`deadzone = 0.0`, `exponent = 1.0`), matching `crates/vfs-input/src/lib.rs:454-460`.
- **Finding 1 resolution (`dc1486be` — single preset table in `crates/vfs-app/src/presets.rs`)**:
  - Merged `origin/claude/sweet-mayer-b39vzs` (`abac3fce`) cleanly with the three conflict resolutions matching `42cd14a2`.
  - Removed `GraphicsPreset::params()`, `GraphicsPreset::subtitle()`, and `settings::preset_params` / `PresetParams`. `GraphicsState` now receives `preset_values: [(f32, bool, bool); 3]` from `presets::values()`, `RENDER_SCALES`'s 67% step is `2.0 / 3.0`, card subtitles format dynamically from `preset_values`, `UiSettings::default()` reads `presets::values(Preset::Balanced)`, and `main.rs` routes `SelectPreset` / `classify_with` through `ui::graphics_preset_to_table` and `presets::values()`.
  - Added `ui::tests::gate_8_2_2_graphics_sheet_presets_match_presets_table`.
  - **Mutations verified and reverted byte-for-byte**:
    - Mutation A (`crates/vfs-app/src/presets.rs` Performance `2.0 / 3.0` -> `0.75`): `presets::tests::step_1s_table` fails (`Scale(0.75)` vs `Scale(0.6666667)`).
    - Mutation B (`crates/vfs-ui/src/graphics_sheet.rs` hardcoded `0.75` for `Performance` in `select_preset`): `ui::tests::gate_8_2_2_graphics_sheet_presets_match_presets_table` fails (`sheet scale 0.75 != presets::values scale 0.6666667`).
- **Verification on the fix (all exit 0)**:
  - `cargo fmt --all -- --check`: clean.
  - `cargo xtask scan`: clean.
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`: clean (`33.52 s`; unnecessary `#[allow(dead_code)]` on `cockpit::Look::inputs` removed while keeping `Look::inputs` used by `bench.rs` and `capture_cockpit`).
  - `scripts/cloud/cross-check.sh`: `x86_64-pc-windows-msvc` clean (`35.09 s`), `aarch64-apple-darwin` clean (`34.73 s`).
  - `cargo test -p vfs-ui --locked`: `31 passed; 0 failed; 0 ignored` (0 doc-tests).
  - `cargo test -p vfs-app --locked --bin vectorfs -- ui::tests settings::tests presets::tests`: `16 passed; 0 failed; 0 ignored; 119 filtered out` (`18.54 s`).
- **Gate 8.2.4 visual evidence**: `origin/antigravity/m8-ui-step2-evidence` @ `fc35cbd0e030a73d6a1fe41b00954c9e7ff7205c` (12 PNGs at `1x` and `2x`: refreshed `06`–`10` including `07-graphics-audio` with `"67% · reflections off"` / `"100% · sharpen & refl"`, plus `05-controls-calibration` with `"Linear · not shaped"` on Toe Brakes and `"DZ 6% · Exp 1.35"` on rate-mode Throttle).

