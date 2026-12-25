# M8: radio navigation that's real

Status: built and run, 25 December 2026 ("As run", at the end), waiting for review.
The lead read it first, and rule 4's last two sentences come from that. Part B of the lead's brief
of 24 December. The rules and gates below were frozen before any code. The autopilot's NAV and APR get their own note, and no code
until the lead says step 6 has landed.

## The problem

Today nothing on the panel receives anything.
- **The course needle, the glideslope and the GPS point at Jackson Hole's runway 19 from every
  airport in the world.** The panel's runway is set once, to coordinates typed into the avionics
  (`atlas.rs`, `NavRunway::kjac_rwy_19`), and the app never changes it. The brief says the needle
  follows the chosen runway. It doesn't.
- **None of the panel's avionics knobs or buttons works.** Those the interaction map gives the
  `avionics` domain reach no code: tuning, the OBS, the altimeter's setting, the GPS buttons and the
  audio panel among them. So the altimeter reads pressure altitude whatever the weather.
- **Magnetic instruments show true headings:** the wet compass, the directional gyro, and the pause
  menu's heading, which the code calls magnetic.
- The glideslope is a 3° line to that same runway, shown within 18 NM of it.

## The sources

| Source | Gives | Terms |
| --- | --- | --- |
| FAA NASR, 24 December 2026, `ILS` and `NAV` | 1,551 US localizers, 1,378 glideslopes, 928 ILS DMEs, 382 markers, 1,600 stations | US government work, as part A's |
| OurAirports `navaids.csv`, part A's commit | 11,008 stations worldwide, no ILS | Public domain |
| WMM2025 (in part A already) | Magnetic variation, 2025 to 2030 | US government work |
| FAA AIM 1-1-3 to 1-1-10; 14 CFR part 171; FAA-H-8083-15B | Coverage, beam widths, needle scales, idents | Read, not copied |

Pins:
- `navaids.csv`: `d7292380662c33a95214945023ec0a5b13189599305fd18be739e167a97a9bd1`
- `24_Dec_2026_ILS_CSV.zip`: `279a71479f9cba2f4fbf70dec1a70bc60b02d331ef19a122a6b2b981e8b6658c`
- `24_Dec_2026_NAV_CSV.zip`: `5497c81875e341db10b7eb611ecfe0398f299393917f2b9afb326e90ac92c842`

As in part A, a reduced extract of the FAA's two zips is committed, so the recipe runs without them.

**OurAirports' stations are old.** Of its 2,804 US stations, 1,446 (52%) have no FAA station of that
ident within 10 km, 1,316 of them NDBs. Among VORs it's 105 of 1,050. I expect the same elsewhere, and
nothing free says which. So a station outside the US may have closed.

## The rules

### Stations

1. **The FAA's list is the only one used in the US.** All of OurAirports' US rows are left out. The
   FAA's 59 rows abroad win over an OurAirports row of the same ident within 10 km.
2. **Left out:** stations shut down, VOR test signals (VOT), fan markers, the marine beacon, and
   OurAirports VORs whose frequency isn't a VOR's (2). Each is counted. *Added while coding:* 11 of
   OurAirports' whose own names say they're closed or decommissioned, all Australian.
3. **A localizer comes only from the FAA's list.** Outside the US there's none, and an airport
   without one gets none. The app says so where a player would look for it.
4. **Class,** for range: the FAA's own. Where it gives a VOR none (13), Terminal, the smallest.
   Outside the US, from OurAirports' use: terminal is T; low, RNAV or blank is L; high or both is H.
   *Added in review:* where the FAA leaves only a DME's class blank, it's its VOR's (17 stations, all
   outside the US: 16 High, 1 Low). Terminal is only for the 39 where both are blank.
5. **A VOR's north** is the variation it was set to, not today's: the FAA's `MAG_VARN`, else
   OurAirports' slaved variation (1,870 of 2,603 have one), else WMM2025 at the station, marked
   estimated. That's why a radial can differ from a compass by a few degrees, as it does in life.
6. **A TACAN** gives a civil radio its distance and no bearing.

### Localizers and glideslopes

**The course.** The FAA states a magnetic course and a variation, and also surveys the antenna.
Of the 1,543 localizers that can be checked, 90% agree with the runway to about half a degree. About
ten disagree by whole degrees with the antenna right on the centerline: KALW 20 by 6°, KDMA 13 by 6°. There the
stated variation is old. So:
- where the antenna is within 10 m of the runway's extended centerline, the course is the runway's;
- otherwise (offset localizers and LDAs) it's the stated course plus the stated variation.

