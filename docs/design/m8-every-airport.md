# M8: every airport

**Status: note, 24 December 2026. The gates below are frozen; no code yet.** It's Claude3's, from
`docs/cloud/handoffs/claude3-brief-2026-12-24.md`, part A. It lands after Antigravity's
airport-kit stack (`317b10ff..503fe530`).

## The problem

The app knows six airports: KBOS, KJFK, KLAX, EGLL, RJTT and KJAC. They're typed into
`crates/vfs-world/src/airport_data.rs`, and the screens were laid out for six. The overhaul plan
ends with every OurAirports airport.

With the rules below, the pinned sources give **16,934 runways at 13,348 airports**, the six
included. They fit in about 0.65 MiB.

## The sources, pinned

| Source | What it gives | Pin | Terms |
| --- | --- | --- | --- |
| OurAirports | The world's airports and runways | Commit `43299cf4f504f743eca25bf0ba21758eea37ff1c` of `davidmegginson/ourairports-data` | Public domain (Unlicense) |
| FAA NASR, airports | US runways, with their paint and lights | Cycle of 24 December 2026, `24_Dec_2026_APT_CSV.zip` | A US government work, so no copyright (17 U.S.C. 105). Neither the file's readme nor the FAA's pages state other terms |
| NOAA WMM2025 | Magnetic variation, to check runway numbers | `WMM2025COF.zip` | "In the public domain"; a notice is asked for |
| Terrarium tiles | The ground under each runway and its approaches | 33,663 tiles, zooms 10 and 12 | As NOTICE.md has them |
| EGM96 | Geoid heights | The bundled grid | As NOTICE.md has it |

SHA-256, in full in the recipe's manifest:
- `airports.csv` `7826a668…`, `runways.csv` `95fd8290…`, `countries.csv` `2a9dbee6…`;
- the FAA's zip `986971fd…`;
- NOAA's zip `2e765693…`.

**The FAA's old cycles may not stay up.** Its server answered for cycles back to December 2025, but
promises nothing. A copy of the zip belongs beside the authored assets in the repository's
release. Publishing there is the lead's to decide.

## The rules

`scripts/airports/reference.py` is the rules in Python, written first. The recipe in Rust is written
from this section, not from the script, and the two have to agree (gate 1).

**Which source wins.** In the US, the FAA's list decides which runways exist, where their ends are,
and their surface, paint and lights.
- An OurAirports airport is matched to the FAA's by local code, ICAO code, GPS code, then ident,
  within 5 km.
- Where the FAA lists a runway but doesn't place its ends, OurAirports' ends are used.
- 145 airports only the FAA has are added.
- An airport the FAA lists as closed is left out.

**What's left out, in this order, and how many:**

| Left out | Count |
| --- | --- |
| Heliports, closed airports, seaplane bases, balloonports | 23,395, 13,794, 1,281 and 62 airports |
| Airports closed by the FAA's list | 229 airports |
| The FAA's alone, with its code taken or no runway | 176 airports |
| Closed runways | 449 |
| Runways whose ends nobody has placed | 18,716 |
| US runways that aren't on the FAA's list | 128 |
| The FAA's helipads and one-ended rows | 347 |
| On water, or a helipad | 29 and 2 |
| Poleward of 85° (NZSP: the tiles stop there) | 1 |
| Shorter than 150 m, or longer than 5,600 m | 30 and 3 |
| Ends further from the stated length than 100 m and 15% | 357 |
| A displaced threshold past the middle | 3 |
| Ends over 25° from the runway's number, read as magnetic and as true | 22 |
| Over 10 km from its airport | 4 |
| Stated elevations over 100 m from runway-like ground | 7 |
| Steeper than 5%, where the ground disagrees | 3 |
| No elevations, and ground that isn't a runway's | 116 |
| No elevations, and ground over 100 m from the airport's stated elevation | 28 |
| A second row for another runway's strip | 17 |

**No runway is worked out from a reference point.** 927 large and medium airports end up with no
usable runway, among them Yangon (VYYY), Valencia (LEVC) and Vágar (EKVG). They're kept by name, so a
search finds them and says why they can't be flown.

**What's mended, and marked:**
- **Ends that are really landing thresholds (36 runways).** Some rows place the thresholds, not the
  pavement's ends. Where adding both displaced lengths gives the stated length within 30 m, the
  ends move out by them. Dubai's two runways are the best known.
