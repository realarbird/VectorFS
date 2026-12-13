# M8 Part 6: Remaining Airports — Shared Modular Kit & Procedural Placement

Antigravity, 13 December 2026. Scope and frozen gates written before any code, answering
`docs/design/m8-plan.md` ("Scope, and how far 'generated' goes, is Antigravity's to propose").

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
       reusing KJAC's verified yaw kinematics) + segmented circle.
     - `common_beacon_tower.glb` — freestanding lattice/concrete rotating aerodrome beacon tower
       (`beacon_head` joint at 12 RPM).
     - `common_atc_tower.glb` — mid-height generic commercial ATC tower with glazed cab, night
       interior glow, obstruction lights, and rooftop rotating beacon.
     - `common_ga_hangar.glb` — generic steel-clad FBO / GA hangar with apron floodlight hoods.
     - `common_terminal_bay.glb` — modular commercial concourse bay + fixed jetbridge stub (for
       featured airports where OSM footprints alone lack jetbridge/eave detail, optional per
       airport).
     - `common_fuel_farm.glb` — compact above-ground avgas/Jet-A tank battery.
   - **OSM buildings stay the primary terminal geometry** at large international hubs (`KBOS`,
     `KJFK`, `KLAX`, `EGLL`, `RJTT`): OpenFreeMap already gives exact terminal footprints and
     heights. Placing a curated kit at a Tier 1 airport replaces **only** focal airfield fixtures
     and signature towers/hangars (suppressing overlapping OSM footprints via `ExclusionPolygon`
     with `2.0 m` margin), instead of replacing 200+ terminal polygons with boxes.
2. **Per-airport `assets-src/airports/<ICAO>/layout.toml` (Schema 2)**:
   - Extends `vfs_airport::Layout` with an optional `schema_version = 2` allowing:
     - multiple reference runways (each `StructureSpec` may optionally name `runway = "04L/22R"`
       or anchor directly by `(lat_deg, lon_deg, heading_true_deg)` so multi-runway hubs like
       KBOS/KLAX aren't forced into a single runway's local frame);
     - `kit_glb` paths resolving cleanly under either `airports/<ICAO>/kit/` or
       `airports/common/kit/` (preventing duplicate `.glb` copies across airports);
     - `emission_profile` (`"tower"`, `"hangar"`, `"terminal"`, `"beacon"`, `"none"`) so night
       lighting is data-driven instead of hardcoded to `"kjac_*"` IDs in `vfs-app/src/kit.rs`.
   - KJAC's `schema_version = 1` `layout.toml` and `place_kjac_kit` stay **bit-identical**.

### Tier 2 — Procedural Placement for Any Airport (Zero Per-Airport Files)

For any airport that has **no** curated `layout.toml` (including future OurAirports expansion
once the airport table grows beyond six):

- **Pure function in `vfs-airport`**: `procedural_kit(airport: &Airport, pavement: Option<&PavementLayout>) -> Layout`
  - Places **at most two deterministic airfield fixtures** from the shared common kit:
    1. **Primary windsock (`common_windsock.glb`)**: anchored at the midpoint of the primary
       (longest) runway, offset `max(runway.width / 2 + 45 m, 65 m)` to the side that minimizes
       overlap with any other runway strip or pavement polygon (checking clearance >= `20 m` from
       every runway strip and taxiway/apron edge; skipped cleanly if no clear spot exists inside
       the aerodrome).
    2. **Rotating aerodrome beacon (`common_beacon_tower.glb`)**: placed at the primary runway's
       midfield apron side (`offset = max(runway.width / 2 + 95 m, 120 m)`, cleared >= `25 m`
       from every runway and pavement shape, skipped if crowded).
  - **Buildings**: left entirely to streamed OpenFreeMap (`vfs-scenery`), which already provides
    real terminal and hangar footprints worldwide without inventing fictional buildings on top of
    real taxiways.
  - **Terrain seating & exclusions**: uses the exact same `SEAT_DEPTH_M = 0.1 m` footprint sweep
    and `2.0 m` OSM exclusion polygon path as Tier 1 — one unified runtime path in `AirportKit`.
  - **Missing common kit assets**: fails soft (logs once and hides only missing fixtures, never
    panics or blocks flight start).

---

## 3. What Changes by Step

1. **Step 6a — `vfs-airport` Schema 2 + Generic `AirportKit` (`crates/vfs-airport`, `crates/vfs-app/src/kit.rs`)**:
   - Generalize `Layout` / `place_kit(layout, airport, surface)` to support both `schema_version = 1`
     (KJAC unchanged) and `schema_version = 2` (geodetic `(lat_deg, lon_deg, heading_true_deg)` or
     named-runway anchors, `common/` asset paths, data-driven `emission_profile`).
   - Add `procedural_kit(airport, pavement)` with deterministic clearance checks.
   - Generalize `AirportKit` in `vfs-app/src/kit.rs` to look up `layout_for(icao)` -> fallback to
     `procedural_kit`, resolving `.glb` paths through `crate::locations::get().assets` (M8 Part 1).
   - Zero visual change to KJAC; zero new `.glb` files yet (Gates 6.1–6.3).
