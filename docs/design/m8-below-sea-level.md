# M8: bare ground below the sea's level isn't water

Status: built, 27 December 2026, **and on the lane since 28 December, on the user's yes, for the working branch only and not for main.** Checked as `c2ba206d`: cross-check clean, full verify 90 results, 1,760 passed, 0 failed, 301 ignored, and the recordings' corpus unchanged. **Recordings made before it at about 1,200 of 13,354 airports are refused.** Claude2 has read the code (`m8-below-sea-level-code-review.md`, on Claude2's branch), and "After the review" below has what came of it. The lead has approved the code and Haneda's new identity. "As run on the second map" has what the gates gave. The plan was approved by the lead with changes and reviewed by Claude2 (`m8-below-sea-level-review.md`).
This is its second version, with both worked in, written before any code. The measurements are done, by scratch tests that aren't kept. It changes what
the tires feel, so after the lead it goes to Antigravity.

**What's new since the first version:** cells of 2 pixels, not 4. Haneda is put right. The gates are sharper. **And the file is 1.7 MB, not 61 or 155 KB** (1.38 as it is now, with the margin)**:** those sizes were for 1 km round 176 airports, and
the rule says 3 km round every runway. I hadn't measured that before.

**In short:** the wheels take any bare ground at or below 0 m for water, friction 0.08 where grass has 0.42. Within 1 km of
Amsterdam's runways that's 76% of the ground, all of it dry land. The land cover knows better, but it's downloaded. So I'd build
a small map of the dry ground from it once and ship it with the app, 1.38 MB. Then the answer is the same for a whole flight, offline too.

## What a pilot meets today

**At Amsterdam,** with the real elevation, by test:

- **Off a runway:** asphalt, then grass to about 155 m from the centerline, then water. 200 m to the right of the middle of all 12
  runway directions, at -0.6 to -7.2 m, the ground is water.
- **On an apron or a taxiway with no layout loaded:** 89% of the built-up ground within 1 km of a runway is at or below 0 m, so it's
  water too. A layout only comes before a flight starts, and one that's late waits for the next flight. The notice then says "off the
  runways the ground is grass", which isn't so there.
- **With a layout loaded,** its aprons and taxiways are asphalt, and the ground between them is water as before.

**What the airplane does on it,** level ground 3 m under and 3 m over the sea, no wind. "Systems" is the app's model, "M7" its
M7GroundWind:

| | Systems, water | Systems, grass | M7, water | M7, grass |
| --- | --- | --- | --- | --- |
| Full power on full brakes, 10 s | slides 36 m, 16 kt | 0.6 m | slides 38 m, 17 kt | stands |
| Full brakes from 20 kt stop it in | 125 m | 53 m | 128 m | 39 m |
| From 40 kt | 380 m | 181 m | 402 m | 137 m |
| Full pedal at 15 kt, after 4 s | turned 46° | 99° | 44° | 43° |

Nothing else changes on water. It carries the airplane as hard ground does, and nothing sinks or ends the flight. So the
fault is that it slides.

**Everywhere:** at 176 of the 177 airports with a runway end at or below 0 m (the 177th, NFNM, isn't in the app's database), all the ground
within 1 km of a runway, every 20 m:

| Dry ground that's water to the wheels | The lane's terrain | With the far-north terrain fix |
| --- | --- | --- |
| Over half of all the ground, airports | 44 | 40 |
| Over a tenth | 109 | 95 |
| Over a hundredth | 148 | 131 |

Rotterdam has 84%, Lelystad 84, Imperial 83, Thermal 80, Astrakhan 80, El Centro 79 and New Orleans 45.

## The rule

**Ground at or below 0 m is water, as today, unless a map shipped with the app says it's dry. There it's grass.**

- **The map** is made once from ESA WorldCover 2021 v200, which the app already draws with. Each cell is 2 pixels of a zoom 14 tile across,
  12 m at Amsterdam, which is how finely the app reads the cover. It's dry where the cover has neither open water nor no data, **there and in the eight cells round it** *(the margin, added on 27 December, below)*.
- **Where it reaches:** whole zoom 14 tiles within 3 km of a runway, at every airport in the database whose lowest runway end is at most 30 m over the sea. Only tiles with
  at least 50 cells, one to two hectares, that are dry, at or below 0 m and within those 3 km. Elsewhere it's as today.
- **Canals narrower than about 50 m may roll as grass,** though they're drawn as water. The cover doesn't see most of them.
- **It ships in the app,** beside the airport database, with its SHA-256 in a manifest, and `cargo xtask` makes it again from the
  same tiles. Neither source changes once published.
- **It answers the same for a whole flight.** It's in memory before the flight, nothing downloads it, and nothing replaces it. Offline
  it's the same. A parked airplane's ground can't change under it.
- **Recordings:** where the map says anything in the nine contact tiles round the airplane, its hash goes into the surface's identity. So a
  recording made there replays on the same ground, and one made before the change is refused by the terrain's name. Where it says nothing, the
  identity is the same bits as now.

**Measured,** within 1 km of the same 176 airports' runways, against the cover at its full detail:

| | Water taken for dry | Dry taken for water | The worst airport, both | Packed |
| --- | --- | --- | --- | --- |
| Today, leaving out the strips beside runways | 0 | 27.2% | | |
| All low ground dry, with no map | 14.3% | 0 | 97% (French Frigate Shoals) | 0 |
| The map, cells of 2 pixels | 0.00% | 0.00% | 0.0% | 155 KB |
| **Cells of 4 pixels** | **0.17%** | **0.05%** | **1.9%** | **61 KB** |
| Cells of 8 | 0.23% | 0.18% | 3.6% | 22 KB |

The 0.00% isn't accuracy: 2 pixels is how finely the app reads the cover. Claude2 has checked the cover against OpenStreetMap's water at 175 of these airports. They agree on 96% of the ground that's
water to the wheels today, and 97% of the dry part is put right.

**The size,** surveyed over every contact tile within 3 km of the 6,730 runways at the 2,605 airports with a runway end at most 30 m up. 24,451 tiles have ground at or below 0 m, and 14,798 have some of it dry. Each tile
is packed by itself, so the app unpacks only those it flies over:

| Airports by their lowest runway end | Tiles with 50 dry low cells or more | Packed | Of all the dry low cells found |
| --- | --- | --- | --- |
| Up to 2 m | 2,345 | 449 KB | 61.7% |
| Up to 5 m | 5,502 | 1,119 KB | 83.9% |
| Up to 15 m | 7,770 | 1,578 KB | 96.7% |
| **Up to 30 m** | **8,513** | **1,716 KB** | **99.4%** |

Asking for 200 cells makes it 1,066 KB and keeps 97.2%. Asking for one makes it 2,813 KB. Higher airports weren't surveyed: the 700 between 15 and 30 m added under 3%.

**Why Claude2's cells differ more from the cover than mine did,** 0.32% against 0.22%, both at 4 pixels: I counted pixels, which are smaller toward the poles, and Claude2 counted area. By area mine are 0.27%. The rest is
the terrain. On the lane's, without the far-north fix, mine give 0.35%. With cells of 2 pixels it no longer matters.

**What I'd not do:**
- **Ask the land cover while flying,** as the drawing does. Contact would have to wait for it or change when it comes, and somebody with
  the elevation cached and no network would get water again.
- **Install it before the flight, as a taxiway layout is.** That holds for a flight, but offline it's still water, and one start could differ from the
  next at the same place.
- **Call all low ground near an airport dry.** It needs no map, but takes the bay beside many island and harbor airports for grass.

## With the sea-bed rule (`c814b196`)

They read the same heights and answer different questions:
- **The sea-bed rule is about a runway's height.** Ground under the sea never replaces stated elevations that are over it. It's
  used once, when the airport database is made.
- **This one is about what the ground is made of,** and never changes a height.
- **They agree on what low ground means:** by itself it doesn't say sea. The first says the elevation may be the sea's bed under dry land, and the
  second that dry land may be under the sea's level.
- **Where both speak,** at Maniitsoq, 12% of the ground round the runway is land by the cover with the sea bed's height. It turns from water to
  grass, still down at the bed's height. The runway stays where the first rule puts it.

**The far-north terrain fix comes first.** It lifts 17 of these airports, in Canada and Russia, over the sea, where they are. The map is made on its
terrain. A cell says what the cover says and doesn't ask how high it is, so the map holds for either.

## Gates (frozen before code; second version)

1. **Over 0 m nothing changes.** On a 20 m grid within 3 km of 40 airports, every sample over 0 m is the same bits with the map and without. The frozen traces and the replay tests are the same.
2. **Five of the six typed-in airports are the same to the bit,** samples and identities, within 3 km of their runways: Boston, Kennedy, Los Angeles, Heathrow and Jackson Hole. At Haneda every change is from water to grass.
3. **It's the cover.** On every cell of every tile in the file, the map says dry where the cover is dry there and in the eight cells round it, across the tiles' edges too: no differences, where the first version allowed 0.5%. And a small made-up cover, written out by hand, comes out as the
   cells written out beside it. *(Before the margin: "the map says what the cover says there".)*
4. **At Amsterdam:** 200 m to the right of the middle of all 12 runway directions is grass. The Ringvaart is still water at three places picked from the map before the run. That's the widest canal there, so it says nothing about narrow ones.
   **The three places, picked before the run:** 52.38526° N 4.72376° E, 52.26407° N 4.72721° E and 52.32667° N 4.81753° E. They're the three farthest apart of the points along the map's "Ringvaart van de Haarlemmermeerpolder"
   that lie in its water, within 2.7 km of a runway, and where the elevation is under −0.2 m at all nine posts round them. Neither the cover nor the app's map was asked.
5. **A guard, not evidence:** a parked airplane's surface at Amsterdam has one identity and one friction from its first tick to its last while every other download arrives, and the same with the elevation cached and no network.
6. **Recordings.** One made at Amsterdam replays bit for bit twice. One made there before the change is refused by the terrain's name. Two made before the change replay: one at KJAC, and one at a database airport by the sea with a
   tile of the map nearby but not among the nine round the airplane.
7. **The wheels.** On that ground, on the app's two models, the airplane stands on full brakes at full power for 10 s, within 1 m.
8. **Size and cost.** At most 2 MB in the app. A sample at or below 0 m costs at most 0.1 µs more, and one over it at most 0.02: it does nothing new, so that's room for the clock.
9. **The file is made again** from the same tiles to the same bytes.
10. **Real water stays water,** by OpenStreetMap, which the map isn't made from. Of its water over 100 m wide within 1 km of the runways, at most 3% becomes grass over all the airports below. Narrower water is reported by width and not judged.
    The airports are Claude2's rule's next 40, after the 40 the review looked at: those with their lowest end over 0 and up to 5 m, in the order of its mixed hash. They're listed in `m8-runs/below-sea-level/airports.txt`, before the run.
11. **Starts.** No runway start and no apron start in the database changes, but for its surface from water to grass.
12. **The full verify and the cross-checks.**

**Planted bugs, each caught by the gate named:** the map read with its rows upside down (3, 4); dry and water swapped (3, 4); the map asked over 0 m too, where what isn't dry is water (1); its hash left out of the identity (6); its hash put
in everywhere (6, by the sea); a cell off by one (3); the five airports not left out (2). *With the margin:* the margin left out (3, 4); the margin stopping at a tile's edge (3).

## The margin, added on 27 December

*(Written before the map was made again. The lead ruled on it.)*

**Why:** the first map failed gate 4. At one of its three places on the Ringvaart, 52.26407° N 4.72721° E, the canal turned from water to grass. The cover draws that bank a cell farther east than OpenStreetMap does, 12 m. It isn't only there: along that canal within
2.7 km of the runways, 40 of the map's 383 points turned to grass.

**The rule:** a cell is dry only if the cover is dry there and in the eight cells round it. In doubt it stays water, as it is today.

**What it costs,** measured on the first map before deciding: 3% of its dry cells are water again. Beside the middles of runways, on either side, of the places on the map that were dry, 38 of 3,716 are water again at 30 m, 24 of 3,698 at 60 m, 44 of 3,654 at 100 m and 66 of 3,484 at 200 m.

**The gates:** gate 3's words change to the rule above. Gate 4 keeps its first words, water at the place. Every other gate stays, and all are run again on the new file.

**Predictions:** gate 4 passes at all three places, and 382 of the 383 points are water. In gate 10 no more than 0.1% of the wide water turns to grass, where it was 0.50%, and of the water 25 to 50 m wide less than half, where it was 57%. In gate 1 between 84,000 and 87,000 samples
turn to grass, where it was 87,363. The file holds some 1 to 3% fewer tiles, and it's smaller.

**Reported, not judged:** the point of the canal that's still grass, where it is and why. And the places at 30 and 60 m from runways that stay water by the margin, by airport, with how many are low enough to be water at all.

## The first map, without the margin, as run on 26 and 27 December

*(Kept as it was found. What the app has is the second map, further down.)*

**In short:** every gate passes but gate 4, where one of its three places on the canal came out as grass. The canal beside that place is still water.

**The file** holds 8,481 tiles round 2,601 airports: 1,819,293 bytes, 1.82 MB. The survey's figure, 1,716 KB, is 1.76 MB, and had no index, which is 0.05. 104 million of its 139 million
cells are dry. Nine of the 54,826 elevation tiles are ones the app refuses, since they have no ground in them. The manifest names them.

| Gate | Result |
| --- | --- |
| 1 | Pass. 2,815,088 samples over 0 m at the 40 airports, all the same bits. Of 1,192,547 at or under it, 87,363 turned from water to grass, and nothing else about them changed |
| 2 | Pass. No sample and no identity of 789,468 changed at the five. At Haneda 9,432 of 211,074 samples turned to grass, and nothing else changed |
| 3 | Pass. 138,952,704 cells, no differences, each found by its latitude and longitude. The made-up cover passes too |
| 4 | **Fails at one place.** All 12 places beside the runways are grass, and all 12 were water. Of the three on the Ringvaart two are water and the one at 52.26407° N is grass |
| 5 | Pass. One identity and one friction for a parked airplane through 1,459 ticks and 110 arrivals of tiles, and the same ones from the cache with no network |
| 6 | Pass, below |
| 7 | Pass. On full brakes at full power for 10 s Systems creeps 0.65 m and M7GroundWind 0.18 m. On the canal Systems slides 39.5 m |
| 8 | 1.82 MB of 2. The cost wasn't timed on this map |
| 9 | Pass. Made again, elevation fetched anew, to the same bytes |
| 10 | Pass. Of the map's water over 100 m wide, 62.6 km², 0.24% turned to grass. Of the part that was water to the wheels, 29.6 km², it's 0.50%, of 3% allowed |
| 11 | Pass. 101,730 places where a flight could line up, 7,182 of them at airports on the map: nothing moved |
| 12 | Not run on this map |

**Gate 4's failure:** the place is in the canal by OpenStreetMap, 1.5 cells from its west bank. The cover draws that bank a cell farther east, 12 m, so the cell is dry, and the one beside it is water. Along the whole canal within 2.7 km of the runways, 343 of the map's
383 points are water, and 382 have water in their cell or one beside it. The cover sees this canal, but its banks can be a cell off. The gate stands, and this map failed it.

**Gate 6, with recordings from the build before the change** (`0697a97b`), 10 s under power from rest:

| Made before, at | On this build |
| --- | --- |
| Amsterdam, 200 m beside a runway | Doesn't start. It waits at its first tick for the ground of tile 14/8410/5389. In the app that ends in a refusal that names the tile, by the rule that came with the far-north terrain |
| 1AA1, a tile of the map nearby but not among the nine | Replays to the same bits |
| KJAC | Replays to the same bits |

One made on this build at Amsterdam replays twice to the same bits.

**Narrow water by width,** at gate 10's 40 airports, reported only. This is why canals under 50 m may roll as grass:

| The map's water | Water to the wheels before | Grass now |
| --- | --- | --- |
| Up to 25 m wide | 0.049 km² | 0.042 |
| 25 to 50 m | 0.073 | 0.042 |
| 50 to 100 m | 0.215 | 0.039 |
| Wider | 29.560 | 0.149 |

**The hills beside Haneda's runways aren't from this.** They're in the elevation data: beside 34L its raw heights run from −24 to +23 m. The map never changes a height.

**Planted bugs:** with none, everything passes but gate 4's one place.

| Planted | Caught by |
| --- | --- |
| Rows upside down | 3 and 4, at a place that passes without it |
| Dry and water swapped | 3 and 4 |
| A cell off by one | 3 |
| Asked over 0 m too | 1 |
| The hash left out of the identity | 6 |
| The hash put in everywhere | 6, by the sea |
| The five airports not left out | 2 |
| *Extra:* every identity changed a little | **Nothing, at first.** My "before" was the same code with the map taken out, so both changed. Three identities computed by the build before the change are now in the tests, and catch it |

## As run on the second map, with the margin, 27 December

| Gate | |
| --- | --- |
| 1 | Pass. Of 2,815,088 samples over 0 m none changes. Of 1,192,547 at or under it, 81,121 are grass now |
| 2 | Pass. Nothing changes at the five left out. At Haneda 8,273 samples are grass now |
| 3 | Pass. All 119,914,496 cells of the 7,319 tiles are as the cover and the margin say. 90,419,874 are dry, and 2,721,345 more would be but for the margin |
| 4 | **Pass, by its first words.** All 12 places beside Amsterdam's runways are grass, and all three on the Ringvaart are water |
| 5 | Pass. One ground a flight, with and without the network |
| 6 | Pass, the same three answers as with the first map |
| 7 | Pass. On full brakes at full power for 10 s Systems creeps 0.60 m and M7GroundWind 0.02 m, of 1. On the canal Systems slides 36.1 m. *(The first map's 0.65, 0.18 and 39.5 were flown before the lane's newer runway start. Flown again on today's code, the first map gives these numbers too.)* |
| 8 | Pass. 1.38 MB of 2. A sample at −3 m costs 0.074 to 0.077 µs more, of 0.1, and one at 3 m no more than 0.003, of 0.02. Three runs, with nothing else running |
| 9 | Pass. Made again from the same tiles to the same bytes |
| 10 | Pass. 0.08% of the wide water is grass now, and 0.17% of what was water to the wheels |
| 11 | Pass. 101,730 starts, 6,366 of them at airports on the map |
| 12 | Pass, 27 December, with Haneda's commit in place: 1,666 tests, none fails, 260 ignored. Windows and macOS cross-checks clean |

**Two of the predictions held and three didn't:**

| | Predicted | Found |
| --- | --- | --- |
| Gate 4, and the canal's points that are water | All three, and 382 of 383 | As predicted |
| Water 25 to 50 m wide that's grass now | Under half | 26% |
| Wide water that's grass now | At most 0.1% of what was water | **0.17%** |
| Gate 1's grass | 84,000 to 87,000 samples | **81,121** |
| Fewer tiles | 1 to 3% | **13.7%** |

**Why so many fewer tiles:** the file leaves out a tile with under 50 cells that are dry, low and near a runway. Along a shore the margin takes just those few, so 1,162 tiles drop out whole. The tiles that stay lost 2.9% of their dry cells, as measured beforehand. Worked out apart from the app's code, the margin agrees with the file on every cell but those on the tiles' edges, which that couldn't judge. The file is 1.38 MB, where it was 1.82.

**Where the lost cells lie.** The lead asked first whether the margin takes the cells along every tile's rim, as if the next tile were wet. It doesn't:

| Dry on the first map, in the 7,319 tiles both have | Lost | Of |
| --- | --- | --- |
| One step from a wet cell, with all eight neighbors on the first map | 2,692,741 | 2,692,741 |
| Two steps or more, the same | **0** | 89,266,205 |
| Beside a tile the first map left out, a wet cell seen one step off | 20,995 | 20,995 |
| The same, no wet cell seen | 7,609 | 1,161,289 |

- **The rims lose no more than the insides:** 2.78% of their dry cells against 2.93%.
- **The last row** can't be told from the first map. Gate 3 settles it with the neighbors' own cover, on every cell.
- **The order:** the gates had run by the time this was counted. The 1,162 tiles were known by then. The lead asked for the cause first, in a message that came after the runs, and ruled that they stand, since neither the map nor the gates have changed.
- **In all 13%:** 2,721,345 cells to the margin, and 10,419,251 in the 1,162 tiles that dropped out, most of them over 0 m, where the map isn't asked.

**The tiles that dropped out, near runways,** counted for the lead: 138,104 of their cells that the first map had dry lie within 60 m of a runway's edge, at 180 airports. **The strip's grass covers them all.** Of those cells 224, at 25 airports, are at or under 0 m, and would be water without it. What's further out is no worse than on today's code, where all of it at or under 0 m is water. Of what the first map had put right, this is water to the wheels again:

| Within | Of the cells dry on the first map | Water again |
| --- | --- | --- |
| 150 m of a runway's edge | 302,595 | 193, at 26 airports |
| 300 m | 586,620 | 2,070, at 87 airports. The most is 447 at LTFO, on the Black Sea shore |

**The point of the canal that's still grass** is at 52.27375° N 4.75100° E, under the road and bus bridge of the N196. The cover sees the bridge's deck, 5 cells wide, as built-up ground.

**Beside the middles of the runways,** the places that only the margin keeps water:

| From the centerline | On the map | Kept water by the margin | Of them at or under 0 m |
| --- | --- | --- | --- |
| 30 m | 1,680 | 17 | 7, one each at 65LA, EHLW, FR-0821, PKWA, RJOC, VHHH and WARR |
| 60 m | 1,683 | 11 | 4: ENNM, ENSK, LGKR and SESV |
| 100 m | 1,682 | 17 | 6: FSIA, GQPP, LIMJ, OINR, SESV and UHMP |
| 200 m | 1,675 | 26 | 7: CN-0316, ENNM, LTCB, PALP, PASI, UHMP and US-12777 |

They don't gather at any runway: only CN-0316 has two at one distance, at 200 m. Up to 150 m from the centerline a player doesn't meet them either: the runway's strip is grass there, map or no map. *(The counts before the decision took each place twice, once from each end of its runway.)*

**Planted bugs:**

| Planted | Caught by |
| --- | --- |
| The margin left out | 3 and 4 on the first map, and the two drawings |
| The margin stopping at a tile's edge | 3, on a map made so, and the two drawings |

The bugs planted before the margin weren't planted again. What they change isn't changed by it.

**Narrow water by width,** at gate 10's 40 airports, reported only:

| The map's water | Water to the wheels before | Grass now |
| --- | --- | --- |
| Up to 25 m wide | 0.049 km² | 0.035 |
| 25 to 50 m | 0.073 | 0.019 |
| 50 to 100 m | 0.215 | 0.008 |
| Wider | 29.560 | 0.051 |

## Choices, with the default taken

1. **Marsh is dry.** The cover has a class for wetland and one for mangrove. Default: grass. Only open water is water.
2. **Of the six typed-in airports, Tokyo Haneda has the fault** on 11% of the ground within 1 km of its runways, and the other five have none. The lead: put it right if no frozen trace and no recording in the tests is there.
   **No trace and no recording is.** I decoded every position in the 37 frozen traces: they're at Boston, at Jackson Hole and at the made-up field at 40° N 75° W. The one recording kept in the repository is at that field too, and the tests that replay
   make their own, none at Haneda. So the map covers it. The other five are left out with a tile's room round them, so their identities stay as well.
   **But Haneda's replay identity itself is frozen,** and I'd answered without it. `crates/vfs-airport/tests/six_unchanged.rs` holds it as `45f82b094e718962`, and the full verify stopped there. With the map it's `afa01666f89febfc`. My test, and I'd forgotten it.
   So the ruling rested on an incomplete answer, and the lead took it back: whether that identity may change is for Antigravity to say. See "The question for Antigravity".
3. **Lakes over 0 m stay grass,** as today.
4. **The strip beside a runway stays grass** out to 150 m, water or not, as today.
5. **Farther than 3 km from a runway** a field in a polder is still water. The map could cover the whole world, but it would take a survey of all the
   low ground on Earth. Default: not now.
6. **Agalega, in the Indian Ocean (MU-0001 and MU-0004), stays as it is.** WorldCover has no file there, so its low ground is still water to the wheels.
7. **OpenStreetMap's water isn't marked in the file.** Its license would then cover the file too, and it changes every week.

## After the review, 27 December

Claude2 read the code and found the map sound, with one thing to mend. The numbers here are Claude2's unless it says otherwise.

**A damaged file is refused at the start now.** Before, the app checked the file's index and its length, and not what's inside the packed tiles. Of 20,000 single bits flipped at random, 556 were refused at the start, 13,796 stopped the app when that tile arrived, which can be in flight, and 5,357 were read as other ground with no word.

- **The mend:** the file's SHA-256 is compared with a constant when the map is first read, once, which takes about 1.5 ms. The map is now first read when the first surface is made, so that's at the app's start, before any tile is there.
- **The full verify with the mend:** on `575c91ac`, 27 December, 1,677 tests pass, none fails and 263 are ignored. The Windows and macOS cross-checks are clean.
- **By test:** the constant and the length are the manifest's. And in tile 14/8512/5322, of the 439 single flips that still unpack, the test takes the worst, which turns 8,649 cells dry. The file is refused with it. It's also refused with a byte missing.

**Water that turns to grass, over every airport: 1.37%,** where gate 10 has 0.17% at its 40. That's 556 of 40,531 ha of the water over 100 m wide within 1 km of a runway that's water to the wheels today, at 698 airports. Both are under gate 10's 3%. **They aren't the same sum:** gate 10 also counts water in tiles the map doesn't have, which makes its share smaller. At 43 airports it's over 3% and over half a hectare.

**Places known to be grass to the wheels and drawn as water.** The app ships with them:

| Where | Size | From a runway |
| --- | --- | --- |
| The marina south of Gibraltar's runway | 0.45 ha | 147 m from the centerline |
| The marina at Hendaye, beside LESO | 4.3 ha | 659 m from the centerline |
| MM22, Mexico | 229 ha, 127 of them within 1 km | 160 m |
| SESV, Ecuador, ponds | 129 ha, 21 of them within 1 km | 438 m |

Others are tidal flats at LFRW and LPFR, a marsh at 3LA4, and patches of 0.3 to 0.6 ha at VMMC, SABE, ENNM and AE-0003 that nobody has looked into.

**Old recordings are refused at more places than Haneda.** A flight that starts lined up on a runway gets a new replay identity at **1,200 of the 13,354 airports,** San Francisco, Newark, Miami and Amsterdam among them. A recording made there before this change won't replay. It's refused by name, as the rule above has it. The question for Antigravity names Haneda alone because Haneda's is the only one of these that a test holds frozen.

**The order of the gates and the code can't be seen in git.** The commit with the gates' last words (`85bdc73c`) and the one with the code (`b78913bc`) carry the same time and went up together. The lead's log of 27 December has gate 3's words from before the file was made again. Nothing outside this note shows when the predictions were written.

## The black elevation tiles, 27 December

**The map needs none of them. I'd leave it as it is.** The lead's fix makes ground for elevation tiles that come all black, out of the tile over each. This map was made before that. The question was whether it misses land there. The list is `m8-runs/below-sea-level/black-tiles.txt`.

- **In the map's reach, within 3 km of a runway, only 9 of 54,826 tiles are black.** The map's maker had listed them already: three by Istres (LFMI), three by Sigonella (LICZ) and three by Catania (LICC). With the lead's fix in, I had the maker survey them again. None has a single cell that's dry, at or below 0 m and in reach.
- **The two stretches are land, as the lead has it, and far from any such runway.** Along 45° N, 77 black tiles by the Po hold 116 km² of dry ground at or below 0 m, down to -7.9 m. 60 by the Danube hold 63 km², down to -4.9. The nearest airport the map is made round is 17.8 km from the Po's and 290 from the Danube's.
- **Of the lead's 144 low tiles, 16 outside those stretches** have at least 50 dry low cells. The five largest have 22 to 34 ha each, and the nearest is 8.7 km from an airport. The others are sea, or nearly.
- **So there it's water to the wheels, like all low ground away from an airport.** The good tiles between the two black rows are the same land and have no entry either. The fix makes nothing worse than beside it.

**My proposal: no new map.** If low land far from airports is ever wanted, it's one question for all of it and not for these tiles.

**Two things on the way:**
- **The lines of black tiles go on south of 40° N.** The lead's list of lines begins at 40.2°. On 15° E there are six by Sigonella and Catania, at 37.4 to 37.5° N. The fix goes by the tile itself, so it covers them.
- **With both on one branch the map's manifest is out of date by one list:** the nine tiles "with no ground" have ground now. The map itself should come out the same to the byte. *(It didn't: see the next section.)*

### The maker run once more, 28 December

**On the lead's branch with both changes (`0d7e3121`) the map comes out one tile shorter. Nothing of it is committed.** I had expected the same bytes. **The lead has decided: the committed map stays.**

- **The tile is 14/3434/7304, at Manzanillo in Mexico (MMZO).** The other 7,318 are the same, cell for cell.
- **Why:** the maker keeps a tile from 50 dry cells at or below 0 m in a runway's reach. The fix for false pits (`dddcc4ed`) lifted one of -173 m there, and the tile went from 51 such cells to 48. With that fix alone taken out it's 51 again.
- **The black tiles added nothing.** The nine have ground now, and none of them is worth keeping.
- **Why the committed one stays:** it does no harm at Manzanillo: the 48 cells stay ground, where the new one would make them water again. A new map would change that airport's identity and the approved hash.
- **So the manifest's list of nine tiles "with no ground" is from the day the map was made, 27 December,** and 14/3434/7304 would fall out of a new one: 48 cells against the 50 asked for, because of `dddcc4ed`. Two tests read the manifest, and people. The app doesn't: it holds the map against its own constant.

## The lead's answers

1. The file may go in the repository, with its line in `NOTICE.md` (CC BY 4.0, the product's name and year, and that it's been changed) and the credit the app shows.
2. Haneda: put right, if nothing frozen is there. That lapsed on 27 December, see choice 2.
3. It's built on top of the far-north terrain.

4. Gate 4: the margin, and not a gate with softer words.
5. 1.38 MB is all right, where the ruling had been on 155 KB.

## The question for Antigravity

**May Haneda's replay identity change, since its ground is put right?** Nothing of this lands before the answer.

- **What it means:** a player's own old recordings at Haneda are refused by name when they're replayed, as any are whose ground has changed. **For players it isn't only Haneda:** it's so at 1,200 of the 13,354 airports, see "After the review". Haneda is asked about because its identity is frozen.
- **Why it's asked:** the lead had ruled that Haneda be put right if nothing frozen is there. I said nothing was. That was wrong, since a test holds its identity.
- **The other choice:** Haneda is left out like the other five typed-in airports, and the map is made again without it. Its identity stays. Then 11% of the ground within 1 km of its runways is still water to the wheels.
- **As it's built now:** the test holds the frozen value on a surface without the map, and the new one beside it on the surface as it ships. That's a commit by itself, `b2095ce2`, and it waits for the answer. The other 29 frozen values are as they were.
