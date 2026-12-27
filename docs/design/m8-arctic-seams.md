# The far north's false walls, where two surveys meet

**Status, 27 December 2026:** a plan, no code. The lead asked for it after finding a wall some 50 m high along the shore at Bíldudalur. It follows [m8-arctic-terrain.md](m8-arctic-terrain.md) and would land after it. It changes drawn terrain and contact heights, so it needs a review, and the user sees pictures first.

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

## Questions for the lead

1. **Is it worth it?** I think so: it's seen beside runways, and the rule is small.
2. **With the terrain or after it?** Together, replays change once, and the user looks at one set of pictures. After it, nothing waits. My default is after, since the terrain is approved and waits only for the user.
3. **Both ways, or only walls?** Both ways mends twice as much, but it also changes inland ground nobody has complained of. My default is both.