**Laid off against the runway the app draws.** An antenna's place is worked out along and across the FAA's
own survey of the runway, then measured off on ours. It matters at KJAC: the typed-in runway there is
18 to 21 m to one side of the survey, and a localizer at its surveyed place would lead to the
runway's edge. The other three US airports of the six are within 6 m.

**Both ends on one frequency:** 185 runways. 14 CFR 171 has an interlock let only the end in use
transmit. The end on the air is the flight's chosen runway if it's one of them, else the end with
the headwind, else the lower number.

### What a receiver hears

Pure functions of the station, the aircraft's place, the ground under it and the tuning. No state.

| | Rule | Source |
| --- | --- | --- |
| Line of sight | 1.23 (√h₁ + √h₂) NM, h in feet over the lower of the two grounds, the antenna 16 ft up | The usual formula for a 4/3 Earth |
| VOR range | By class and height over the station: T 25 NM to 12,000 ft; L 40; H 40, 100, 130, 100; VL 40, 70; VH 40, 70, 100, 130, 100 | AIM table 1-1-1 |
| DME range | T, L and H as a VOR's; DL and DH line of sight to 12,900 ft, then 130 and 100 NM | The same |
| VOR overhead | No signal above 40° of elevation: the cone. The flag shows | ICAO's required limit (to check at coding) |
| Localizer, front | 18 NM within 10° of the course, 10 NM to 35°; up to 7° of elevation and 4,500 ft over the antenna | AIM 1-1-9; 14 CFR 171.109 |
| Localizer, back | The same behind the antenna, only where the FAA lists a back course as usable. The needle reverses by itself | `BK_COURSE_STATUS_CODE` |
| Localizer width | Full scale is 350 ft each side at the threshold, held between 3° and 6° in all | AIM 1-1-9; handbook |
| SDF (1) | 6° in all, to 35° | 14 CFR 171.109 |
| Glideslope | 10 NM, 8° each side, 0.45 to 1.75 times its angle; full scale is 0.24 of its angle | 14 CFR 171, ISMLS |
| Glideslope's angle | From its own antenna, the Earth's curve included (20 m at 10 NM) | Geometry |
| DME distance | Slant range | AIM 1-1-7 |
| Marker | An ellipse 2,400 by 4,200 ft at 1,000 ft up, growing with height | AIM 1-1-9 |

- **Beyond the published range the flag shows,** though a real radio often still hears something. The
  published range is the only one with a source.
- **Two stations on a frequency:** the nearest that can be heard.
- **The line of sight never limits a published range** above 1,000 ft: 43.8 NM there against 40, 91.9 at
  5,000 ft against 70, 153 at 14,500 ft against 100. It decides only lower down.
- **Mountains don't block signals yet.** The app has ground only near the aircraft. A gap to state, since it
  matters most at airports like KJAC.
- **No errors** in bearing, no scalloping, no false glideslope above 1.75 times the angle.

### Magnetic variation: what changes, and what stays

| Changes to magnetic | Stays |
| --- | --- |
| The wet compass, and its turning error by magnetic heading | The simulation, its autopilot's heading, and recordings: true |
| The directional gyro: set to magnetic at the start, then it drifts as today | The painted runway numbers, as the data has them |
| The OBS, radials, GPS course and bearing | The world map, north up and true, its headings marked °T |
| The pause menu's heading, as its name already says | Track, marked °T |
| | Reported winds: a METAR's are true |

- Variation is WMM2025's at the aircraft, for the simulator's date, held to 2025 to 2030.
- **Painted numbers aren't recomputed.** 811 runways of 16,903 (4.8%) are painted over 10° from today's
  magnetic heading, because variation moves and paint doesn't.
- **Near the magnetic poles** the compass goes useless: under 2,000 nT of horizontal field the card stays
  where it was, and up to 6,000 nT it turns more slowly. NOAA gives those limits.

### The panel

1. **Every avionics control in the map works, or is listed here as doing nothing.** Listed: the
   GPS flight plan button and the ELT switch. The knobs belong to the panel, not the flight controls, so
   they aren't recorded. A replay shows the panel as it stands.
