# The far north's terrain at the right height

**Status, 25 December 2026:** design, read by the lead, with the lead's three changes in. **The gates are
frozen.** No code yet. It lands after part A, on its own. It follows from the fault in
[m8-every-airport.md](m8-every-airport.md), "A fault this found in the far north's terrain". It changes drawn
terrain and contact heights, so it needs Antigravity's approval, and the user sees pictures before it lands.

## The fault

The elevation tiles are a mosaic of many surveys. All but one give heights over the sea. ArcticDEM gives them
over the ellipsoid, and the mosaic took them as they were. The app then adds the geoid's height to every tile,
so ArcticDEM's ground has it twice.

- Iceland is drawn about 65 m too high, and northern Canada up to about 49 m too low.
- 485 runways with stated elevations lie on such tiles. The ground is a median 10.4 m from them as read, and
  2.3 m once the geoid is taken off.
- Where one tile holds two surveys, there's a cliff between them as high as the geoid.
- Zoom 9 and coarser hold no ArcticDEM, so the ground also steps where the drawn zoom changes.

## What the tiles say of themselves

Each tile's HTTP reply names its sources, in `x-amz-meta-x-imagery-sources`. The app's fetch already gets that
reply and drops the header.

**How many tiles mix ArcticDEM with another survey?** A random sample, 150 places for each zoom in each 5° of
latitude, counting tiles with land. "Mixed" ignores the seabed's source.

| Latitude | Zoom | Tiles with land | ArcticDEM's alone | Mixed |
| --- | --- | --- | --- | --- |
| 45–60° | 14 | 325 | 3 | 3 |
| 60–65° | 14 | 113 | 82 | 14 |
| 65–70° | 14 | 129 | 89 | 24 |
| 70–75° | 14 | 78 | 58 | 5 |
| 75–85° | 14 | 84 | 71 | 2 |
| 60–85° | 12 | 399 | 227 | 109 |
| 60–85° | 10 | 401 | 80 | 118 |
| 45–85° | 8 and 9 | 1,331 | 0 | 0 |

So seven land tiles in ten there are wholly ArcticDEM's at zoom 14, where the wheels touch, and about one in
ten is mixed. South of 60° it turned up only in Alaska, the Aleutians and Kamchatka, and in Russia down to
59.7° N.

**Can a mixed tile be taken apart?** Yes, from three things.

1. **The header names ArcticDEM's squares** (`pgdc_5m/14_51_2_2_5m_v2.0.tif`): row and column of a 100 km
   square on the polar grid EPSG:3413, counted from 4,000 km below and left of the pole, then the column and
   row of its quarter. All 1,394 sampled tiles at zooms 11 to 14 lie where their names say. Ground outside
   every named square is another survey's. But in 401 of the 410 mixed tiles the squares cover the whole tile,
   and the other survey fills holes in them.
2. **The seams are as high as the geoid.** Counting neighboring posts whose heights differ by the geoid's
   height to 2 m, where that's over 8 m: none in 48 zoom 14 tiles that are ArcticDEM's alone, and up to 1,024
   in a mixed one.
3. **The other surveys' ground matches zoom 9.** A zoom 9 tile is made from the same surveys without
   ArcticDEM. The median difference between a tile and the zoom 9 tile over it:

| | Posts' median, middle tile | Nine tenths of tiles |
| --- | --- | --- |
| No ArcticDEM, zoom 12 | 0.0 to 0.1 m | 0.9 to 2.1 m |
| No ArcticDEM, zoom 14 | 0.2 to 0.8 m | 0.7 to 29.6 m (one of four) |
| ArcticDEM alone, zoom 14, less the geoid | 4.3 to 11.4 m | 12.0 to 38.5 m |

## The design

**The header is kept with the tile.** The elevation fetch returns it, and the cache keeps it in a small file
beside the tile, `<y>.from`.
- It's wanted only where ArcticDEM can be: north of 59°, and north of 50° between 150° E and 130° W. All 2,393
  tiles I know to hold any are inside that. Everywhere else nothing is read, asked or written, and a tile
  decodes to the bits it has today.
- A cached tile there without its `.from` counts as not cached, so an old cache mends itself. With no network
  it's missing ground, as an unfetched tile is. A wrong height that looks right is worse.
- The offline seed holds no tile there: none of the six airports is that far north.

**The geoid comes off where the tile is decoded,** after its spikes are mended and before anything reads it.
So contact, drawing, water, buildings and runway patches all agree without being told.
- No ArcticDEM in the header: unchanged.
- ArcticDEM alone: every post less the geoid's height there.
- Mixed, or with the seabed's source:
  1. Posts outside every named square are another survey's.
  2. The rest is cut into pieces along the seams: between two neighbors whose heights differ by the geoid's
     height, within 2 m, more than their other neighbors do.
  3. A piece is another survey's where the median of its difference from zoom 9 is under 3 m, or under half
     the geoid's height where that's less. Otherwise it's ArcticDEM's.
  4. Where the geoid is under 5 m high there are no seams to find, and the piece is the tile. A wrong answer
     there costs under 5 m, against the same 5 m today.
