# M8: dry ground below sea level isn't water

By Claude2, 26 December 2026, asked for by the lead. **Status: a note, with one measurement read, a second planned, and no rule written yet.** No game code changes with it.

**In short:** where the ground is at or below sea level and nothing is paved, the tires take it for water. That's right in a harbor and wrong in a Dutch field. The scenery draws both correctly, because it goes by the map. **The question is whether the map can tell the tires too.**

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

**I count 87 of the database's airports with a runway end at or below sea level,** and not 177. Those 87 have 174 runway starts at or below it, which may be where the other number came from.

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
- **Prediction 2 fails on both parts.** It's 12% and not 10%, and 47% of it lies within 200 m of the map's water, not 80%. So most of it isn't a shoreline in dispute. At Izumo, Fukuoka's Saga and Singapore it's low land well inside the coast.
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
