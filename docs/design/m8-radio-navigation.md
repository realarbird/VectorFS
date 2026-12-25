# M8: radio navigation that's real

Status: draft for the lead, 25 December 2026, part B of the lead's brief of 24 December. The rules and
gates below are frozen before any code. The autopilot's NAV and APR get their own note, and no code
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
