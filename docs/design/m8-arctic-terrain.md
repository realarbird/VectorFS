# The far north's terrain at the right height

**Status, 25 December 2026:** built, reviewed and approved by the lead ("As run", at the end). It lands once the user has
seen the pictures. The lead read the design, and the gates were frozen with the lead's three changes before any code. It
lands after part A, on its own. It follows from the fault in [m8-every-airport.md](m8-every-airport.md), "A fault this
found in the far north's terrain". It changes drawn
terrain and contact heights, so it needs a review, and the user sees pictures before it lands. The lead reviews it:
the user's word of 25 December is that a Claude chat may review some of Antigravity's queue, but not the flight model.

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
- The offline seed holds no tile there: none of the six airports is that far north. A seed isn't read there,
  since it couldn't say what its tiles are made from.

**The geoid comes off where the tile is decoded,** after its spikes are mended and before anything reads it.
So contact, drawing, water, buildings and runway patches all agree without being told.
- No ArcticDEM in the header: unchanged.
- ArcticDEM alone: every post less the geoid's height there.
- Mixed, or with the seabed's source: each post is one survey's or the other's, and the choice is made for the
  whole tile at once. **It's the choice that leaves the least step in the ground.**
  1. Posts outside every named square are another survey's.
  2. Two neighboring posts given to one survey cost the step between them, less the ground's own slope there.
     Given to different ones, they cost the step that's left once the geoid's height is off one of them. So a
     seam costs nothing when the choice changes along it, and the geoid's height everywhere it doesn't.
  3. Each post also leans to the survey whose usual distance from zoom 9 fits it better: about 1 m for the
     others, and 6 m for ArcticDEM once the geoid is off. A post's leaning is worth at most a few centimeters of step, because zoom
     9's error is much the same over a whole tile. It decides which side of a seam is whose, and tiles with no seam.
  4. The cheapest of all choices is found exactly, as a minimum cut of a graph. Posts by a step get a node each,
     and the ground between them one for each square of up to 8 by 8 posts.
  5. Where the only other source named is the sea bed, rough ground is certainly ArcticDEM's. The bed's own is
     smooth: a post is rough with no calm square of 5 by 5 posts round it, one where at most five posts bend by
     over 3 cm, and none of 133 random tiles of the bed's alone has a rough post. Other surveys can be rough, so
     beside those it isn't used.
  6. Where the geoid is under 5 m high there are no seams to find, and the tile is one survey's: another's where
     its median is within 3 m of zoom 9, or within half the geoid's height where that's less. A wrong answer
     there costs under 5 m, against the same 5 m today.
- The zoom 9 tile comes from the same cache and network. Zoom 9 and coarser are never corrected.

**Across the edge of a tile.** Each tile judges its own posts, so two neighbors could judge the same ground
differently and leave a new cliff along the edge they share. Contact reads across that edge.
1. Every tile has its own answer first, from its bytes, its header and the zoom 9 tile alone. A tile that's
   ArcticDEM's alone, or holds none, is certain of it.
2. A mixed tile is then chosen again, together with its four neighbors. Each neighbor comes as the regions of
   its own answer, with what each region leans to and what the steps between them cost. A region also ends at
   any step over a quarter of the geoid's height, and at every 16 posts, so a neighbor's mistake in one part
   doesn't drag the rest. A certain neighbor's lean outweighs everything. The steps along the shared edge count like any others.
3. That's done once. Two neighbors each settle with the other's own answer, so a few edges can still
   disagree. Gate 4 counts them.

**A tile's heights never depend on what had loaded.** Otherwise its identity would change from one run to the
next. So a mixed tile needs its header, its zoom 9 tile and its four neighbors with theirs. While any of them
is missing it's missing ground, as one without its `.from` is, and it's never decoded some other way
meanwhile. A neighbor the server says doesn't exist, or one outside the two regions, has no say.

**Then the airports' workaround goes.** `Entry::airport()` stops adding the geoid to the 448 raised runways.
The database doesn't change: it holds true elevations and one bit, and the bit is then unused. An altimeter at
Keflavík reads right.

**This isn't how the plan had it.** The plan cut a tile into pieces along steps of the geoid's height, to 2 m,
and judged each piece by zoom 9. On the 48 real tiles that left 998 of 1,000 steps where they were. The other
survey is itself some meters off, so the steps are the geoid's height only roughly, and one gap in a seam joins the
pieces on either side. The choice above needs neither. **The gates are as they were frozen.**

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

## As run

25 December, on this container's software renderer. The code is `vfs-world`'s `arctic.rs`, `arctic/cut.rs` and
`stream/north.rs`. The gates on real tiles fetch theirs once and check them by hash (`tests/arctic.rs`, ignored by default).

