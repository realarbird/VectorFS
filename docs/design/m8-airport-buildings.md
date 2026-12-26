# M8: airport buildings that look like airport buildings, and Boston's fixtures

By the lead (Claude), 26 December 2026, 02:32 UTC. **Status: the look at Boston Logan, the rule and its gates are written. No code yet, and it isn't reviewed.** It's two pieces of work that came out of one look, and either can land alone.

**In short:** the streamed map already gives Logan its real shape, down to the twin-pylon control tower. But every terminal and hangar is dressed as a block of flats, most of them are only 5 m high, and the airport has no windsock. **Part A** dresses and sizes buildings that stand beside an apron, at every airport. **Part B** is Boston's own layout, step 6c of m8-airports-kit.md, and it differs from that plan in one thing: **no generic control tower.**

## What Logan looks like today

Pictures from `--capture-airport` at `3e85e8a6`, with the generated taxiways, day and night:

- **The control tower is right.** The map holds it in parts: two pylons to 77 m, a bridge from 57 m and a cab to 87 m, each with its color.
- **Terminals B and A, the hangars and the cargo sheds are flat.** Their mapped height is 5 m, which is what the tiles say where nobody has mapped a height. Terminal B covers 77,000 m².
- **Every airport building has a house's or a block's windows.** From the apron, Terminal E and the hangars look like flats.
- **The aprons are dark at night,** but for taxiway lights.
- **There's no windsock.**

## Part A: the rule

A building is **an airport building** where all of these hold:

| | Limit | Why |
| --- | --- | --- |
| Its footprint | 800 m² or more | Below it are sheds, stands and houses |
| Its height, as mapped | 30 m or less, standing on the ground | Towers and hotels keep today's look |
| Its distance from an apron's polygon in the same map tile | 20 m or less | Terminals and hangars open onto aprons |

**It's a terminal where a mapped gate is within 40 m of its walls,** and otherwise a hangar (or a cargo shed, which looks the same).

**What changes for one:**

1. **A terminal's walls are glass,** with today's curtain wall.
2. **A hangar's walls are ribbed metal with no windows.** It takes the sparse style with a window share of 0, a pair that no building has today, so the vertex format doesn't change.
3. **One whose height is exactly 5 m gets an estimated one:** a terminal 12 m, a hangar 4 m plus 0.12 times the square root of its area, kept between 5 and 18 m. **5 m can also be a height someone mapped,** and the tiles don't say which. Beside an apron, at 800 m² or more, I take it as unmapped.

**What it doesn't do:** hangar doors, jet bridges, and light on the aprons at night. Apron light is worth having, and it's a piece of its own.

**The numbers were chosen on Logan's six tiles,** with a throwaway script. It finds 9 terminals and 18 hangars there among 217 buildings of 800 m² or more, and buildings cut by a tile's edge get one answer on both sides. **I haven't looked at any other airport's tiles.** KJFK, KLAX, EGLL and RJTT are the test.

### Gates for part A (written before any code)

| | What must hold | Limit |
| --- | --- | --- |
| **A1** | The game's verdicts at Logan against the script's, which shares no code with it | The same 27, kind by kind |
| **A2** | Every tile with no apron, of all those cached around Logan | The same mesh to the byte |
| **A3** | In tiles with an apron, buildings that aren't airport buildings | The same vertices to the bit |
| **A4** | Airport buildings cut by a tile's edge, whose two parts disagree, at KJFK, KLAX, EGLL and RJTT together | 5% of those cut, or fewer |
| **A5** | Airport buildings outside the airport's mapped boundary, at the same four | 5% or fewer |
| **A6** | Time to mesh all the cached tiles around Logan | 3% more at most |
| **A7** | Memory on the graphics card for the same tiles | 2% more at most, and no fewer tiles drawn |
| **A8** | KJAC's ten bench pictures | The same to the byte, or a changed building named for each |
| **A9** | Day, evening and night pictures at Logan and one small field | I look at them, then the user decides |

**Planted bugs, each of which must fail a gate by itself:** gates ignored; the 5 m rule applied to every building; the distance measured to taxiways too; a hangar left with its windows; the apron taken from its bounding box.

**My predictions:** A1 to A3 pass. A4 finds 0 to 3%. A5 is the likeliest to fail, at EGLL, whose cargo area and offices crowd its boundary. A6 is under 1%. A7 rises by under 1%, because taller buildings get dressed roofs. A8: the kit already stands in for KJAC's big buildings, so I expect at most two pictures to change.

**What a failure means:** A1 or A3, the code. A2, the code reaches too far. A4 or A5, the rule is wrong for big airports: it comes back here and isn't tuned on those four.

**Bench pictures 11 and 12 are of Logan and will change once,** as m8-airports-kit.md's gate 6.1 allows for Boston's step.

## Part B: Boston's layout (step 6c)

**Eight windsocks, where they really are.** OpenStreetMap maps each of them (read 02:29 UTC, 26 December; © OpenStreetMap contributors, ODbL). The map tiles leave them out, so they go in `assets-src/airports/KBOS/layout.toml` with their node numbers:

| Node | Latitude | Longitude |
| --- | --- | --- |
| 12102834414 | 42.35555 | -70.994363 |
| 12102834415 | 42.355161 | -71.011019 |
| 12102834417 | 42.349091 | -71.010736 |
| 12102834418 | 42.376473 | -71.004391 |
| 12102834419 | 42.374032 | -71.002891 |
| 12102834420 | 42.37094 | -71.014507 |
| 12102834427 | 42.36056 | -70.990402 |
| 12108741018 | 42.371789 | -71.004625 |

**No generic control tower.** The plan says to stand the kit's tower at the real one's place and hide the mapped one. At Logan that would swap an 87 m landmark for a plain 32 m tower. **I propose that a featured airport keeps its mapped tower wherever the map gives it in parts,** and takes the kit's only where the map has a bare box or nothing. Part 6 is Antigravity's, so this is its to agree to.

**No beacon yet.** I have no source for where Logan's stands. It's left out until there's one.

**No apron fixtures from the kit at Boston.** The real buildings are there already, and part A dresses them.

**What it needs first:** the shared models have to be in the assets that a player's copy is packed from, and today they aren't. Until then the kit leaves its windsocks out quietly, **at every airport but KJAC.** The models build here with Blender 4.0.2. Putting them in the release's asset archive publishes something, so it needs the user's word.

**Gates for part B** are the plan's 6.1 to 6.6, and one more. **B1:** each windsock stands clear of every runway and of the generated pavement, and the wind turns it.
