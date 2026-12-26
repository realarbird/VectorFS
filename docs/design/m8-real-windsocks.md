# M8: windsocks where they really are, at every airport that has them mapped

By the lead, 26 December 2026. Status: a plan with its gates, written before any code. It takes the place of Boston's own layout (m8-airport-buildings.md, part B) and of a layout by hand for each of the other featured airports' windsocks.

## Why

Today an airport without a layout of its own gets **one windsock at a guessed place:** 300 m past the longest runway's threshold, beside it. Boston's step put its eight real ones in by hand, from OpenStreetMap. Looking up the other featured airports' the same way, I counted the whole world's:

| | |
| --- | --- |
| Windsocks mapped (`aeroway=windsock`, 17:48 UTC, 26 December) | 11,431 |
| Of them within 1 km of a runway in the app's database | 6,441 |
| **Airports with at least one, of 13,348** | **4,275, a third** |
| Of the 3,603 whose code starts with K | 1,790, half |
| Of the 4,013 with a runway over 1,800 m | 1,714 |

So one small file does it for all of them. O'Hare has 17, Frankfurt 10, Charles de Gaulle 9, Boston and Haneda 8, Los Angeles 2, Heathrow 1. Kennedy, Dubai and Singapore have none mapped.

**A windsock is something a pilot flies by.** At a small field without a tower it's how you choose the runway. So a real one in its real place is worth more than one that's only near the runway.

## The rule

1. **The file:** `crates/vfs-world/data/windsocks/windsocks.csv.gz`, a line for each: the node's number, latitude, longitude and whether it's lit where the map says so. `cargo xtask windsocks --from FILE` makes it from Overpass's answer. In it goes every mapped windsock within 1 km of a runway in the database, but for those tagged as something for tourists (nine at Wellington are a sculpture). A manifest beside it has the query, the map's own time, the counts and the SHA-256.
2. **An airport has every windsock in the file within 1 km of one of its runways,** wherever its data came from. Jackson Hole keeps its own.
3. **One that would stand on what's drawn is left out:** on a runway or its shoulder, on a taxiway or an apron, or in a building.
4. **Where none is left, it's as today:** the guessed one, and at the six featured airports nothing.
5. **Lit** where the airport has lights, unless the map says this one isn't. An airport with no lights has none on its windsocks either, as today.
6. **The beacon is as today:** guessed, and none at the featured airports.
7. **Boston's layout goes.** Its eight are in the file. The places are the same to the map's last digit, so nothing about Boston's pictures should change.
8. **The credit:** the map's data is under the ODbL, and the file is too, by itself, as Jackson Hole's pavement is already. NOTICE.md says so, and OpenStreetMap is credited on screen where such a windsock stands, whether or not buildings or pavement came from the network.

**What it doesn't do:** draw other airports' windsocks on the way. The kit is only at the airport a flight starts from, today too.

## Gates (frozen before code)

| Gate | What | Limit |
| --- | --- | --- |
| **W1** | The file is made again from the same answer | The same bytes, and at most 120 KB |
| **W2** | Every row is within 1 km of a runway, no node twice, all in order; and a count by another program (`socks.py`'s) | Equal |
| **W3** | At all 13,348 airports, no pavement and no buildings: each has the file's windsocks but for those on a runway, or else what it has today | No exception |
| **W4** | With real tiles at 24 airports: no windsock stands on a runway, a taxiway or an apron, or in a building. How many are left out, by reason | None stands. The counts are reported |
| **W5** | Boston: the same eight places as its layout, and its pictures by day and night | Within 0.1 m. The same to the byte, or what differs is looked at |
| **W6** | Placing at O'Hare, 17, in the frame that starts the flight | 60 ms more than today's one, in release |
| **W7** | Twenty airports by a hash of their code, small ones too: is a mast or its pad in the satellite picture there? | At least 15 of 20, not counting where the picture is too coarse to tell |
| **W8** | An airport with no light has none on a real one. The wind turns it | By test |
| **W9** | Offline, with nothing cached: the windsocks stand, and OpenStreetMap is credited | By test |
| **W10** | Jackson Hole's ten bench pictures | The same to the byte |
| **W11** | The full verify, the cross-checks, planted bugs | Clean. Each caught |
| **W12** | Pictures of Los Angeles, Heathrow, Haneda and one small field | The user decides |

**My predictions:** W4 leaves out under 5%, most of them on aprons that the map draws wide. W6 is near 20 ms. W7 is 17 or 18 of 20. The guessed windsock is over 200 m from the nearest real one at more than half of the airports that have one.