- **Elevations from the ground (3,478 runways).** Where neither source states both, a line is
  fitted to the zoom 12 tiles every 30 m along the runway (least absolute deviations, so trees and
  buildings don't pull it). It's used if nine tenths of the samples are within 8 m of it and it
  slopes under 5%. Marked estimated.
- **Elevations 30 to 100 m from runway-like ground (51).** The ground's are used, marked estimated.
- **No usable width (171).** 18 m, marked estimated. A width outside 18 to 500 ft counts as none.

A stated elevation is kept where the ground isn't runway-like. Istanbul (LTFM) was built after the
tiles were made, and its surveyed heights are right. Real slopes are kept too: Lukla's 12% stands,
because the ground agrees.

**Approaches.** Each end gets the longest of 3, 2 or 1 NM from which the ground stays under a
surface rising 1.5° from the threshold (half the glide path, and never less than 15 m), read from
the zoom 10 tiles to 600 m beyond the start. Otherwise it gets none, and a flight there starts on the
runway. 30,858 ends have 3 NM, 398 have 2, 506 have 1 and 2,106 have none. At 328 runways both ends
have none, Paro (VQPR) among them. Aspen's (KASE) runway 33 has none.

*Amended on 24 December, on the lead's reading of this note.* The ground and the threshold are both
compared as heights over the sea. The first version compared the tiles as read with the runway as
raised (below), but the fault that raises a runway depends on the zoom: at Keflavík the zoom 12 tile
is ArcticDEM's and the zoom 10 one isn't.
- A zoom 10 tile made from ArcticDEM alone has the geoid taken off.
- One made from ArcticDEM and another land source is taken as whichever reading is higher, as the
  header doesn't say which pixels are whose. Of 3,306 zoom 10 tiles read in the far north, 36 are
  ArcticDEM's alone, 111 are mixed, and the rest hold none.
- 52 runways' finals changed, and no other value did. Airports by the Ob in Russia gained theirs, and
  some in Finland, Alaska and Greenland lost one.

**The six aren't in the table's flight data.** `airport_data.rs` stays as it is and wins. The
database adds only their codes and city, for search.

## A fault this found in the far north's terrain

**The tiles made from ArcticDEM hold heights over the ellipsoid, and the app reads them as heights
over the sea.** It then adds the geoid again. So Iceland is drawn about 65 m too high, and
northern Canada up to about 49 m too low.
- The tiles' own headers name their sources (`x-amz-meta-x-imagery-sources`, `pgdc_5m`).
- 485 runways with stated elevations lie on such tiles. The ground is a median 10.4 m from them as
  read, and 2.3 m once the geoid is taken off.
- Tiles made from other sources agree: Tromsø's, from Norway's survey, do.

Correcting the terrain changes what's drawn over the whole Arctic, and tiles mix sources pixel by
pixel. That's its own piece of work, with its own note, after this part.

**It depends on the zoom, too.** Around Keflavík the tiles are ArcticDEM's from zoom 12, mixed at 11,
and others' at 10 and coarser, so the drawn ground steps by about 65 m where the zoom changes. From
3 NM out at 1080p the runway and the ground round it are drawn from zoom 14, a node splitting while a
cell of it covers over 7 pixels. Zoom 10 begins some 90 km off, and the runway's own ground is laid
over every zoom. At Resolute it's ArcticDEM's from zoom 10.

**Until then,** the database holds true elevations and one bit for each of the 448 runways concerned.
The bit is decided at zoom 12, from the tiles under the runway's ends and, where its elevations are
stated, by which reading they fit better. Where they aren't, the zoom 14 tiles under both ends have to
name ArcticDEM too. Contact reads zoom 14, which gate 7's flights check.
The app adds the geoid's height to those, so the runway lies on the ground as drawn. The cost is an
altimeter that reads wrong there by the same amount: about 217 ft high at Keflavík. When the
terrain is corrected, that addition goes, and the data doesn't change.

**The terrain is now corrected** ([m8-arctic-terrain.md](m8-arctic-terrain.md)), so the app adds nothing and an altimeter
reads right. The bit stays in the data, and nothing reads it.

*Amended on 25 December, after part A landed.* The last rule is new, and it mends the data. A zoom 12 tile
covers some 5 km there, so it can name ArcticDEM for ground that isn't the runway's. The heights of a runway
with none stated come from the ground, less the geoid's height where the bit is set. Seven had the bit on
another survey's ground, so they were kept 11 to 18 m too low (6 m at AA16): EFKY 16/34, EFLA 07/25 and
12/30, EFRN 18/36, MTF 06/24, and AA16 02/20 and 16/34. The app added the same height back, so all seven were
drawn right and an altimeter read wrong.
- Now the bit is off and the heights are the ground's. The runways lie where they did, to the
  database's 0.1 m, and an altimeter reads right.
- Their finals were judged from the low heights. EFKY 16, EFLA 07 and both of EFLA 12/30's ends had none, and
  have 3 NM. Nothing else in the table changed, and `stations.bin` is the same bytes.
- 52 runways with no stated heights keep the bit. The corrected terrain
  ([m8-arctic-terrain.md](m8-arctic-terrain.md)) is how this was found. Where the geoid is over 8 m high, 50 of
  the 52 are there and lie within 3 m of it, and the first five above were 11 to 18 m under it.
- The recipe and the reference script agree on all of it: the ground's 17,105 rows to 0.01 m, and the table to
  the last character.
- It's on the lane at `b6aa549c`. The lead's full verify of that code (`e24b6ecc`) passed 1,547 tests, none
  failed, 155 ignored, and the cross-check is clean for Windows and macOS.

**The tiles are read mended,** as the app reads them (`tiles.rs`, `mend`): this source has false
spikes of hundreds of metres. *Amended on 24 December, before any code: the first version read them
raw. The same runways are accepted; six ends' approach distances changed, and a spike no longer
closes Eastport's (KEPM) runway 14.*

## The database

- **`crates/vfs-world/data/airports/airports.bin`,** in the binary (`include_bytes!`): columns,
  deflated, little-endian. Coordinates to 1e-7° (about 1 cm), heights to 0.1 m. **At most 1 MiB.**
- **`ground.csv.gz`** beside it, about 0.4 MiB, not bundled: what the tiles say about each
  candidate runway. It lets the database be rebuilt without 2.3 GB of tiles.
- **`faa.csv.gz`** beside it, 0.9 MiB, not bundled: the columns and rows the rules read of the FAA's
  zip, whose link the FAA takes down some cycles later. `cargo xtask airports faa` makes it from the
  pinned zip, and nothing else needs the zip. *(The lead's answer, in place of a release upload.)*
- **`manifest.json`:** each source's URL, size and SHA-256, the output's SHA-256, and every count in
  this note.
- **`cargo xtask airports [--from DIR] [--check]`** fetches the pinned files, but for the FAA's, or
  takes them from `DIR`, checks their hashes, and writes the database. `--check` compares instead of writing.
- **`cargo xtask airports ground --tiles DIR`** rebuilds `ground.csv.gz`, fetching tiles that aren't
  in `DIR`.
- No new dependency. A small CSV reader and zip reader are written in `xtask`.
- NOTICE.md's OurAirports line is replaced, and gains the FAA's and NOAA's.

## In the app

**`vfs_world::catalogue`,** a new module, decodes the database once, when it's first asked for.
- An entry has the ident, ICAO, IATA, GPS and local codes, name, city, country, position, kind and
  runways, or no runway.
- `entry.airport()` makes the `Airport` the rest of the app already uses.
- `airports()` still returns the six. `find_airport` looks for an exact code among the six, then
  an exact code in the catalogue, then a name among the six, then the best search result.

**`Runway` gains one field,** `dress: Option<Dress>`: the surface, paint, lights, start distance
and which values are estimated. It's `None` for the six and isn't serialized then, so they draw,
hash and record as today.

### Surfaces

| Surface | Runways | Drawn as | The wheels feel |
| --- | --- | --- | --- |
| Asphalt | 10,221 | Asphalt, as today | Asphalt |
| Concrete | 1,682 | Concrete, paler | Asphalt's friction, as today's pavement |
| Grass | 3,640 | Mown grass, no hard edge | Grass |
| Gravel, dirt | 507, 219 | Gravel, bare earth | Grass's friction |
| Snow or ice | 3 | Snow | Grass's friction |
| Unpaved, kind unknown | 144 | Bare earth | Grass's friction |
| Unknown | 518 | Bare earth, no paint | Grass's friction |

The contact model has asphalt, grass and water. Gravel, dirt and ice of their own would be M7's.
**Until then ice brakes far too well:** at the three runways of snow or ice the wheels grip as on
grass, 0.42, several times what ice gives.

**Below the sea's level** the ground off a runway is classed as water where it's at or under 0 m,
as at Schiphol, Bar Yehuda and Death Valley. *From the lead's answer:* within a database runway's
strip, 150 m each side of the centerline and 60 m past each end, it never is. A runway's patch
already makes its ground grass out to 130 m and half its width, so this reaches only beside runways
under 40 m wide. The six, and everything outside a strip, are as they were: the grass between
Schiphol's far taxiways is still water to the wheels.

A database runway says so in the surface's identity, and whether it's paved. The six's identities
don't move.

### Paint and lights

**In the US, only what the FAA lists for that end.**
- **Paint:** precision, non-precision, basic or numbers only, as coded. No code, no paint.
- **Edge lights:** where the FAA gives an intensity, with threshold and end lights.
- **Centerline lights:** where listed.
- **PAPI:** four-light and two-light, on the listed side, at the listed angle.
- **Approach lights:** the systems that can be drawn from a published layout (MALS, MALSF, MALSR,
  SSALR and the ALSFs). An end with any other system, or a VASI, gets none, and the ends are
  counted in the as-run.

**Elsewhere, OurAirports says only "lighted" and the surface.**
- A lighted runway gets edge, threshold and end lights. It gets no PAPI and no approach lights.
- A paved runway gets its number and a centerline, and from 1,200 m threshold bars and an aiming
  point. That's inferred from ICAO's marking standard (Annex 14, 5.2), not from data about that
  runway. Checked against EASA's CS-ADR-DSN Issue 7, which follows it.
- An unpaved or unknown one gets no paint.

**An unlit airport has no lights of any kind:** none on its taxiways, no floodlights and no
beacon. A beacon elsewhere needs the FAA to list one, or a lighted runway outside the US.

### Finding one

**Search.** One box takes a code, a name, a city, a country, or coordinates.
- Case and accents don't matter ("Vagar" finds Vágar).
- Order: exact ident, exact ICAO, exact IATA, exact local or GPS code, a code's start, every word
  typed starting a word of the name, city or country, every word typed anywhere in them. Within
  each, large airports first, then those whose name alone matches, then name and city, then the
  longest runway.
- An empty box lists the airports nearest the chosen one.
- Coordinates list the nearest airports to that point.

**The world map's screen** is Antigravity's design. Its components and tokens stay. What changes:
- the search box, today only drawn, takes typing;
- the six chips hold the chosen airport and the five nearest it, and the results open under the
  search box, in the chips' style, in one scrolling column;
- the chart is drawn from the catalogue: a Mercator map with a real graticule and scale bar, points
  by kind, names as room allows, drag to move, wheel to zoom, click to choose;
- an airport with no usable runway is shown greyed, with the reason;
- "3 nm final" gives the end's real distance, and is greyed with "terrain" where it has none;
- a runway's line adds its surface, and "est." where a value is.

**The hand-drawn Teton chart stays** while KJAC is chosen and the chart hasn't been moved. The
terrain profile under it is Teton Pass's, so under the real chart that pane lists the chosen
airport's runways instead. The real chart has no coasts, terrain, airspace, stations or wind: there's
no data for them here, so those layers are greyed.

**Typing.** A letter or a click opens the search box. While it's open, Enter takes the highlighted
result, the arrows move it, and Escape closes the box. While it's closed the keys do what they did.

**A flight** starts on the end's own final. Where terrain leaves none, it starts on the runway. With
no runway named, it takes the longest that has a final.

**Scenery.** Mapped buildings, roads and trees within 15 m of a runway are left out.

**Weather.** An airport with no ICAO code or no report asks the nearest large and medium airports
within 100 km, up to four, in order of distance. The label names the station and how far it is. With
none, it says so and leaves the weather as it was. A borrowed report's cloud heights are over its own
station, so they're moved by the difference in elevation.

## Choices for the user, with the default taken

**Decided on 25 December 2026:** the user said yes to all four defaults, in words the lead passed on.

1. **How unpaved runways look.** Default: the table above.
2. **Paint inferred from the standard outside the US.** Default: yes, as above. The alternative is
   bare asphalt.
3. **The real chart, and when the Teton drawing shows.** Default: as above.
4. **The Arctic altimeter error** until the terrain is corrected. Default: runways lie on the ground
   as drawn.

Screenshots of each go to the user before this lands.

## Gates (frozen before code)

1. **The database rebuilds and matches the reference.**
   - `cargo xtask airports --check` with the pinned files reproduces `airports.bin` byte for byte.
     One changed byte in any source fails on its hash.
   - `cargo xtask airports ground` reproduces `ground.csv.gz` byte for byte from the tiles.
   - The accepted runways, read back from `airports.bin`, equal the reference script's table: the
     same runways, and every value equal, except that a height taken from the ground may differ by
     0.1 m. Every count equals this note's.
   - `airports.bin` is at most 1 MiB.
2. **The six don't change.** Against main `3dbe8367`:
   - `airports()` serializes to the same bytes;
   - for each of the six, the drawn vertices, indices and lights hash the same, with and without
     an approach end;
   - the surface's patch hash and replay identity are the same;
   - no existing test's expectation changes. A test that builds a `Runway` by hand may gain the new
     field.
3. **Every airport passes the pure checks** (a test over the whole database, no network):
   - every value finite and in range; codes unique; every runway 150 to 5,600 m long, with ends, a
     width, and elevations;
   - the length and heading worked out from the ends, and the two ends' entries pair into one strip,
     drawn once;
   - the runway's surface patch is accepted, and its height at both thresholds and the middle is the
     database's to 0.01 m;
   - `area()` for generated pavement gives tiles, or a stated refusal, and never panics;
   - the approach start is above the threshold and `runway_start` is on the runway.
4. **Nothing is invented** (over the whole database):
   - an end's lights are exactly those its data gives, by kind, and an unlit airport has none from
     the runway, the taxiways, the floodlights or the beacon;
   - an unpaved or unknown runway has no paint vertex. A US runway's paint is its code's.
5. **Finding one:**
   - every airport is found first by its own ident; every ICAO and IATA code finds its airport first,
     or second for the three that are another airport's ident (OIBH, SVSN and CJJ);
   - a fixed list of 40 queries, written before the search, gives its expected first result;
   - nearest agrees with a brute-force great-circle check at 1,000 points, both poles and the
     antimeridian among them.
6. **Budgets,** release build, this container (4 cores), the median of 20 runs:
   - decoding the database at most 50 ms, and start-up doesn't wait for it;
   - a search at most 5 ms for the slowest of gate 5's queries;
   - building the chart's scene at most 4 ms at every zoom, with the whole world shown;
   - with the map closed, the frame does no work for it.
7. **Flights.** `--capture-flight` exits 0 and replays bit for bit at: BIKF (raised terrain), ENSB
   (78° N), LLMZ (−380 m), SLLP (4,058 m), VNLK (short, 12%), VQPR (no approach, so from the runway),
   KASE, OMDB (mended ends), NFNL (179° E), an unlit gravel strip (00AN), a grass field (EGLM), and an
   airport with estimated elevations (FAAG). The terrain, the runway and the aircraft agree on the height
   at the start to 0.5 m.
8. **Weather:** an airport with no station names the station used and its distance. With none in
   range, the weather is unchanged and the label says so. No test uses the network.
9. **The full `cargo xtask verify` and `scripts/cloud/cross-check.sh`** pass.

*Amended on 24 December, before the search was written: the order above had name before city
whatever the airports' sizes, which could put a farm strip over São Paulo's airport; and gate 5 asked for both
airports with one code to come first. Later that day, by the first run of gate 5: ties went by ident,
which put Akureyri before Keflavík for "iceland". They now go by the longest runway. The list of
queries hasn't changed.*

**Planted bugs, each caught by the gate named:** a source's byte changed (1); the length rule off
(1); a fitted height off by 1 m (1); the six read from the database (2); a surface class hashed for
asphalt (2); two ends that don't pair (3); a PAPI on every lighted runway (4); paint on grass (4);
a taxiway light at an unlit field (4); accents not folded (5); nearest worked out without wrapping
at 180° (5); the raised bit ignored (7).

## Questions for the lead, and the answers

*Answered on 24 December.* 1: this branch, with its own note, after this part. 2: only within a
database runway's strip, as above. 3: yes, and the note says what it gets wrong. 4: no; a reduced
extract is committed. 5: when the stack lands, here.

1. The Arctic terrain fault above: who corrects it, and when?
2. Off the runway, ground at or below 0 m is classed as water (`surface.rs`, `sample`). That makes
   the grass at Schiphol (EHAM), LLMZ and Death Valley water. It's in `vfs-world`, but the wheels feel
   it. Should part A change it, and to what?
3. Is grass's friction acceptable for gravel, dirt and ice until M7 has its own?
4. May the FAA's zip go into the release beside the authored assets?
5. Two test literals in Antigravity's stack (`vfs-airport/src/kit.rs`) will need the new `Runway`
   field when the two merge.

## As run

Code tip `e4e0fc2f`, 24 and 25 December, in the lead's container size (4 cores, 15 GB, software
rendering). It holds the lane at `5ccdfe45`, with Antigravity's kit steps 6a and 6b. The full
`cargo xtask verify` on it exits 0: 1,442 passed, 0 failed, 129 ignored (33 minutes, 25 December). The
flights, timings and planted bugs below were run on `a6f76a70`, before that merge.

| Gate | Result |
| --- | --- |
| 1 | Pass. The recipe reproduces `airports.bin` (888,215 bytes), `ground.csv.gz` and `faa.csv.gz`, with or without the FAA's zip. The reference script agrees on all 16,934 runways and 14,275 airports, and on every count. |
| 2 | Pass. |
| 3 | Pass, over 13,348 airports with a runway. |
| 4 | Pass, after a hole in it was closed (below). |
| 5 | Pass. |
| 6 | Pass, release build, nothing else running, medians: the database is read in 34 to 38 ms of 50; the slowest search ("united states") takes 3.4 ms of 5; the chart takes 1.3 to 3.3 ms of 4 at every zoom. Opening the map takes 17 ms once. |
| 7 | Pass: 12 flights of 12, below. |
| 8 | Pass. |
| 9 | Pass on `e4e0fc2f`: the full verify above, and `scripts/cloud/cross-check.sh` clean for Windows (`x86_64-pc-windows-msvc`) and macOS (`aarch64-apple-darwin`). |

### The flights (gate 7)

Each exits 0 and replays bit for bit. "Agree" is the most that contact, the drawn mesh, the runway's
line and the wheels differ at the start.

| Airport | Ticks | Ground at the start | Agree | Tiles alone | Over the ground at the final's start |
| --- | --- | --- | --- | --- | --- |
| BIKF | 3,640 | 99.64 m | 0.00 m | 99.5 m | 415 m |
| ENSB | 3,758 | 51.59 m | 0.00 m | 53.0 m | 596 m |
| LLMZ | 3,890 | −379.25 m | 0.00 m | −387.0 m | 325 m |
| SLLP | 3,698 | 3,996.83 m | 0.00 m | 4,007.2 m | 354 m |
| VNLK | 3,772 | 2,791.12 m | 0.00 m | 2,793.9 m | 523 m, from 2 NM |
| VQPR | 2,961 | 2,242.03 m | 0.00 m | 2,235.8 m | From the runway |
| KASE | 4,114 | 2,342.18 m | 0.00 m | 2,340.2 m | 435 m |
| OMDB | 3,695 | 6.00 m | 0.00 m | 3.0 m | 311 m |
| NFNL | 3,983 | 10.28 m | 0.00 m | 9.1 m | 316 m |
| 00AN | 3,781 | 36.93 m | 0.00 m | 30.3 m | 317 m |
| EGLM | 3,718 | 38.31 m | 0.04 m | 38.4 m | 293 m |
| FAAG | 3,751 | 794.28 m | 0.00 m | 794.4 m | 314 m |

### The planted bugs

Each was put into the code, its gate run, and the code put back.

| Bug | Gate | Caught by |
| --- | --- | --- |
| A source's byte changed (`runways.csv`, the zip, the extract) | 1 | Its hash |
| The length rule off | 1 | The recipe: "no ground for SA12 17/35", a runway the rule drops |
| A fitted height off by 1 m | 1 | `airports.bin` differs |
| The geoid left on ArcticDEM under a final | 1 | A unit test |
| The six read from the database | 2 | The six's own table |
| A surface class hashed for asphalt | 2 | The six's identities |
| The strip given to the six | 2 | Two unit tests |
| Two ends that don't pair | 3 | The pure checks |
| **A PAPI on every lighted runway** | 4 | **Missed at first;** the new test |
| **Paint on grass** | 4 | **Missed at first;** the new test |
| Identifier lights wherever there are edge lights (added) | 4 | The new test |
| A taxiway light at an unlit field | 4 | The unlit test |
| Accents not folded | 5 | The fixed queries |
| Nearest without wrapping at 180° | 5 | The brute-force check |
| The raised bit ignored | 7 | The flight at BIKF: "the ground is 66.0 m off the runway laid on it" |
| The strip left out | – | The test at EHAM and LLMZ |
| A start with no final put on one | – | Two start tests |

**Gate 4 had a hole.** Its tests compared what's drawn with the runway's `Dress`, and nothing compared the
`Dress` with the data. A bug there passed. `gate_4_every_end_has_what_its_data_lists` now reads every
end's codes apart from `Dress::new` and compares them, over the whole database.

### What the lights and paint were built from

- **Paint:** FAA AC 150/5340-1M, and EASA CS-ADR-DSN Issue 7 for ICAO's.
- **Lights:** AC 150/5340-30J, AC 150/5345-46E and Order JO 6850.2B. ALSF-1 is UFC 3-535-01's, cut at the
  FAA's 2,400 ft.
- **Drawn in the US,** by end, the six left out: PAPI, 6,916 ends (P4L 3,466, P2L 2,847, P4R 455, P2R 148).
  Approach lights, 1,330 (MALSR 849, ALSF-2 176, ALSF-1 126, MALSF 94, MALS 71, SSALR 14).
- **Listed but not drawn:** 152 ends' approach lights (ODALS 94, SALSF 19, SALS 15, RLLS 11, not
  standard 11, SSALS 1, SSALF 1), and 582 ends' VASI or other slope lights (VASI 481, the rest 101).
