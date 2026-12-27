# Guessed fixtures stay out of the water

Status: a plan with its gates, written 27 December 2026 before any code. Not reviewed. It goes on
top of the real windsocks (`5ef12704`), since both change `kit_procedural.rs`.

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
