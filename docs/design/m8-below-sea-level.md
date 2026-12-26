# M8: bare ground below the sea's level isn't water

Status: a plan, 26 December 2026, for the lead's review. No code yet. The measurements below are done, by scratch tests
that aren't kept. It's Claude3's, asked for by the lead on 25 December. It changes what the tires feel, so after the lead it
goes to Antigravity.

**In short:** the wheels take any bare ground at or below 0 m for water, friction 0.08 where grass has 0.42. Within 1 km of
Amsterdam's runways that's 76% of the ground, all of it dry land. The land cover knows better, but it's downloaded. So I'd build
a small map of the dry ground from it once and ship it with the app, about 60 KB for the airports measured. Then the answer is the
same for a whole flight, offline too.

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

- **The map** is made once from ESA WorldCover 2021 v200, which the app already draws with. Each cell is 4 pixels of a zoom 14 tile across,
  23 m at Amsterdam. It's dry where at least half of it is neither the cover's open water nor without data.
- **Where it reaches:** within 3 km of any runway in the database, and only tiles that have ground at or below 0 m. Beyond that it's as today.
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

The 0.00% isn't accuracy: 2 pixels is how finely the app reads the cover. Whether the cover itself is right I haven't checked.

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

## Gates (frozen before code)

1. **Over 0 m nothing changes.** On a 20 m grid within 3 km of 40 airports, every sample over 0 m is the same bits with the map and without.
   The frozen traces and the replay corpus are the same.
2. **The six typed-in airports are the same to the bit,** samples and identities, within 3 km of their runways.
3. **It's right where it speaks.** At each airport the map covers, on the pixels within 3 km of a runway: over all of them at most 0.5% of the ground
   differs from the cover at full detail, both ways together, and at any one at most 4%.
4. **At Amsterdam:** 200 m to the right of the middle of all 12 runway directions is grass. The Ringvaart, the canal round the polder, is still water at three
   places picked from the map before the test is run.
5. **The same for a flight.** A parked airplane's surface at Amsterdam has one identity and one friction from its first tick to its last while
   every other download arrives, and the same with no network.
6. **Recordings.** One made at Amsterdam replays bit for bit twice. One made there before the change is refused by the terrain's name. One made at KJAC
   before the change replays.
7. **The wheels.** On that ground, on the app's two models, the airplane stands on full brakes at full power for 10 s, within 1 m.
8. **Size and cost.** At most 1 MB in the app. A sample at or below 0 m costs at most 0.1 µs more, and one over it nothing that can be measured.
9. **The file is made again** from the same tiles to the same bytes.
10. **The full verify and the cross-checks.**

**Planted bugs, each caught by the gate named:** the map read with its rows upside down (3, 4); dry and water swapped (3, 4); the map asked over 0 m
too (1); its hash left out of the identity (6); a cell off by one (3); the six airports not left out (2).

Gate 3's limits come from the measurement within 1 km above, so they aren't blind.

## Choices, with the default taken

1. **Marsh is dry.** The cover has a class for wetland and one for mangrove. Default: grass. Only open water is water.
2. **The six typed-in airports are left out, as the lead asked. But Tokyo Haneda is one of them and has the fault:** 11% of the ground within 1 km
   of its runways is dry land that's water to the wheels. Boston, Kennedy, Los Angeles, Heathrow and Jackson Hole have none. Putting Haneda right would
   change what old recordings there replay on. Default: left as it is.
3. **Lakes over 0 m stay grass,** as today.
4. **The strip beside a runway stays grass** out to 150 m, water or not, as today.
5. **Farther than 3 km from a runway** a field in a polder is still water. The map could cover the whole world, but it would take a survey of all the
   low ground on Earth. Default: not now.

## Questions for the lead

1. Is a file of our own made from WorldCover (CC BY 4.0, credited in the app already) all right in the repository? It needs a line in `NOTICE.md`.
2. Haneda: as it is, or put right?
3. Should it wait for the far-north terrain to land? I'd build it on top of that.
