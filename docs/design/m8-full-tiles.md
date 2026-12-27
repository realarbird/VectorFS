# M8: tiles too full for all their buildings

Status: coded, 26 December 2026, by the lead (`6c23c8e1` on the session branch, tests in `e3051e50` and `15eab8f1`). It goes to Claude2 for review. It's graphics (vfs-scenery), so a Claude chat may review it.

**In short:** a tile of scenery stops at 131,072 triangles, and its buildings go in in the map's order. In the densest cities that leaves out a third to a half of
the ground that's built on, warehouses of 13,000 m² among it, and all the water, bridges and piers. The fix: build them all, and where they don't fit, drop
the smallest.

## What a pilot meets today

At the sixteen airports of m8-airport-buildings.md, six tiles need more than the cap by a rough count (`run-7-full-tiles.txt`), and the mesher itself fills eight: two at
Kennedy, two at Los Angeles, four by Haneda. 24,811 building outlines are left out there up close.

| Tile | Outlines | Needs, of the cap | Built-on ground left out today | If the smallest went first | Biggest left out, today and then |
| --- | --- | --- | --- | --- | --- |
| KJFK 4832-6162 | 10,797 | 1.08 | 12% | 2% | 10,744 and 21 m² |
| KLAX 2805-6547 | 7,697 | 1.31 | 40% | 11% | 10,652 and 91 m² |
| KLAX 2805-6548 | 7,811 | 1.26 | 34% | 10% | 13,786 and 84 m² |
| RJTT 14551-6457 | 13,900 | 1.45 | 39% | 11% | 7,571 and 46 m² |
| RJTT 14551-6458 | 18,297 | 1.92 | 54% | 23% | 4,148 and 61 m² |

**What comes after the buildings gets nothing.** Bridges, piers and water are built last. In five of these six tiles none is drawn, up close: by Haneda 352 stretches of bridge deck in
three tiles, and all their water. In the sixth, at Kennedy, 2 pieces of water of 210 are.

## The rule

1. **The mesher builds every building,** as if there were room for four times the cap.
2. **If they come to more than the cap less 8,192 triangles, the smallest are dropped until they don't.** Smallest by the ground they stand on, an airport building by
   the whole's (m8-airport-buildings.md). The rest stay in the map's order. 8,192 is the room that roof dressing already leaves for water, bridges and piers.
   **Added while coding, before any gate ran:** a second cap stands behind the first. A tile may have 65,536 corners in all, and 8,000,000 checks of one edge against another, shared by its
   buildings, piers and water. Two of Haneda's tiles have 72,574 and 95,914 corners. The buildings get four times both, and the piers and water both afresh. A new test found it.
3. **A tile that fits isn't touched.** A tile between the two, whose buildings fit and leave less than 8,192, loses some sheds and gets its water back.

Up close and far off the same way.

**What I'd not do:** raise the cap. A tile by Haneda needs twice it, 13 MB of the 96 the scenery may hold. That's a question for the Mac's own timing.

## Gates (written before any code)

The twenty airports of m8-refused-outlines.md, and **four fresh ones by dense cities, not looked at before this: SBSP, RCSS, MMMX and RJOO.**

| Gate | What | Limit |
| --- | --- | --- |
| **C1** | A tile that left nothing out for room and had 8,192 triangles to spare after its buildings: the mesh before and after | The same to the byte |
| **C2** | In a full tile, a building left out for room against every one drawn | None is bigger than one that's drawn |
| **C3** | Water, bridges, piers and quay walls in a full tile, against the same tile with its buildings taken away | The same count of each, quay walls aside, which stand against buildings and are only reported |
| **C4** | Triangles in any mesh | 131,072 at most |
| **C5** | Time: all of Logan's tiles, by A6's second method; and each full tile, before and after | 1% more at Logan; 2.5 times at most for a full tile |
| **C6** | Los Angeles and Haneda before and after, looked at from the air by day | Whole blocks no longer missing, and the water is there |

Reported and judged by nobody: how many buildings over a tile's edge have a half drawn on one side only, before and after.

**Tests:** a tile of small houses with one big hall last and a pond, over the cap; one just under it. **Planted bugs:** the biggest dropped first; no room kept for the water; the drop
done in a tile that fits; an airport building ranked by its own piece.

**Predictions:** C1 to C4 pass. A full tile takes 1.3 to 2.2 times as long. At the fresh airports two to eight tiles are full.

## As run (code `6c23c8e1`)

At the twenty airports and at SBSP, RCSS, MMMX and RJOO (`run-7-full-tiles-judged.txt`):

| Gate | Result |
| --- | --- |
| C1 to C4 | **Pass, no exception.** 26 tiles are full up close. The ground missing its buildings goes from 14.84 to 7.04 km², though more outlines are left out, 111,863 to 153,950: they're the small ones. Of the 26 tiles 23 had none of their water drawn, and now all have all of it |
| C5 | Passes. Logan's tiles take the same time (0.01% less, limit 1%), ten turns each. Of the 26 full tiles the worst takes 2.09 times as long, 226 ms for 108 (limit 2.5), and most under 1.4 (`run-7-timing.txt`, judge8.py) |
| C6 | By Haneda, seen from 90 m up, a whole district of apartment blocks was missing and now stands. Los Angeles looks much the same. **In São Paulo, low over the fullest tile, dozens of tall towers were missing and now stand** (below) |