- **Liberties taken:** half a metre's grace on the touchdown bars' limits, and arrowheads narrowed on
  runways 30 ft wide. The colors of concrete, gravel, earth and mown grass, and the 15 m scenery
  margin, are by eye.

### For the review request

**Where to look first:**
1. Raised runways: `raised` in the recipe (`xtask/src/airports/rules.rs`), and `ends` in
   `vfs-world/src/catalogue.rs`, which lays a far-north runway by its tiles and not by its true height.
2. `sample` in `vfs-world/src/surface.rs`: what the wheels feel on and beside a database runway, and the
   six airports' identities, which must not move.
3. `Dress::new` in `vfs-world/src/dress.rs`: gate 4 had a hole there once.

**The four choices were the user's, and they took the default for each** (25 December): how unpaved runways look,
paint inferred from the standard outside the US, the real chart and when the Teton drawing shows, and the
Arctic altimeter error. They're listed above, under "Choices for the user".

**A known fault, in the user's words: the needles point at Jackson Hole from every airport.** The course
indicator and glideslope still follow KJAC's runway wherever the flight is, as they did before.
Radio navigation, the next part, replaces them with real stations. Pointing them at the
chosen runway here would draw a glideslope at airports that have none, and the next part would
then take it away.

**The screenshots** went to the user on 24 December. They're 0.2 to 1.8 MB each, so they aren't in the
repository. These make them again in `OUT`, by day and by night:

