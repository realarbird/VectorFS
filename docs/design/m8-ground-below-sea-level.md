# M8: dry ground below sea level isn't water

By Claude2, 26 December 2026, asked for by the lead. **Status: stopped, 26 December, by the lead's word. The plan that gets built is Claude3's, m8-below-sea-level.md on `claude/lucid-sagan-ydf1fq`.** The two measurements here stand and feed a review of it. The rule and gates at the end are a record of what I'd have proposed, and nobody builds them.

**In short:** where the ground is at or below sea level and nothing is paved, the tires take it for water. That's right in a harbor and wrong in a Dutch field. The scenery draws both correctly, because it goes by the map. **The question was whether the map can tell the tires too.**

**The answer: nearly, and not alone.** At the 87 low airports, 72% of the ground called water is dry land on the map. But the map also leaves out some real water, mostly fish ponds and ground being reclaimed, by a satellite's map. **So I'd have proposed that ground is grass only where neither of the two shows water.** The rule and its gates are at the end.

## Where the rule comes from

`SurfaceSnapshot::sample` in vfs-world's `surface.rs` gives a point's class. A runway or a taxiway is asphalt, and a runway's surroundings are grass. **Anywhere else, the ground is water if its elevation is 0 m or less, and grass if it's higher.**

It came over from the web version, whose own notes list it as a limit (`docs/baseline/web-final/world.md`): "Water is detected only where Terrarium height is at or below zero. Inland lakes read as grass." So it's wrong both ways, and only the first way is this note's item.

**One exception was added on 25 December** (m8-every-airport.md): ground within 150 m of a database runway's centerline, and 60 m past its ends, is never water. The six typed-in airports don't have it.

## What each reader does with it

| Reader | What it takes | On ground called water |
| --- | --- | --- |
| **The tires, players' airplane** | `sample`'s friction | 0.08 where grass has 0.42 |
| **The tires, M7's ground** | The class, for its material | The same 0.08, and it rolls at 0.018 where grass has 0.04 |
| **A recording** | The material, as a number for each wheel | Water, 4 |
| **A runway start** | Heights only | Nothing. Starts are on runways, which are never water |
| **The terrain and its photograph** | Heights only | Nothing |
| **The drawn water** | The map's polygons | Nothing. A Dutch field is drawn as a field |
| **Sound, the panel, the autopilot, crashes** | Nothing | Nothing |

**So only the tires feel it, and the pilot sees no reason for it.** By formula and not flown: from 55 kt with the wheels locked, 0.42 stops an airplane in about 97 m and 0.08 in about 510 m. In a wind, an airplane parked there slides, as the starts on `level(0.0)` did (m7-ground-pauses.md).

**It's more than the grass beyond 150 m at one airport.** The surface holds only the runways of the airport the flight started from. Fly from Rotterdam to Amsterdam and Schiphol's runways aren't in it, so they're water too, at −4 m.

## How many airports

