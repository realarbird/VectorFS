# VectorFS UI Design Specification

## 1. Why the Legacy Web UI Read as Generated

Auditing `src/ui/layout.ts` and `src/ui/style.css` (1,319 lines) exposes six structural habits that made the web build look like an AI-authored SaaS dashboard rather than a flight simulator:

1. **Dashboard framing around a small viewport:** A 49 px top bar, a persistent left sidebar, a 2D bottom instrument drawer, and a bottom status strip boxed the 3D world into roughly 58% of the window area.
2. **Tracked 10 px uppercase micro-labels:** Every button, section title, input caption, and badge used `font-size: 10px` with `letter-spacing: 0.06em` to `0.13em` (`CURRENT FLIGHT`, `PRIMARY FLIGHT DISPLAY`, `FETCH LIVE METAR`, `DETACH INSTRUMENTS`). When everything shouts in tracked capitals, hierarchy disappears.
3. **Default template fonts:** `Inter` paired with `IBM Plex Mono` is the universal default of generated developer dashboards.
4. **Dark slate boxes with a single Tailwind-blue accent:** Surfaces (`#0b0d10`, `#12151a`, `#1a1e24`), 1 px slate borders (`#2a303c`, `#343d4c`), and `#3b82f6` primary fills/accents mirror generic cloud-console templates, reinforced by more than 40 ad-hoc hex literals outside `:root`.
5. **Decorative pseudo-technical filler:** Captions such as `6-DOF / RK4 / 120 HZ`, `ADC / AHRS`, `GPS / TRUE`, `180 HP`, and `VFS / TRAINER 180` occupied permanent screen real estate without helping the pilot fly.
6. **Instruments divorced from the aircraft:** Putting flat 2D gauges in a permanently docked bottom bar made the 3D aircraft feel like a preview widget rather than a cockpit you sit inside.

---

## 2. Design Direction: Charts, Flight Manuals, and Airport Signage

VectorFS draws its visual language from three real physical artifacts every pilot handles:

- **Printed Pilot's Operating Handbooks (POH / AFM):** Warm uncoated paper stock (`#F2EFE6`), crisp charcoal ink (`#1D2226`), clear tabular specifications, numbered checklists with physical check boxes, and generous margins.
- **FAA VFR Sectional Aeronautical Charts:** Hypsometric terrain relief tints, hydrography, lat/lon graticules with minute ticks, towered blue (`#1F4F8F`) versus non-towered lithographic magenta (`#85295C`) airport symbols, dashed Class D cylinders, Maximum Elevation Figures, and cased course lines.
- **FAA AC 150/5340-18G Taxiway & Runway Guidance Signs:** High-contrast black-on-yellow (`#1D2226` on `#F2C230`) and yellow-on-black location frames for active selection, and white-on-red (`#FAF8F2` on `#B3261E`) strictly for mandatory hold/warning actions.

### Core Coherence Rule: One Choice per Axis

Every screen inherits the exact same structural constants from `crates/vfs-ui/src/theme.rs`:

| Axis | Single System Choice | What Is Forbidden |
| --- | --- | --- |
| **Corner radius** | `2 px` (`Radius::SHARP`) everywhere | Mixing pill buttons, 8–12 px cards, and square inputs |
| **Surface depth** | Flat matte tonal steps + `1 px` / `1.5 px` / `2 px` solid rules | Drop-shadow halos, glass blur, translucent frosted cards, gradients |
| **Interactive accent** | Airport signage yellow (`#F2C230`) paired with `#1D2226` ink | Generic blue (`#3B82F6`), purple, cyan, or multi-hue status badges |
| **Casing** | Sentence case for all prose, headings, buttons, and labels | All-caps labels or positive `letter-spacing` on UI text |
| **Spatial grid** | `4 px` base (`4, 8, 12, 16, 24, 32, 48, 64, 96`) | Arbitrary pixel margins or uniform spacing between unrelated groups |

