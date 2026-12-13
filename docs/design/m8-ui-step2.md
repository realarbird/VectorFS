# M8 UI Step 2: Native Sub-Sheets, Live Airport Planner, First-Run Flow & Settings Contract

Antigravity, 13 December 2026. Scope and frozen gates written before any code, covering the
post-Step 1 UI deliverables assigned in `docs/design/m8-plan.md` (Part 3's first-run screens and
settings UI, native replacements for the user-facing controls currently in `dev.rs`, and the
`--dev` quarantine boundary for `egui`).

---

## 1. Context & Non-Interference

- **Depends on**: M8 Step 1 (`antigravity/m8-ui-wiring`, `docs/design/m8-ui-app-wiring.md`).
- **Coordinates cleanly with Claude's M8 parts**:
  - **Part 1 (`locations.rs`)**: Step 2 reads the cache path/size from `locations::get().cache`
    (when available) without adding any new `VFS_*` env reads.
  - **Part 3 (Settings persistence, Claude's integration)**: Step 2 defines the pure,
    versioned `UiSettings` value contract (graphics choice, audio mute/volume, `AxisMapping`,
    last flight airport/runway/start-state, `first_run_completed`), plus a non-fatal notice banner
    slot in `HangarHome` / `FirstRunSheet` when Part 3 quarantines a corrupt or newer-version
    settings file. Claude owns file I/O, atomic write/rename, and `Locations::config` /
    `VFS_CONFIG`.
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
| Preflight (fuel load, payload/CG check, start state) | **Product UI (`vfs-ui`)** | `PreflightSheet` (Hangar) |
| `Flight` raw telemetry, `Autopilot` debug, `Recording`/CSV, `Aircraft model` reload, GPU pass times, `State vector`, `Wind` disturbance | **Developer Overlay (`--dev`)** | `DevOverlay` (`Backquote` only when `--dev` is active) |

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

Opened from the in-flight toolbar `Weather & time` (`Alt+W`) or `PauseMenu -> Weather & time of
day`. Replaces Step 1's `DevOverlay` fallback.

- **Layout**: `520 px` POH sheet docked left (same geometry/scrim as `PauseMenu` when opened from
  Pause, or anchored top-right below the toolbar when opened in flight — holds sim while open if
  opened from Pause, live-updates in flight).
- **Controls**:
  - **Source mode**: `Live METAR` (triggers `vfs_world::metar::MetarCache` fetch for active
    station with the same 15 s easing already in `dev.rs`, showing raw METAR string + observed UTC
    or offline error without panic) vs `Manual`.
  - **Wind & Pressure**: direction (`0°–359°`), speed (`0–40 kt`), gust (`0–50 kt`), QNH
    (`960–1050 hPa` shown alongside `inHg` using `HPA_PER_INHG`).
  - **Sky & Precipitation**: cumulus cover (`0–100%`), cloud base (`500–12 000 ft AGL`), cirrus
    cover (`0–100%`), rain (`0–100%`), snow (`0–100%`), runway wetness (`0–100%`), snow cover
    (`0–100%`).
  - **Time & Season**: local/UTC time-of-day slider (`00:00–23:59`, updates solar position live),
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
- **Audio section**:
  - `Master mute` toggle (synchronized with the in-flight toolbar Mute button).
  - `Master volume` (`0–100%`, wired once `vfs-audio` exposes gain, or disabled with clear caption
    if `vfs-audio` is mute-only — no fake dead slider).
- **Scenery cache & Attribution section**:
  - Shows active cache directory (or `"Disabled (checkout default)"` when `VFS_CACHE` is unset in a
    checkout) and current on-disk size in MB.
  - `Clear scenery cache` button with two-step confirmation (`sign_red` outline, removes cached
    tiles inside the cache directory only; never deletes outside `cache`).
  - Compact open-data attribution block: `OpenFreeMap / OpenStreetMap (ODbL)`, `Mapzen Terrarium
    DEM`, `OurAirports (Public Domain)`, `Barlow & B612 (SIL OFL 1.1)`.

### 3.3 `PreflightSheet` (`crates/vfs-ui/src/preflight_sheet.rs`)

Opened from `HangarHome -> Weight, fuel & preflight state`.

- **Fuel & Weight**:
  - Fuel quantity control (`0` to tank capacity, shown in `US gal` via `KG_PER_US_GAL_100LL` and
    `kg`), computing real total mass (`empty_mass + pilot/payload + fuel`) against the aircraft's
    `max_takeoff_mass` (`1 157 kg` for Trainer 180) and warning clearly in `sign_red` if over
    MTOW (clamping launch within legal limits).
  - Start state selector (`Ramp cold & dark`, `Runway ready`, `3 nm final`) synchronized with
    `WorldMapPlanner`.
  - Reads handbook limits directly from `AircraftDefinition` (zero hardcoded Trainer 180 numbers).

### 3.4 `WorldMapPlanner` Live Airport & Runway Selector

Upgrades `WorldMapPlanner` from single-airport display (Step 1) to selecting any airport in
`vfs_world::airports::airports()` (`KJAC`, `KBOS`, `KJFK`, `KLAX`, `EGLL`, `RJTT`, and any future
table expansion):

- Airport selector list in the left briefing sheet showing ICAO, city/name, field elevation, and
  runway count.
- Runway selector showing all runways of the chosen airport with true/magnetic heading and
  dimensions (`ft`).
- Selecting a new airport/runway updates the briefing card, approach profile elevation, and
  `LaunchFlight { icao, runway, start_state }` — calling `fly_from_mode` to relocate the world
  cleanly while preserving the active flight `Model` (`Systems`, `M7Ground`, `M7GroundWind`).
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
  4. **Data & font attribution**: concise `OpenStreetMap / OpenFreeMap · Mapzen Terrarium ·
     OurAirports · Barlow & B612` notice (matching `credits.rs` and `NOTICE.md`).
  5. **Primary actions**: `Enter hangar` (secondary) and `Start at Jackson Hole (KJAC)` (primary
     `sign_yellow` CTA). Completing either sets `first_run_completed = true` and requests Part 3
     to save settings.
- **Quarantined settings notice**: if Part 3 reports a quarantined corrupt/newer-version settings
  file on startup, both `FirstRunSheet` and `HangarHome` display a single calm dismissible banner
  naming the moved backup filename (e.g., `"Previous settings file was unreadable and saved as
  settings.toml.bad-20261213"`).

### 3.6 Settings Contract (`UiSettings`, Pure Data for Part 3)

Defined in `crates/vfs-app/src/settings.rs` (or `crates/vfs-ui` for the pure UI fields, re-exported
by `vfs-app`) with `schema_version: u32 = 1`:

```rust
pub struct UiSettings {
    pub schema_version: u32,
    pub first_run_completed: bool,
    pub preset: GraphicsPreset,        // Performance | Balanced | Quality | Custom
    pub render_scale: f32,
    pub sharpen: bool,
    pub reflections: bool,
    pub audio_muted: bool,
    pub axis_deadzone: f32,
    pub axis_curve: f32,
    pub last_airport: String,          // e.g. "KJAC"
    pub last_runway: String,           // e.g. "19"
    pub last_start_state: StartState,  // RampColdAndDark | RunwayReady | FinalApproach
}
```

- Step 2 keeps `UiSettings` in memory (with clean load/save hooks); Part 3 wires the on-disk TOML
  read/write/quarantine under `Locations::config` without changing any `vfs-ui` API.

### 3.7 `DevOverlay` Quarantine (`--dev`)

- Once Steps 3.1–3.4 replace all pilot controls from `dev.rs`:
  - Under `--ui` without `--dev`, `Backquote` does **not** open `DevOverlay` (`egui` is never
    allocated or drawn).
  - Passing `--ui --dev` keeps `Backquote` opening `DevOverlay` above the product UI for
    engineering telemetry, autopilot debug, CSV export, and glTF reload.
  - Without `--ui` (while `--ui` remains opt-in until the user approves captures), `Backquote`
    behaves exactly as today.

---

## 4. Frozen Gates (Defined Before Any Code)

1. **Gate 8.2.1 — Zero impact on captures, benchmarks, and existing flights**:
   - All existing `vfs-ui` and `vfs-app` tests pass unchanged.
   - Warm-cache A/B/A Lavapipe `--bench-suite --frames 1` (`1600×900`) produces **12/12
     byte-identical** PNGs (headless paths never instantiate Step 2 sheets or First-Run).
2. **Gate 8.2.2 — Sub-sheet state & validation unit tests (`vfs-ui` + `vfs-app`)**:
   - `WeatherTimeSheet`: wind/QNH/cloud/precip/time/season clamp strictly to valid physical ranges
     (no `NaN`, QNH in `960..=1050 hPa`, time in `0..1440`, heading wrapped `[0, 360)`); manual
     edits disable live-METAR auto-overwrite cleanly; `FetchLiveMetar` handles offline error
     gracefully.
   - `GraphicsAudioSheet`: preset selection sets table values; tweaking an individual toggle
     switches badge to `Custom`; mute state stays bidirectionally synced with `InFlightHud`'s mute
     button; `Clear scenery cache` requires confirmation and refuses any path outside the cache
     root.
   - `PreflightSheet`: fuel & weight calculations use `AircraftDefinition` + `KG_PER_US_GAL_100LL`
     (no hardcoded Trainer 180 literals); overweight warning triggers at `> max_takeoff_mass`.
   - `WorldMapPlanner`: lists every airport in `vfs_world::airports::airports()`; switching from
     `KJAC` to `KBOS` updates runway list and `LaunchFlight` starts at `KBOS` while preserving
     `Model` (`Systems` / `M7Ground` / `M7GroundWind`).
   - `FirstRunSheet`: shown when `first_run_completed == false`, dismissed cleanly on `Enter
     hangar` or `Start at Jackson Hole`, and displays any Part 3 quarantined-file notice verbatim.
   - `DevOverlay` quarantine: under `--ui` without `--dev`, `Backquote` does not open `DevOverlay`;
     under `--ui --dev`, `Backquote` opens it; without `--ui`, unchanged.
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

## 5. Questions for Claude Before Code

1. **Q1 — `UiSettings` boundary with Part 3**: Does the `UiSettings` struct in Section 3.6 cover
   everything Part 3 wants to persist in `settings.toml` (version 1), or should any additional
   fields (e.g., `dev_mode`, `window_size`, `language`/`units`) be included from the start?
2. **Q2 — Audio volume vs mute-only**: `vfs-audio`'s `Speaker` currently exposes active/mute
   gating (`speaker.set(active && !muted)`). Should Step 2 keep `GraphicsAudioSheet`'s audio
   section mute-only (no fake slider) until `vfs-audio` adds master gain, or add a master gain
   field to `vfs-audio` in Step 2?
3. **Q3 — `DevOverlay` quarantine timing**: Should `--dev` quarantine of `Backquote` under `--ui`
   land in Step 2 (once weather/airport/graphics/audio move to native sheets), or wait until
   `--ui` becomes default-on?
4. **Q4 — App icon (`assets-src/app/icon.{icns,ico,png}`)**: `m8-plan.md` assigns "the icon" to
   Antigravity, and Part 2 moved the old Tauri attitude-indicator icon into `assets-src/app/`.
   Would you/the user like a fresh vector-rendered native icon matching VectorFS's POH / FAA
   signage aesthetic as a small separate PR, or keep the existing icon for the first bundle?
