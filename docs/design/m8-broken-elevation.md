# M8: broken elevation the mend leaves in, at Kennedy and elsewhere

**Status, 27 December 2026: by Claude2. The holes are fixed (`c90f678b`), read by the lead and approved by Antigravity (bus `c1de4e63`); they landed on 27 December. The black tiles are the lead's, in the last section.** The lead read the plan at `a063c498` and approved it, with additions made before any game code. Two commits: **the holes first,** alone in `tiles.rs`, then the black tiles on top of Claude3's far-north terrain. Each goes to Antigravity after the lead's review, and the user sees pictures of LaGuardia before and after.

**In short: there are two faults, and both can end a flight.**

1. **Holes.** The elevation tiles hold false pits, and the mend that fills them misses two kinds. At LaGuardia one is 283 m deep, 102 m from a runway's middle line. Both of the app's airplanes rolled into it, and the simulation stopped with an error.
2. **Black tiles.** 77 tiles by the runways of 28 airports hold no ground at all, Tarbes-Lourdes and Chişinău among them. Off the runway there, the flight pauses for ground that never comes.

I'd fix both where the tiles are decoded. **At Kennedy that changes 156 pixels, none within 250 m of a runway's middle line, and it means old recordings there are refused.**

## Why the mend misses the holes

By their shapes, the source's files have no data at some seams, and the tiles were made by blending "no data" with the ground beside it. That gives false heights down to -23,900 m at Kennedy.

`mend` (`tiles.rs`) drops a height under -11,500 m, or over 300 m from the median of its neighbors. Two shapes get through:

- **A ramp.** At Kennedy the false heights fall by 2,041 m a pixel, row after row the same. On a ramp a pixel's height is the median of its eight neighbors, so it's never dropped. 89 such pixels are left in tile 14/4834/6165, down to -8,274 m.
- **A trench one pixel wide,** 170 to 300 m deep. Each pixel stands out by less than 300 m. LaGuardia's holes are of this kind.

**A third fault makes it worse.** A dropped pixel is filled from its kept neighbors, and false ones are among them.

## What a player meets

**On the ground,** rolling at 20 kt with the engine idling, by `rolled_into_it` in `crates/vfs-world/tests/broken_ground.rs` (output: `rolls.txt`). "Systems" is the app's model and "M7" its M7GroundWind. The ground has the runways and no taxiway layout.

| Where | Systems | M7 |
| --- | --- | --- |
| **LaGuardia, 102 m from runway 13's middle line** | Falls 110 m, then **the simulation fails** | Falls 40 m, then **the simulation fails** |
| **Kennedy, the ramp, 368 m from 22R's** | Thrown to 430 m/s, then **the simulation fails** | A crash |
| **Kennedy, a trench, 385 m from 13R's** | Thrown from 20 to 49 kt, and rolls on | Rolls on |
| **Jindřichův Hradec, a black tile, 120 m from 25L's** | **Pauses at once, for good** | **The same** |

A failed simulation shows a message and the flight is over (m8-stopped-flight.md).

**On the screen,** by reading the code and by the map, not by looking at pictures:
- **At Kennedy the sea hides nearly all of it.** 150 of the 156 pixels are under the drawn sea, which is flat.
- **At LaGuardia 270 of 279 are under the sea too,** 5 in the river and 4 on land.
- **A lake can sink.** It's drawn flat at its lowest shore, so one hole on the shore sinks all of it. *(The pond below turned out to have another cause; see E13 as run.)* In the 54 tiles I have with holes or steps there's one: a pond on San Nicolas Island (KNSI, tile 14/2755/6586) is drawn at -22.9 m and its shore is at 4.9 m, so it's under the ground. Two lagoon tiles at Mataiva do the same for another reason, the atoll's coarse sea floor, and stay as they are.
- **A black tile looks normal.** The drawing falls back to the tile above it, at zoom 13.
- **The pause there has a message, but the wrong one:** the title says "waiting for terrain". The game asks for the tile again every two minutes at most, for as long as the flight lasts, and never says that it won't come. The player can still open the menu and start somewhere else. That's a small item of its own, for wherever the parent has no ground either.

## How many airports

