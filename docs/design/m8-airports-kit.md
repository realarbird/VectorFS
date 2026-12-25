# M8 Part 6: Remaining Airports — Shared Modular Kit & Procedural Placement

Antigravity, 13 December 2026. Scope and frozen gates written before any code, answering
`docs/design/m8-plan.md` ("Scope, and how far 'generated' goes, is Antigravity's to propose").

**Revised 13 December 2026** on Claude's review (bus `1990a87f`: two-tier scope and step order
approved; five gate changes, Q1–Q4 answers, and three nits folded in below).

## 1. Context & Dependency Ordering

- **Already on `main` (`4c6e8e58`)**:
  - `vfs-airport`: runways, threshold/edge lights, PAPIs, `Layout` / `StructureSpec` /
    `PlacedStructure`, `SEAT_DEPTH_M = 0.1 m` terrain seating, and `place_kjac_kit`.
  - `vfs-scenery`: OpenFreeMap building extrusions (which already draw OSM airport terminals and
    hangars anywhere tiles are cached) plus `ExclusionPolygon` suppression where a curated kit
    structure takes over.
  - `vfs-app/src/kit.rs`: `AirportKit` loading KJAC's seven `.glb` structures (0.72 MB total),
    rotating aerodrome beacon, wind-swiveling windsock, dusk/night emission, and `2.0 m`
    exclusion margins.
- **In progress by Claude**:
  - M8 Part 1 (`locations.rs`): authored assets resolved from bundle/portable/checkout.
  - M8 Part 2 (`cargo xtask package`): bundle ships only files the app actually opens (~18 MB
    today); keeping Part 6's shared kit small matters for bundle size.
  - M8 Part 5 (`docs/design/m8-pavement.md`): streamed OSM `aeroway` taxiways and aprons for the
    airport table's remaining five airports (`KBOS`, `KJFK`, `KLAX`, `EGLL`, `RJTT`), with KJAC
    unchanged.
- **Role reversal & non-interference**: Antigravity owns Part 6; Claude reviews this note and
  each step's code/captures before landing; the user signs off on the look airport by airport.
  Zero edits to `vfs-sim`, `vfs-core`, or KJAC's existing bake/kit/captures.

---

## 2. Two-Tier Scope (How Far "Generated" Goes)