Uppercase is reserved strictly for real-world aviation identifiers that are uppercase by ICAO/FAA standard (`KJAC`, `KDIJ`, `RWY 19`, `VFR`, `KIAS`, `MSL`, `AGL`, `UTC`, `ATIS`, `VOR`, `CTAF`), set with zero added tracking.

---

## 3. Design Tokens (`crates/vfs-ui/src/theme.rs`)

All colors are specified in sRGB hex and converted once into linear-light `vello::peniko::Color` constants inside `theme.rs`. Hardcoded color literals outside `theme.rs` are banned by `cargo xtask scan`.

### 3.1 Paper & Ink Palette (Menus, Sheets, Kneeboard, Planner)

| Token | Hex | Contrast vs `--paper` | Role |
| --- | --- | --- | --- |
| `paper` | `#F2EFE6` | — | Primary menu, manual, and planner sheet background |
| `paper_raised` | `#FAF8F2` | — | Buttons, text fields, data tables, active cards |
| `sheet` | `#E6E1D3` | — | Recessed headers, table totals, hover state on raised controls |
| `ink` | `#1D2226` | **13.95 : 1** | Primary body copy, headings, heavy structural borders, primary CTA fill |
| `ink_2` | `#464D53` | **7.48 : 1** | Secondary descriptions, field labels, inactive metadata |
| `ink_3` | `#5D646A` | **5.05 : 1** | Units (`ft MSL`, `KIAS`, `nm`, `gal`) and keyboard shortcut hints (WCAG AA >= 4.5:1) |
| `rule` | `#CFC9B9` | 1.38 : 1 | Non-interactive hairline row dividers inside grouped tables |
| `rule_strong` | `#857F70` | **3.48 : 1** | Interactive input and button boundaries (WCAG 1.4.11 >= 3.0:1) |

### 3.2 Airport Signage & Semantic Tokens

State is never communicated by color alone: active selections combine fill inversion, an inset/outset rule frame, or an explicit check/pressed indicator.

| Token | Hex | Contrast Pair | Role |
| --- | --- | --- | --- |
| `sign_yellow` | `#F2C230` | **9.58 : 1** with `#1D2226` | Active camera/tab selection, focus ring (`3 px`), primary launch action on planner |
| `sign_black` | `#1D2226` | **9.58 : 1** with `#F2C230` | Ink and border pair on `sign_yellow` controls and map leg callouts (never used for uppercase status badges) |
| `sign_red` | `#B3261E` | **6.54 : 1** with `#FAF8F2` | Destructive actions (`End flight`), stall/exceedance warnings |
| `ok_green` | `#255C3A` | **6.92 : 1** on `#F2EFE6` | Hardware calibration confirmed, positive terrain clearance note |

### 3.3 Night Cabin & In-Flight Toolbar Tokens

Used permanently for the unobtrusive in-flight mouse-reveal strip (so it does not glare over dusk/night skies) and optionally for the kneeboard/pause sheet when sun elevation is below `-6°`:

| Token | Hex | Contrast vs `night_surface` | Role |
| --- | --- | --- | --- |
| `night_surface` | `#1B2024` | — | Solid matte toolbar and night-mode sheet fill (never translucent glass) |
| `night_surface_2` | `#252B30` | — | Button hover and keycap fill on night surfaces |
| `night_text` | `#F2EFE6` | **14.30 : 1** | Toolbar button labels |
| `night_text_2` | `#BAB6AC` | **8.10 : 1** | Shortcut hints and compact weather summary in toolbar |
| `night_rule` | `#4D565E` | **3.10 : 1** | Outer `1.5 px` border and vertical group dividers |

### 3.4 Sectional Chart Symbology Palette (World Map Planner Only)

| Token | Hex | Role |
| --- | --- | --- |
| `chart_blue` | `#1F4F8F` | Towered airports (`KJAC`), Class B/C/D airspace rings, VOR compass roses, MEF figures |
| `chart_magenta` | `#85295C` | Non-towered airports (`KDIJ`), Class E transition rings (lithographic ink, never neon) |
| `chart_water` / `chart_shore` | `#BCD8E2` / `#4B81A1` | Lakes, braided rivers, and shoreline strokes |
| `chart_road` | `#B8563B` | Valley highway visual landmarks |
| `terrain_0` .. `terrain_5` | `#E3EAD0`, `#EBE6C4`, `#E8DAB0`, `#DFC898`, `#D2B480`, `#C19E6B` | Hypsometric elevation bands derived directly from `vfs-world` DEM |
| `contour` | `#AA8E5F` | Index contour strokes between elevation bands |