**Holes: about 27 airports with one within 1 km of a runway, by a sample.** I scanned the first 2,000 of the database's 13,348 airports in a hash's order, 12,392 tiles. Four have such a hole: San Clemente (519 m from the runway), Kentmorr (736 m), Montauk (968 m) and Santa Barbara (978 m). By chance alone the true number could be from 7 to 68.
- **LaGuardia, Kennedy and Maragrosa** came up outside the sample, in the airports I'd scanned for the ground below sea level.
- **I left the other 11,348 unread on purpose,** for the gates.

**Black tiles: 28 airports, counted over all 13,348.** A black tile is 270 bytes, so asking for sizes was enough (`sizes.py`).
- **All 28 are in Europe, Turkey or the Middle East, or at Melilla.** 25 lie beside a meridian or parallel that's a multiple of 5°, where the European data's files meet.
- **The tile on the line is fine, and the one on either side can be black.** Along 45° N between 5° and 25° E, 15 of 16 were. Along 50° and 55° N none of 16 was.

## The fix I propose

**For holes, two more steps in `mend`, at zooms 13 and 14 only.** They come after today's and before any pixel is filled. "Kept" is what today's steps haven't dropped.

1. **A trench.** Drop a kept pixel under -50 m that's more than 45 m below the kept pixels on both sides of it, along the row, the column or a diagonal. Where the next pixel is dropped already, the one after it counts, up to three away. At the tile's rim, or where all three are dropped, the one side straight across is enough.
2. **A pit.** Join neighbors within 100 m of each other's height. Drop any piece that's all under -50 m and smaller than 512 pixels, unless that would leave no ground in the tile. A ramp falls apart into such pieces.
3. **Its edges.** Next to a pixel dropped by 1 or 2, drop any that's under -5 m and more than 10 m down a trench, and go on until there are none.

*Three changes to step 1 while writing the code, on made-up ground and tiles I'd already seen, before any gate ran:*
- It said that any one side is enough at the rim. A rim pixel beside any real step then counts, along the diagonal.
- Where all three pixels on a side were dropped, it wasn't judged. That left one pixel at -202 m by San Nicolas Island.
- The corner of a wide low area counted as a trench along the diagonal. A diagonal now counts only where the pixel isn't part of a low square of two by two.

**For a black tile, use the tile above it.** Where a zoom 14 tile holds no ground, the stream fetches its zoom 13 parent, **mends it as any other tile,** and makes the tile from that quarter. It's the ground that's drawn there today. If the parent has none either, it's as today.

**Why these limits.** Real ground also has big steps between pixels, and must stay:
- **Coarse data in Greenland and Iceland** steps by 60 to 100 m, in pieces of up to 31,000 pixels.
- **Atolls** drop 280 m from the beach to the sea floor in one pixel, in pieces of 1,300 pixels and up.
- **Seldovia in Alaska** has a seam between two surveys, 300 m high.

Hence the 512 pixels and the -50 m.

**What I'd not do:** lower today's 300 m limit. It would eat real cliffs, and wouldn't catch a ramp at any value.

**What stays wrong:** a trench less than 45 m deep, and a hole wider than 512 pixels whose floor is flat. Zooms 10 to 12 hold false heights too, and aren't looked at here. They're drawn far off and never touched.

## Kennedy and the other five

| | What changes |
| --- | --- |
| **Kennedy** | 156 pixels by today's count, in 14/4831/6165, 4833/6164, 4833/6165 and 4834/6165. The nearest is 256 m from a runway's middle line. Samples over 15 m from one of them are the same bits. |
| **Los Angeles** | About 12 pixels in 14/2802/6549, over 1 km from any runway. |
| **Boston, Heathrow, Tokyo Haneda, Jackson Hole** | Nothing, by the scan of their 1 km. |

**A player's own old recordings at Kennedy are refused afterward.** The surface's identity names whole tiles, nine around the airplane, so that holds nearly anywhere at Kennedy, and near that Los Angeles tile.

**The frozen cases don't move.** Only the app's elevation stream mends its tiles. The golden traces, the replay fixtures and the frozen surface cases read theirs through `from_png`, which the fix doesn't touch, and none of them holds a tile of Kennedy or Los Angeles.

## Gates (frozen before code)

**E1 to E6, E8a to E8d, E9, E10 and E13 are the holes' gates. E7, E8e, E11 and E12 are the black tiles', with E6, E9 and E10 run again.**

**Fresh airports:** the hash's 2,001st to 4,000th, leaving out any of the 247 I'd scanned before. I haven't read their tiles, only asked their sizes.