2. **The course indicator** on VLOC: 2 dots are 10° for a VOR, half the course's width for a localizer
   and half the slope's for a glideslope, with the stop at 2.5. TO and FROM by the OBS; a localizer ignores the
   OBS.
   The flags show with no power, no signal or in the cone.
3. **The GPS:** direct to any airport or station. Two dots are 5 NM, and 1 NM within 30 NM of the
   airport, as the AIM has it. No glideslope.
4. **At the start of a flight** the panel is as a pilot would leave it: the altimeter set to the
   reported pressure, the gyro to the compass, NAV 1 on the runway's localizer or else the nearest VOR,
   standby on the nearest other VOR, the OBS on the course, and the GPS direct to the airport.
5. **DME** has no display on this panel. Default: a line in the NAV half of the radio, with the decoded ident,
   as current units show it.
6. **NDBs** have no receiver on this panel. They're on the GPS and the search only.

### Sound

- The ident in Morse with the NAV 1 ident button pressed and a signal: 1,020 Hz, about 7 words a minute, six
  times
  or more a minute. A localizer's starts with I.
- With a DME, one ident in four is the DME's, at 1,350 Hz, about every 30 s (AIM 1-1-7).
- Markers with the marker button pressed: dashes, dot-dash and dots by kind. **Their tones need a
  source before they're coded:** AIM gives the codes and not the pitch. *Found while coding:* the FAA's
  Pilot/Controller Glossary has the outer (400 Hz, two dashes a second), the middle (1,300 Hz, 95 dot-dash
  pairs a minute) and the inner's six dots a second, without its pitch. The Instrument Flying Handbook and
  14 CFR 171 have none of them. The inner's 3,000 Hz is ICAO's Annex 10, read in the Philippines' adoption of
  it (CAR-ANS part 6, 6.3.1.7.4.1), which gives the other two the same. The back course marker's has no
  source, so it's silent.
- Nothing playing leaves the sound as it is today, bit for bit.

## Where the code goes

| Piece | Where |
| --- | --- |
| The recipe | `cargo xtask stations`, beside `airports` |
| Database and search | `vfs-world/src/stations.rs` |
| Receivers | `vfs-world/src/radio.rs`, pure |
| Panel state, knobs and needles | `vfs-avionics`, which takes the receivers' readings and knows no database |
| Joining them, and the start | A new module in `vfs-app` |
| Idents | `vfs-audio` |

No crate gains a dependency. Nothing in `vfs-sim` changes.

It comes as five commits, so each can be reviewed alone: the database, the receivers, variation, the panel and
its
knobs, and direct-to with its search.

## Choices for the user, with the default taken

1. **Guidance where there's no ILS.** Today every runway seems to have a glideslope. Default: none,
   outside the US included. The alternative is an advisory path, as some current GPS units draw for a
   visual approach, and labeled so.
2. **The DME and ident line on the radio.** Default: shown.
3. **The panel set up at the start,** as above. The alternative is to leave it all to the pilot.
4. **How direct-to is entered.** The GPS has no letter keys. Default: its button opens the airport
   search, which also finds stations.

## Gates (frozen before code)

1. **The database rebuilds and matches the reference,** as part A's gate 1: byte for byte from the pinned files
   or
   the extract, any byte changed refused, and a separate script's table and counts equal.
2. **Nothing is invented.** Every localizer, glideslope, DME and marker is a row of the FAA's. No airport
   without
   one has one. No US station comes from OurAirports.
3. **The receivers match a reference** written apart from them: 2,000 fixed cases over every kind, class and
   edge
   of coverage, the antimeridian and 80° N among them. The same flag in each, needles to 0.02 dots, bearings to
   0.05°, distances to 5 m.
4. **Every localizer leads to its runway.** For each with its antenna on the centerline: at 5 NM on the runway's
   extended centerline as the app draws it, under 0.1 dots; at the threshold, 350 ft to either side, 2 dots
   to within 0.1 where the width isn't held; fly-left when right of course.
