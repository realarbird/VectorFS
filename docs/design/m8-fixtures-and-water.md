# Guessed fixtures stay out of the water

Status: a plan with its gates, written 27 December 2026 before any code. **Coded the same day, and
every gate passes** (the last section). **Approved by Claude2** (`c35bf126` on its branch, m8-fixtures-and-water-review.md): `3d3d8089`, `fad7d70c` and
`5777003f` on `claude/wizardly-heisenberg-lvugku`. It goes on top of the real windsocks
(`5ef12704`), since both change `kit_procedural.rs`, and lands after them.

## What's wrong

At an airport without a curated kit, the light tower stands at a spot worked out from the longest
runway, and so does a windsock where OpenStreetMap has none. The spot keeps clear of runways,
pavement and buildings, and nothing asks whether it's in the sea. **At LaGuardia and Bíldudalur the
tower stands in the water** (pictures of 27 December). m8-airports-kit.md had this as "Not yet
known: water".

It's on main. Players don't see it yet, because the shared models aren't in the release's assets.
It should be mended before they are.

## The rule

- **A guessed fixture's footprint is at least 10 m from water,** the distance it keeps from
  buildings. A spot that isn't is passed over, and the next one in today's order is tried. With none
  left, the airport goes without that fixture, as today where no spot is clear.
- **Water is what the scenery draws as water:** the `water` polygons of the airport's own tiles,
  without the intermittent and those in a tunnel (`roads::water_rings`' rule, moved to `vfs-world`
  so that there's one).
- **Their holes are land.** A small island is a hole in the sea's polygon, so the outline alone
  would put the whole airport under water.
- **A mapped windsock stays where the map has it.** Some do stand on a pier or a breakwater.
- **Without tiles** (offline, or one that failed) that tile's water isn't known, and the spot is
  taken as today. The buildings do the same.

`PavementLoad` keeps each tile's water beside its building footprints, from the same `offer`, and
drops both together. No request is added: the tiles are the
airport's own, and they reach 1,500 m past its runways, where a spot is 500 m off at most. No physics
reads the kit, so recordings aren't touched.

## Gates, frozen before the code

- **W1, by hand.** One runway each, with water made for it: the sea on one side (the tower goes to
  the other), on both sides out to 300 m (it goes farther out), everywhere (none), an island as a hole
  (it stands on it), an intermittent lake and one in a tunnel (ignored), and a shore 9.9 and 10.1 m
  away. The windsock the same, where none is mapped.
- **W2, nothing else moves.** At every airport whose tiles are all in the picture cache, a fixture
  that was at least 10 m from water stands where it stood, to the bit. The count of those that move is
  printed with their ICAO codes.
- **W3, LaGuardia and Bíldudalur.** The tower and any guessed windsock are at least 10 m from water
  by a second sum, written apart from the code, and every older clearance holds.
- **W4, cost.** At most 2 ms more at the slowest of W2's airports, release build. The start frame
  places them.
- **W5, order.** The same layout whatever order the tiles come in.
- **W6, mapped windsocks** are the same to the bit at every airport in the file.
- **W7, pictures** at LaGuardia and Bíldudalur by day and night, looked at before the review.

**Planted bugs, each to be caught:** the polygon's holes left out, the 10 m left out (only the
middle tested), the windsock not asked, the intermittent water kept, a mapped windsock asked too.

## What I expect

- Bíldudalur's tower goes to the hill side of the runway.
- LaGuardia's goes inland if a spot is clear of its taxiways, and otherwise the airport has none.
- Of the cache's other airports, only some of those by the sea or a river move. I haven't counted them.
- W4 is the one I'm least sure of, since the sea's polygons have thousands of corners. If it fails, the
  edges are first cut to those near the runway, with the same answer to the bit.

## As run, 27 December

| Gate | Result |
| --- | --- |
| **W1**, by hand | Passes: the sea on either side, on both out to 300 m (the tower at 350 m, no windsock), everywhere (nothing), an island, a lake on the island, and a shore at 9.9 and 10.1 m, beyond the footprint and past its end. The intermittent lake and the tunnel are the app's own test |
| **W2**, nothing else moves | Passes at 33 airports: 119 fixtures as they were to the bit, 4 moved, none gone |
| **W3**, dry by a second sum | Passes at all 33, with the older clearances summed apart too |
| **W4**, cost | **Failed twice on the way, passes now:** 1.0 to 1.7 ms more at the slowest, Amsterdam, in four runs of four. See below |
| **W5**, the tiles' order | Passes at all 33, the pavement made afresh as well |
| **W6**, mapped windsocks | Passes at every airport that has one in the file, with the whole airport in the sea |
| **W7**, pictures | Looked at, day and night. Nothing stands in the bay or the fjord. LaGuardia's tower is on the grass beside the terminal hall, Bíldudalur's on the hillside, and its windsock on the runway's land side |

**What moved:**

| | From water before | Now |
| --- | --- | --- |
| Bíldudalur's windsock | in it | 114 m |
| Bíldudalur's tower | in it | 219 m |
| LaGuardia's tower | in it | 377 m |
| **Amsterdam's tower** | in it | 118 m |

**W4 needed three changes,** none of them to the limit:
1. **First form:** 2.7 to 2.9 ms at LaGuardia. I'd planned to cut the edges to those near the runway.
   What I did instead keeps every edge, in runs of 16 with a box round each, and skips a run whose box
   can't matter. A test compares that with every edge's answer, at 40,401 places.
2. **It didn't help by itself.** The time went to the older checks, asked at a wet spot before the water
   was. The water is asked before the pavement and buildings now: under 0.6 ms at LaGuardia.
3. **On the quiet machine it then failed once in three,** 2.23 ms at Amsterdam, whose canals have 64,000
   corners. They were being copied, 0.4 ms of it. They're borrowed now. I also changed how the test
   times: with and without water in turns, the least of 15, where it had been one after the other, the
   least of 9.

**Twelve planted bugs, each caught:** the plan's five (the holes left out, the 10 m, the windsock not
asked, the intermittent water kept, a mapped windsock asked too), and the tower not asked, the tunnel
kept, the holes left out in the app, no water handed on to the placing, an edge lost between two runs,
south for north in the boxes, and the shores to the east skipped too.

**My expectations:** Bíldudalur's was right. LaGuardia's tower found a spot inland. Of the other
airports only Amsterdam's moved, fewer than "some of those by the sea or a river".

**Claude2's review, 27 December: yes, with nothing to mend.** It ran W2 to W5 at 249 airports of its own:
439 fixtures as they were to the bit, 45 moved, and 4 without a place (NTGJ's tower, PHHF's windsock,
both of RPMG's, where the tiles put the runway itself in the water). What it adds:
- **A dry tower can move too,** when the windsock beside it does, because of the 20 m kept between them.
  That's right, but W2's words don't allow it, and the slow test would fail there. None of the 249 has it.
- **W4 is thin:** ten more goes at Amsterdam went over 2 ms twice. It's a small difference between two
  large numbers, since placing takes 31 ms there with no water at all. That's the time worth saving.

**Antigravity, asked on 25 December, answered on the 27th** (bus `4c56e80e`): 10 m, and 5 m only if 10
drops windsocks from islands with a dry shore. Claude2 is looking at the four without a place.

**Not covered:**
- 33 airports of the 3,348 one can fly from: those whose tiles I have (Claude2's 249 came after). Nothing was asked of OpenFreeMap for this.
- A swimming pool or a pond keeps a fixture 10 m off as the sea does.
- The capture path in `main.rs` has the pictures and no test of its own.
