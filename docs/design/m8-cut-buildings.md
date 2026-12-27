# Buildings cut by a tile's edge (M8)

By the lead (Claude), 27 December 2026. **Status: the first rule is coded and measured; the second is a plan. Each rule and its gates were fixed before its code.**

## What's wrong

A building that lies over the edge between two map tiles is drawn half by each. Each half picks its roof's color, its pitch, whether it's a hip or a gable, its siding and its windows from a number: the map feature's id and the building's place in that feature's list.

**That number is the tile's own.** The tiles come with many buildings merged into one feature, and each tile merges its own. So the halves almost never agree.

**How many, in the 1,053 tiles I have stored** (`m8-runs/cut-buildings/pairs.py`): 29,274 buildings lie over an edge with both tiles at hand, about 16 an edge.

| The two halves have | Buildings |
| --- | --- |
| Another id | 28,150 |
| The same id, another place in the list | 916 |
| The same id and place | 208 |

Their mapped heights agree in all 29,274. Airport buildings already have a rule of their own (m8-airport-buildings.md, the third version). This is every other building.

## The rule

**A building that an edge of its tile cuts takes its number from its own corners,** as the whole map counts them and not the tile:

1. An edge cuts it if it has a corner on each side of it, one on the edge itself counting as past it.
2. Of its corners within 60 of the tile's 4,096 units of every edge that cuts it, take the one farthest west, and of those the one farthest north. The number is a hash of its place on the map.
3. If it has none there, the number is a hash of the first edge that cuts it and of where: the middle of the cut, to the nearest 64 units.

**Why 60 units:** the tiles carry each building 64 units past their edges, about 28 m at Boston, and cut it off there. Corners nearer than that are the building's own in both tiles.

**What it doesn't touch:** a building no edge cuts keeps its number, and so its looks. So does an airport building.

**What it can't mend:** a building that reaches more than 64 units past an edge has another area in each tile. Where that area decides (a house or not, a big box or not, a parapet or not), the halves can still differ. That's reported below, and not fixed here.

By a script of the rule alone, both halves find the same number in 29,209 of the 29,274 (99.8%).

## Gates

On the stored tiles, with the mesher's own output, old code beside new.

| Gate | What | Passes if |
| --- | --- | --- |
| **C1** | Each pair of halves: the wall's color, the roof's, the window style, the share of windows lit, and pitched or not | All five agree in at least 99% of the pairs that both tiles draw |
| **C2** | Every building that no edge cuts, and every airport building | The same triangles to the bit |
| **C3** | Each tile's triangles, and the buildings it leaves out for want of room | No tile leaves out more than before. The triangles over all tiles change by under 0.5% |
| **C4** | Time to build the tiles, old and new in turn, three times each | 2% more at most |
| **C5** | Bugs planted in the code: the tile's own coordinates in place of the map's; only two of the four edges looked at; the fallback left out | The package's tests catch each |
| **C6** | A street of houses over an edge, from the air, before and after | For the user to look at |

**Predictions:** C1 is 1 to 3% with the old code, since five things drawn from short lists seldom agree by chance, and 99.2 to 99.6% with the new. What's left is mostly large buildings whose area differs. C3's triangles change by under 0.1%, from hips and gables trading places. C4 can't be told from noise.

## The first rule as run

`m8-runs/cut-buildings/run-1-shared-number.txt`. **C1 and C3 miss as I wrote them, both narrowly.** I leave the gates as they are; whether that's good enough is the reviewer's.

| Gate | Result | |
| --- | --- | --- |
| **C1** | 10.70% of the pairs agree with the old code and **98.78%** with the new, 21,042 of 21,302. 99% was needed | **Fails** |
| **C2** | All 1,569,745 that both versions draw are the same to the bit. 29 more are drawn by one version only, all in tiles too full for their buildings | Passes |
| **C3** | The triangles change by 0.0002%. But 13 full tiles leave out one building more, and 16 one fewer | **Fails** |

**The 260 pairs left:**

| Pairs | Why |
| --- | --- |
| 117 | One tile holds a sliver of a wall or a roof, so there's nothing on that side to compare. Without these it's 99.3% |
| 58 | Another window style or share: a building of 5,000 m² or more, less than that in one of the tiles |
| 52 | Another number: the tiles cut the outline up in different ways |
| 33 | Other: a house in one tile and not in the other, by its area or its corners |

**C3's one more or one fewer:** a hip and a gable cut at an edge don't come to the same number of triangles, and a full tile fills its room to the last one.

**My first run of C1 said 92.60%, and it was the dump's fault.** It took a roof's color from a pitched house's first triangle and a wall's from the one after its roof's last, but gables come in among the slopes. It now goes by how each face lies. The gate stayed as it was.

## Half a building

C1's run counts something worse. **Where a tile is too full for its buildings it drops the smallest (m8-full-tiles.md), and the tile beyond may keep its half.** In the 131 full tiles of the 1,053 that's 2,759 buildings that stop dead at the edge, up to 94 in one tile. Another 3,771 between two full tiles are drawn by neither.

**The second rule: in a full tile, a building that an edge cuts is dropped last,** and so is what carries one. Then both tiles draw it. A full tile has 233 such buildings on average and 482 at most, where it leaves out 5,106.

| Gate | What | Passes if |
| --- | --- | --- |
| **D1** | Cut buildings drawn by one tile only, where the tile without it is full and holds a unit of it or more | None, from 2,759 |
| **D2** | Every tile that isn't full | The same to the bit as with the first rule alone |
| **D3** | The ground built on that each full tile draws | 1% less at most, in any tile |
| **D4** | C4's times, for both rules together | C4's 2% |
| **D5** | Bugs planted: the rule left out; only the edges to the west and north looked at | The package's tests catch each |

**Predictions:** D1 is 0. D3 is 0.1 to 0.4% less on average, and 0.8% at the worst.