```sh
vectorfs --capture-airport OUT/den --airport KDEN \
  --view final:39.909294,-104.695928,-179.49,120,-5 --view low:39.896337,-104.696077,-179.49,12,-6
vectorfs --capture-airport OUT/an00 --airport 00AN \
  --view final:59.085552,-156.469754,42.13,60,-6 --view low:59.088622,-156.464358,42.13,10,-8
vectorfs --capture-airport OUT/eglm --airport EGLM \
  --view final:51.502379,-0.767842,-115.41,30,-6 --view low:51.501491,-0.770840,-115.41,4,-5
VFS_M8_UI_CAPTURES=OUT/map cargo test -p vfs-app --bin vectorfs -- the_world_map_draws_every_airport
```

**The map's screen** is in `bc9d7d7d` with other app work. Its own files:
- `crates/vfs-ui/src/world_map.rs`
- `crates/vfs-ui/src/world_map/every_airport.rs`
- `crates/vfs-ui/src/airport_chart.rs`
- `crates/vfs-ui/src/airport_finder.rs`
- `crates/vfs-ui/src/overlay.rs`
- `crates/vfs-app/src/map_airports.rs`

(`crates/vfs-ui/src/lib.rs` only names and re-exports them.)

**Two changes to what the wheels feel,** both only at airports from the database (`surface.rs`):
1. Ground at or below 0 m is grass, not water, within 150 m of a runway's centerline and 60 m past its
   ends. A runway's own patch already did that out to 130 m plus half its width, so only runways
   under 40 m wide change: LLMZ does, and EHAM doesn't.