---

## 4. Typography & Spatial Hierarchy

### 4.1 Typefaces (Vendored SIL OFL 1.1 Assets)

1. **`Barlow` (400, 500, 600, 700) & `Barlow Semi Condensed` (500, 600):** Drawn from California highway and rail transport signage. Used for all screen titles, buttons, form labels, checklist prose, and chart Maximum Elevation Figures.
2. **`B612` (400, 700) & `B612 Mono` (400, 700):** Commissioned by Airbus and ENAC specifically for cockpit display legibility under vibration and glance reading. Used for all numeric readouts, frequencies (`118.075`), headings (`194°`), airspeeds (`68 KIAS`), altitudes (`7 340 ft`), coordinates, METAR strings, shortcut hints, and `vfs-avionics` gauge dials.

- **Tabular figures & thin-space grouping:** `font-variant-numeric: tabular-nums` (`tnum` OpenType feature in `parley`) is enabled globally so changing airspeed, altitude, or fuel numbers never jitter horizontally. Because `B612` assigns its `,` glyph a full digit-wide `tnum` advance cell (which makes `"6,231"` visually read like `"6, 231"`), all 4+ digit aviation figures outside raw FAA chart airport data blocks use an ICAO/SI narrow no-break thin space (`U+202F`, e.g., `6 231 ft`, `10 500 ft`) consistently.
- **Font vendoring & `NOTICE.md`:** Static HTML mockups in `docs/design/mockups/` may link Google Fonts, **but the shipped native product must never fetch fonts over the network**. When `crates/vfs-ui` starts, `Barlow` and `B612` `.ttf` files are vendored in-repo and their SIL Open Font License 1.1 copyright and license notices are added to `NOTICE.md`.
- **Keyboard shortcuts:** Menu rows and toolbar buttons must never display permanent `<kbd>` keycap boxes on every row (which makes menus read as a developer tool). Shortcuts are revealed quietly on `:hover` or `:focus-visible`, supplemented at most by a single plain-text footer legend line.

### 4.2 Type Scale (1x Logical Pixels)

| Token | Size / Line Height | Weight & Family | Usage |
| --- | --- | --- | --- |
| `display` | `48 px` / `1.05` | Barlow 700 | Splash / major milestone header only |
| `h1` | `36 px` / `1.12` | Barlow 600–700 | Hangar wordmark, Pause menu primary location title |
| `h2` | `26 px` / `1.15` | Barlow 600 | Sheet titles (`Flight plan`, `Controls & calibration`) |
| `h3` | `20 px` / `1.20` | Barlow 600 | Card headers (`Trainer 180`, `Jackson Hole, Wyoming`) |
| `lead` | `17 px` / `1.35` | Barlow 500 / B612 700 | Primary buttons (`44 px` min height), key table readouts |
| `body` | `15 px` / `1.45` | Barlow 400–500 | Default UI copy, checklist items, toolbar buttons, form inputs |
| `caption` | `13 px` / `1.25` | Barlow 500 / B612 Mono 400 | Field labels, units, airport data blocks (`12 px` minimum solely inside keycaps and chart ticks) |

### 4.3 Gestalt Proximity Ladder

To eliminate the flat, uniform spacing of generated forms, spacing doubles at each structural boundary:

- **Label to its own control:** `4–8 px` (`s1`–`s2`)
- **Control to sibling control in the same group:** `12 px` (`s3`)
- **Group to distinct group / section:** `24–32 px` (`s5`–`s6`)
- **Sheet outer padding:** `32–48 px` (`s6`–`s7`)

---

## 5. Screen Specifications & Mockups

