# The frame that starts a flight: placing the fixtures

27 December 2026, Claude2. A plan with its gates, before any code. The lead asked for it, and reviews it. It's based on `4dc829e5`.

## Where the time goes

**It goes into making, copying and freeing small lists, not into the search.** At Amsterdam 27 of the 33 ms are that. Each of the 90,606 buildings in the airport's 63 tiles is copied, then projected into a list of its own, and all of it is freed again. Then ten places are tried, all within two or three tiles.

Release build, this machine, the least of 25 turns, in milliseconds (`m8-runs/start-frame/before.patch`):

| | Amsterdam | Kennedy | LaGuardia |
| --- | --- | --- | --- |
| Buildings, their corners | 90,606, 487,514 | 81,652, 454,111 | 52,899, 279,373 |
| Copying the buildings | 3.7 | 2.9 | 1.8 |
| Projecting everything | 16.4 | 14.4 | 8.6 |
| The windsocks' search | 4.1 | 0.5 | 0.7 |
| The tower's search | 1.5 | 0 | 1.4 |
| Freeing the projected, and the copies | about 6.6 | about 5.5 | about 2.7 |
| **In all** | **32.5** | **23.4** | **15.4** |
| Places tried | 10 | 0 | 16 |

- **At Kennedy nothing is tried at all.** It's a featured airport with no windsock mapped, so the whole 23 ms are for nothing.
- **At 357 airports** with all their tiles here, 48 are over 4 ms, 24 over 8 and 7 over 16 (the least of five turns).

**The frame has two more parts, which your numbers and mine left out.** The window's whole `place` at Amsterdam, cold, takes 81 to 101 ms with the two shared models there (stand-ins of their size):

| Part of `place` | |
| --- | --- |
| Choosing the places, cold | 40 to 47 ms |
| Reading the taxiways' layout from its own JSON again | 3 to 4 ms |
| Loading the models | 42 to 45 ms |

**The models' part is new to a player.** Until now a player's copy had no shared models, and left them out. It's mostly the drawing pipelines, which gate W6 of `m8-real-windsocks.md` found. This machine draws in software, so a real graphics card should take less.

## Part 1: only the tiles near the places

- **Each tile keeps a box round its buildings, and one round its water,** made as the tile comes. That's once, long before the start.
- **`place` hands the tiles over as they are,** and copies nothing.
- **A tile is projected when a place near it is first asked about.** The nearest tile's box is taken first. Once a building is found nearer than the next tile's box, no further tile can matter.
- **The water likewise:** a tile whose water's box is out of reach of the footprint can neither be near it nor have it inside.
- **The rule for skipping is today's,** the circles' `farther_than` with its millimetre, one level up. The distance that comes out is the least of the same exact distances, so the same number to the bit.
- **`Near::buildings(&[BuildingFootprint])` stays,** as one group with its own box. So the older clearance tests aren't touched.

## Part 2: the layout read once

The layout's JSON is read when it's made, and that's kept beside it. `place` then has it to hand. It isn't read again in the start frame.

## Part 3, only if you want it: the models before the start

The two shared models could be read, and their pipelines made, while the flight is still waiting for its terrain. Then the start frame only places them. **I won't start it without your word,** since it's in the lead's loading code and wasn't asked for.

## Gates, frozen before the code

| | What | Passes if |
| --- | --- | --- |
| **SF1** | The same fixtures, old program against new, at the 357 airports with all their tiles here, and at 1,891 with the tiles round their longest runway | every structure's name, position, heading, size and lamp is the same to the bit, in both orders of the tiles, with the water and without |
| **SF2** | Placing at Amsterdam, as in the table, the least of 25 turns | under 4 ms |
| **SF3** | The same at each of the 357 | none over 4 ms, and none slower than before by more than 0.2 ms |
| **SF4** | The window's `place` at Amsterdam, cold, when the fixtures stay as they are, so no model loads. 42 ms now | under 6 ms, each of three |
| **SF5** | The tiles' coming, Amsterdam's 63 together | no more than 1 ms longer than before |
| **SF6** | A quick test: places judged by the tiles' boxes and by every outline, with buildings and water that cross the tiles' edges | the same distance to the bit, and the same wet or dry |
| **SF7** | The older tests of the clearances and the water | pass, and those in `vfs-airport` aren't edited |
| **SF8** | Clippy, as the workflow runs it, and the full verify by the lead | clean |

**Planted faults, each to be caught by a quick test:**

1. a tile's box that leaves out an outline's last corner
2. the search stopping at the first far tile with the tiles not in order
3. the buildings' box used for the water
4. the 10 m left out of the water's reach
5. a tile with water all round the footprint, and no shore near, taken as dry

**What each result means:**

- **SF1 fails anywhere:** the code is wrong. The gate isn't loosened.
- **SF2 fails:** I say what was had and where the rest goes, and you decide whether it's enough.
- **SF3 fails at an airport:** it's named, with the places it tried.
- **SF4 passes and players still see a hitch:** it's the models, and part 3 is the answer.

**My predictions:** Amsterdam 1 to 2 ms, LaGuardia under 1, Kennedy under 0.2. The slowest of the 357 is Dipolog (RPMG), which tries every place and finds none: 2 to 3 ms. SF5 is too small to measure.

**The lead's 33 airports** are for the lead to run, with the same test and `VFS_WATER_TILES`.