2. A gravel, dirt, grass, snow or ice runway is grass under the wheels, friction 0.42. Ice brakes far too
   well.

**A database runway has its own surface identity,** one for paved and one for unpaved.
- A recording from any of the six airports still replays: their runways' identities are the same bits,
  which gate 2 checks.
- Nobody could record at any other airport before this part. A recording made on this branch before
  `f18b8380` is refused: its surface identity differs, and the engine answers `RecordingTerrainChanged`
  with the tile's name. It isn't replayed to a different end.

### Ground under the sea (25 December, after the terrain's correction)

**The fault.** BGMQ 16/34 (Maniitsoq, Greenland) is in the database at −8.6 and −11.7 m. Its stated elevations are 25.6 and
27.1 m (84 and 89 ft), and the airport's is 27.7 m. The rules use the ground's heights where the stated ones are 30 to
100 m from ground that's like a runway's. There that ground is the sea bed's, from ETOPO1, where ArcticDEM has a hole. The
lead found it.

**The rule: ground under the sea at either end never replaces stated elevations that are both over it.** The stated ones
are kept, and the runway isn't marked as estimated.
- **It isn't the rule the lead suggested,** which keeps the stated elevations wherever a zoom 14 tile under an end names ETOPO1.
  Of the 51 runways whose stated elevations the ground replaced, that would change four, and three of them for the worse:

  | | Stated | The ground, now used | What else says so |
  | --- | --- | --- | --- |
  | MMPS 09/27, Puerto Escondido | 89.6, 89.6 m | 51.4, 89.7 m | One source has the thresholds at 163 and 292 ft (49.7 and 89.0 m) |
  | SPJI 03/21, Juanjui | 349.9, 346.3 m | 277.4, 270.9 m | GeoNames has 272 m by SRTM and 266 by ASTER |
  | SPMS 09/27, Yurimaguas | 173.7, 178.9 m | 143.0, 146.7 m | GeoNames has 142 m by SRTM |

  Their tiles name ETOPO1 beside SRTM, and the ground under them is rough, as SRTM's is and the bed's isn't.
