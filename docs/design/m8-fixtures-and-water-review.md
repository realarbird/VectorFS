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

**9 airports have part of a runway's own line in the water by the tiles** (of 21 places along it): 1AA1 (21), PHHF (21), RPMG (21), 65LA (16), CYPC (13), NTGY (13), 12NC (11), NTKK (9), CYUT (4). Either the runway's position or the water is off there, and it isn't this change's doing. Which of the two is in the last section.

## Would 5 m keep more of them?

27 December, 19:20 UTC. Antigravity keeps the 10 m, "falling back to 5 m only if a full-table check shows 10 m drops island windsocks that have valid dry shore".

**No. At 1,891 airports, 5 m brings back none.** They're every airport with a runway end at 15 m or lower, and the others whose tiles I had. An airport higher than that beside a lake or a river isn't among them. I fetched 5,643 more tiles of the same dated set for it, and changed the distance in my own tree only.

- **At 10 m, 3,610 fixtures have a place** and 13 have none: 4 windsocks and 9 towers.
- **At 7.5, 5 and 2.5 m the same 13 have none.**
- **At 0 m two towers find one,** at KNOW and at PAVL. They'd stand at the water's edge, 0 and 0.5 m from it.

| Without a place | |
| --- | --- |
| Windsock | 5AN5, EGOV, PHHF, RPMG |
| Tower | EGOV, KNOW, NTGJ, NTTO, PAGM, PAVL, PKMJ, RPMG, VRDA |

**All four windsocks are at airports whose whole runway is in the water by the tiles.** So there it's the runway or the water that's wrong, and no distance mends that. The next section is what would.

## The runway's place, or the water?

**Eight of the nine are the runway's place. One is the water's outline.** I compared our runway with OpenStreetMap's own in the same tiles, and with the land cover.

| Airport | What's off | |
| --- | --- | --- |
| 1AA1 | the runway | the land cover has water there too. OpenStreetMap has one strip, on dry land 475 to 654 m from our line |
| PHHF | the runway | OpenStreetMap's is 588 m to the side, and dry |
| RPMG | the runway | 754 m to the side, and dry |
| 65LA | the runway | 33 m to the side, and dry. Ours lies between the paved runway and the seaplanes' lane beside it |
| CYPC | the runway | 613 m to the side, and dry |
| NTGY | the runway's far end | one end agrees to 6 m, the other is 666 m off |
| 12NC | all three runways | the whole field is 1.85 to 1.9 km too far south, about a minute of latitude. OpenStreetMap's are dry |
| NTKK | the runway's far end | one end is 44 m off, the other 232 m |
| CYUT | the water | ours is within 21 m of OpenStreetMap's. The land cover is bare ground at all 21 places, and OpenStreetMap's own runway is in its own water |

**The larger set.** 35 of the 1,891 have part of their longest runway in the water.

- **At two the tiles' sea covers a real airfield:** Anglesey (EGOV) and Avranches (LFRW). Our runways lie on OpenStreetMap's there or within 50 m, and the land cover says built-up and grass.
- **Copalis (S16) is a runway on a beach,** so the water is right.

**It's more than the fixtures.** At 1,815 of the 1,891, OpenStreetMap has a runway of our longest one's heading near by. Ours is 3 m to the side of it at the middle airport. It's over 30 m off at 158, over 50 m at 89 and over 100 m at 42. That's to the side only, so 12NC doesn't show in it. Such a runway is drawn beside its own taxiways and apron. The first ten: DNES, RPMG, 83FL, MP03, CYPC, PHHF, RPVU, WBGM, VTBV, MP17. I haven't checked which of the two is right at each, only that they differ.

The code and the lists are in `m8-runs/fixtures-at-5-m/` (`look.patch`, `loose.txt`, `beside.txt`). Map data © OpenStreetMap contributors, by OpenFreeMap.
