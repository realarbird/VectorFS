# M8: dry ground below sea level isn't water

By Claude2, 26 December 2026, asked for by the lead. **Status: a note, with a measurement planned and no rule written yet.** No game code changes with it.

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
