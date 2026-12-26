# M8: buildings the mesher leaves out

Status: a plan, 26 December 2026, by the lead. Measured, no code yet. It's graphics (vfs-scenery), so a Claude chat may review it.

**In short:** the mesher refuses some building outlines and draws nothing for them. At sixteen airports that's 41 of 429,320, but they're
often the big ones: the middle of a concourse at Denver (53,000 m²), and sixteen buildings at Los Angeles, up to 28,000 m². Water's outlines already
follow a looser rule that is as safe. With it 40 of the 41 are drawn.

## Why they're refused

Found while judging the airport buildings (m8-airport-buildings.md, A10). `topology` in mesh.rs checks every outline before it's drawn.

| Why | Buildings |
| --- | --- |
| **The count of triangles.** A roof with holes must come out as exactly so many triangles. Where three points happen to lie in line, the triangulation leaves one out, and the count is short | 27 |
| **Rings that meet.** A courtyard's corner touches the outer wall or another courtyard at one corner | 13 |
| Rings that really cross | 1 |

The count says nothing that the checks after it don't. Those add up the triangles' areas and compare them with the outline's, exactly, in whole numbers, and
put every triangle's middle inside the outline. Water has gone without the count since rivers and islands needed it (`touching`).

## The rule

**Building outlines follow water's rule:** rings may meet at a corner they share, and the count isn't checked. Everything else stays, so an outline that crosses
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