- Of the 51, only BGMQ's ground is under the sea. No tile's header has to be read, so `ground.csv.gz` stays as it is.
- **Runways with no stated elevations stay as they are.** Five have an end under the sea on a tile that names ETOPO1: EKAE
  15/33, EPDA 04/22, K1B2 03/21 and 06/24, and K66Y 18/36 ([m8-arctic-terrain.md](m8-arctic-terrain.md), "Open"). Being a few
  metres under isn't proof, and we don't guess.
- **What a player sees:** the ground round it is still the sea bed, some 36 m under the runway, so it stands on a raised
  bank. Before, it lay on the bed, under the sea's level. The check of a captured start refuses BGMQ, as the ground is over
  30 m from the runway. That limit stays, since it's what finds a tile read at the wrong height.

**Gates (frozen before the database is built):**
1. **No row changes but those the rule names,** each listed here with its old and new heights. BGMQ is one. `ground.csv.gz` and
   `stations.bin` are the same bytes.
2. BGMQ's ends are at their stated 25.6 and 27.1 m, not marked as estimated, and neither final is shorter than it was.
3. The recipe and the reference script, each changed on its own, agree to the last character.
4. The rule's edges, in a unit test: stated elevations under the sea too are still replaced, and so are those over ground
   that's just over it. One end under the sea is enough. On raised ground, it's the height with the geoid off that counts.
