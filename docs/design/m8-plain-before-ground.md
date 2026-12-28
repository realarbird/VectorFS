# M8: a plain at the airport's height until the ground arrives

28 December 2026, the lead. Found in the pictures of [m8-missing-data-notice.md](m8-missing-data-notice.md)'s gate MN7. **Status: the gates below are frozen before any code.**

## The problem

**At a high airport the runways stand as tall walls until the ground's heights arrive.** Where no elevation tile is there at all, not even the whole world's, the drawn ground is at sea level
(`SurfaceSnapshot::height_grid`, and the border posts in `mesh.rs`). The runway's own field needs no tile and is at its real height. At Denver that's a wall 1.6 km high, with the airplane on top.

- **With no network** it stays, behind the box that says the ground can't be loaded.
- **With one** it's there for the first moments of a start, anywhere that isn't near the sea, until the first coarse tile is in. How long I haven't measured.
- **Jackson Hole** has its seed and doesn't show it.

## The change

**Where nothing is known, the drawn ground is a plain at the height of the airport's runways:** the mean of every runway's height at its point nearest to the place, weighted by one over the distance squared.
So it meets each runway's field at about that runway's height, and far off it's the airport's average. With no runways it's sea level, as today.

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