**I count 87 of the database's airports with a runway end at or below sea level.** The lead's 177 is right too: it counts the terrain under the runways' ends, and mine the runways' own heights in the database. (Corrected on 26 December. I'd written "and not 177".)

- **Some are really low:** Amsterdam, Rotterdam and Lelystad, the Dead Sea, the Salton Sea, Death Valley, and the Caspian's shore from Astrakhan to Iran.
- **14 are in northern Canada, and most of those are a fault in the elevation.** The tiles there take the geoid's height off twice, so the ground is up to about 49 m too low. Claude3's far-north fix is about that (m8-arctic-terrain.md), and it hasn't landed.
- **The runway end isn't the right test anyway.** What matters is the ground around it, and 846 more airports have their lowest end between 0 and 5 m.

## The measurement, planned before it's run

**`crates/vfs-world/tests/low_ground.rs`, by hand.** It takes the area whose map tiles the game already fetches before a flight starts, for the taxiways: the runways' box and 1,500 m around it. Over a grid of points 20 to 38 m apart, it asks the surface for its class and the map for its water.

**The map's water is what the scenery draws:** every water polygon but tunnels and water that's there only part of the year.

- **The low:** all 87.
- **The coastal:** 40 of the 846, picked by a hash of their codes.
- **The typed-in:** Boston and Kennedy, the two of the six by the sea. They're for information.

**My predictions:**

1. **At the low airports, half of the ground called water is land on the map.** At Amsterdam, Rotterdam and Lelystad it's 95% or more.
2. **At the coastal ones it's 10% or less,** and at least 80% of that lies within 200 m of the map's water, where the elevation and the shoreline disagree.
3. **At the 14 Canadian airports,** most of it is land.
4. **The other way round is common:** over a tenth of the map's water at the coastal airports is grass to the tires, being lakes, rivers and tidal water a little over 0 m.

**What each would mean.** If 1 comes out under 10%, the rule is mostly right and isn't worth changing. If 2 comes out over 25%, the fault is at far more airports than the 87. If 4 holds, turning the map's water into water everywhere is a separate and larger change, and I'd leave it out of this one.

### The first measurement, as run

`m8-runs/low-ground/run-1.txt`, committed before I read it (`e8f6574d`).

| | Airports | Called water, km² | Of it, land on the map | Of that, in the airport's own field | Grass on the map's water, km² |
| --- | --- | --- | --- | --- | --- |
| **The low** | 87 | 2,191 | **72%** (1,583 km²) | 58 km², at 42 airports | 105 |
| **The coastal** | 40 | 592 | **12%** (72 km²) | 8 km², at 11 airports | 188 |
| **The typed-in** | 2 | 37 | 1% | None | 35 |

- **Prediction 1 fails low:** I said half and it's 72%. Amsterdam is at 92%, Rotterdam at 90% and Lelystad at 98%, where I'd said 95% at all three.
- **Prediction 2 fails on both parts.** It's 12% and not 10%, and 47% of it lies within 200 m of the map's water, not 80%. So most of it isn't a shoreline in dispute. At Izumo, Saga and Singapore it's low land well inside the coast.
- **Prediction 3 just fails:** 49% at the 14 Canadian airports. They stand among lakes and on the sea.
- **Prediction 4 holds:** 27% of the map's water at the coastal airports is grass to the tires. That stays out of this item.
- **Seasonal water hardly matters:** about 1.6 km² in all, two thirds of it at Bovanenkovo.

**Two faults of mine in it.** The filter that wrote the file dropped the totals, so I've added them from the same run's output. And **the 40 coastal airports aren't a fair pick:** the hash puts codes that start alike together, so 11 are in Japan and seven in Brazil. It needs a second pick.

## The second measurement, planned before it's run

1. **Another 40 coastal airports,** none of the first, by a hash that mixes.
2. **A second opinion on the map: ESA WorldCover,** which the game already uses for the look of the ground. It's a satellite's map of 2021, and shares nothing with OpenStreetMap. **Where the surface says water, the map says land and WorldCover says water, the map may have missed real water.** That's what a rule built on the map would get wrong, so it's the number that matters.

**My predictions:**

5. **At the new 40, 3 to 15% of the ground called water is land,** and a fifth to a half of the airports have over 0.05 km² of it.
6. **WorldCover calls 3% or less of the ground that would turn to grass water,** at the low airports and at both coastal picks.
7. **1% or less is its water over 50 m from any the map draws.** That's a missed pond or a missed bay, and not two shorelines a few meters apart.

**What each would mean.** If 5 comes out over 25%, this is a fault of the whole coast. If 6 or 7 fails, the map can't be trusted alone, and the rule needs WorldCover's word as well or has to stay inside the airport's field.

### The second measurement, as run

`m8-runs/low-ground/run-2.txt`, committed before I read it (`9b552206`). The first three rows repeat run 1's airports.

| | Called water, km² | Land on the map | Of that land, WorldCover says water | Of that land, its water over 50 m from the map's |
| --- | --- | --- | --- | --- |
| **The low, 87** | 2,191 | 72% | 1.7% | 0.9% (14.7 km²) |
| **The first coastal, 40** | 592 | 12% | **8.9%** | **7.1%** (5.1 km²) |
| **The second coastal, 40** | 442 | 5.5% (24 km²) | **11.3%** | **9.0%** (2.2 km²) |

- **Prediction 5 holds:** 5.5%, and 17 of the 40 have over 0.05 km² of dry land called water. So it isn't only the 87.
- **Predictions 6 and 7 hold at the low airports and fail at both coastal picks.** I said 3% and 1%.
- **By what I wrote before the run, the map can't be trusted alone.**

**Where the map misses it.** Seven airports of the 167 make up 58% of it. Singapore has the most, 4.2 km², then Machala in Ecuador with 3.1 km². I haven't looked at pictures of them. My guess is shrimp and fish ponds at Machala, and in Singapore land that was still being filled in 2021, where the map would be the newer of the two.

**The other way, the two agree:** where the surface and the map both say water, WorldCover says so too on 96 to 100% of it.

## The rule I'd have proposed (stopped, not to be built)

1. **Two maps are asked, and either one keeps it water.** Ground that today's rule calls water is grass where the map draws no water **and** WorldCover's class isn't water. Seasonal water and tunnels count as no water, as in the drawn scenery.
2. **It only ever turns water into grass.** Lakes above 0 m stay grass to the tires, as today. No height changes, and nothing is drawn differently.
3. **It holds in the area whose tiles are already fetched for the taxiways,** the runways' box and 1,500 m round it, out to whole tiles. Outside that, today's rule.
4. **It's set before the flight starts, with the taxiways, or not at all.** If a tile of either map is missing, the flight has today's rule for its whole length. Ground never changes under a rolling airplane.
5. **It doesn't need the taxiway layout.** 17 of the 169 airports measured got no layout from the map, mostly for want of a taxiway on it, and they need it as much.
6. **The surface's identity takes in both maps' answers,** so a recording replays on the same ground or is refused.
7. **The six typed-in airports are left alone,** with every bit of their surface. At Boston and Kennedy it would change 0.4 km² at most, none of it in the field.

**The other ways I looked at:**

| | For | Against |
| --- | --- | --- |
| **The map alone** | One source, already fetched | Turns real water into grass, by 6 and 7 above |
| **WorldCover alone** | Doesn't change from week to week | It misses 3.5% of the map's water at the low airports |
| **Only inside the airport's mapped field** | The least change, and it's where airplanes taxi and park | It reaches 58 of 1,583 km² at the low airports, and at 45 of the 87 almost nothing. I didn't check why |
| **A lower limit than 0 m** | No data needed | Schiphol lies at −4 m and so does sea floor |

**What stays wrong, and I'd leave for later:**

- **Any other airport you land at.** Its runways aren't in the surface at all, so this isn't only about water. It needs the runways of the airport you're nearing.
- **Fields beyond the area,** as in most of the Netherlands.
- **The far north,** until Claude3's fix lands. It raises that ground, so much less of it should be under 0 m.
- **The sea is touched at its floor,** not at its drawn surface, since contact goes by the elevation.

## Gates, written before any code

**Fresh airports:** the next 40 coastal ones by the second pick's hash, whose tiles I haven't fetched. The 167 above are spent: they're run again and reported, and judge nothing.

| | What must hold | Limit |
| --- | --- | --- |
| **G1** | **Real water stays water.** Every grid point called water today, where either map shows water, is still water | All of them |
| **G2** | Every grid point called water today, in the area, where neither shows any, is grass | All of them |
| **G3** | Everywhere else, and everywhere outside the area, `sample` gives the same bits, and the height and the normal are the same bits at every point | All of them |
| **G4** | A script that shares no code with the game gives the same class at the 40 airports' grid points | 0 differ |
| **G5** | With no map, half a map, or a tile that doesn't decode, the surface and its identity are today's | The same bits |
| **G6** | The six typed-in airports: samples and identities with every tile at hand; the 24 frozen surface cases; the golden corpus | The same bits |
| **G7** | A recording made on the new ground replays to the bit, and is refused with either map's answer changed | Both |
| **G8** | A `sample` on low ground at Amsterdam, the largest area at 63 tiles, on average | 1.5 times today's at most |
| **G9** | How much later a flight starts for WorldCover's tiles, with an empty cache, at five of the 40 | 2 s at most, and never past today's limit |
| **G10** | Both airplanes brake from 40 kt on Schiphol's grass 300 m from a runway | Stop within 1% of the distance on the same grass at +4 m |

**Planted bugs, each of which must fail a gate by itself:** a polygon's holes ignored; a tile's water read one tile over; tunnels counted as water; WorldCover not asked; the map not asked; ground outside the area turned to grass; grass turned to water; one map left out of the identity.

**My predictions:** G1 to G7 pass. G8 comes out at 1.1 to 1.3, since a sample resolves its height five times and asks the maps once. **G9 is the likeliest to fail,** because WorldCover's blocks come by range from one server in Europe. G10 passes, and today's distances on that grass are over three times as long.

**What a failure means.** G1 to G7: the code is wrong, and it doesn't land. G8: an index over each tile's shores, set out before it's run again. G9: the flight doesn't wait for WorldCover, and one that starts without it has today's rule.

**What it would touch:** `surface.rs` and a new file in vfs-world, and `pavement.rs`, `world.rs` and `main.rs` in vfs-app. No physics file, and no fixture.
