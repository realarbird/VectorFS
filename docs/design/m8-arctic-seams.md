# The far north's false walls, where two surveys meet

**Status, 27 December 2026:** a plan, second version, no code. The lead asked for it after finding a wall some 50 m high along the shore at Bíldudalur, and answered the first version with six points (A to F). "The second version" below has their rules and numbers, written before anything was measured by them. It follows [m8-arctic-terrain.md](m8-arctic-terrain.md) and would land after it. It changes drawn terrain and contact heights, so it needs a review, and the user sees pictures first.

**In short:** ArcticDEM ends some meters short of many shores. The strip from there to the water comes from a coarse survey that can stand tens of meters too high, or too low. About one shore tile in nine where surveys mix has such a wall, near some runways too. Taking the step off where the two meet, and fading that out over 200 m, removes most of it.

## What a pilot sees

At Bíldudalur a wall stands just south-west of runway 04, between the hillside and the water. The hillside behind it is at its right height since the geoid came off. The strip in front is EU-DEM's or GMTED2010's, 52 m high where it begins and falling about 2 m a post toward the sea. It's in the game today as well, but there the hillside is 65 m too high, so the two look like one cliff.

## An outside truth

Copernicus GLO-30 is over the sea, covers the far north, and can be read by anyone from AWS. It was used for measuring only: nothing of it goes into the app or the repository. It has 30 m cells, and off Bíldudalur's shore it says 2 m where the wall stands at 47.

## How common it is

**What was counted:** zoom 14 tiles made from ArcticDEM and another survey, with land and water in ESA WorldCover. A "wall" is at least 20 posts of the other survey's land, within 100 m of ArcticDEM's edge and of the water and nearer the water than that edge, over 10 m above ArcticDEM beside it. It's "false" if those posts are also over 10 m above Copernicus.

- WorldCover's shore isn't the drawn one, and its lakes count as water too.
- A seam is only looked for inside a tile, so some walls at a tile's edge aren't counted.

**Over the whole far north:** 200,000 of the 65.7 million tiles that can hold ArcticDEM were picked at random and their headers read. 11,739 are mixed. Of those, 3,000 were looked at.

| | Mixed, with a shore | With a wall | False |
| --- | --- | --- | --- |
| Russia, Asia | 191 | 42 | 38 |
| Greenland | 78 | 36 | 20 |
| Alaska, Yukon and the Aleutians | 92 | 13 | 12 |
| Canada | 321 | 23 | 11 |
| Norway, Sweden, Finland and the Faroes | 57 | 6 | 3 |
| Svalbard | 6 | 2 | 2 |
| Iceland | 7 | 1 | 1 |
| Russia, Europe | 44 | 5 | 1 |
| **All** | **796** | **128** | **88** |

That's some 113,000 tiles in all, give or take a tenth.

**Within 3 km of a runway,** where every mixed tile was looked at: 139 tiles at 44 airports have a false wall.
- The most ground is at Ísafjörður and Sisimiut (9.7 ha each), Ekati (6.1), Skaftafell (5.9) and Tatitlek (5.8). Bíldudalur has 3.8.
- At Ísafjörður, Bíldudalur and Sisimiut it comes within 10 m of a runway's centerline. A runway is laid over the ground at its own height, and I haven't measured how much of the wall that covers.
- With the rule below, 54 of the 139 tiles still have one, and at Ísafjörður 9.7 ha become 1.7. *(That was measured with a 400 m fade.)*

**It isn't only shores, and it isn't only too high.** Of all land of another survey's within 100 m of ArcticDEM's edge, a quarter is over 10 m from Copernicus, as often below as above.

## The rule I'd take

**Where another survey's ground steps from ArcticDEM's, the step comes off,** all of it at the seam and none of it 200 m away.

1. After the geoid is off, at each of the others' posts beside one of ArcticDEM's: the step is the difference in height, less the ground's own slope on both sides.
2. If it's over 10 m, up or down, it's taken off that post.
3. Each other post of that survey within 200 m takes its nearest seam's step, less the further away it is.
4. ArcticDEM's own posts never change.

- **A real sea cliff stays,** since ArcticDEM is itself high at its edge there. The strip below or beyond it meets that edge.
- **It needs no map of water.** So a tile's heights still depend only on what they depend on today, and never on what had loaded.

**Tried in a scratch script,** on the random sample's 715 tiles with such ground. The two numbers were chosen on these:

| Land within 100 m of ArcticDEM's edge | Over 10 m from Copernicus | Over 20 m | On average | Tiles better / worse by over 2 m |
| --- | --- | --- | --- | --- |
| As it is | 25.2% | 12.5% | 15.1 m | |
| Only steps up, over 10 m, fading over 200 m | 21.3% | 10.9% | 14.4 m | 71 / 42 |
| **Both ways, over 10 m, fading over 200 m** | **16.4%** | **7.6%** | **10.6 m** | **158 / 43** |
| Both ways, over 10 m, over 400 m | 16.0% | 7.5% | 10.5 m | 158 / 46 |
| Both ways, over 5 m, over 200 m | 15.2% | 7.5% | 10.0 m | 239 / 54 |
| Never higher than ArcticDEM's edge | 21.4% | 11.0% | 14.1 m | 68 / 29 |

**What it doesn't mend:**
- Some 43 tiles in 715 come out worse. I haven't looked into why. It's the first thing to do before any code.
- Where the other survey is wrong by itself, far from a seam.
- Where ArcticDEM is itself wrong at its edge.

