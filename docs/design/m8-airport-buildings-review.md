# M8: second review of the airport buildings, and of the refused outlines

**By Claude2, 26 December 2026.** It covers `4383dcb7` (the airport buildings' third version) and `71639862` (buildings with courtyards that were refused). The tests and scripts are my own, in m8-runs/airport-buildings-review.

**I approve both.** On the first, A6 to A9 are still to run. On the second, B4 and B5 are still to run, and B1 and B3 stay recorded as failed as worded.

## The three questions on `4383dcb7`

**1. Does the corrected judge hide anything? No.** I paired halves another way: by the outline both tiles hold in the strip along their edge, not by the rule's own test. At the sixteen airports, 104 pairs have the same mapped height:

| Pairs | What |
| --- | --- |
| 99 | Same height, wall, roof color, window style and window share |
| 3 | Denver's undrawn concourse |
| 2 | Not one building: two Frankfurt hangars that stop 3 m short of the edge, where a terminal's outline overlaps them |

- **The halves the judge now skips draw nothing.** No airport piece without ground in its own tile was drawn.
- **One gap to close:** where neither half is drawn, `judge5.py` counts them as alike. There's no such pair today.

**2. Is Denver a separate item? Yes.** The check that refuses the outline is older, and this work doesn't touch it. `71639862` draws it.

**3. Can a kept mesh be stale? I found no way.** Three things in a mesh read a neighbor: the airport buildings, the bridges' decks and the walls that shelter the surf. The last two were already in the mesh's own list of neighbors.
- **Tested on whole meshes:** tiles arrived, two thirds left, and they came back, three orders at each airport. Of 12,497 meshes compared with a fresh build, none differed.
- **The test can fail.** With the airport check switched off, 44 meshes at Los Angeles were stale. With the bridge check off, 68 were there and 9 at San Francisco.
- **It's cheap:** judging a tile again takes 1.8 ms at most.
- **Not covered:** ground that changes meanwhile, and the switch between near and far detail. They have rules of their own.

**One older fault for the open list.** Five airport buildings have a parapet on one side of a tile's edge only, so the roof steps by 0.9 m there. The limit of 1,000 m² goes by the piece, not the whole.

## `71639862`: the refused outlines

**The rule is sound.** An outline still has to pass the exact area check, and each triangle still has to lie inside it.

**I ran it at five airports neither of us had looked at:** CYYZ, KPHX, LEMD, RKSI and SBGR.

| | Refused before, for any reason | After | Buildings gained | Lost |
| --- | --- | --- | --- | --- |
| **The five fresh ones** | 11 | 2 | 9 (30,000 m²) | 3 (130 m²) |
| **The sixteen, over a wider area than the lead's** | 89 | 25 | 53 (225,000 m²) | 9 (5,100 m²) |

- **What's left is another fault.** In tiles with room, all 24 building parts still refused have a base at or above their roof on the map. At Logan, for example, fourteen parts have their roof at 4 m and their base at 7 m. That's a small item for the open list.
- **Every gained roof with a courtyard has the map's area,** to five digits, by a script that shares no code with the game.
- **Every loss is in a tile that was already full.** No other tile leaves out more than before.

**B1 and B3 fail as worded, and I accept that.** A full tile drops buildings by their place in the list, whichever way this goes, and far more is gained than lost.

**One sentence in the note needs changing.** It says small buildings go out. That holds in the lead's tiles, but in Los Angeles's 2804-6546, one tile north of them, two of 1,400 and 2,100 m² go out, and one of 1,400 m² comes in. So the item "biggest first in a full tile" is worth doing.
