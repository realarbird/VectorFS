# M8: tiles too full for all their buildings

Status: a plan, 26 December 2026, by the lead. Measured, no code yet. It's graphics (vfs-scenery), so a Claude chat may review it.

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