## What it would touch

- `vfs-world/src/arctic.rs`, where a mixed tile's posts are chosen. Nothing outside the two regions, and no tile that isn't mixed.
- **Across a tile's edge** the nearest seam can be in the next tile. A tile already waits for its four neighbors, so their seams are there to be used. At a corner the diagonal one isn't, and that needs an answer.
- **Replay identities** at places on mixed tiles change, as they do with the terrain it follows. If both land together, that happens once.
- **Its cost** counts against the terrain's gate 9, 8 ms a tile.

## Gates I'd freeze, once the plan is agreed

1. **Nothing else moves:** a tile that isn't mixed, or is outside the two regions, is the same to the bit. So is every post of ArcticDEM's.
2. **Made by hand:** a shore with a strip 45 m too high, one 30 m too low, a real cliff of 60 m, and a hillside with no step. The first two come within 5 m of the ground they're made from, and the last two don't change.
3. **By Copernicus,** on a new random sample that chose nothing: at most 18% of the land within 100 m of an edge over 10 m off, where it's 25% now, and at least three tiles better for each one worse.
4. **The runways:** at the 44 airports, false walls within 3 km of a runway cover at most a third of the ground they cover now.
5. **Bíldudalur's wall** is gone in the lead's view, and in a picture for the user.
6. **Edges between tiles** agree as well as today, by the terrain's own gate 4.
7. The terrain's other gates, its time among them, and the full verify.

## The lead's answers, 27 December

It's worth it, it lands after the terrain, and it works both ways, unless the "below" side makes most of the 43 worse tiles. Before any code, six points: A, the worse tiles; B, streaks; C, the edges between tiles; D, the other zooms; E, runway ends; F, a second place for gate 5.

## The second version: the rule and its numbers, before measuring

**B. No streaks.** Taking the nearest seam post's step makes ridges, and so does a hard limit at 10 m: steps of 9, 11 and 9 m would give 0, 11 and 0 off. This replaces the rule's steps 2 and 3:

- **The limit comes in gradually.** Nothing of a step comes off up to 5 m, all of it from 15 m, and a growing share between.
- **Each post takes a weighted mean** of all the seam's posts within 200 m of it. A seam post at *d* metres weighs ((200 − *d*) / (*d* + 60))². So it comes in from nothing at 200 m, and no single post decides.
- **It fades** with the distance to the nearest seam post, from whole at the seam to nothing at 200 m.
- **Its gate:** between two neighboring posts, both the other survey's and *d* metres apart, the correction differs by at most 0.5 m and *d*/80 of the largest step within reach. For a wall of 45 m that's 2.7 m between posts 4 m apart. It holds on the hand-made cases, 9, 11 and 9 m among them, and on every pair in a new random sample.
- *Where the number is from:* on a straight seam where the step jumps from nothing to its whole height, the weights spread that over 120 m, and the fade is 1/200 a metre. Together that's 1/103 at the steepest.

**C. The edges between tiles.** No post belongs to two tiles: a tile's last column and the next one's first are 4 m apart. So today's agreement isn't exact by nature. It's that both tiles take the same survey along the edge, and the terrain's gate 4 counts where they don't: none of 6,144 posts beside a certain neighbor, and 34 of 6,144 between two mixed ones.

What must be exact is the correction. It's one field over the ground, and a post gets the same value to the bit whichever tile works it out:

- It's made from the seams as they're finally settled, and summed in one order over the whole map's posts.
- 200 m is under a tile's width, so a mixed tile needs the seams of all eight neighbors, the four diagonal ones too. A mixed neighbor's seams need its own four neighbors' answers.
- **A tile that's all another survey's** isn't corrected, or every such tile would need its neighbors. So beside one the correction also fades to nothing toward the edge they share, over the same 200 m.
- **Its gate:** at 200 pairs of tiles, 50 of them diagonal, the correction worked out from either side for the posts along the shared edge is the same to the bit.
- **Its cost in requests** is to be counted at the 693 airports: the tiles a start asks for, as it is and with this rule.

**D. Other zooms.** Contact reads zoom 14, and nothing finer is drawn. Zooms 10 to 13 hold ArcticDEM too. The rule works on each by itself, in metres and not in posts, so 200 m is three posts at zoom 10. Zoom 9 and coarser have no seam, and no wall either: there the hillside is the coarse survey's as well.

- **To be measured:** how many false walls there are at zooms 12 and 13 at the same places, and how far zooms 12 and 14 disagree by the seams.
- **Its gate:** within 200 m of a seam, the middle difference between zoom 12 and zoom 14 is no larger than before the rule, and at most half as many places as before differ by over 20 m.

**E. Runways.** A runway's height is a number from the airport data. It isn't read from the terrain while flying. Its own ground is the runway, 10 m each side and 45 m past the ends, and the terrain has no say there. From there it eases into the terrain over 120 m, and that part does change with the rule, as it should: that's where the wall is seen.

- **Its gate:** at every runway in the two regions, the height at the centerline and at both edges, every 50 m, is the same to the bit with the rule and without it. The airport data file doesn't change either.

**A. The worse tiles** are looked at with this rule, not the first one. If one cause makes them, the rule should know it. If steps down make most of them, question 3 goes back to the lead.

**F. Gate 5's second place** is Ísafjörður, runway 25's end, from the pilot's seat, before and after. The lead named it or Sisimiut, and no number here was chosen on it. Sisimiut is looked at as well, but isn't a gate.