5. A picture of BGMQ, looked at: the runway is over the water, on its bank.
6. The full verify and the cross-check.

**Planted bugs:** the rule left out (1, 2); the rule used wherever the ground is lower than stated (1); the stated elevations'
own sign not looked at (4); the geoid left on (4).

**As run, 25 December:**

| Gate | Result |
| --- | --- |
| 1 | Pass. One row of 16,934 changed: BGMQ 16/34, from −8.6 and −11.7 m to 25.6 and 27.1. `airports.bin` is 888,205 bytes. `ground.csv.gz` and `stations.bin` are the same bytes, and the stations' manifest names the new database. The count of stated elevations replaced is 50, from 51. |
| 2 | Pass. It isn't marked as estimated, and both finals are 3 NM, as before. |
| 3 | Pass. The same 16,934 runways and 14,275 airports, to the last character. |
| 4 | Pass (`ground_under_the_sea_never_replaces_stated_heights_over_it`). |
| 5 | Pass, by two pictures against the old database's: from 2 km out and from beside it. The runway is on a bank over the water. Before, it was at the water's edge, under the cliffs. The third view, down the final, ran out of time and wasn't taken. |
| 6 | Pass, on `9746ecb5`: 1,569 passed, 0 failed, 160 ignored, and its own exit is 0. The cross-check is clean for Windows and macOS. |