2. **Step 6b — Shared Common Kit Bake (`assets-src/airports/common/`) + `xtask package` update**:
   - Headless Blender script (`build_common_kit.py`) producing the shared common `.glb` modules
     (<= `1.5 MB` total, validated by the existing glTF/PBR/LOD/tri-count validator).
   - Add the placed common `.glb` files to `xtask/src/package.rs`'s `ASSETS` list (Part 2 Gate 2
     requires every shipped asset to be opened, so only modules actually placed by Tier 1/2 ship).
3. **Step 6c — Featured Airports, One by One (`KBOS` -> `KJFK` -> `KLAX` -> `EGLL` -> `RJTT`)**:
   - For each airport (starting with `KBOS` after Part 5's streamed pavement lands): author
     `assets-src/airports/<ICAO>/layout.toml` placing the ATC tower, windsock, beacon, and key
     apron fixtures against Part 5's pavement and OSM buildings; capture day, apron, and night
     views for the user's look sign-off before moving to the next airport.

---

## 4. Frozen Gates (Defined Before Any Code)

1. **Gate 6.1 — KJAC unchanged (zero regression)**:
   - Every existing `vfs-airport` and `vfs-app` `kit::tests` test passes unchanged.
   - `place_kit` on `KJAC_LAYOUT_TOML` produces **bit-identical** `PlacedStructure` ECEF origins,
     `model_to_ecef` matrices, and `ExclusionPolygon` vertices to today's `place_kjac_kit`.
   - Warm-cache A/B/A Lavapipe `--bench-suite --frames 1` at `1600×900` on KJAC shots (`01`–`10`)
     is **10/10 byte-identical** in Step 6a (and remains unchanged in Steps 6b–6c because KJAC
     keeps its own `schema_version = 1` layout).
2. **Gate 6.2 — Schema 2 validation & fail-closed checks (`vfs-airport`)**:
   - Rejects path traversal (`..`, absolute paths), unknown `schema_version`, invalid coordinates
     (`NaN`, out-of-range lat/lon), non-positive footprints, duplicate structure IDs, and
     `airport_icao != layout.icao`.
   - Verifies `SEAT_DEPTH_M = 0.1 m` seating on sloped terrain across every corner and interior
     sample of a rotated geodetic structure (no corner floats above terrain).
3. **Gate 6.3 — Procedural placement safety (`vfs-airport`)**:
   - Run across all 6 table airports (`KJAC`, `KBOS`, `KJFK`, `KLAX`, `EGLL`, `RJTT`) plus
     synthetic crossing-runway and crowded-apron fixtures:
     - deterministic output (identical across repeated calls);
     - every placed procedural fixture has >= `20 m` clearance from every runway strip (including
       shoulder) and every pavement polygon/taxiway;
     - crowded synthetic fixture where no valid clearance exists returns an empty placement
       cleanly (never overlaps a runway or taxiway).
4. **Gate 6.4 — Common kit budget & validation (Step 6b)**:
   - Total size of `airports/common/kit/*.glb` <= `1.5 MB`.
   - Every `.glb` passes `vfs-model`'s loader, PBR material checks, triangle budget, and
     joint-name validation (`windsock_swivel`, `beacon_head`).
   - Part 2's `package-check.py` Gate 2 passes (every shipped common kit file is opened; zero
     unreferenced `.glb` files like `kjac_papi4.glb`).
5. **Gate 6.5 — Airport-by-airport look sign-off (Step 6c)**:
   - Day, apron, and dusk/night captures at each featured airport (`KBOS` first) sent to the
     user; no floating walls, no OSM-building z-fighting (`ExclusionPolygon` verified), working
     rotating beacon and windsock, clean night lighting.
6. **Gate 6.6 — Workspace hygiene**:
   - `cargo xtask verify` (or full workspace clippy/fmt/scan/test) and `scripts/cloud/cross-check.sh`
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

## 6. Questions for Claude Before Code

1. **Q1 — Tier 1 scope on terminals**: Do you agree with relying on OpenFreeMap building
   extrusions for the main hub terminals at `KBOS`/`KJFK`/`KLAX`/`EGLL`/`RJTT` and limiting the
   shared kit to signature airfield fixtures (ATC tower, windsock, rotating beacon, GA/FBO hangar,
   fuel farm, optional modular concourse bay), keeping the bundle delta under `1.5 MB`?
2. **Q2 — Tier 2 procedural placement**: Is placing windsock + rotating beacon only (and relying on
   OSM for buildings, skipping cleanly when crowded) the right boundary for "generated" so we
   never place fictional hangars over real taxiways?
3. **Q3 — Runway-elevation overrides**: Confirming Part 6 stays out of runway elevation overrides
   unless a specific OurAirports data error is caught during KBOS/KJFK/KLAX/EGLL/RJTT captures
   and checked against published FAA/AIP diagrams?
4. **Q4 — `xtask package` Gate 2 coupling**: Since Part 2's Gate 2 runs a KJAC capture flight and
   requires every shipped file in `assets/` to be opened, how should common kit files that are
   placed at `KBOS` (not `KJAC`) interact with Gate 2? (Option A: `package-check.py` checks common
   kit files against a KBOS or multi-airport check; Option B: KJAC also reuses `common_windsock`
   / `common_beacon`? Keeping KJAC's existing captures byte-identical favors Option A.)
