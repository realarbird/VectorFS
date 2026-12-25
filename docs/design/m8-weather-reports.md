# M8: reading a weather report as what it reports

**Status: done and through all its gates, 25 December 2026.** The gates were frozen before the code. It's Claude3's, asked for by the lead, who reviews it. It lands on its own, before the layered clouds ([m8-layered-weather.md](m8-layered-weather.md)).

## The faults

A METAR says what's there now. A forecast for the next two hours can follow (`TEMPO`, `BECMG`, `NOSIG`), and then remarks
(`RMK`). `parse_metar` in `crates/vfs-world/src/metar.rs`, a copy of the web build's, searches all of it for each field.

1. **What comes after the report is read as the report.** Where the report leaves a field out, the first match after it counts:
   - Canada's automatic stations often give no visibility, but a pressure tendency in their remarks. `CWZW … M08/M10 RMK AO1
     SOG 22 1006 SLP962` sets a visibility of 1,006 m.
   - `LFLB … 0450 0350 … FG VV/// 03/03 Q1031 BECMG CAVOK` is fog, forecast to clear. It gives 50 km, as `CAVOK` counts
     wherever it stands.
   - The clouds are added up, so `UUEE … OVC006 … TEMPO 2000 FZDZ SN OVC003` puts the overcast at 300 ft.
   - `TUPJ … A3001 RMK Q1016` takes the remark's rounded pressure over the report's own.
2. **A layer marked as a thunderstorm's (`CB`) or a towering cumulus's (`TCU`) isn't read:** `FEW020CB` is no cloud.

The same reading sets the live flight's weather, so these faults reach the flight and not only the picture.

The hour of reports the clouds' note uses is NOAA's `metars.cache.csv.gz` of 25 December, 02:13Z: 4,979 reports. A second one,
from 10:11Z, has 5,118. With each field's own pattern, before and after the cut below:

| Field | 02:13Z | 10:11Z |
| --- | --- | --- |
| Visibility taken from after the report | 143, all but two from remarks; 52 of them under 5 km | 155, all but one from remarks; 86 under 5 km |
| Clouds taken from after it | 36 | 46 |
| Pressure | 1 | 0 |
| `CAVOK` from after it | 0 | 2 |
| Wind or temperature from after it | 0 | 0 |
| A layer marked `CB` or `TCU` | 60 | 100 |

- **No wind came from a forecast in either hour.** It could, where a report's own wind is missing and its forecast has one.
- **No other marker is in either hour.** `INTER` and `PROB` aren't there at all. `FM`, `TL` and `AT` with a time come only
  after `TEMPO` or `BECMG`. Some stations' names begin with `FM`.
- **No report has a pressure only in its remarks** in a form the parser reads, so there's nothing to fall back on. *(217 and
  215 reports have no altimeter setting, but give the sea-level pressure as a remark, `SLP962`. It isn't read today. See "Found,
  and left".)*

## The rules

1. **Every field is read only up to the first `TEMPO`, `BECMG`, `NOSIG` or `RMK`.** A field the report leaves out keeps the weather there
   was before it, as now when no match is found.
2. **One function finds that place,** `metar::observed`. `parse_metar` uses it, and so do the two in `dev.rs` that already stop
   there with their own copies: the rain and snow falling, and the temperature that says whether snow lies.
3. **A height with `CB` or `TCU` after it is a layer like the others.** What kind it is isn't kept, as nothing uses it.

**What changes for a player.** Live weather changes, in flight too. A visibility or a ceiling taken from remarks or a forecast is gone,
and storm clouds show. A wind taken from a forecast would be gone too. **Recordings don't change:** one keeps the weather
itself, at its start (`initial_weather`) and with every change of input (`InputEvent::weather`), and no report. The bench's
reports have no forecast, remarks, `CB` or `TCU`, so its pictures stay as they are.

It's no longer the web build's reading where a report has one of these. The fixture recorded from that build has none, so it stays as it is.

## Found, and left

These are other things the parser gets wrong, seen while comparing it with a strict reading. They aren't in this change. *(The lead
asked for the first two afterwards: see "Two visibilities more".)*

| | 02:13Z | 10:11Z | What happens |
| --- | --- | --- | --- |
| `M1/4SM`, less than a quarter mile | 1 | 0 | Reads as 4 miles: thick fog is drawn as haze. It's what an American station gives in fog, so a foggy morning has more |
| `0300NDV`, a visibility with no directions given | 16 | 20 | No visibility read |
| `06/` or `11///`, no dew point | 8 | 8 | No temperature read. The code says it's deliberate, to match the web build |
| No altimeter, `SLP` in the remarks | 217 | 215 | The pressure stays what it was, 1013 at the start |

## Gates (frozen before the code)

1. **The 31 reports recorded from the web build read the same to the bit,** and no test that's there now is edited.
2. **Real reports,** 24 of them or more, in a fixture with what each field should be, by a reader in Python written apart from the Rust.
   They have each marker, each field that was taken from after the report, `CB`, `TCU`, and a report that's cut to nothing but its
   station and time.
3. **Both hours, every report:** the Rust agrees with the Python, other than in the kinds listed under "Found, and left" and text run together
   by a station's own fault, each listed. Every report whose reading changes is counted by field, with examples of each.
   None changes that has neither a marker nor a `CB` or `TCU`.
4. **The rain, the snow and the temperature in `dev.rs`** stop at the same word as before in every report of both hours.
5. The full verify and the cross-check.

