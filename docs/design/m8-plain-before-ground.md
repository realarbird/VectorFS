# M8: a plain at the airport's height until the ground arrives

28 December 2026, the lead. Found in the pictures of [m8-missing-data-notice.md](m8-missing-data-notice.md)'s gate MN7. **Status: on the lane since 28 December, 03:42 UTC. The gates were frozen before any code. PG1 fails as worded, along its own lines, at 22 of 13,354 airports; Claude2 approved the change and accepts that (m8-plain-before-ground-review.md).**

## The problem

**At a high airport the runways stand as tall walls until the ground's heights arrive.** Where no elevation tile is there at all, not even the whole world's, the drawn ground is at sea level
(`SurfaceSnapshot::height_grid`, and the border posts in `mesh.rs`). The runway's own field needs no tile and is at its real height. At Denver that's a wall 1.6 km high, with the airplane on top.

- **With no network** it stays, behind the box that says the ground can't be loaded.
- **With one** it's there for the first moments of a start, anywhere that isn't near the sea, until the first coarse tile is in. How long I haven't measured.
- **Jackson Hole** has its seed and doesn't show it.

## The change

**Where nothing is known, the drawn ground is a plain at the height of the airport's runways:** the mean of every runway's height at its point nearest to the place, weighted by one over the distance squared.
*As built, the distance is from the edge of the runway's own field (below).* So it meets each runway's field at about that runway's height, and far off it's the airport's average. With no runways it's sea level, as today.

- **Drawn ground only.** `sample`, `sample_height`, the contact surface, `ready` and the replay's identity stay as they are: nothing can stand on the plain, and no start is let go on it.
- **One tile over a place is enough to end it there,** however coarse, as today.

## Gates (frozen before code)

| Gate | What | Limit |
| --- | --- | --- |
| **PG1** | No tile at all, every airport in the table: points 5 m apart going straight out from each runway, off both ends and both sides, to 3 km | No step over 3 m between neighbors |
| **PG2** | The same places, and 50 km off in eight directions | Never lower than the airport's lowest runway end or higher than its highest, by 1 m |
| **PG3** | With a tile over the place, at zoom 0 alone, at 5 alone, and at Jackson Hole's 14: the drawn grid | The same bits as today's |
| **PG4** | With no tile: `sample`, `sample_height`, `content_over`, `replay_identity`, `ready` | The same bits and answers as today's |
| **PG5** | A drawn node with no tile, off the runways' fields, its border posts too | Every normal within 2° of straight up |
| **PG6** | Building a node with no tile, at the airport with the most runways | At most 1.5 times today's time |
| **PG7** | The packaged app at Denver with no network, at 6 and 20 s, before and after | No wall, and the notice as it was |
| **PG8** | Full verify and cross-check | Clean |

**Planted bugs, each to be caught:** the plain used where a coarse tile is there; the plain in `sample_height`; the border posts left at sea level; the plain at one runway's height for all of them; the height of the
nearest end taken where the nearest point is meant.

**Review:** a Claude chat.

## As run, 28 December (`75aa0d18`)

| Gate | Result |
| --- | --- |
| **PG1** | **Fails as worded, at 22 of 13,354 airports,** below. It looks straight out from each runway only. In every direction, on Claude2's 37 m grid, 27 airports have a step over 3 m on the plain, 6.7 m at most (HLLQ), and none is worse than it was by more than half a metre |
| PG2 | Passes: 1e-12 m outside the runways' heights at most |
| PG3, PG4, PG5 | Pass |
| PG6 | Passes at 1.2 times: 0.344 ms a node at O'Hare, where it was 0.287. The first way took 0.565, 2.0 times, and failed; it's the same sum with cheaper steps now |
| PG7 | Passes at 20 and 40 s: no wall, and the notice as it was. **At 6 s the window wasn't open yet, before or after,** so that picture shows nothing |
| PG8 | Pass, on the lane with the notice and this (`3c0673f2`, local): the cross-check is clean, and the full verify has 90 results, 1,740 passed, 0 failed, 291 ignored |
| Planted | Five, each caught, on the code as it is now |

**Told as it was:**
- **PG1, the first way.** With the distance from the runway itself, the plain missed the nearer of two runways by up to 5 m where they lie close together at different heights. So the distance is now from the edge of the runway's own field, and there it meets that field.
- **PG1, what's left.** At **16 airports** the step is between two runways' own fields (10.4 m at DAOI, 10.4 at KPSB, 8.8 at LFBI). This change doesn't touch those: it's how the fields blend, as before. At **6 airports along these lines** the plain climbs from one field to
  another close by: 5.5 m at SAZW, 4.8 at KFLY, 3.3 or less at OIAI, OEMA, LFRB and KAFF. The walls there were as high as the airport.
- **I'd take it so,** and that's for the reviewer to say. The test over every airport holds it to these numbers: no more airports, and none higher.

**Not measured:** how long the walls were there with a network.

**How long the walls stood with a network** (Claude2, nine cold starts here): the first heights come 0.06 to 0.15 s after the first frame, 3 to 9 frames, on a data center's connection. **For whoever changes the plain next:** no pair of points worse than with sea level, in every direction.