Static 1920×1080 HTML mockups live in `docs/design/mockups/` (pure text/SVG committed to git; rendered 1920×1080 PNG review captures live in `$VFS_ASSETS_OUT/design-mockups/`). Open `docs/design/mockups/index.html` to view all screens together.

### 5.1 In Flight (`docs/design/mockups/01-in-flight.html`)

- **Default steady state (`?state=idle`):** Empty world. The 3D viewport occupies the entire `1920×1080` window (`100%` area). No top bar, no sidebar, no bottom 2D instrument panel, no FPS or coordinate banner. All flight and engine instruments live physically on the 3D cockpit panel (or in an optional detached second native window on multi-monitor setups).
- **Pointer-reveal toolbar (default mockup view):** Moving the mouse reveals a single `44 px` tall solid matte bar (`night_surface`, `1.5 px` `night_rule` border) centered `16 px` from the top edge. It hides cleanly after `2.5 s` of pointer inactivity unless a popover is open.
  - **Camera group:** `Cockpit`, `Exterior`, `Fly-by`, `Free` (shortcuts `F1`–`F4` shown on hover/focus tooltip, never as permanent keycap boxes). Active camera uses `sign_yellow` fill + `sign_black` ink + `aria-pressed`/active frame.
  - **Flight tools group:** `Checklist`, `Sectional map`, `Weather & time` (with inline summary `16:42 · 190°/08 kt`), `Mute`.
  - **System group:** `Pause`.
- **Kneeboard (`?kneeboard=1` or `K`):** A `356 px` wide paper POH checklist card anchored top-right (`Before landing`, etc.) with interactive check boxes and handbook target values (`65 KIAS`, `Both`, `Rich`).

### 5.2 Pause Menu (`docs/design/mockups/02-pause-menu.html`)

- **Layout:** Pressing `Esc` freezes the simulation frame behind a flat `46%` matte charcoal scrim (zero blur) and docks a `540 px` wide full-height printed manual sheet along the left edge (`2 px` solid `ink` right border).
- **Content hierarchy:**
  1. Sentence-case `Flight paused` header + local and UTC clock (no uppercase status badge).
  2. Context heading (`Jackson Hole approach` / `Trainer 180 · 2.8 nm final for Runway 19`).
  3. Compact `2×3` printed flight-state table (`Altitude`, `Indicated airspeed`, `Heading & track`, `Fuel remaining`, `Surface wind`, `Altimeter`) set in `B612` bold with muted units (`7 340 ft MSL`).
  4. Grouped sentence-case action stack: `[Resume flight, Restart 3 nm final for Runway 19]` separated by `24 px` from `[Weather & time of day, Sectional flight planner, Controls, axes & response curves, Graphics & audio]`, with `End flight and return to hangar` anchored at the foot in `sign_red` outline, shortcuts revealed on hover/focus, and a single quiet footer legend (`Esc Resume · R Restart · M Map · O Options`).
  5. **Approach-plate reference strip** anchored bottom-right over the frozen world (`KJAC · Field elevation 6 451 ft · Runway 19 6 300 × 150 ft PAPI-4L · Jackson Tower 118.075 · ATIS 125.100`).

### 5.3 World-Map Flight Planner (`docs/design/mockups/03-world-map-planner.html`)

- **Two-pane structure:** Left `468 px` flight-plan briefing sheet (`paper`) + right `1452 px` procedural VFR sectional chart with a `196 px` bottom vertical terrain-clearance profile.
- **Procedural VFR sectional chart (drawn in `vello` from `vfs-world` data, zero third-party web tiles):**
  - Hypsometric elevation polygons and index contours generated from DEM tiles.
  - Rivers, lakes, and valley road landmarks from vector scenery data.
  - Authentic sectional symbology: blue towered (`KJAC`) vs magenta non-towered (`KDIJ`) airport glyphs with actual runway-heading bars inside the circle, airport data blocks (elevation, lighting, longest runway in hundreds of feet, CTAF), dashed Class D ceiling boxes (`[75]`), VOR compass roses, and quadrangle Maximum Elevation Figures.
  - Cased yellow-on-black course polyline (`KDIJ -> TETON PASS -> KJAC`) with magnetic course and leg distance callouts.