| Gate | Result |
| --- | --- |
| 1 | Pass, but for one phrase that can't hold: a northern tile that names no ArcticDEM does write something more, its `.from`. Without one we couldn't tell it from an old cache's. South of the two regions nothing more is asked or written, and every expectation stands. The review accepted this. |
| 2 | Pass, on four tiles at zooms 10, 12 and 14. |
| 3 | Pass. |
| 4 | Pass. Inside the 48 tiles, 171 of 5,166 posts by a seam still are (3.3%, against a twentieth). Along the shared edges, none of 6,144 beside a certain neighbor and 34 of 6,144 between two mixed tiles. |
| 5 | Pass: a median of 1.85 m at zoom 14, where the wheels touch (10.55 m before), and 2.12 m at zoom 12 (10.39 m). By region below. |
| 6 | Pass, barely: 5.97 m, against 6 (14.22 m before). By region below. |
| 7 | Pass. BIKF 01: ground, drawing, runway and wheels all at 41.26 m, by a published threshold of 135 ft (41.1 m). ENSB 09: all at 19.36 m. Both replay bit for bit. The database's figures for ENSB are 19.2 and 22.3 m, OurAirports', and Norway's own chart has 21.6 and 24.1 m, so that runway is some 2 m low. |
| 8 | Pass. |
| 9 | Pass, in three runs on a quiet machine: at most 6.3 ms more for a mixed tile (2.3 for the middle one), 7.6 ms for a neighbor, its reading and decoding included, and 0.3 ms for any other northern tile. The first version took 17 and 23 ms. |
| 10 | Pass, in the app: the notice names the tile. It comes at once where only the tiles changed. Where the runways came down too, it comes after a minute with every tile here. That minute is a safeguard: the window puts pavement in only before a flight starts. The simulation itself is as it was, and would have waited for ever. The review accepted both. |
| Full verify and cross-check | Pass, on `06264f2d`: 1,568 passed, 0 failed, 160 ignored. Clippy is clean for Windows and macOS. |

**The medians by region, metres, with those as read:**

| | Gate 5, zoom 14 | Gate 6 |
| --- | --- | --- |
| Alaska | 1.76 (8.07) | 2.27 (6.26) |
| Canada | 1.39 (18.38) | 2.07 (12.23) |
| Greenland | 4.23 (27.21) | 335.69 (365.00) |
| Iceland | 1.99 (64.16) | none drawn |
| Russia | 1.80 (12.34) | 5.89 (12.22) |
| Scandinavia | 2.64 (17.87) | 5.97 (6.34) |

Greenland's in gate 6 is the ice: zoom 9 has the ground under it, and ArcticDEM its surface.

**How far runways are laid from their ground at zoom 14** (`runways_off_their_ground`, which only reports):

| | Over 10 m | Before | Over 5 m | Before |
| --- | --- | --- | --- | --- |
| 375 marked as raised, the geoid over 8 m high | 3 | 2 | 24 | 24 |
| 196 not marked, the same | 13 | 10 | 35 | 25 |

- The worst that are marked: at BGGH 04 (Nuuk) the ground is 14.2 m under the runway and at AN03 05 (Alaska View) 13.3 m
  over it, both as before. At CYWY 11 (Wrigley) it's 10.1 m under, from 0.6.
- The worst that aren't, all with the ground under the runway: BGUK 05 (Upernavik) by 42.6 m, from 27.2; BIVM 03
  (Vestmannaeyjar) by 24.6 m, as before; EFJM 09 (Jämijärvi) by 18.2 m, where it was 0.6 m over; PAFL 13 (Tin Creek) by
  15.9 m, from 1.4; and BIGJ 04 (Gjögur) by 15.8 m, where it was 7.6 m over.

**Added after the code, at the lead's word: an altimeter reads right at Keflavík.** Stood at the start of 01 on a
standard day it reads 41.26 m, less its own height over the wheels. That's 135 ft, as the threshold is published. It
read some 217 ft too high before. The check of every captured start now holds the altimeter to the ground, to 0.5 m
and a thousandth of the height.

**A gap in the gates.** Every one of them passed while a piece of the coast at Bíldudalur stood 65 m too high in the
pictures. The tile (14/7120/4194) was right by its own answer. Settling it with its neighbors turned the piece
over, because a neighbor's answer came in regions so large that its mistake on one patch had to be taken whole.
Gate 4 counts posts by a seam over 48 tiles and 48 pairs, and one tile's coast doesn't move it. The regions are now
at most 16 posts across, and `a_neighbor_s_mistake_in_one_part_stays_there` holds that. No gate looks at whether
ground is right over a whole area, so there may be others like it.

**Planted bugs,** seventeen of seventeen caught. The first ten are the ones named above. The last came with the review.

