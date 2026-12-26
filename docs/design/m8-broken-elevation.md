# M8: broken elevation the mend leaves in, at Kennedy and elsewhere

**Status, 26 December 2026: by Claude2. The lead read it at `a063c498` and approved the plan,** with additions that are in the text now, before any game code. Two commits: **the holes first,** alone in `tiles.rs`, then the black tiles on top of Claude3's far-north terrain. Each goes to Antigravity after the lead's review, and the user sees pictures of LaGuardia before and after.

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
- **A lake can sink.** It's drawn flat at its lowest shore, so one hole on the shore sinks all of it. In the 54 tiles I have with holes or steps there's one: a pond on San Nicolas Island (KNSI, tile 14/2755/6586) is drawn at -22.9 m and its shore is at 4.9 m, so it's under the ground. Two lagoon tiles at Mataiva do the same for another reason, the atoll's coarse sea floor, and stay as they are.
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

## With the other work

- **Claude3's far-north terrain changes the same two files** (`tiles.rs`, `stream.rs`). The black tiles go on top of it once it's on the lane. It has a way to make a tile from given heights, which they need too. The holes don't wait for it.
- **Claude3's dry-ground map** is made only for tiles with ground at or below 0 m. A false hole counts as that, so the map is best made after this fix.

## The lead's answers, 26 December

1. **Kennedy and Los Angeles may change.** Being kept to the bit protects right ground, and this ground is false.
2. **Zoom 13's ground is right for a black tile.**
3. **Both, as two commits, holes first.** The holes' commit has nothing of Claude3's in it, so it can land without waiting for the far-north terrain.