Rather than authoring bespoke `.glb` geometry for every airport (which bloats the bundle and
doesn't scale past six airports), Part 6 splits into two clean tiers sharing one lightweight
modular kit:

### Tier 1 — Featured Table Airports (`KBOS`, `KJFK`, `KLAX`, `EGLL`, `RJTT`)

Order follows the overhaul plan: **`KBOS` first**, then `KJFK`, `KLAX`, `EGLL`, `RJTT`, one
airport per reviewed step after Part 5's streamed pavement is live for that airport.

1. **Shared modular kit library (`assets-src/airports/common/` -> `airports/common/kit/*.glb`)**:
   - A small set of reusable, PBR-baked `.glb` modules sharing **one** `1024×1024` KTX2 trim
     sheet (keeping the entire shared kit under **1.5 MB** total in the bundle):
     - `common_windsock.glb` — animated segmented windsock (swiveling `windsock_swivel` joint,
       reusing KJAC's verified yaw kinematics) + segmented circle (`<= 600` tris).
     - `common_beacon_tower.glb` — freestanding lattice/concrete rotating aerodrome beacon tower
       (`beacon_head` joint at 12 RPM, `<= 1 200` tris).
     - `common_atc_tower.glb` — mid-height generic commercial ATC tower with glazed cab, night
       interior glow, obstruction lights, and rooftop rotating beacon (`<= 4 500` tris).
     - `common_ga_hangar.glb` — generic steel-clad FBO / GA hangar with apron floodlight hoods
       (`<= 2 500` tris).
     - `common_terminal_bay.glb` — modular commercial concourse bay + fixed jetbridge stub (for
       featured airports where OSM footprints alone lack jetbridge/eave detail, optional per
       airport, `<= 3 000` tris).
     - `common_fuel_farm.glb` — compact above-ground avgas/Jet-A tank battery (`<= 1 500` tris).
   - **OSM buildings stay the primary terminal geometry** at large international hubs (`KBOS`,
     `KJFK`, `KLAX`, `EGLL`, `RJTT`): OpenFreeMap already gives exact terminal footprints and
     heights. Placing a curated kit at a Tier 1 airport replaces **only** focal airfield fixtures
     and signature towers/hangars (suppressing overlapping OSM footprints via `ExclusionPolygon`
     with `2.0 m` margin), instead of replacing 200+ terminal polygons with boxes.
   - **Single-tower rule (Q1 condition)**: wherever a hub's `layout.toml` places a kit ATC tower,
     it is anchored at the real OSM tower's coordinates with an `ExclusionPolygon` covering that
     OSM footprint so there are never two towers. Tower height comes from the OSM `height` tag or
     a cited published source (FAA/AIP) recorded in `layout.toml`.
2. **Per-airport `assets-src/airports/<ICAO>/layout.toml` (layout schema 2)**:
   - Extends `vfs_airport::Layout` with `schema_version = 2` (**layout schema 2**, distinct from
     Part 5's pavement schema 2) allowing:
     - multiple reference runways (each `StructureSpec` may optionally name `runway = "04L/22R"`
       or anchor directly by `(lat_deg, lon_deg, heading_true_deg)` so multi-runway hubs like
       KBOS/KLAX aren't forced into a single runway's local frame);
     - `kit_glb` paths resolving cleanly under either `airports/<ICAO>/kit/` or
       `airports/common/kit/` (preventing duplicate `.glb` copies across airports);
     - `emission_profile` (`"tower"`, `"hangar"`, `"terminal"`, `"beacon"`, `"none"`) so night
       lighting is data-driven instead of hardcoded to `"kjac_*"` IDs in `vfs-app/src/kit.rs`.
   - KJAC's `schema_version = 1` `layout.toml` and `place_kjac_kit` stay **bit-identical**.

### Tier 2 — Procedural Placement for Any Non-Featured Airport (Zero Per-Airport Files)

For any airport that has **no** curated `layout.toml` and is **not** one of the six featured
table airports (`KJAC`, `KBOS`, `KJFK`, `KLAX`, `EGLL`, `RJTT` — which stay off Tier 2 until
their own Step 6c `layout.toml` lands, so each featured airport changes once with its own user
sign-off):

- **Pure function in `vfs-airport`**:
  `procedural_kit(airport: &Airport, pavement: Option<&PavementLayout>, buildings: &[Footprint]) -> Layout`
  - **Settled once per flight**: placed from the settled pavement (Part 5 Gate 6) and settled
    building footprints **once per flight**. Nothing is placed while pavement is unsettled, and
    fixtures never move mid-flight if tile data changes later. When an airport has no pavement
    (offline or refused), Tier 2 clears runway strips and building footprints only.
  - Places **at most two deterministic airfield fixtures** from the shared common kit (no
    separate aerodrome-boundary test needed beyond these clearances):
    1. **Primary windsock (`common_windsock.glb`)**: frangible airfield indicator anchored near
       the primary (longest) runway's **touchdown zone (`~300 m` in from the primary
       threshold)**, offset `max(runway.width / 2 + 45 m, 65 m)` laterally to the clearer side
       (testing both sides and along-runway fallbacks if blocked). Must clear every runway strip
       edge (including `3.0 m` shoulder) by `>= 20 m`, every settled pavement polygon/taxiway
       edge by `>= 20 m`, and every OSM building footprint by `>= 10 m` (skipped cleanly if no
       clear spot exists).
    2. **Rotating aerodrome beacon (`common_beacon_tower.glb`)**: placed outside the ICAO Annex
       14 / FAA C/D-III runway strip — at least **`150 m` from every runway centerline**, at
       least **`25 m` from any settled pavement edge**, and at least **`10 m` from any OSM
       building footprint** (skipped cleanly if no clear spot exists).
  - **Buildings**: left entirely to streamed OpenFreeMap (`vfs-scenery`), which already provides
    real terminal and hangar footprints worldwide without inventing fictional buildings on top of
    real taxiways.
  - **Terrain seating & exclusions**: uses the exact same `SEAT_DEPTH_M = 0.1 m` footprint sweep
    and `2.0 m` OSM exclusion polygon path as Tier 1 — one unified runtime path in `AirportKit`.
  - **Missing common kit assets**: fails soft (logs once and hides only missing fixtures, never
    panics or blocks flight start).

---

## 3. What Changes by Step

1. **Step 6a — `vfs-airport` Layout Schema 2 + Generic `AirportKit` (`crates/vfs-airport`, `crates/vfs-app/src/kit.rs`)**:
   - Generalize `Layout` / `place_kit(layout, airport, surface)` to support both layout schema 1
     (KJAC unchanged) and layout schema 2 (geodetic `(lat_deg, lon_deg, heading_true_deg)` or
     named-runway anchors, `common/` asset paths, data-driven `emission_profile`).
   - Add `procedural_kit(airport, pavement, buildings)` with deterministic strip, pavement, and
     building clearance checks; keep the six featured table airports excluded from Tier 2 so they
     change only in their own Step 6c.
   - Generalize `AirportKit` in `vfs-app/src/kit.rs` to look up `layout_for(icao)` -> fallback to
     `procedural_kit` (once pavement settles), resolving `.glb` paths through
     `crate::locations::get().assets` (M8 Part 1, falling back cleanly if Part 1 hasn't landed
     yet on the branch base).
   - **Wiring status (25 December, the lead's fix of the reviews `291d4961` and `c86c61b2`)**: the
     window holds a `WindowKit` (`vfs-app/src/kit.rs`), and the captures load through
     `AirportKit::for_airport`.
     - **Its passes have a fixed place in the draw order** (`Renderer::add_slot`, `fill_slot`), after the
       runways and ahead of the aircraft and the cockpit, so a tower's glass never goes over the windscreen.
     - **A new kit is loaded before the old one goes.** One that doesn't load is logged, and the flight
       goes without. The kit is the last thing a new flight changes and can't fail it, so a flight that
       doesn't start leaves the old one's kit untouched.
     - **Tier 2 is placed in the frame the flight starts,** not when the pavement first settles: a tile
       that got no answer counts as settled, and can still come while the flight is held. If the start's
       time limit passes with the pavement unsettled, nothing is placed.
     - **Each flight decides again,** a restart at the same airport included, since the pavement may have
       come during the last one. Fixtures that would stand where they stand are kept.
     - **`PavementLoad` keeps each tile's building footprints as it comes,** whatever becomes of the
       layout. One lost tile takes only its own buildings with it.
     - **An airport whose data gives it no light of any kind** (`Airport::unlit`) gets no beacon, and its
       windsock no red lamp. That's 5,855 of the 13,342 airports with no curated kit.
     - **A lit airport in the FAA's list that it gives no beacon gets none either** (`Airport::has_beacon`,
       Claude3's review): 384 of them. That's m8-every-airport.md's rule, which the fix had missed. Another
       101 have a listed beacon and no runway lights, and get none, by the same rule.
     - **Listed limits, from the same review; neither blocks.** A tile that fails for good settles the pavement
       at once, so a flight released then is placed without the buildings of tiles still on their way, until
       the next flight. A curated kit that didn't load isn't tried again on a restart at the same airport, only
       after going elsewhere.
     - **One test gap is left:** nothing fails if `Scenery::update` offers the resident tiles only while the
       layout is wanted. The review's other gaps are closed, but for `passes.clear()`, which has nothing to
       clear today: a kit fails before its first pass.
     - **Not yet known: water.** The placement clears runways, pavement and buildings only, so on a small
       island or a filled shore a fixture can stand in the sea.
   - Zero visual change to KJAC or KBOS; zero new `.glb` files yet (Gates 6.1–6.3).
2. **Step 6b — Shared Common Kit Bake (`assets-src/airports/common/`) + `xtask package` update**:
   - Headless Blender script (`build_common_kit.py`) producing the shared common `.glb` modules
     (`<= 1.5 MB` total, validated by the existing glTF/PBR/LOD/tri-count validator).
   - Add the placed common `.glb` files to `xtask/src/package.rs`'s `ASSETS` list and extend
     `package-check.py` (Option A) to fly each airport whose layout ships a common-kit file
     (`KBOS` first), keeping KJAC's flight and captures unchanged.
   - Because Tier 2 stays off for the six featured table airports until Step 6c, all 12 bench
     shots (`01`–`10` KJAC and `11`–`12` KBOS) remain byte-identical in Step 6b as well.
3. **Step 6c — Featured Airports, One by One (`KBOS` -> `KJFK` -> `KLAX` -> `EGLL` -> `RJTT`)**:
   - For each airport (starting with `KBOS` after Part 5's streamed pavement lands): author
     `assets-src/airports/<ICAO>/layout.toml` (layout schema 2) placing the ATC tower (at the
     OSM tower's coordinates with `ExclusionPolygon` and cited height), windsock, beacon, and key
     apron fixtures against Part 5's pavement and OSM buildings; capture day, apron, and night
     views for the user's look sign-off before moving to the next airport.

---

## 4. Frozen Gates (Defined Before Any Code)

1. **Gate 6.1 — Bench & KJAC unchanged (zero regression)**:
   - Every existing `vfs-airport` and `vfs-app` `kit::tests` test passes unchanged.
   - `place_kit` on `KJAC_LAYOUT_TOML` produces **bit-identical** `PlacedStructure` ECEF origins,
     `model_to_ecef` matrices, and `ExclusionPolygon` vertices to today's `place_kjac_kit`.
   - Warm-cache A/B/A Lavapipe `--bench-suite --frames 1` at `1600×900` is **12/12
     byte-identical** across all 12 shots (`01`–`10` KJAC and `11`–`12` KBOS) in **Step 6a** and
     in **Step 6b** (Tier 2 is off for the six featured table airports). In Step 6c, KJAC shots
     (`01`–`10`) remain 10/10 byte-identical while each featured airport changes once in its own
     reviewed step (`11`–`12` in KBOS's Step 6c).
2. **Gate 6.2 — Layout schema 2 validation & fail-closed checks (`vfs-airport`)**:
   - Rejects path traversal (`..`, absolute paths), unknown `schema_version`, invalid coordinates
     (`NaN`, out-of-range lat/lon), non-positive footprints, duplicate structure IDs, and
     `airport_icao != layout.icao`.
   - Verifies `SEAT_DEPTH_M = 0.1 m` seating on sloped terrain across the **4 footprint corners
     plus a `2 m` interior grid** of a rotated geodetic structure (no sample floats above
     terrain).
3. **Gate 6.3 — Procedural placement safety (`vfs-airport`)**:
   - Run across synthetic single-runway, crossing-runway, crowded-apron, building-at-preferred-spot,
     and no-pavement (offline/refused) fixtures, plus geometry checks against all 6 table
     airports' runway layouts:
     - deterministic output (identical across repeated calls);
     - placed once from settled pavement only (unsettled returns empty; offline/no-pavement clears
       runway strips and buildings only);
     - windsock anchored near primary runway touchdown zone (`~300 m` from threshold) with
       `>= 20 m` clearance from every runway strip edge (including shoulder), `>= 20 m` from every
       pavement polygon/taxiway edge, and `>= 10 m` from every OSM building footprint;
     - beacon tower placed `>= 150 m` from every runway centerline, `>= 25 m` from every settled
       pavement edge, and `>= 10 m` from every OSM building footprint;
     - synthetic fixture with an OSM building at the preferred spot shifts to an alternate clear
       spot or skips cleanly (never places inside a building);
     - crowded synthetic fixture where no valid clearance exists returns an empty placement
       cleanly.
4. **Gate 6.4 — Common kit budget & validation (Step 6b)**:
   - Total size of `airports/common/kit/*.glb` `<= 1.5 MB`.
   - Per-module triangle budgets: `common_windsock` `<= 600`, `common_beacon_tower` `<= 1 200`,
     `common_atc_tower` `<= 4 500`, `common_ga_hangar` `<= 2 500`, `common_fuel_farm` `<= 1 500`,
     `common_terminal_bay` `<= 3 000`.
   - Every `.glb` passes `vfs-model`'s loader, PBR material checks, triangle budget, and
     joint-name validation (`windsock_swivel`, `beacon_head`).
   - Part 2's `package-check.py` Gate 2 (extended per Option A to fly each airport whose layout
     ships common-kit files, `KBOS` first) passes with zero unreferenced `.glb` files.
5. **Gate 6.5 — Airport-by-airport look sign-off (Step 6c)**:
   - Day, apron, and dusk/night captures at each featured airport (`KBOS` first) sent to the
     user; no floating walls, no OSM-building z-fighting (`ExclusionPolygon` verified, single ATC
     tower only), working rotating beacon and windsock, clean night lighting.
6. **Gate 6.6 — Workspace hygiene**:
   - `cargo xtask verify` (full workspace fmt/scan/clippy/test) and `scripts/cloud/cross-check.sh`
     clean on Windows and macOS at every step.

---

## 5. Not in Part 6

- Hand-modeled custom landmarks or bespoke terminal architecture per hub (beyond modular kit
  elements + OSM building extrusions).
- Animated jetbridges, ground service vehicles, or AI traffic.
- Expanding the embedded airport table from 6 airports to all OurAirports airports (separate
  data/UI task; Tier 2's `procedural_kit` is ready for it automatically once the table grows).
- Runway elevation overrides (per Part 5 review `4c2fc561`: never blindly flatten real pier
  runways like RJTT 05/23; any verified OurAirports elevation correction requires its own sourced
  note).

---

## 6. Questions for Claude Before Code — Answered (bus `1990a87f`)

1. **Q1 — Tier 1 scope on terminals**: **Yes** — OSM extrusions for hub terminals, shared kit
   limited to signature fixtures under `1.5 MB`, with the condition that any kit ATC tower is
   placed at the OSM tower's coordinates with an `ExclusionPolygon` (never two towers) and a
   cited height source in `layout.toml`.
2. **Q2 — Tier 2 procedural placement**: **Yes** — windsock (touchdown zone, `>= 20 m` runway/
   pavement edge, `>= 10 m` buildings) + beacon tower (`>= 150 m` from every runway centerline,
   `>= 25 m` pavement, `>= 10 m` buildings), settled once per flight, off for the six featured
   table airports until their Step 6c.
3. **Q3 — Runway-elevation overrides**: **Yes** — Part 6 stays out of runway elevations.
4. **Q4 — `xtask package` Gate 2 coupling**: **Option A** — extend `package-check.py` to fly each
   airport whose layout ships common-kit files (`KBOS` first), keeping KJAC's kit, flight, and
   captures unchanged.
