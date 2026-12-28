# The far north's false walls, where two surveys meet

**Status, 27 December 2026: closed. The walls stay as they are, and nothing ships.** No code was written. A rule to fade the steps out did harm and was dropped. A file of Copernicus heights for the gaps failed the criterion frozen before looking: it should have had at most half the big misses of today's fill, and in Alaska it has about as many ("What it showed"). It opens again only with an independent source of heights for Iceland, Greenland and Svalbard. The note keeps the plan, both versions of the rule and the measurements as they were written. It follows [m8-arctic-terrain.md](m8-arctic-terrain.md).

**The plan in short, as it was:** ArcticDEM ends some meters short of many shores. The strip from there to the water comes from a coarse survey that can stand tens of meters too high, or too low. About one shore tile in nine where surveys mix has such a wall, near some runways too. Taking the step off where the two meet, and fading that out over 200 m, removes most of it.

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

## Two ways, side by side, 27 December

The lead's try of the second version found land put under the sea, sea bed raised, and real cliffs lost where ArcticDEM ends at their top. Its limits for the cost, set before mine was measured: at the 693 airports a start asks for at most 10% more tiles on average, and the terrain's 8 ms a tile stay.

**The rule can't hold the first limit.** A start's nine tiles need 11.3 on average today, their neighbors counted. With the second version it's 16.0, 42% more, and at most 45 where it's 21. Where one of the nine is mixed, 15.6 become 28.7. If neighbors gave only their own first answers it would be 12.8, still 13% more, and wrong wherever a tile's answer changes when it's settled.

**The other way:** where a mixed tile's post isn't ArcticDEM's, take its height from Copernicus GLO-30. Either the app reads that from its server, or a file with the ground near airports is made once and ships with the app, as the map of dry ground does.

| | The rule | Copernicus from its server | Copernicus in a file |
| --- | --- | --- | --- |
| New source, new host | Neither | Both | A source, no host |
| Where | Everywhere | Everywhere | Within 4 km of an airport: 3,842 tiles, some 1.5 MB |
| A start at one of the 245 airports with a mixed tile | 13 more tiles | 2.3 more requests and 2.2 MB on average, 6.9 MB at most | Nothing |
| New code | The field, its weights and its exceptions | A reader for tiled GeoTIFF: byte ranges, deflate, the floating point predictor. Its own cache | A reader for our own file, and the tool that makes it |
| Without a network | As the tiles are | A mixed tile waits, unless its block was kept | Works, where the tiles are kept |
| Real cliffs, the sea | Needs exceptions | As surveyed | As surveyed |
| Neighbors needed | Eight, and theirs | None more than today | None more than today |

**What Copernicus is:**
- **Heights** over EGM2008, where the app uses EGM96. Along 3,842 tiles' seams ArcticDEM and Copernicus differ by 0.13 m in the middle, so no offset shows on the whole.
- **A surface model,** trees and buildings included, as ArcticDEM is. Cells of about 30 m. It has no tiles over open sea, where the height is 0.
- **The license** allows adapting and distributing it free of charge. It asks for this notice, "produced using Copernicus WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved", and this sentence: "The organisations in charge of the Copernicus programme by law or by delegation do not incur any liability for any use of the Copernicus WorldDEM-30". We may not suggest they endorse us, and whoever passes the data on is bound by the same.
- **Its server** is a public bucket on AWS. I found no word on its limits, or on applications reading it directly.

**What it wouldn't mend:** where ArcticDEM itself is off at its edge. At a fifth of the seams' posts it's over 10 m from Copernicus, and at a tenth over 20 m. Some of those steps would stay, and some would be new. I can't say how many of them are Copernicus's mistake, since it was my only outside truth. A second one is needed before either way is judged by it.

**What I'd choose: the file.** It costs a start nothing, works without a network, needs no exceptions for cliffs, and can be checked once and pinned. Its price is a new source to credit, and walls that stay where no airport is near. A new source is the user's decision, and so is leaving the walls as they are.

**A mended wall can also leave a runway in the air** where that runway's height was read from the ground it replaces. That's so for all three, and the lead's gate for it stands: no runway worse by over 3 m.

## The lead's choice, and a second truth, 27 December

**The rule is dropped.** Its points a to h stay as what a rule would have to hold. Of the two Copernicus ways it's the file, but it doesn't go to the user yet: a fill can't be judged by the survey it's made from.

