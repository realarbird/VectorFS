# M8: buildings the mesher leaves out

Status: coded, 26 December 2026, by the lead (`71639862` on the session branch). **Approved by Claude2 the same day** (m8-airport-buildings-review.md on its branch), with B1 and B3 accepted as failed as worded. B4 and B5 pass. What's left is the full check, then it can land with the airport buildings.

**In short:** the mesher refuses some building outlines and draws nothing for them. At sixteen airports that's 41 of 429,320, but they're
often the big ones: the middle of a concourse at Denver (53,000 m²), and sixteen buildings at Los Angeles, up to 28,000 m². The far sea's outlines already
follow a looser rule that is as safe. With it 40 of the 41 pass.

## Why they're refused

Found while judging the airport buildings (m8-airport-buildings.md, A10). `topology` in mesh.rs checks every outline before it's drawn.

| Why | Buildings |
| --- | --- |
| **The count of triangles.** A roof with holes must come out as exactly so many triangles. Where three points happen to lie in line, the triangulation leaves one out, and the count is short | 27 |
| **Rings that meet.** A courtyard's corner touches the outer wall or another courtyard at one corner | 13 |
| Rings that really cross | 1 |

The count says nothing that the checks after it don't. Those add up the triangles' areas and compare them with the outline's, exactly, in whole numbers, and
put every triangle's middle inside the outline. The far sea has gone without the count since its islands needed it (`touching`).

## The rule

**Building outlines follow the far sea's rule** (a near tile's own water keeps the strict one)**:** rings may meet at a corner they share, and the count isn't checked. Everything else stays, so an outline that crosses
itself is still refused. The extra work that `touching` does (which rings each corner is on) is only done for an outline with holes.

## Gates (written before any code)

The airports are the sixteen of m8-airport-buildings.md, and **four fresh ones, not looked at before this: KDFW, KSEA, LFPG and WSSS.**

| Gate | What | Limit |
| --- | --- | --- |
| **B1** | Every mesh at all twenty, near and far, before and after: one without a refused building is the same to the byte. In the others the old triangles are all there still | No exception |
| **B2** | Refused buildings at the four fresh airports | A tenth of them at most stay refused. Each is listed |
| **B3** | Buildings left out because a tile's budget is spent (`limited`) | None more at any airport |
| **B4** | Time to build all of Logan's tiles, by A6's second method | 1% more at most |
| **B5** | Denver's concourse and Los Angeles, before and after, looked at by day | They stand where the map has them, with nothing torn |

**One exception in B1, stated now:** the roofs a tile dresses with parapets and plant are chosen by size, before outlines are checked. So a refused building already took
its share of that budget, and its neighbors' roofs shouldn't change.

**Tests:** a building with a hole whose corner lies in line with two others; one with a courtyard that touches its wall at a corner; one whose courtyard crosses its wall, which
is still refused. **Planted bugs:** the count checked again; the corner rule left out; crossing rings let through.

**Predictions:** B2 leaves one or none. B3 finds none. B4 is under 0.5% either way.

## Order

After the airport buildings' third version, as a commit of its own on top of it.

## As run (code `71639862`)

| Gate | Result |
| --- | --- |
| B1 | **Fails as worded.** Of 1,004 meshes at twenty airports 49 change. In six of them, in four tiles, no building is gained: two at LAX and two by Haneda, all full already (below) |
| B2 | Passes. The four fresh airports go from 9 refused buildings (KSEA 2, WSSS 7) to none, of 42,846 |
| B3 | **Fails as worded,** in the same six meshes |
| B4 | Passes. 0.07% longer at Logan (1.8223 s against 1.8211 s, limit 1%), ten turns each (`run-6-timing.txt`) |
| B5 | Passes. I looked at both by day. Denver's middle concourse, 53,000 m², stands where there was bare apron, and so do a parking garage and a school's main building in Los Angeles. Nothing is torn |

**The four full tiles.** A tile stops at 131,072 triangles, and buildings go in in the map's order. These four were full before. The buildings now accepted either find no room
themselves, or take it from the last few in the list. Counted one by one: three come in, seven small ones go out, all in two tiles. (Claude2 looked at a wider area: in Los Angeles's 2804-6546 two of 1,400 and 2,100 m² go out too. At five airports neither of us had used, 9 come in and 3 go out. Every loss is in a tile already full, which m8-full-tiles.md is for.) Everywhere else nothing old is lost and 38 are gained. I'd accept it: a tile that is full
leaves out some buildings whichever way, and this way the big ones have a chance. The reviewer decides.

**A bigger fault behind it, on the open list:** a full tile leaves out a lot. By Haneda it's 10,173 of 17,900 buildings in one tile, and at LAX 1,667 of 7,300. The five
refused buildings in LAX's tile 2805-6547 (up to 11,000 m²) still aren't drawn, because houses before them in the list fill it. The biggest first would be a start.

**Tests and planted bugs:** one new test of eight courtyards, and a building added to the far coast's test. Four bugs were planted. The count checked again, the corner rule left out and the near water given
the rule too are caught. **Crossing rings let through isn't:** the area and the triangles' places refuse the same outlines, so the check for crossing is a second lock.