5. **Every glideslope** reads under 0.05 dots at its angle at 3 NM, and crosses the threshold at 25 to 100 ft
   at 99% of them. The rest are listed. (In the FAA's own data 1,373 of 1,375 do, the median 53 ft. KRND 33L
   and KMUI 25 don't.)
6. **Published ranges:** a station is heard just inside each limit of the AIM's table and not just
   outside, at every breakpoint. No published volume above 1,000 ft reaches past the line of sight.
7. **The panel:** each control in the map changes the state it names or is on the list of two; every reading
   drops to
   its flag with the avionics off, the breaker out or the master off; each instrument's picture before
   and after goes to the user.
8. **Magnetic:** at 20 airports the compass, gyro and GPS agree with the FAA's magnetic course for the runway to
   1°
   plus the difference between its variation and today's. No recording, trace or simulation test changes.
9. **The ident** decoded from the rendered sound equals the station's, for 200 stations. With no ident, the
   sound is today's bit for bit.
10. **In flight:** captured finals at KJAC 19, KBOS 04R, KLAX 24R and KDEN with an ILS, and LFPG with
    none. Each exits 0 and replays bit for bit; the needles at the final's start are under 0.5 dots
    where there's an ILS and flagged at LFPG.
11. **Budgets,** release build, this container: decoding at most 15 ms, one update of every receiver
    at most 50 µs.
12. **The full verify and the cross-check** pass.

**Planted bugs, each caught by the gate named:** a frequency off by one channel (1); an OurAirports US row let
in
(2); a localizer made up at an airport with none (2); today's variation used for a VOR's radials (3); ground
distance for slant range (3); the cone left out (3); the needle reversed (4); the antenna at its surveyed
place at KJAC (4); the slope measured from the threshold (5); a T station heard to 40 NM (6); the
breaker ignored (7); variation added with the wrong sign (8); the I left off a localizer's ident (9);
both ends of a runway on the air (3).

## Questions for the lead

1. The brief has the needle following the chosen runway, and it doesn't. Should the plain fix, passing it the
   chosen runway, land early with part A, or wait for this?
2. Beyond the published range, flag or fading needle? I've taken the flag.
3. KJAC's typed-in runway is about 20 m to one side of the FAA's survey. The rule above works round it. Is
   moving the runway wanted some day?

## As run

Code tip `1b3c15d8`, 25 December, in the lead's container size (4 cores, 15 GB, software rendering). The full
`cargo xtask verify` exits 0: 1,480 tests passed, none failed, 130 ignored.

| Gate | Result |
| --- | --- |
| 1 | Pass. `cargo xtask stations` reproduces `stations.bin` (240,908 bytes) and `faa.csv.gz`. The reference script makes the same 13,805 lines and the same counts: 9,599 stations, 1,541 localizers, 1,374 glideslopes, 919 DMEs, 372 markers. |
| 2 | Pass. |
| 3 | Pass, 2,000 of 2,000 cases with the same flags. The worst needle is 0.0001 dots off, radial 0.0004°, distance 0.06 m. |
| 4 | Pass, 1,477 localizers on their centerlines, the worst 0.0001 dots at 5 NM; 2,196 edges at two dots, and 758 where the width is held. |
| 5 | Pass, 1,336 slopes, a median of 53 ft over the threshold. KRND 33L is the one outside 25 to 100 ft. |
| 6 | Pass. |
| 7 | Pass. |
| 8 | Pass at 20 airports, 0.97° at worst. The test first made its own signals, so the variation turned the wrong way in the panel passed it. It now reads through the panel (`56d3e4f5`) and catches that. |
| 9 | Pass, 200 of 200: 100 VORs and 100 localizers, some of them over the engine at cruise. With nothing on the radio, the old and new synthesizers give the same bits: two listeners, three sample rates, every other sound in turn. |
| 10 | Pass. Five captured finals, each exit 0 and replayed bit for bit: KJAC 19 (3,870 ticks), KBOS 04R (3,805), KLAX 24R (3,880), KDEN 35L (3,751), LFPG 26L (3,672). The needles are below. |
| 11 | Pass, release build, nothing else running: reading the stations 6.2 ms, every receiver once 17.6 µs. The first run failed at 21.8 ms: each landing aid worked out its runway's length and never used it. It doesn't now (`1318a3ca`), and all 1,541 aids come out the same to the bit. |
| 12 | Pass: the verify above, and the cross-check clean for Windows and macOS. |

**After the lead's reading** (rule 4's addition), gates 1, 2, 3 and 6 ran again and pass, as do the tests of
everything the change touches. The full verify above is from before it.
- The database differs from the one before by those 17 DMEs' classes and nothing else.
- Of gate 3's old 2,000 cases, 33 then failed, each by its distance alone, at 11 of the 17. The same script then drew
  the cases again, from the same seed. All 2,000 pass: the worst needle 0.0001 dots off, radial 0.0003°, distance 0.07 m.
- A new test reads both classes from the FAA's extract. It fails on the database from before.