**The second truth, for measuring only:** Norway's height service (Kartverket, CC BY 4.0, "©Kartverket") and the United States Geological Survey's for Alaska (public domain). Neither asks for a login. Norway's takes at most 50 points a request, and I found no other limit on either.

**What's asked, written before any of it was seen:** points by the seams within 3 km of a runway, picked at random, at most two a tile on each side: ArcticDEM's own posts at its edge, and the other survey's land within 100 m of it. At most 1,000 points in Norway and 500 in Alaska, one request after another.

- Both services give the bare ground, while ArcticDEM and Copernicus have the trees on it. So what counts is judged at points that WorldCover doesn't call trees, and the others are only reported.
- Their sea levels differ from the app's by a meter or two. Only misses over 10 m count.

| | Counts for the file | Counts against it |
| --- | --- | --- |
| In the gap, points where the height is over 10 m off | Copernicus has at most half as many as today's fill, in both countries | It has more than three quarters as many in either |
| Copernicus by itself, in the gap | Over 10 m off at 5% of the points at most | At over 10% in either country |
| ArcticDEM at its own edge | Over 10 m off at 5% of the points at most | At over 10%: then many walls are ArcticDEM's own, and the file would leave them or make new ones |

Anything between counts neither way. A country with under 100 such points on a side says nothing, and if both do, it stops there.

*I'd begun to ask both services an hour too early, before the lead's word and before reading their terms: up to 3,200 points in Norway at 40 a request, most of which failed, and some hundreds in Alaska. The run stopped at its time limit without printing or keeping a height that I looked at.*

### What it showed: it counts against the file

**Norway says nothing.** None of these seams lies within 3 km of a runway there: the ground is Kartverket's own already. My first 1,000 points turned out to be in Sweden and Finland, where the service has no heights.

**Alaska,** 500 points, all answered by the USGS's 3DEP elevation service, 50 a request. The point service I'd named gave the first 75 and took up to 18 s for each. The two agree within 3 m. At points not under trees:

| | Over 10 m off | Over 20 m | On average |
| --- | --- | --- | --- |
| In the gap, 113 points: today's fill | 10 (8.8%) | 1.8% | 3.7 m |
| Copernicus there, interpolated | 9 (8.0%) | 4.4% | 3.6 m |
| Copernicus there, at the nearest cell | 12 (10.6%) | 2.7% | 3.7 m |
| At ArcticDEM's edge, 105 points: ArcticDEM | 3 (2.9%) | 1.0% | 2.6 m |

- **In the gap Copernicus should have at most half as many misses as today's fill.** It has 9 for 10, and 12 for 10 at the nearest cell, which is how I'd measured before. **Both count against the file.**
- **Copernicus by itself** is at 8.0%, between the two limits. At the nearest cell it's over the 10% that counts against.
- **ArcticDEM is right at its edge:** 2.9% is under the 5% that counts for.
- **Where the two differ by over 10 m in the gap, 13 points,** Copernicus is nearer the truth at 7. So many of the walls I called false by Copernicus alone may not be, at least in Alaska.
- **Under trees** (282 points) it's no better: 12.0% for Copernicus in the gap and 11.3% for today's fill.
- Interpolating was decided after I saw the first comparison, since a shipped file would do so. It changes no verdict. Nine of the 113 points lie on tiles filled with the USGS's own heights. Without them it's 10 of 104 for the fill.

**What it can't say:** anything of Iceland, Greenland or Svalbard, where Bíldudalur's wall and the largest ones are. There the fill is EU-DEM or GMTED2010, and I know no open national heights that aren't made from ArcticDEM themselves. It's also about all the land in the gap, not about walls only.

**So I'd leave the walls as they are.** A file would cost a new source and 1.5 MB, and where it can be checked it's no better than what's there.

## Closed, 27 December

The lead closed this on the result above. No choice goes to the user, and no file is shipped.

- **Why:** the file failed its criterion. Where it can be checked, it's no better than the ground there now.
- **Some of the walls counted as false may be real ground.** They were counted by Copernicus alone. In Alaska, where the two are over 10 m apart, Copernicus is the nearer one at 7 points of 13. So "How common it is" counts the walls that disagree with Copernicus, not known faults.
- **Iceland, Greenland and Svalbard have no second truth.** Bíldudalur's wall is among those that couldn't be checked.
- **What would open it again:** heights there that are independent of ArcticDEM and of Copernicus.
