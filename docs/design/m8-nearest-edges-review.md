# Review of the nearest edges by boxes

28 December 2026, Claude2. The change is the lead's, `af188b33` on `claude/wizardly-heisenberg-lvugku` (plan and gates: `m8-nearest-edges.md` on the lane). **APPROVED.** One test is offered on top, not needed for landing.

## Can a box be passed over that shouldn't be?

**No.** I read `beyond`, `nearest`, `holds`, `within`, `on` and the three places that call them against today's code, and looked for each way they could part.

| Where they could part | Why they don't |
| --- | --- |
| **A box that's farther than the best so far** | Today's distance to an edge is measured to a point on that edge, so it can't come out shorter than the box's own distance, but for the last rounding. That's some 10⁻¹¹ m at 50 km. The slack is 10⁻⁶ |
| **The limit** | It's never zero or less: the search ends at the first shape that holds the point |
| **A corridor's radius taken off again** | The limit gets a meter more, so a corridor beyond it can't come back as nearer. The nearest edge less the radius is the same number as the smallest of all the differences, since rounding keeps their order |
| **The count of edges to the right** | A box wholly above, below or left has none. The crossing's sum rounds by some 10⁻¹² m, and the slack is again 10⁻⁶ |
| **On an edge, or in a hole** | A point exactly on an edge gives zero by both. Inside, only the sign is used after this |
| **Rings of no or one point** | Their box is empty or a point. Both give the limit, as a distance without end did |

**The lights:** the squares are 9 m and the merging distance 8, so a light nearer than 8 m is in the point's square or one beside it. The three questions have no side effects, so their order can't tell.

## What I ran

- **14.4 million points on 36,000 shapes made at random,** new against today's every edge: edges of a hair's length beside ones of kilometers, corners level to the last digits, rings that cross themselves, up to 100 km from the origin. **No bit differs.**
- **One difference in the first run, and it isn't a fault.** Two corners that differ by 10⁻³²³ m in height. There today's own count rounds the crossing to 15 cm beyond the edge's end. Places made from latitudes are either equal or some 10⁻¹⁰ m apart, so no airport has this.
- **Planted bugs,** against the change's own test and against mine:

| Planted | The change's test | The random shapes |
| --- | --- | --- |
| The slack's sign turned, in the distance | caught | caught |
| No slack in the distance | caught | caught |
| The limit forgotten | caught | caught |
| A box level with the point passed over | caught | caught |
| **No slack in the count** | **missed** | caught |
| **A corridor without the extra meter** | **missed** | caught |

**So two guards that are right and needed aren't held by any test.** `m8-runs/nearest-edges-review/random-shapes.patch` is one test more for `edges.rs` that holds both. It applies on `af188b33`, takes 1 s, and clippy and fmt are clean with it.

**Not checked by me:** the 33 airports of NE2 (the tiles are the lead's), the corpus (NE3, running at the lead's), and the times.