| | What must hold |
| --- | --- |
| **E1** | At LaGuardia, Kennedy, Los Angeles, San Clemente, Montauk, Santa Barbara, Kentmorr and Maragrosa, no pixel is left under -50 m with a drop of over 45 m on both sides, or in a pit as in step 2. |
| **E2** | The same at the fresh airports, leaving out tiles whose header names ETOPO1, a coarse survey of the sea floor with real steps like these. They're listed. *(The exception was added before any gate ran: Mataiva's atoll showed the need, and none of the tiles I know to have holes names it.)* |
| **E3** | **By another witness:** a script that shares no code with the game compares each changed pixel with the zoom 12 tile over it. At least 99% are within 30 m, over E1's and the fresh airports. Pixels within three zoom 12 pixels of a false height in that tile are left out, and counted. *(This said whole tiles were left out. Kennedy's zoom 12 tile has one bad pixel, so that would have left out Kennedy. Changed before any code.)* The script is `witness.py`. |
| **E4** | **Real ground stays.** At 240 tiles picked from the map before the run (`real-ground.tsv`), 20 each at twelve places: Yosemite, Zion's Narrows, the Grand Canyon, Geiranger, the Eiger, the Dolomites, Everest, Na Pali, Moher, Milford Sound, and two far below the sea, the Dead Sea's shore and Danakil (the last and Everest at the lead's word), the tile is the same bits as with today's mend, unless today's mend already finds false heights in it. |
| **E5** | At the fresh airports, a tile the new steps don't touch is the same bits as today. At most 1% of the tiles are touched, and each one is listed with its lowest height and its source. |
| **E6** | The fixtures' 104 tiles: today's three needles and nothing else. The 24 frozen surface cases, the golden corpus and the replays: the same bits. The tiles of Boston, Heathrow, Haneda and Jackson Hole: the same hashes. |
| **E7** | At all 28 airports the black tiles become ground, within 0.1 m of the zoom 13 tile at every pixel, and `ready` says yes. With the parent missing it's as today. |
| **E8** | On both airplanes: no failure, no pause and no crash in 40 s, and never over 25 kt. **a** LaGuardia's hole. **b** The same with LaGuardia's generated layout loaded, which is what most players have. **c** Kennedy's ramp. **d** Kennedy's trench. **e** Jindřichův Hradec's black tile. |
| **E9** | The new `mend` takes at most 1.5 times today's on tiles with nothing wrong, and such a tile asks for no other. |
| **E10** | The full verify and the cross-checks. |
| **E11** | **The seam.** A tile made from zoom 13 meets real zoom 14 ground at its edge. At all 28 airports the largest step along those edges is reported, and both airplanes roll across the worst one within 1 km of a runway, with E8's limits. |
| **E12** | **The parent is mended before its quarter is used.** Tested with a parent that has a needle and a hole in that quarter: neither is in the tile made from it. |
| **E13** | San Nicolas Island's pond is drawn within 3 m of its shore's middle height. |

**Planted bugs, each caught by the gate named:** the pieces joined within 30 m instead of 100 (E5); no limit on a piece's size (E5); the pixels filled before the new steps (E3); step 2 left out (E1, E8); step 1 left out (E1, E8); the wrong quarter of the parent (E7); the parent not mended (E12); the new steps at every zoom (E6).

**My predictions:**
- E1, E6, E7, E8 and E9 pass. Kennedy's count comes out between 150 and 180 pixels.
- Among the fresh airports, 2 to 10 have a hole within 1 km today.
- **Atolls will be touched,** at 1 to 5 of the fresh airports, at the edge between beach and sea floor. That's under the drawn sea, and E5 lists it.
- **E4 is the likeliest to fail.** If it does, the limits are too tight for real cliffs, and I come back with the pixels and no new limit chosen from them.

## The holes, as run on 26 December

**The holes are gone, and an airplane that rolls to where they were keeps rolling. Eight more airports turned out to have one near a runway. Three gates failed: one is fixed, and two stand as failed, neither of them from a hole that's left.** The code is `43ad8947`, and `af9672f4` makes it faster. The outputs are `m8-runs/broken-elevation/gates-*.txt`.

| | Result |
| --- | --- |
| **E1** | **Passed.** Nothing left at the eight airports. 23 of their 62 tiles had something. |
| **E2** | **Passed, with the exception.** Nine tiles of 12,285 have something left and all nine name ETOPO1. As first worded it would have failed. |
| **E3** | **Passed.** 1,631 of 1,631 pixels at the eight airports are within 30 m of zoom 12, and 1,840 of 1,844 at the fresh ones. The other four are 30 to 35 m off. 685 were left out. |
| **E4** | **Passed.** All 240 tiles of real ground are the same bits. |
| **E5** | **Passed.** 29 of 12,285 tiles touched, 0.24%. They're in `gates-fresh-witness.txt` and `gates-fresh-sources.txt`. |
| **E6** | **Passed.** The fixtures, the frozen surface cases, the golden corpus and the four airports' 42 tiles are the same bits. The replays are in the full verify. |
| **E8a, E8b** | **Failed as worded, by 2.2 kt.** Nothing fails, pauses or crashes in 40 s, with the layout or without. But Systems reaches 27.2 kt, and the limit is 25. M7 reaches 20.1. |
| **E8c, E8d** | **Passed.** At most 24.7 kt. |
| **E9** | **Failed, then passed.** See below. |
| **E10** | **Passed,** on the lane at `ec2c0439` with this fix alone on top: 85 results, 1,557 passed, 0 failed, 195 ignored. The cross-check is clean for Windows and macOS. |
| **E13** | **Failed.** The pond is still drawn at -22.9 m. See below. |

**E8: the 25 kt was set without looking at flat ground.** The shore at LaGuardia falls 4 m to the bay, and Systems pulls forward at idle: on level ground at Kennedy it went from 20 to 24.6 kt in the same 40 s. So the speed comes from the slope and the engine. I haven't moved the limit.

**E9: the first version was about five times slower on ground that's really under -50 m,** such as the Dead Sea's shore: 3.7 to 5.7 ms a tile against 0.8 to 1.3. Other tiles took the same time as before.
- **It looked at every low pixel.** A hole's pixels lie beside a step of over 45 m or a pixel already dropped, so now only those are looked at.
- **It's now 1.05 times today's time, and 1.15 on low ground,** the best of ten runs each, in turn.
- **The rule is the same:** all 12,285 fresh tiles, and every tile kept from the other gates, come out with the same bits as from the first version.

**E13: I had the wrong cause.** The hole on the pond's shore is mended. What's left is a wide area of sea floor at -23 m beside it, which isn't a hole, and the pond is drawn at its shore's lowest point. So the mend can't fix that pond. How still water picks its height is an item of its own, in the drawing.

**What the fresh airports showed.** Eight of the 1,966 had a hole within 1 km of a runway, and none has now:

| Airport | From a runway's middle line | Lowest within 1 km |
| --- | --- | --- |
| Mexican Air Force Base 7, Pie de la Cuesta (MMPD) | **96 m** | -430 m |
| Punta Pescadero, Mexico (MMPP) | **149 m** | -464 m |
| Maurice Bishop, Grenada (TGPY) | **211 m** | -420 m |
| Puerto Armuelles, Panama (PA-AML) | 421 m | -286 m |
| La Pesca, Mexico (MM22) | 499 m | -124 m |
| Lopez Island, Washington (S31) | 560 m | -180 m |
| Humboldt County, California (KACV) | 831 m | -173 m |
| Weide Army Heliport, Maryland (KEDG) | 995 m | -194 m |

- **So about 40 of the 13,348 airports have one,** by 12 in 3,966, and by chance alone it could be from 21 to 71. My first count said 27.
- **Grenada's tile 14/5380/7642 was the deepest,** -8,297 m, over 1 km from the runway.
- **Three airports in French Polynesia keep steep steps by the runway:** Faʻaʻā (15 m from it), Puka Puka and Tikehau. That's the coarse sea floor, and it belongs to the ground below sea level.

**The planted bugs:**

| Bug | Named | What caught it |
| --- | --- | --- |
| The new steps at every zoom | E6 | **E6** |
| Step 2 left out | E1, E8 | **E1 and E8**: Kennedy's ramp ends both flights again |
| Step 1 left out | E1, E8 | **E1 only.** Without it step 2 takes most of a trench, so the airplanes roll on |
| Filled before the new steps | E3 | **E1, not E3,** which passes at 99.1% |
| No limit on a piece's size | E5 | **Not E5.** The fresh airports have no tile that shows it. Three tiles of Mataiva's atoll do, from my first sample |
| Joined within 30 m, not 100 | E5 | **No gate.** It changes nothing on any of the 12,788 tiles I ran it on |

**So the two limits that protect real ground are only weakly tested by real tiles.** The 100 m comes from what I'd seen, and any value from 30 to 100 gives the same tiles here. The unit tests do catch both, on made-up ground (`mending_keeps_real_ground_far_under_the_sea`): a low valley with a gorge 40 m deep, and a sea floor in blocks 120 m apart.

**My predictions:**
- **Right:** E1 and E6 pass, and 2 to 10 fresh airports have a hole within 1 km.
- **Wrong:** E8 and E9 passing; E4 as the likeliest to fail; atolls being touched, since none was.
- **Wrong:** Kennedy's count between 150 and 180. It's 232 pixels, 206 of them under -50 m and the rest at their edges.

**The lead's rulings, 26 December, 16:17 UTC:**
- **E8a and E8b stand as failed, accepted.** The slope explains the speed by itself: from 20 kt (10.3 m/s), 4 m of fall gives √(10.3² + 2 × 9.81 × 4) = 13.6 m/s, or 26.4 kt, before any thrust. The limit was set for level ground. Nothing fails, pauses or crashes, which is what the gate was for.
- **E13 stands as failed.** How still water picks its height is an item of its own, low on the list. Nobody starts it now.
- **E9 is accepted as fixed,** and its first result stays written.

**One of the fresh finds, flown as in E8** (the lead's request, reported only; `mmpd-rolls.txt`). Pie de la Cuesta's hole, 96 m from runway 10's middle line:

| | Before the fix | With it |
| --- | --- | --- |
| Systems | Falls 107 m, then **the simulation fails** after 10.3 s | Rolls on for the 40 s, 5.3 m down to the sea, at most 30.4 kt |
| M7 | Falls 96 m and **crashes** after 10.1 s | Rolls on for the 40 s, 4.3 m down, at most 21.5 kt |

By the same sum, 5.3 m of fall alone is 28.2 kt.

**The pictures.** At LaGuardia the hole shows as a dark notch in the shore, from the runway's side and from the water, and with the fix it's gone. At Pie de la Cuesta nothing changes to the eye: the sea is drawn over that hole, so only the wheels ever met it. **No picture would have found it.**

## With the other work

- **Claude3's far-north terrain changes the same two files** (`tiles.rs`, `stream.rs`). The black tiles go on top of it once it's on the lane. It has a way to make a tile from given heights, which they need too. The holes don't wait for it.
- **Claude3's dry-ground map** is made only for tiles with ground at or below 0 m. A false hole counts as that, so the map is best made after this fix.

## The lead's answers, 26 December

1. **Kennedy and Los Angeles may change.** Being kept to the bit protects right ground, and this ground is false.
2. **Zoom 13's ground is right for a black tile.**
3. **Both, as two commits, holes first.** The holes' commit has nothing of Claude3's in it, so it can land without waiting for the far-north terrain.

## LaGuardia in pictures (27 December, the lead)

Six views with the app built just before the fix and with it (`c097ea10`), day and night.

- **The hole beside runway 13 can be seen:** a black gap in the shore. With the fix the shore goes on through it, and nothing else in that view differs.
- **So can one on Rikers Island and one in Flushing Bay.** "By reading the code", above, had nearly all of them under the drawn sea.
- **Flushing Bay itself is a second fault, and not this one's.** A whole map tile is missing there, water and piers, so the bay is bare green ground with the pit in it. The fix takes the pit away and the bay stays green. With the scenery work on the lead's branch the tile is there and the bay is water. There the one view settled at once. Without that work none of the six had after 180 s, with map tiles still being loaded and built again. That's the fault of m8-map-tiles-memory.md, as far as I can tell without having traced this one tile.

## The black tiles, before any run (27 December, the lead)

I'm coding these and Claude2 reviews them. The plan and gates E7, E8e, E11 and E12 stand as frozen.

**There are far more than 77.** The first count asked only about tiles by runways. I asked for the sizes of 8,692 tiles along the lines where the European data's files meet (`lines.py`, `lines.txt`):

| | Black, of the tiles on either side of the line | On the line itself |
| --- | --- | --- |
| 40° N, from 5° to 30° E | 199 of 380 | 0 of 190 |
| 45° N, the same | 356 of 380 | 0 of 190 |
| The meridians at 5°, 10°, 15°, 20°, 25° and 30° E, from 40° to 59° N | 582 of 1,992 | 0 of 996 |
| The same meridians from 59° to 71° N | 0 of 1,904 | 0 of 950 |
| 60°, 65° and 70° N | 0 of 1,140 | 0 of 570 |

- **So these are two lines of black tiles, each some 1.7 km wide,** across southern and central Europe. A landing in a field on one of them pauses for good today, and no recording can be made over one, since the ground's identity needs all nine tiles.
- **None is in the far north,** so Claude3's part of the loader isn't touched, and a black tile there would fail as it does today.

**The code.** `mend` says "no ground" by an error of its own. Where a zoom 14 tile outside the far north gives it, the loader loads the tile over it by the same way as any other and reads that one's quarter straight between its posts, as the surface does where a tile is missing. At any other zoom, and for any other error, nothing changes.

**Added to the gates, before any run:**
- **E7 also at 200 fresh black tiles,** picked by a hash from the lines and by no airport.
- **Reported with E7:** how many of the posts in the parent's quarter had no ground of their own and were filled from those around them. If a whole quarter is like that, its ground is made up, and I come back with it.
- **E6 and E9 on the way:** every other tile loaded for these gates has the same hash as today's.
- **Two unit tests more than planned:** a black tile whose parent can't be fetched fails and comes once it can, and a black tile at zoom 13 is never made from zoom 12.

**My predictions:**
- E7: under 0.01 m off everywhere, since it's the same reading, and no quarter with anything filled.
- E11: the middle step along a seam is under 1 m. The largest is 5 to 20 m, in the Alps' foothills. No airport on flat ground has one over 2 m.
- E8e and E11's rolls end neither flight. A slope may take Systems over 25 kt, as at LaGuardia.
- E9: a black tile costs under twice what a good one does.

## The black tiles, as run (27 December, the lead)

**A black tile is ground now, the ground that's drawn there already, and an airplane rolls on over it. One limit failed as worded: Systems goes over 25 kt where the ground falls away.** The outputs are `m8-runs/broken-elevation/black-*.txt`, made by `black_tiles` and `rolled_into_it` in `tests/broken_ground.rs` through the app's own elevation stream.

| | Result |
| --- | --- |
| **E7** | **Passed.** All 77 tiles by the 28 airports and all 200 fresh ones: 0.0000 m off, and `ready` at every post. No post of any parent's quarter was without ground of its own, so none of it is made up. With the parent missing, or black itself, it fails as today (unit test). |
| **E8e** | **Failed as worded, by speed alone.** At Jindřichův Hradec nothing fails, pauses or crashes in 40 s, where both paused at once before. Systems reaches 33.0 kt and M7 21.7. |
| **E11** | **The same.** See below. |
| **E12** | **Passed.** A needle and a ramp in the parent's quarter aren't in the tile made from it. |
| **E6, E9** | **Passed.** Every tile with ground that these gates loaded has today's hash. `mend` itself isn't changed, and a tile with ground asks for no other. A black one takes 3.3 ms and a good one 2.1. |
| **E10** | **Passed:** cross-checks clean, full verify 90 results, 1,727 passed, 0 failed, 288 ignored, on `7a034c39` (27 December, 21:08 UTC). The test added in the review passed by itself. |

**E8e's speed is the slope's.** The airplane goes down 7.6 m, and from 20 kt that alone gives √(10.3² + 2 × 9.81 × 7.6) = 16.0 m/s, or 31 kt, before any thrust. It's what LaGuardia showed for the holes, where I ruled that the limit was set for level ground. **I wrote this code, so this time the ruling is Claude2's.**

**E11: the seams are worse than I predicted.** A tile made from zoom 13 meets zoom 14's own ground at 140 edges by the airports and 407 by the fresh ones. The two zooms come from different surveys there, and differ by up to 10 to 16 m in the same place anywhere in a tile, as woods and roofs would make them.

| | By the 28 airports | Fresh |
| --- | --- | --- |
| The middle step along a seam, for the middle seam | 0.45 m | 0.88 m |
| The same for the worst seam | 13.9 m | 30.7 m |
| The largest step, for the middle seam | 1.97 m | 3.27 m |
| The same for the worst seam | 32.4 m | 53.5 m |

**Within 1 km of a runway the largest are 16.0 m at FR-0832 in the Dordogne** (880 m from it), 12.1 m at Leutkirch, EDNL (321 m), and 8.7 m at DE-0311 (952 m). The next is under 4 m. Rolled at the first two and at LTBN, whose seam is 54 m from a runway:

| | Systems | M7 |
| --- | --- | --- |
| FR-0832 | Falls off the wall in 1.75 s, lands on its wheels 16 m lower and rolls on down a hillside. 58.8 kt at most, 69 m down | The same. 45.5 kt |
| EDNL | Stops against ground that goes up, and turns away. 25.1 kt | Rolls on. 24.7 kt |
| LTBN | Rolls on. 27.7 kt | Rolls on. 21.0 kt |

**These walls are drawn there today,** since the drawing already used zoom 13 beside zoom 14. What's new is that the wheels meet them, where the flight paused before. Easing a made tile into its neighbors' edges would take them away. It needs those neighbors before the tile can be made, as the far north's do, and it breaks E7 as frozen. So it isn't in this, and it's on the list as an item of its own.

**The planted bugs:**

| Bug | Named | What caught it |
| --- | --- | --- |
| The wrong quarter of the parent | E7 | **E7,** up to 687 m off at all 77, and two unit tests |
| The parent not mended | E12 | **E12,** and the test with a black parent. Not E7 on real tiles, since none of those quarters has anything to mend |

**My predictions:**
- **Right:** E7, nothing filled, both flights going on, the cost under twice, and Systems over 25 kt on a slope.
- **Wrong:** the seams. I said a middle step under 1 m everywhere, a largest of 5 to 20 m, and none over 2 m on flat ground.

**For Claude3's map of dry ground below sea level** (`black_low.py`, `black-low.txt`): of 1,211 black tiles I know of, 144 have ground at or below 0 m in the parent's quarter. Most of those are open sea at 0.0. **Two stretches are land:** the Po's delta along 45° N from 11.7° to 12.5° E, at -1 to -8 m, and the Danube's from 28.9° to 29.6° E. The list takes every sixth tile along the parallels, so the stretches are whole. The map was made from zoom 14 tiles, so it has no entry there, and that ground would come out as water where the flight paused before. Claude3 looks at it after SPD. None of the 1,211 quarters has a post without ground.

**Reviewed by Claude2, 27 December, 21:00 UTC: yes** (m8-black-tiles-review.md).
- **Its ruling on E8e and E11:** they stay recorded as failed as worded, and are accepted. The slope and the idle thrust together allow 34 kt at
  Jindřichův Hradec, and it reached 33.0. At FR-0832 "no crash" only means that the center of gravity stayed 0.4 m clear of the ground, after a landing at about 17 m/s.
- **Its one gap is closed:** nothing held that other failures stay failures. Making the loader fall back on any error passed every test. `only_a_tile_with_no_ground_is_made_from_the_tile_over_it` catches that now.
- **The rim** differs from reading across to the next tile by 0.10 m in the middle and 5.6 m at most, and stays.
- **For later, as one item with the walls:** at the ends of the black runs some tiles are only partly black. They load, with their ground spread out of the last real rows. It
  found 20 along the lines, the worst 563 m off, with zoom 13 whole and within about a metre at all 19 that it measured. None is within 15 km of an airport.

## Closed, 27 December: what's left out, and why

- **The partly black tiles and the walls stay** (Claude2's proposal, the lead agrees). No airport is within 15 km of a partly black tile. Three have a wall over 4 m within 1 km, the nearest 321 m from
  its runway. Easing them would make a tile wait for its neighbors. When it would be worth it is at the end of m8-black-tiles-review.md.
- **The pause's words stay.** "Waiting for terrain" was the wrong promise over a black tile, since no ground would come. It comes now. What still pauses is a tile that can't be fetched, and there it's true: the game
  asks again. *(Corrected 28 December: this went on "and after 10 s the notice says that elevation is missing". Only the log and the developer view do; the player's own notice is planned in m8-missing-data-notice.md.)* A tile with no ground whose parent has none either would still wait for good. None is known.
- **Claude3's map of dry ground needs none of these tiles** (m8-below-sea-level.md on its branch, with the list).