**Planted bugs, each caught by gate 2 or the unit tests:** each of the four markers left out (4); each field read from the whole text
again: wind, pressure, temperature, visibility, clouds, `CAVOK` (6); `CB` not read, `TCU` not read (2).

## As run, 25 December

| Gate | Result |
| --- | --- |
| 1 | Pass. The 31 read the same to the bit, and no older test was edited. |
| 2 | Pass. 25 real reports, `crates/vfs-world/tests/fixtures/weather-reports.tsv`. The parser as it was fails on the first. A made-up report has the wind and the temperature only after each marker, as no real one does. |
| 3 | Pass, both hours, below. |
| 4 | Pass. The words up to the marker are the same in all 10,097 reports. |
| 5 | Pass, on `5a963f8b`. The full verify: 1,572 passed, 0 failed, 161 ignored, exit 0. The cross-check for Windows and macOS is clean. An earlier verify died of an illegal instruction in `vfs-model`'s graphics tests: the machine had come back on another processor, and the software renderer's cache held code made for the old one. With a cache for each processor they pass. |

**What changes (gate 3).** 235 reports of 4,979, and 298 of 5,118. A report can count under more than one field. None changes
that has neither a marker nor a `CB` or `TCU`.

| Field | 02:13Z | 10:11Z | An example |
| --- | --- | --- | --- |
| Visibility | 138 | 154 | `CWZW … RMK AO1 SOG 22 1006 SLP962`: 1,006 m, now what it was before the report |
| | | | `LFLB … 0450 0350 … FG VV/// 03/03 Q1031 BECMG CAVOK`: 50 km, now 450 m |
| Cloud layers | 96 | 144 | `SBPA … BKN008 SCT040 FEW045TCU BKN090`: three layers, now four |
| Lowest base | 45 | 70 | `URRP … BKN013 07/04 Q1018 … TEMPO 0200 FG OVC001`: 100 ft, now 1,300 ft |
| Most cover | 16 | 30 | `UZST … OVC039CB M01/M02 Q1036 NOSIG`: clear, now overcast |
| Pressure | 1 | 0 | `TUPJ … A3001 RMK Q1016`: 1016.0 hPa, now 1016.3 |
| Wind, temperature | 0 | 0 | |

The first table has 143 and 155 visibilities. `CAVOK` in the report itself already won over five of the first and three of the
second, and the two with `CAVOK` after the report are added here.

**Where the Rust and the Python still differ (gate 3):** the kinds listed above, 25 reports and 27. Three more have text run
together: `/FEW075` and `/SCT044` from KQFT, and `SCT0:!OVC031` from KNBT, whose layers the Rust reads and the Python doesn't. Six
more are refused, as before, for a time that isn't six digits and a `Z` (`MZBZ 250200`, `SAAV 25090Z`).

**Planted bugs:** 12 of 12 caught.

**To run it again:** `scripts/weather/reports.py` says how. NOAA's file is only ever the latest hour, and isn't kept here. Its SHA-256 was
`e00e1a32…` at 02:13Z and `2a3eda0e…` at 10:11Z.

## Two visibilities more (25 December, asked for by the lead)

In a commit of its own, on top of the one above. Rules and gates written before its code.

- **`M1/4SM` is the quarter mile it's under,** 402 m. It's the only number the report gives, so no lower one is guessed. The same goes
  for any other distance with an `M`. Before, the pattern found `4SM` in it, and that was 4 miles.
- **`0300NDV` is a visibility of 300 m,** and `9999NDV` is 9,999 like any other. The station can't say whether it differs by direction.
- **Left open:**
  - **`06/` and `11///`, no dew point, so no temperature is read:** 8 reports in each hour. One of the 31 frozen reports is there for
    this reading (`source-missing-dewpoint-boundary-behavior`, `10///`). The lead decided to leave it: a frozen fixture isn't
    reinterpreted for 8 stations in 5,000.
  - **`SLP962` with no altimeter setting,** 217 and 215 reports. It's reduced to sea level differently from an altimeter setting, so it
    needs a conversion of its own.

**Gates:**
1. The 31 frozen reports the same to the bit, and no older test edited. The 25 real reports above still read the same.
2. Real reports with each, by the Python reader: `M1/4SM`, and `NDV` with a number and with `9999`.
3. Both hours, every report: the Rust and the Python differ only in the missing dew points, text run together and refused times. Every report that changes has
   `M` before its miles or `NDV` after its metres, and only its visibility changes.
4. The full verify and the cross-check.

**Planted bugs:** the `M` not read (2); a lower number guessed for it, half (2); `NDV` not read (2).

**As run, 25 December:**

| Gate | Result |
| --- | --- |
| 1 | Pass. |
| 2 | Pass, with four reports more in the fixture: KSFZ's `M1/4SM`, SKMD's `9999NDV`, and SKUI's `0400NDV` and `0550NDV`. |
| 3 | Pass. 17 reports change in the first hour and 20 in the second, each only in its visibility: KSFZ's from 4 miles to a quarter, the others from none read to what they say. 8 in each hour still differ from the Python, all with no dew point. The three with text run together and the six refused are as before. |
| 4 | Pass, on `65c7cb5c`, on the second run. The full verify: 1,572 passed, 0 failed, 161 ignored, exit 0. The cross-check for Windows and macOS is clean. The first run failed at `gate_2_a_frame_never_waits_for_the_airport_s_mesh`: a frame took 124 ms, and the limit is 100. Two picture runs and a test of mine were on the same four cores then, and this commit touches only the reading of reports. The second run had the machine to itself until that test had passed. |

Three of three planted bugs caught.