- **Vertical terrain profile (`2 nm` lateral corridor):** Plots both centerline terrain elevation and highest ridge within `2 nm` of track against the planned climb, cruise (`10 500 ft MSL`), and `3°` approach profile, reporting exact minimum terrain clearance (`2 069 ft over Teton Pass`).
- **Left flight-plan sheet:** Route leg table with totals (`Distance`, `Time enroute`, `Cruise`, `Trip fuel`), initial state selector (`Ramp cold & dark`, `Runway ready`, `3 nm final`), aircraft/cruise fields, mass & CG check against the `1 157 kg` envelope, live METAR strip, and primary signage-yellow launch CTA.

### 5.4 Hangar & Home (`docs/design/mockups/04-hangar-home.html`)

- **Live 3D background:** The window opens directly into a real-time wgpu hangar scene showing our own Trainer 180 (`N180VF`) parked in natural daylight near open hangar doors (camera orbits gently on drag).
- **Left POH binder sheet (`472 px` wide, `32 px` inset):**
  - Clean `VectorFS` wordmark (`Barlow 700`, `36 px`) without marketing slogans or solver acronyms.
  - **Quick flight-release card (`Ready to fly` in sentence case):** Resumes the pilot's last flight setup in one keypress (`Enter` / `Fly now`).
  - **Navigation stack:** `Plan flight on sectional map`, `Weight, fuel & preflight state`, `Traffic patterns & approaches`, separated from `Controls, axes & calibration` and `Graphics, audio & scenery cache`, with shortcuts revealed on hover/focus, controller readiness status (`Flight stick, throttle & pedals — Calibrated`), a single quiet footer shortcut legend, and `Quit to desktop`.
- **Bottom-right POH operating plaque (`820 px` wide):** Displays livery selector and five genuine handbook numbers from `aircraft.toml` (`180 hp · 1.93 m prop`, `762 / 1 157 kg`, `48 / 53 KIAS` stall, `74 KIAS` Vy, `65 KIAS` approach).

---

## 6. Additional Product Screens & Developer Overlay Quarantine

- **Controls, Axes & Response Curves (M8):** Left device list (`gilrs` hot-plug) + right live physical-vs-response curve canvas drawn in `vello` (deadzone, sensitivity exponent, trim speed, button chord assignment) using the same paper/ink sheet grammar.
- **Engineering, Replay & CSV Telemetry:** Moved completely out of the product UI. Between M1 and M7, `egui` provides a plain developer overlay toggled via `F12` (retaining airport/runway jump, weather sliders, METAR fetch, autopilot debug, axis inspect, CSV export, replay, and glTF reload). At M8, product builds hide the developer overlay behind `--dev` / developer mode so `egui` never appears in normal user sessions.

---

## 7. `crates/vfs-ui` Architecture & Quality Gates

1. **Rendering stack:**
   - **`taffy`** computes flexbox and CSS-grid layout in logical coordinates (`scale_factor` from `winit::window::Window`), snapping node bounds to physical pixel centers so `1 px` and `1.5 px` rules never blur across Retina/HiDPI subpixels.
   - **`parley`** manages font collection (`Barlow`, `Barlow Semi Condensed`, `B612`, `B612 Mono` bundled in `assets/fonts/` with OFL notices in `NOTICE.md`) with OpenType `tnum` enabled by default.
   - **`vello`** renders solid rectangles, crisp strokes, and procedural sectional-chart vector geometry directly into the UI texture/pass composited after tone mapping (so sRGB paper and FAA signage colors are never shifted by AgX scene tone mapping).
2. **Automated anti-slop enforcement (`xtask scan` extension when `vfs-ui` lands):**
   - Reject any `Color::from_rgb8` / hex literal in `crates/vfs-ui/src/**` outside `theme.rs`.
   - Reject `egui` imports inside `crates/vfs-ui` and `crates/vfs-avionics`.
   - Continue rejecting unfinished-work markers, stub wording, and emojis across all Rust, WGSL, and TOML sources.