A captured start there is refused: "the ground is -34.6 m off the runway laid on it".

**Planted bugs:** four of four caught, all by the unit test, and the first two by `cargo xtask airports --check` too.

### Open: far-north runways whose tiles change survey between zooms

*Mostly closed by the terrain's correction.* What's left is under "Open" in [m8-arctic-terrain.md](m8-arctic-terrain.md). This
is how it was before.

The raised bit is decided at zoom 12, and the ground is drawn and touched at zoom 14. Where zoom 14 is
made from another survey, the runway is laid at the wrong one of the two heights. I compared both ends of
each of the 455 raised runways, and of the 191 others in the region where the geoid is over 8 m high, with zoom 14:

| Runway | Laid | Ground at zoom 14, by end | What a player sees |
| --- | --- | --- | --- |
| ESNZ 12/30, Östersund, Sweden | 364 to 376 m | 393, 405 m | The runway at the bottom of a cutting 30 m deep |
| ESSD 14/32, ESNN 16/34, Sweden | True height | Up to 26 and 24 m higher | The same |
| BIGJ 04/22, Gjögur, Iceland | 30 m | 92, 10 m | A cutting 62 m deep at one end and a bank at the other |
| BIBD 04/22, Bíldudalur, Iceland | 68 to 73 m | 34, 3 m | A runway on a bank up to 70 m high |
| BIVO 04/22, Vopnafjörður, Iceland | 67 m | 67, 5 m | The same, at one end |
| ESUV 04/22, Älvsbyn, Sweden | 100 to 103 m | 101, 59 m | The same, up to 44 m |
| BGGH 04/22, Nuuk, Greenland | 112 m | 70, 91 m | The same, up to 42 m |
| CYRT 13T/31T, Rankin Inlet, Canada | −20 to −17 m | −33, −16 m | A bank 13 m high at one end |

- 15 raised runways, and 14 of the others with ArcticDEM's ground under them, are off by over 10 m at
  an end. One of the 14 is another kind of fault: Upernavik's (BGUK) tile is up to 128 m from its
  stated height, with a geoid of 23 m.
- **Canada:** Rankin Inlet's 13 m is the worst. The 49 m I gave before is the geoid's height there, a bound that no
  runway reaches.
- Contact and the drawn ground read the same patch, so each can be flown. The patch joins the runway to
  the ground round it.
- Where one end's tile is one survey's and the other end's is another's, no height is right for both.
  Correcting the terrain ([m8-arctic-terrain.md](m8-arctic-terrain.md)) mends them all, and the bit then goes.

### What it does not do, and what it found

1. **The side letter.** On the six, the letter of 04L or 22R is painted beyond the number. The FAA's figure A-1
   and ICAO's L-1 put it nearest the threshold, as database runways have it. The six aren't changed.
2. **Height over the ground is over the seabed at sea.** The elevation tiles carry the sea floor, and
   the sea is drawn over it. Off Svalbard that's 238 m too much. It was so before this part.
3. **The map's "2 rwy" chips** count runway ends. That's the existing label.
4. **OurAirports may list airports that have closed.** In the US the FAA's list settles it (229
   removed). Nothing does elsewhere.
5. **Ice brakes far too well,** as above.
6. **Antigravity's generic kit** isn't on in the app yet. When it is, it has to leave out floodlights and
   beacons where an airport has none. Its two test runways in `vfs-airport/src/kit.rs` have the new field.
