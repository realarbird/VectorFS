# Guessed fixtures out of the water: a second reading, at 249 airports

27 December 2026. My review of `3d3d8089`, `fad7d70c` and `5777003f` (`m8-fixtures-and-water.md`, the lead's). **Yes, with nothing that has to be mended.** This keeps what I measured, since the lead's own run had tiles for 33 airports.

**The tiles** are the ones I still had from the low airports' ground and from pictures: 3,724, for the whole area of 249 airports. Nothing new was asked of OpenFreeMap. Bíldudalur isn't among them, LaGuardia and Amsterdam are.

## What holds

- **The lead's own test, W2 to W5, at all 249:** 439 fixtures are as they were to the bit, 45 moved, and 4 found no place. Each guessed fixture that's left is 10 m from water, to the 0.1 m the test's second sum allows, and keeps the older clearances.
- **The skipped shores.** Each of the 1,547 places asked about was also judged by every edge, counting to the west and not the east: 846 wet and 701 dry, the same every time.
- **Six planted faults, all caught** by the quick tests: the box as wide as the 10 m alone, a run skipped if it's west of the footprint's east side, the shores counted once and not in turn, near shores asked about to the west only, a run skipped if it's north of the middle, and the first piece of water only.
- **`seen()`** is `water_rings`' old filter, term for term.
- **A polygon with a ring far out of its tile** can't come from the decoder. It refuses the whole tile at the same 16 extents, and a ring of under three points too.

## To know

1. **A dry tower can still move, when the windsock does.** The two keep 20 m apart. Say the threshold is displaced so that the windsock stands beside the runway's middle, and there's water from 40 to 151 m out on both sides. The windsock then goes out to 175 m. The tower's dry place at 165 m is now too near it, and it takes the other side. That's right, but W2's words don't allow it. None of the 249 does it.
2. **W4 is a small difference between two large numbers.** Placing takes 31 ms at Amsterdam and 26 at Kennedy without any water, on this machine. The water's part came out as 1.5 to 2.0 ms at the slowest in five whole runs of five, so the gate passes here too. Asked ten times more at Amsterdam alone it gave 0 to 2.2 ms, over the 2 ms twice.
3. **The change in how W4 is timed didn't make it pass.** At Amsterdam, the middle of five, in two runs: with the borrowed water the old way of timing gave 1.5 and 0.1 ms and the new way 1.4 and 1.0. With the copies it was 3.8 and 4.7 the old way, 2.4 and 1.7 the new. So the copies were the cost.
4. **Taking the water out of the tiles isn't in W4.** It's done as each tile comes, 2.6 ms for Amsterdam's 63 together. The buildings' part of that is 22 ms, and was there before.
5. **`mesh.rs` has the rule three more times,** word for word. So there isn't one rule yet, though they agree.

## What moved

| Airport | | From water before | Now |
| --- | --- | --- | --- |
| 1AA1 | windsock | in it | 20.6 m |
| AE-0003 | windsock | in it | 12.5 m |
| CYBB | tower | 6.0 m | 171.9 m |
| CYCB | tower | in it | 109.4 m |
| CYEK | tower | in it | 26.4 m |
| CYPC | windsock | in it | 73.5 m |
| CYPC | tower | in it | 98.4 m |
| CYUB | windsock | 0.6 m | 15.3 m |
| CYUX | tower | in it | 246.7 m |
| CYYH | tower | in it | 33.9 m |
| EHAM | tower | in it | 118.3 m |
| ESNK | tower | in it | 220.8 m |
| FR-0821 | windsock | in it | 151.4 m |
| KLGA | tower | in it | 376.9 m |
| KOTH | tower | in it | 438.2 m |
| LGKR | tower | in it | 45.4 m |
| LIMJ | tower | in it | 104.3 m |
| MMPD | tower | in it | 119.6 m |
| NC12 | windsock | in it | 126.0 m |
| NTAR | tower | 5.1 m | 331.4 m |
| NTGJ | windsock | in it | 23.3 m |
| NTGY | windsock | in it | 26.8 m |
| NTTP | windsock | in it | 14.6 m |
| NZAA | tower | in it | 404.0 m |
| OINR | tower | 7.8 m | 333.5 m |
| OMAS | tower | in it | 343.7 m |
| PAEE | tower | in it | 66.2 m |
| RJBB | tower | 6.0 m | 412.0 m |
| RJBE | tower | in it | 475.4 m |
| RJBK | tower | in it | 34.2 m |
| RJFR | tower | 3.7 m | 408.4 m |
| RJFS | tower | in it | 15.4 m |
| RJFU | tower | in it | 26.6 m |
| RJKA | tower | in it | 329.7 m |
| RJKN | tower | in it | 86.7 m |
| RKJM | windsock | in it | 44.3 m |
| RKJM | tower | in it | 78.1 m |
| SBRJ | tower | 5.6 m | 348.6 m |
| SESA | tower | in it | 292.6 m |
| TFFG | windsock | 2.4 m | 25.1 m |
| TFFM | tower | in it | 127.8 m |
| TVSC | windsock | in it | 49.7 m |
| TVSC | tower | in it | 17.6 m |
| UHMP | tower | in it | 33.9 m |
| ZGSZ | tower | 3.7 m | 21.1 m |

**Without, now:** NTGJ's tower, PHHF's windsock, RPMG's windsock, RPMG's tower.

**9 airports have part of a runway's own line in the water by the tiles** (of 21 places along it): 1AA1 (21), PHHF (21), RPMG (21), 65LA (16), CYPC (13), NTGY (13), 12NC (11), NTKK (9), CYUT (4). Either the runway's position or the water is off there. I haven't looked which, and it isn't this change's doing.