**My doubt, answered.** In São Paulo everything under about 150 m² goes in the fullest tiles, and I feared bare streets of small houses. The first pictures couldn't tell, as the scenery never settled there for another reason (m8-map-tiles-memory.md). With that fixed, seen from 90 m up over tile 14/6069/9298: most streets of small houses there show as flat ground, before and after alike. A few small houses and sheds go, and the towers come,
up to the horizon. That's the trade, and I think it's right.

**What it costs, not in any gate:** a full tile now holds its water, bridges and all, and the big buildings' tiles far off are fuller. In 96 MiB the graphics card holds 67 of Haneda's 90 tiles where it held 72, and at Los Angeles 50 where it held 51. The farthest go.

**Predictions:** C1 to C4 as I said, and a full tile's time runs from 0.93 to 2.09 times where I'd said 1.3 to 2.2. Of the fresh airports only two have full tiles, São Paulo five and Osaka thirteen, so "two to eight" was wrong for Osaka.

**The tests:** 127 pass in vfs-scenery, with clippy clean. Seven bugs planted one by one are all caught. The first round missed one, the water left with what the buildings leave, so a test was added.

## The review, and a second rule (26 December, written before its code)

**Claude2 approved this, and would choose otherwise on what goes** (`c0a69641` on its branch, m8-runs/full-tiles-review/). By ground alone a slim tower goes before a single-storey shed. By its count from the map, in São Paulo's five fullest tiles 670 parts of 20 m or taller are left out, and 294 of those have
no drawn part that tall within 3 m. By **ground times height** it's 59 and 21, for the same ground left out to half a point. I agree, so the rule changes before the user sees more.

**Rule 2, as it is now:** the smallest by the ground they stand on **times the height of their top.** An airport building's ground is the whole's, as before.

**What the count didn't look at:** the map cuts a tall building into pieces, a podium of 10 m and a tower that starts at 20. By ground the podium always outlasts its tower. By volume the tower can outlast its podium, and would then hang in the air. **So a part that another stands on ranks at least as that one.** *Stands on:* the upper one's box has its
middle in the lower one's box, and it starts higher. On a tie the one that starts higher goes first.

| Gate | What | Limit |
| --- | --- | --- |
| **C1, C3, C4** | As they were, against the code before the full tiles (`71639862`) | As they were |
| **C5** | Each full tile's time, as it was | 2.5 times |
| **C9** | In a full tile, a building left out for room against every one drawn, by the new rank, worked out by the judge from the map | None ranks higher than one that's drawn |
| **C10** | In a full tile, a drawn part that starts above the ground, with something in the map to stand on, all of it left out | None |
| **C11** | São Paulo's five fullest tiles, parts of 20 m or taller left out | 100 at most |
| **C6** | São Paulo and Haneda, low, looked at again | No worse than by ground, and the slim towers there |

C9 replaces C2, which was about ground. **Predictions:** all pass. C11 gives 40 to 90. Without the rule for what stands on what, C10 would find some, and I'll count them.

### As run (26 December, `4c498fc8` and its listing `f50a91b2`)

**Every gate passes.** Runs: m8-runs/airport-buildings/run-10-full-tiles-by-volume.txt (judge10.py) and run-11-timing.txt.

- **C1, C3, C4, C9, C10:** no exception, over the same 24 airports' tiles.
- **C11: 34 parts of 20 m or taller** left out in São Paulo's five fullest tiles, none of them over 73 m. I predicted 40 to 90, from Claude2's count of 59; its count lists what the map says, and the mesher splits and refuses some.
- **C10 without its rule** would have found one part hanging in all 24 airports. So the rule matters little on today's maps, but it's cheap.
- **C5:** the slowest tile takes 2.11 times what it did (228 ms, on the mesher's own thread). By ground it was about the same.
- **C6:** the slim towers are back on São Paulo's skyline. **The price is there too:** in the tiles with many towers more single-storey houses are flat, just the photo's roofs. The ground left out is the same as by ground alone (46% in the fullest tile). I think that's the better picture from the air, and the user decides.
- **Ten planted bugs,** six in the ranking and four in the map tiles' fix, are all caught.

### The second review, and the rule read as it was meant (26 December, `67770c33`)

Claude2 approved `4c498fc8` with one gap to close (`e8f3960f`, m8-runs/full-tiles-review/). A part took the *own* size of what stands on it, not the raised one, so in a stack of three that leans, the base never heard of the top. In a made-up tile with 6,000 such stacks, 6,000 upper parts hang.

**Its fix is taken as it wrote it,** with its test: from the highest start down, each part passes on its size as raised. **On the 24 airports' tiles it changes nothing:** all 48 of the listings and mesh tables are the same files as before, so every result above stands. It costs one more sort, of the raised parts alone.

It also looked at the tie rule (right, the base is the last of its stack to go) and at taking the box's middle for "stands on". What that gets wrong: a tower across two halves of a podium holds up only the half under its middle. It found none in the eleven full tiles it has.