- The zoom 9 tile comes from the same cache and network. Zoom 9 and coarser are never corrected.

**Across the edge of a tile.** Each tile judges its own pieces, so two neighbors could judge the same ground
differently and leave a new cliff along the edge they share. Contact reads across that edge.
1. Every tile has its own answer first, from its bytes, its header and the zoom 9 tile alone. A tile that's
   ArcticDEM's alone, or holds none, is certain of it.
2. A mixed tile then looks at its four neighbors' own answers. Where a piece runs on over the edge (the
   heights on either side don't step by the geoid's height) and the two answers differ, the surer one wins: a
   certain tile over a judged one, else the piece whose median is farther from the line between the two
   answers, times its posts. Both tiles do the same sum, so both come to the same winner.
3. That's done once. A piece turned by one neighbor isn't looked at again for another, so some edges can still
   disagree. They keep a step, no higher than today's cliffs, and gate 4 counts them.

**A tile's heights never depend on what had loaded.** Otherwise its identity would change from one run to the
next. So a mixed tile needs its header, its zoom 9 tile and its four neighbors with theirs. While any of them
is missing it's missing ground, as one without its `.from` is, and it's never decoded some other way
meanwhile. A neighbor the server says doesn't exist counts as holding no ArcticDEM.

**Then the airports' workaround goes.** `Entry::airport()` stops adding the geoid to the 455 raised runways.
The database doesn't change: it holds true elevations and one bit, and the bit is then unused. An altimeter at
Keflavík reads right.

**What I looked at and left:**
- **Correcting in the mesh and in contact separately:** two places to agree, and water and buildings would be
  a third and fourth.
- **Another elevation source for the far north:** Copernicus GLO-30 is over the sea and covers it, but it's a
  second format, license line and server, for one region.
- **A bundled list of what every tile is made of:** some millions of tiles at zoom 14.

## Gates (frozen before code)

1. **Nothing else moves.** A tile outside the two regions, or whose header names no ArcticDEM, decodes to the
   same bits, asks for nothing more and writes nothing more. Every existing test's expectation stands. The six
   airports' ground and identities are the same.
2. **ArcticDEM alone:** every post is the tile's less the geoid's height there, to 0.01 m.
3. **Mixed, made by hand:** tiles of two surveys with a known border, over plains, hills and sea, the geoid at
   −45, −12, 12 and 65 m. At least 99% of posts are given to the right survey.
4. **Mixed, real:** the 48 sampled zoom 14 tiles, by hash. Where the geoid is over 8 m high, at most a
   twentieth of the posts that stood by a seam still do. **And between neighbors:** 24 pairs of an
   ArcticDEM-alone tile beside a mixed one and 24 of two mixed ones, by hash, with the geoid over 8 m high. At
   most a twentieth of the posts along the shared edges stand by a step of the geoid's height, to 2 m.
5. **Against surveyed runways:** over the 485 with stated elevations, the ground is a median of 2.5 m or less
   from them, and no region (Iceland, Greenland, Canada, Alaska, Scandinavia, Russia) is worse than it is as
   read.
6. **Across zooms:** at 200 places in the far north drawn at random, the height at zoom 14 and the one at zoom
   9 differ by a median of 6 m or less, and by no more than as read in any region.
7. **Keflavík, whole:** BIKF's flight starts on ground, runway and wheels that agree to 0.5 m, at the
   airport's true elevation to 1 m. ENSB's too.
8. **Missing pieces:** a cached northern tile with no `.from` is fetched again; with no network it isn't used;
   a header that doesn't parse leaves the tile unused and says so once. A mixed tile without its zoom 9 tile,
   or without a neighbor, is missing ground until it comes, and then has the same bits as if it had been there
   from the start, in whatever order they came.
9. **Cost,** release build, this container: a mixed tile takes at most 8 ms more to decode, plus 8 ms for each
   neighbor not yet judged, and any other northern tile 2 ms. Nothing south changes.
10. **Recordings:** one made at BIKF before the change is refused after it, the reason naming the terrain tile
    whose content changed (`RecordingTerrainChanged`). It doesn't play to a different end.

**Planted bugs, each caught by the gate named:** the geoid added, not taken off (2); taken off a tile outside
the region (1); a square's column and row swapped (3); a piece's label turned round (3, 4); zoom 9 corrected
too (6); the raised bit still applied (7); a tile without `.from` used as it is (8); a piece judged from its
own tile alone when its neighbor disagrees (4, pairs); a mixed tile decoded without zoom 9 (8); the tile's
identity left as the raw bytes' (10).

## Answered by the lead, 25 December

1. **Old far-north recordings stop replaying: acceptable,** as long as the refusal names the terrain. Gate 10
   is that.
2. **It lands after part A, on its own.** Until then the altimeter's error in the far north is a known fault,
   and so are the runways that part A's note lists under "Open".