| Bug | Caught by |
| --- | --- |
| The geoid added, not taken off | 2, 3, 8 |
| Taken off a tile outside the region | 1 |
| A square's column and row swapped | 3, 4, 5, 6, 8 |
| A piece's label turned round | 3, 4, 5, 6, 8 |
| The zoom 9 tile corrected too | 6 |
| The raised bit still applied | 7, by `a_runway_on_ground_that_was_raised_is_at_its_own_height` |
| A tile without `.from` used as it is | 8 |
| A tile judged without its neighbors | 4, 8 |
| A mixed tile decoded without zoom 9 | 8, once its test had a tile whose neighbors don't need zoom 9 either |
| The tile's identity left as the raw bytes' | 8. Gate 10 is about the notice, and reads heights made by hand |
| Zoom 9 held to have some of ArcticDEM's | 1 |
| A square takes in the steps inside it | 3, 4 |
| A neighbor in regions of any size | The test named above, once a stretch of its ground ran on without a step |
| A region runs over its steps | The same, once its border wasn't also the end of a piece. The real tiles are hardly worse without this rule: 37 posts by a seam, not 34 |
| Rough ground beside the sea bed not taken as ArcticDEM's | `rough_ground_beside_the_sea_bed_is_arcticdems` |
| Rough ground beside any survey taken as ArcticDEM's | 3, 4 |
| A replay's minute used up while its tiles are still coming | `a_replay_whose_tiles_are_slow_still_waits_for_its_runways` |

Three of them were missed at first: the ninth and the two about regions. The tests are stronger for it, and the code
was right in all three.

### Tiles a player already has

They hold the heights as served. In the two regions, one without its `.from` counts as not cached, so it's fetched
again the first time it's wanted. With no network it's missing ground, never the old height. Tiles anywhere else stay
as they are.

### Open

- **Ten surveyed runways stand over 5 m farther from their elevation than before,** of 485, at zoom 14: BGUK 05/23 (42.6 m
  under, 27.2 before), EFJM 09/27 (18.2), PAFL (15.9), BIGJ (15.8), CKX (13.5), ZNC (11.7), PAAT (9.4), PACY
  (8.6), L20 (8.4) and PAIM (7.9). Most of their tiles seem to have been put over the sea already, though they say
  ArcticDEM. BGUK's is far off either way.
  Zoom 9 can't tell which: of 338 runway ends on such tiles, 12 are nearer as read and 313 nearer corrected.
- **Two runways in mixed tiles are left on ground that isn't corrected:** CYWY is 10.1 m off and CYXQ 7.0 m, both under 1 m before,
  when the app moved the runway with its ground.
- **Two of the 48 tiles keep a cliff.** In 14/9656/4262 the other survey is itself some 19 m off. In 14/13962/3967 a
  patch of ArcticDEM's own is some 10 m off, about the geoid's height there, and it has 141 of gate 4's 171 posts.
- **GMTED's coast near Bíldudalur** is a blurred wall in the sea, some 58 m high at 14/7119/4195 and 14/7120/4195. It's
  that survey's own, and it stood there before.
- **The raised bit** stays in the database, and nothing reads it, by the lead's word.

- **An older fault, in the database: BGMQ 16/34 (Maniitsoq, Greenland) is on the sea bed.** The lead found it. The runway is
  at −8.6 and −11.7 m and the airport's stated elevation is 27.7 m. Its zoom 14 tiles name ETOPO1 and ArcticDEM, and the
  ground under all of it is the bed's. The rule that uses the ground where a stated elevation is 30 to 100 m off then took it.
  - A rule that never takes ETOPO1's ground for a runway would mend it. That's a separate change, after this one.
  - **I looked for others.** Of the 3,523 runways that have the ground's height, 44 have a zoom 14 tile naming ETOPO1 under
    an end. BGMQ's is the only ground that's clearly the bed's.
  - Five more are under the sea at an end. Three can't be told from the tiles alone: EKAE 15/33 (−4.7 and −3.5 m), EPDA
    04/22 (−1.2, −1.7) and K1B2 03/21 (−4.4, 0.0). The other two, K1B2 06/24 (−4.7, −2.6) and K66Y 18/36 (5.6, −1.7), are
    on rough ground, which the bed's never was in the tiles I sampled.

### The review, 25 December

The lead's, of `b5ff5a00`: approved once the replay's minute was put right. The minute counted every tick a replay
waited, so tiles that took longer than that to come had used it up. Now it starts when the last of them is here. The
lead also checked 19 runways with estimated heights that aren't marked as raised, where the geoid is over 8 m high. At
all of them the ground at zoom 14 is another survey's, so nothing here leaves them in the air.
