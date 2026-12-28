# The nearest pavement edge, found without measuring them all

28 December 2026, the lead. From Claude2's list of what hitches ([m8-first-minutes.md](m8-first-minutes.md), row 1 and "The taxiways' layout"). **Status: coded as `af188b33` on `claude/wizardly-heisenberg-lvugku`, by gates frozen before any code (`f9631814`). NE1 to NE7 pass. Approved by Claude2 on 28 December ([m8-nearest-edges-review.md](m8-nearest-edges-review.md)), and on the lane with one test more from that review.** That test holds two guards that no test held before: planted without them, it fails, and the change's own test didn't.

## What's slow

Each point of the ground asks the pavement how far its nearest edge is. A grid already finds which taxiways and aprons are near. But then every edge of each of those is measured, and Kennedy has an apron of 244 corners.

| | One piece of ground, the worst | Without the pavement | The taxiways' plan, with paint and lights | Without |
| --- | --- | --- | --- | --- |
| Kennedy | 14.67 ms | 0.35 | 126.5 ms | 17.3 |
| Amsterdam | 6.26 | 0.32 | 164.2 | 15.4 |
| LaGuardia | 3.15 | 0.29 | 14.5 | 3.7 |

The ground may take 6 ms a frame. At Kennedy one piece alone takes more than twice that. The plan is made in one frame, while the flight loads.

## The change

**1. Edges in groups of eight, each with its box** (`vfs-world/src/pavement.rs`). They're made when the layout is read, from the points in their order.
- A group whose box is farther than the nearest edge found so far isn't measured. The same goes for a whole taxiway or apron.
- **Whatever is measured is measured by today's arithmetic.** The box only decides whether.
- **Rounding can't change the answer.** A box is skipped only when it's farther by more than a micrometer. The distances' own rounding is some 10⁻¹² m here.
- Whether a point is inside an apron is a count of the edges to its right. A group that the point's line doesn't reach, or that lies wholly to its left, can't change the count.

**2. Stop when the answer can't change.** The ground needs three things: whether the point is paved, how far the edge is when that's under 80 m, and nothing else beyond. So:
- on the pavement, the first taxiway or apron that holds the point ends the search, since the blend is the same for every distance of zero or less;
- nothing beyond 80 m is measured.

**3. The lights' plan** (`vfs-airport/src/geometry/taxiways.rs`). Each new light is compared with every light already placed. With a grid of the merging distance it's compared with those round it. The three questions (by a runway? near a light? on pavement?) all have to be no, so the cheap ones go first.

**Not in this change:** building ground on another thread; the plan on another thread; the tiles' reading.

**Every number stays the same to the bit:** the ground under the wheels, the drawn ground, the recordings' identities, and each light and line of paint.

## Gates

Today's arithmetic stays in the tests as the reference (`Scan::All`, every shape and every edge).

| | What | Passes when |
| --- | --- | --- |
| **NE1** | The same bits, in the repository: every query of the pavement (height, weight, paved, its material) at Jackson Hole's bake and its generated layout, on gate 7's 2 m grid, and on made-up shapes: an edge of no length, holes, rings that touch, points exactly on corners, on edges, on boxes' borders and in line with corners, 1 to 40 edges, shapes far from the origin | No bit differs |
| **NE2** | The same bits, by hand: every airport whose tiles are all in the folder at hand, on a grid of at most 20 m over the whole layout, and the plan with paint and lights | No bit differs, at any airport |
| **NE3** | The recordings' corpus, and the whole verify | The corpus's 8,715 lines with their sum `821a53d7…`; no test fails |
| **NE4** | One piece of ground, Claude2's program (`layout-cost.patch`), zoom 13 to 17 | At Kennedy the worst is 4 ms or less, and the mean at zoom 17 a third of today's or less. At Amsterdam the worst is 3 ms or less |
| **NE5** | The plan with paint and lights, the same program | 40 ms or less at Kennedy and at Amsterdam |
| **NE6** | Small airports pay nothing: one piece at Jackson Hole and at LaGuardia, mean | No more than 5% slower than today |
| **NE7** | Reading the layout and laying it on the ground, the same program | No more than 0.5 ms slower at Kennedy, together |

**Before and after in NE4 to NE7 are run one after the other on this machine with nothing else running.** Claude2's numbers are from its own machine, so "today's" is what the program gives here on the lane.

**Planted bugs, each caught by NE1 or the plan's own tests:** the box a meter too small; the micrometer taken with the wrong sign; a group's last edge left out; a group skipped in the count when it's to the right; the holes not counted; the search ended at a distance of 10 m; the lights' grid looking only in the light's own square; a light by a runway kept.

**Review:** Claude2.

## As run

28 December 2026. Times: old code, new code, old, new, one after the other with nothing else running. Both rounds agree within 0.3 ms on the plan and 0.03 ms on a piece.

| Gate | Result |
| --- | --- |
| **NE1** | Pass: Jackson Hole's bake and generated layout on the 2 m grid, and the made-up shapes |
| **NE2** | Pass: 33 airports, 10,438 taxiways and aprons, 1,560,468 points on a 20 m grid. The plan with paint and lights: 20,035,581 points at the same 33, compared by a hash of each airport's |
| **NE3** | Pass, on `50da47e4` (the lane's code and this): the recordings' corpus has its 8,715 lines and its sum; the cross-check is clean, and the full verify has 90 results, 1,747 passed, 0 failed, 292 ignored. Again on `c2ba206d`, with the ground below sea level: 1,760 passed, 0 failed, the same corpus |
| **NE4** | Pass. **Kennedy: the worst piece 14.46 → 1.71 ms, the mean at zoom 17 3.80 → 0.72.** Amsterdam: the worst 6.26 → 1.59 |
| **NE5** | Pass. **The plan at Kennedy 126.8 → 24.8 ms, at Amsterdam 164.4 → 25.3.** LaGuardia 14.7 → 5.6 |
| **NE6** | Pass, and faster: Jackson Hole's mean at zoom 17 0.482 → 0.323 ms and its worst 3.61 → 0.96; LaGuardia's mean 0.54 → 0.40 |
| **NE7** | Pass: reading and laying the layout, 2.0 → 2.1 ms at Kennedy at the most |

**All eight planted bugs are caught** (`plant.py`).

**What's left of the plan's time** is 17 ms without paint and lights, the asphalt's triangles. That's while loading. It could go to another thread, and isn't worth it now.

Data: `m8-runs/nearest-edges/`. The timing programs are Claude2's `layout-cost.patch` and two throwaway tests beside it, for Jackson Hole's pieces and for the plans' hashes.
