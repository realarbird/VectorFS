# M8: bare ground below the sea's level isn't water

Status: a plan, 26 December 2026, approved by the lead with changes and reviewed by Claude2 (`m8-below-sea-level-review.md`).
This is the second version, with both worked in, written before any code. The measurements are done, by scratch tests that aren't kept. It changes what
the tires feel, so after the lead it goes to Antigravity.

**What's new since the first version:** cells of 2 pixels, not 4. Haneda is put right. The gates are sharper. **And the file is 1.7 MB, not 61 or 155 KB:** those sizes were for 1 km round 176 airports, and
the rule says 3 km round every runway. I hadn't measured that before.

**In short:** the wheels take any bare ground at or below 0 m for water, friction 0.08 where grass has 0.42. Within 1 km of
Amsterdam's runways that's 76% of the ground, all of it dry land. The land cover knows better, but it's downloaded. So I'd build
a small map of the dry ground from it once and ship it with the app, 1.7 MB. Then the answer is the same for a whole flight, offline too.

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
  12 m at Amsterdam, which is how finely the app reads the cover. It's dry where the cover has neither open water nor no data.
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
3. **It's the cover.** On every cell of every tile in the file, the map says what the cover says there: no differences, where the first version allowed 0.5%. And a small made-up cover, written out by hand, comes out as the
   cells written out beside it.
4. **At Amsterdam:** 200 m to the right of the middle of all 12 runway directions is grass. The Ringvaart is still water at three places picked from the map before the run. That's the widest canal there, so it says nothing about narrow ones.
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
in everywhere (6, by the sea); a cell off by one (3); the five airports not left out (2).

## Choices, with the default taken

1. **Marsh is dry.** The cover has a class for wetland and one for mangrove. Default: grass. Only open water is water.
2. **Of the six typed-in airports, Tokyo Haneda has the fault** on 11% of the ground within 1 km of its runways, and the other five have none. The lead: put it right if no frozen trace and no recording in the tests is there.
   **None is.** I decoded every position in the 37 frozen traces: they're at Boston, at Jackson Hole and at the made-up field at 40° N 75° W. The one recording kept in the repository is at that field too, and the tests that replay
   make their own, none at Haneda. So the map covers it. A player's own old recordings there are refused, by the terrain's name. The other five are left out with a tile's room round them, so their identities stay as well.
3. **Lakes over 0 m stay grass,** as today.
4. **The strip beside a runway stays grass** out to 150 m, water or not, as today.
5. **Farther than 3 km from a runway** a field in a polder is still water. The map could cover the whole world, but it would take a survey of all the
   low ground on Earth. Default: not now.
6. **Agalega, in the Indian Ocean (MU-0001 and MU-0004), stays as it is.** WorldCover has no file there, so its low ground is still water to the wheels.
7. **OpenStreetMap's water isn't marked in the file.** Its license would then cover the file too, and it changes every week.

## The lead's answers

1. The file may go in the repository, with its line in `NOTICE.md` (CC BY 4.0, the product's name and year, and that it's been changed) and the credit the app shows.
2. Haneda: see choice 2.
3. It's built on top of the far-north terrain.

**One question open:** is 1.7 MB all right, where you ruled on 155 KB? I take it as yes until you say otherwise, since `airports.bin` beside it is 0.9 MB. The other way is 1,066 KB for 2.2% less of the ground.