The verify ran in a checkout and a build folder of its own. Two checkouts sharing one folder can each pick up the
other's crates, since cargo names them by their path in the workspace.

### The needles where the final starts

| Runway | Localizer | Across | On the slope | DME |
| --- | --- | --- | --- | --- |
| KJAC 19 | IJAC, 109.10 | −0.009 dots | +0.072 | 4.2 NM |
| KBOS 04R | IBOS, 110.30 | +0.011 | +0.034 | 4.8 |
| KLAX 24R | IOSS | −0.018 | +0.096 | |
| KDEN 35L | IAQD, 108.50 | 0.000 | +0.052 | 5.2 |
| LFPG 26L | None on any frequency | GPS direct | Flagged | |

Gate 10's "flagged at LFPG" is read as no localizer and no glideslope there. The course needle itself is on
the GPS, which works.

### The planted bugs

Each was put into the code, its tests run, and the code put back.

| Bug | Gate | Caught |
| --- | --- | --- |
| Today's variation for a VOR's radials; ground distance for slant range, by a station's DME and an ILS's; the cone left out; both ends of a runway on the air; the wind ignored; a marker as wide as it's long | 3 | 7 of 7 |
| The needle reversed; the antenna at its surveyed place at KJAC | 4 | 2 of 2 |
| The slope measured from the threshold; the glide angle's scale | 5 | 2 of 2 |
| A T station heard to 40 NM; the curve of the Earth left out | 6 | 2 of 2 |
| A localizer made up at LFPG; a frequency off by one channel; OurAirports' US rows let in | 2, 3 | 3 of 3 |
| NAV 1 without its breaker; the kHz knob carrying into the MHz; the OBS knob dead; the ident button dead | 7 | 4 of 4 |
| Variation with the wrong sign; the gyro left true | 8 | 2 of 2 |
| The I left off a localizer; the DME on the station's tone; a wrong letter in the Morse table; five idents a minute; a marker without power | 9 | 5 of 5 |
| The glideslope drawn on GPS; the wrong runway tuned; the needle 0.6 dots off | 10 | 3 of 3 |
| The direct-to list not by distance | – | Its own two tests |

### What it does not do, and what it found

- **A replay shows the panel as it stands,** not as the flight's start would set it: the knobs aren't recorded.
- **Markers are heard and not seen.** The panel has no marker lights. The back course marker is silent.
- **Idents:** half of the localizers' are too long to send, with their DME's, six times a minute at seven words
  a minute: 750 of 1,541. With a DME they come 4½ to 6 times.
- **The marker tones:** the outer and middle from the FAA's Pilot/Controller Glossary, the inner's 3,000 Hz from ICAO's
  Annex 10 as the Philippines adopted it (CAR-ANS part 6, 6.3.1.7.4.1), which gives the other two the same.
- **DL and DH DMEs** stop at 130 NM low down too, and an ILS's DME is heard 18 NM all round. Where two steps of
  the AIM's table meet, the longer reach counts.
- **A station with no stated height** (93) stands on ground like that under the aircraft.
- **Not checked against a source:** the VOR's 40° cone, and that a localizer shows TO.
- **KBUR 08's flag shows from 0.4 to 0.07 NM out.** Its antenna stands 307 m before the threshold, not past
  the far end, so an aircraft on the slope passes more than 7° above it. That's the airport and not a slip in the
  data: the FAA's own remark is "LOC UNUSBL INSIDE 0.9 NM TO THLD". No other plain localizer stands before its
  threshold.
- **The FAA's remarks aren't read.** 294 of its 1,551 localizers have one that says where the localizer isn't
  usable, KBUR's among them. There the needle works farther than it does in life.
- **The marker's ellipse** has no top. The glideslope's 8° are measured from the course's line, not from its antenna.
- **The compass's turning error** keeps the northern hemisphere's sign everywhere.
- **COM frequencies** are still KJAC's at every airport.
- **The kHz and transponder knobs** barely turn on screen, 0.47° a click: the map gives them the whole
  band for one turn.
- **The direct-to search** needs the GPS powered, lists 15 stations at most, and the flight goes on under it.
- **The old needles' runway** was 194° true. KJAC 19 is 199.5°.
- **Open: KJAC's typed-in runway is 18 to 21 m from the FAA's survey.** The landing aids are laid off to the runway
  as drawn. Moving it would change frozen traces, so it isn't done.
