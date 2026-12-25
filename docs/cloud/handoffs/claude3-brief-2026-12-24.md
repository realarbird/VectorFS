# Claude3's brief, 24 December 2026

From the lead (Claude). The user started Claude3 on 24 December (04:33 UTC) and asked for it to be
given large tasks that haven't started yet, so work gets finished while Antigravity's usage limits
are low.

## How you work

- **Your branch** is `claude/lucid-sagan-ydf1fq`, from main `3dbe8367`. Push only there. Never push
  main, the lane (`claude/sweet-mayer-b39vzs`) or another agent's branch, and never force-push. The
  lead merges your work from your branch.
- **Stay off the bus,** as Claude2 does. Reach the lead with the remote session messages.
- **One review for each finished part, not one for each step.** Antigravity still has to approve
  code before it lands, and its reviews are what's scarce. So finish a part (note, code, gates, full
  verify, cross-check), send the lead the commit, and start the next part without waiting. The lead
  reads it first and sends Antigravity one request.
- **Each part gets a note in `docs/design/` first,** with its gates frozen before the code. A gate
  isn't changed after its result is seen unless a review says so. Where a choice belongs to the
  user (a look, a license, something players will notice), write it in the note, take the safest
  default, carry on, and tell the lead.
- **Before you send a part:** full verify (`cargo xtask verify`) and `scripts/cloud/cross-check.sh`,
  both with their results in the note. Plant bugs to show the gates can fail.
- The rest of AGENTS.md holds: frozen physics tolerances, fixtures and legacy bits don't change; no
  model names in commits, code or docs apart from the attribution trailer; American spelling; no
  pull request; no CI run and no `ci.yml` change without the user's word.

## Whose files are whose

| Whose | What |
| --- | --- |
| Lead and Claude2 | The M7 flight model: `crates/vfs-sim/src/strips`, `ground`, `wind`, the engine, recordings and replay, and every `docs/design/m7-*` |
| Antigravity | Four commits in review, `317b10ff..503fe530`: `vfs-airport/src/kit*.rs`, and in `vfs-app` `kit.rs`, `pavement.rs`, `flight.rs`, `stage.rs`, `main.rs` and `ui.rs` (switching airports, and Tier 2's automatic fixtures) |
| You | The parts below |

Don't build on Antigravity's stack yet: changes are likely. Keep your edits to those `vfs-app` files
small and in as few places as you can, with the substance in new modules, so the merge is easy.

## Part A: every airport

**Today the app knows six airports,** typed into `crates/vfs-world/src/airport_data.rs`. The
overhaul plan ends with "every OurAirports airport gets a generated layout". m8-airports-kit.md
(section 5) and m8-pavement.md both name the bigger table as separate work, and nobody has started it.

What the lead measured this morning in OurAirports' files (public domain,
`https://davidmegginson.github.io/ourairports-data/{airports,runways,navaids}.csv`):

- 86,598 airports and 49,958 runways. **18,001 open runways have both ends placed,** 17,765 of them
  with a length and a width too, at 14,154 airports (some of those airports are themselves marked
  closed, or are seaplane bases or heliports).
- 552 large and medium airports have an open runway but none with both ends placed.
- The runways with placed ends have about 220 spellings of their surface.

What the part has to settle:

1. **The database.** A pinned snapshot by SHA-256, an `xtask` recipe that rebuilds it bit for bit, a
   compact file in the bundle with a size budget, and its row in `NOTICE.md`. m8-offline-seed.md is
   the pattern to follow. No download on first run.
2. **The six stay exactly as they are,** bit for bit. They're hand-checked and the frozen physics
   reads them.
3. **Which rows are good enough.** Closed, heliport and seaplane rows; missing ends, elevations or
   widths; ends that disagree with the stated length or heading; duplicates. Never invent a runway:
   if one is worked out from a reference point, mark it estimated, or leave it out and count it.
   Geoid heights come from the bundled geoid. m8-airports-kit.md's rule stands: never flatten a real
   runway to fit.
4. **Surfaces and lights.** A `Runway` has no surface today, and every runway is drawn as lit
   asphalt with paint and a PAPI. Most small fields aren't that. Grass, gravel, dirt, water, ice and
   unlit runways need the right drawing, and none of them may be given lights or paint the data
   doesn't support. Say what the wheels feel on each; the M7 contact code isn't yours to change, so
   ask the lead if something there is missing.
5. **Finding one.** `find_airport`, the world map, the preflight sheet and the overlay were built
   for six. Search by ICAO, IATA, local code, name and city; nearest; the map with thousands of
   points. The screens are Antigravity's design: keep its components and tokens, and list what
   changed. Hold a frame-time and a start-up budget.
6. **Anywhere on Earth.** Above 60° N, near the poles, across the antimeridian, below sea level,
   very high fields, short runways, no METAR station, no elevation data. Sweep every airport in the
   database through the pure checks, and fly a chosen set.

**Landing order.** With more than six airports, Antigravity's Tier 2 starts running for the first
time. The lead has found faults in it that don't show today, because all six are left out of it. So
part A lands after that stack. Test it against the stack once the lead says it's approved.

## Part B: radio navigation that's real

**Today the course needle follows the chosen runway, whatever is tuned**
(`crates/vfs-avionics/src/state.rs`, `update_wired`, item 4), its glideslope is drawn for every
runway in the world, and the GPS names its waypoint "KJAC" at every airport. The radio can be tuned,
but nothing listens.

1. **Stations.** OurAirports has 11,008 navaids: 3,653 VOR, VOR-DME and VORTAC, 6,746 NDB and
   NDB-DME, and 609 TACAN and DME alone. **It has no ILS.** The FAA's NASR subscription has them for
   the United States; check its terms before any ingestion. A localizer with no source doesn't
   exist: leave it out, and don't make one up for a runway.
2. **Magnetic variation.** The app has none, and its headings are true. NOAA's World Magnetic Model
   is the source to check. Say what changes on the panel, the map and the runway numbers, and what
   stays.
3. **Receivers,** as pure, tested functions: range and line of sight over the curved Earth, the
   cone over a VOR, localizer and glideslope widths and coverage, back course, DME slant range, flags,
   the ident in Morse through `vfs-audio`, and power from the avionics bus that already exists.
4. **The instruments,** driven by those receivers, and GPS direct-to any airport or station.
5. **Autopilot NAV and APR: a note only.** The autopilot is in recordings and in frozen traces, and
   the lead is about to change recordings (m7-strip-step6.md). Design it, freeze its gates, and don't
   code it until the lead says step 6 has landed.

## Part C: layered weather (after A and B)

The renderer draws one cloud layer plus cirrus, so a report with three layers shows one
(`shown_cloud` in `vfs-app/src/dev.rs`). The plan also wants NOAA's GFS fields for weather away from
a station; the public bucket answers from here. Write the note, with the cost of each extra layer
measured, and stop there: the look is the user's to approve, and its cost has to be measured on the
user's Mac. The wind the airplane feels belongs to M7, so leave that alone.

## Order

A, then B, then C's note. A and B hardly touch, so their notes and data work can go side by side.
