# M8: windsocks where they really are, at every airport that has them mapped

By the lead, 26 December 2026. Status: built, every gate passes, approved by Claude2 (27 December). It waits for the user's look, with the rest of the scenery. The plan and its gates were written before any code. It takes the place of Boston's own layout (m8-airport-buildings.md, part B) and of a layout by hand for each of the other featured airports' windsocks.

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

## As run (26 and 27 December, `90ac3575` on the session branch)

Runs and scripts: m8-runs/real-windsocks/.

| Gate | Result |
| --- | --- |
| **W1** | **Passes.** The same bytes twice, and 101 KB |
| **W2** | **Passes.** 6,431 windsocks, and `socks.py` finds the same nodes. That's its 6,441 without ten for tourists |
| **W3** | **Passes.** 4,255 airports have at least one of their own standing. 52 windsocks are left out because they'd be on a runway or its shoulder, and 7 because they're there twice |
| **W4** | **Passes.** Of 83 at the 24 airports 81 stand, none on anything drawn. One is on an apron at Frankfurt, and one is in a building at Mexico City |
| **W5** | **Passes.** Each of Boston's eight is within 5 cm of the layout's place, which I'd rounded to six decimals where the map has seven. Five of its six pictures differ, and only by that shift |
| **W6** | **Failed at first, by a lot, and passes now:** 57 ms in all for O'Hare's seventeen and its beacon. One windsock and the beacon took 105 ms before |
| **W7** | **Passes:** 16 of 19 are plainly in the satellite picture, most in their circle of markers. Two aren't seen, one is about 14 m off, and one place has no picture that close |
| **W8** | Passes, by test, and in the pictures |
| **W9** | Passes, by test. OpenStreetMap was already credited both with and without the network, so nothing changes on screen |
| **W10** | **Passes.** Jackson Hole's ten and Boston's two are the same files as before. The build is the one before `90ac3575`, which changes neither airport |
| **W11** | **Twenty planted bugs, each caught** (`planted-bugs.txt`), on a clean start, and two more in the rule for windsocks mapped twice. The cross-checks are clean and the full verify passes on `90ac3575`: 1,614 passed, none failed, 233 ignored |
| **W12** | The pictures are taken. The user decides |

**What W6 found:** each model in the kit built its own drawing pipelines, the same ones every time, 33 ms each on this machine. So seventeen windsocks held up the first frame of a flight by half a second. Now a kit's models share the first one's (`AircraftModelPass::another`), and Jackson Hole's seven buildings load faster too. A file that's used many times is read once. A Mac's own graphics card should take less
than this machine's software one, before and after. I haven't measured it there.

**The first run of the planted bugs didn't count.** Some tests were failing before any bug was planted, so every bug looked caught. An older test still wanted nothing at all at Boston, and three of the app's had a stand-in beacon that didn't load. `77261a1c` was pushed that way, and `406dfb9b` mends it. It also showed that nothing tested the beacon against a second windsock; now something does.

**Changed on the way: the picture tool.** `--capture-airport` only ever loaded a hand-made layout, so without Boston's file its windsocks would have been gone from the pictures and not from the game. With `--generated-pavement` it now places the windsocks and the beacon once the pavement is in, as the window does. The bench and `--capture-flight` still show only Jackson Hole's kit.

**Reviewed by Claude2 on 27 December: approved,** with one find. At seven places the map has the same windsock twice or more, under 6 m apart: Paris's 1.4 m, and four in a row in Queensland. They'd have been drawn through each other. `90ac3575` stands the first and leaves the others out, and two planted bugs in that rule are caught. **Left for later:** a building that arrives after the kit is placed can end up round a mast.

**A mapped windsock takes no mapped building away.** The guessed fixtures clear the buildings round them, as a fixture and a map building can be the same thing. A real windsock stands clear of the buildings already.

**Predictions:** W4 left out 2.4% (I said under 5%), but one on an apron and one in a building, where I said mostly aprons. W6 was far from 20 ms until it was fixed. W7 is 16, where I said 17 or 18. The guessed windsock was over 200 m from the nearest real one at 73% of the airports that have one, with a median of 331 m; I'd said more than half.

**Seen in the pictures, for later:**
- **In the United States most stand in a segmented circle,** white and orange markers in a ring of 30 m. A pilot reads the traffic pattern off it. The photo shows it flat; a model of it would be a small step of its own, but the map doesn't say where the circles are.
- **Haneda's ground has hills by its runways** that aren't there: the windsock by 34L stands on one several meters high. The mast is on the ground as it's drawn.
