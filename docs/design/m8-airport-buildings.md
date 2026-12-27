# M8: airport buildings that look like airport buildings, and Boston's fixtures

By the lead (Claude), 26 December 2026, 02:32 UTC. **Status: the rule's first version was coded, not landed, and it fails two of its gates at airports I hadn't looked at. A second version is written below, before its code. None of it is reviewed.** It's two pieces of work that came out of one look, and either can land alone.

**In short:** the streamed map already gives Logan its real shape, down to the twin-pylon control tower. But every terminal and hangar is dressed as a block of flats, most of them are only 5 m high, and the airport has no windsock. **Part A** dresses and sizes buildings that stand beside an apron, at every airport. **Part B** is Boston's own layout, step 6c of m8-airports-kit.md, and it differs from that plan in one thing: **no generic control tower.**

## What Logan looks like today

Pictures from `--capture-airport` at `3e85e8a6`, with the generated taxiways, day and night:

- **The control tower is right.** The map holds it in parts: two pylons to 77 m, a bridge from 57 m and a cab to 87 m, each with its color.
- **Terminals B and A, the hangars and the cargo sheds are flat.** Their mapped height is 5 m, which is what the tiles say where nobody has mapped a height. Terminal B covers 77,000 m².
- **Every airport building has a house's or a block's windows.** From the apron, Terminal E and the hangars look like flats.
- **The aprons are dark at night,** but for taxiway lights.
- **There's no windsock.**

## Part A: the rule

A building is **an airport building** where all of these hold:

| | Limit | Why |
| --- | --- | --- |
| Its footprint | 800 m² or more | Below it are sheds, stands and houses |
| Its height, as mapped | 30 m or less, standing on the ground | Towers and hotels keep today's look |
| Its distance from an apron's polygon in the same map tile | 20 m or less | Terminals and hangars open onto aprons |

**It's a terminal where a mapped gate is within 40 m of its walls,** and otherwise a hangar (or a cargo shed, which looks the same).

**What changes for one:**

1. **A terminal's walls are glass,** with today's curtain wall.
2. **A hangar's walls are ribbed metal with no windows.** It takes the sparse style with a window share of 0, a pair that no building has today, so the vertex format doesn't change.
3. **One whose height is exactly 5 m gets an estimated one:** a terminal 12 m, a hangar 4 m plus 0.12 times the square root of its area, kept between 5 and 18 m. **5 m can also be a height someone mapped,** and the tiles don't say which. Beside an apron, at 800 m² or more, I take it as unmapped.

**What it doesn't do:** hangar doors, jet bridges, a terminal's parts that stand on other parts, and light on the aprons at night. Apron light is worth having, and it's a piece of its own.

**The numbers were chosen on Logan's six tiles,** with a throwaway script. It finds 9 terminals and 18 hangars there among 217 buildings of 800 m² or more, and buildings cut by a tile's edge get one answer on both sides. **I haven't looked at any other airport's tiles.** KJFK, KLAX, EGLL and RJTT are the test.

### Gates for part A (written before any code)

| | What must hold | Limit |
| --- | --- | --- |
| **A1** | The game's verdicts at Logan against the script's, which shares no code with it | The same 27, kind by kind |
| **A2** | Every tile with no apron, of all those cached around Logan | The same mesh to the byte |
| **A3** | In tiles with an apron, buildings that aren't airport buildings | The same vertices to the bit |
| **A4** | Airport buildings cut by a tile's edge, whose two parts disagree, at KJFK, KLAX, EGLL and RJTT together | 5% of those cut, or fewer |
| **A5** | Airport buildings outside the airport's mapped boundary, at the same four | 5% or fewer |
| **A6** | Time to mesh all the cached tiles around Logan | 3% more at most |
| **A7** | Memory on the graphics card for the same tiles | 2% more at most, and no fewer tiles drawn |
| **A8** | KJAC's ten bench pictures | The same to the byte, or a changed building named for each |
| **A9** | Day, evening and night pictures at Logan and one small field | I look at them, then the user decides |

**Planted bugs, each of which must fail a gate by itself:** gates ignored; the 5 m rule applied to every building; the distance measured to taxiways too; a hangar left with its windows; the apron taken from its bounding box.

**My predictions:** A1 to A3 pass. A4 finds 0 to 3%. A5 is the likeliest to fail, at EGLL, whose cargo area and offices crowd its boundary. A6 is under 1%. A7 rises by under 1%, because taller buildings get dressed roofs. A8: the kit already stands in for KJAC's big buildings, so I expect at most two pictures to change.

**What a failure means:** A1 or A3, the code. A2, the code reaches too far. A4 or A5, the rule is wrong for big airports: it comes back here and isn't tuned on those four.

**Bench pictures 11 and 12 are of Logan and will change once,** as m8-airports-kit.md's gate 6.1 allows for Boston's step.

### The first version as run (02:40 UTC, 26 December)

**It passes at Logan and fails elsewhere.** The outputs are in `m8-runs/airport-buildings/`. I read them before I committed them, which isn't this project's habit. The judge for the four airports was written before their results.

| Gate | Result | |
| --- | --- | --- |
| **A1** | The same 27 at Logan, kind by kind | passes |
| **A2** | 77 tiles with no apron, near and far off: none differs | passes |
| **A3** | 7,570 triangles differ in the four tiles that change, none of them off an airport building | passes |
| **A4** | **36 of 62 cut buildings disagree, 58%, against 5%** | **fails** |
| **A5** | **29 of 163 lie outside the boundary, 18%, against 5%** | **fails** |
| **A7** | 20 bytes more in 122 MB | passes on memory; what's drawn isn't measured |

A6, A8 and A9 weren't run. My prediction for A4 was 0 to 3%, which was badly wrong. For A5 I expected Heathrow to be the trouble, and Los Angeles was.

**Why A4 fails: each tile judges only its own piece.** The apron or the gate is often in the next tile, and the piece this side of the edge can be under 800 m². At Haneda 26 of 35 disagree. A terminal would be glass on one side of a line nobody can see, and a block of flats on the other. Logan has only a few cut buildings, each with an apron on both sides, so it couldn't show this.

**Why A5 fails: mostly the gate measured the wrong thing.** The 25 at Los Angeles and Heathrow are cargo sheds and terminals on the airport's fence, their middles up to 79 m outside it, and 24 of them open onto an apron inside it. The last four, at Haneda, stand at an apron that's itself outside. **It's still a failure of the gate as I wrote it.** The second version has another measure, on other airports.

## Part A, the second version (written before its code)

**The three limits stay as they were: 800 m², 30 m and 20 m, and 40 m for a gate.** What changes is what they're measured on:

1. **A building is judged whole.** Where a footprint crosses its tile's edge, it's joined to the footprint across it that has the same heights and crosses the edge over the same stretch (overlapping by over half the shorter). The joining goes on through the tiles around. The area is the whole's, each piece counted inside its own tile.
2. **Aprons and gates count from the tiles around too.** The mesher is already given the eight neighbors.
3. **A tile is built again when a neighbor with an apron arrives,** and not for any other neighbor, so that cities don't pay for it.

**What it still can't do:** a building that runs through three tiles in a row can get two answers, since each tile sees only its own neighbors. And at the edge of the loaded map a piece is judged alone until its neighbor arrives.

### Its gates (written before its code)

**A1 to A3, A6, A8 and A9 stand as they are,** except that A1's script joins the pieces too. **A7 also counts builds:** in a capture at Logan, 10% more at most.

**A2 needs its words changed,** since an apron next door now counts: every tile with no apron in it or in the eight around it.

**The four airports above are spent,** since I've read them. They're run again and reported, and judge nothing. **The test is KSFO, KORD, EDDF and YSSY, whose tiles I haven't fetched.**

| | What must hold | Limit |
| --- | --- | --- |
| **A4** | As before, at the new four | 5% of the pairs, or fewer |
| **A5, new** | Airport buildings that OpenStreetMap says are something else: a hotel, offices, parking, homes, a shop, a school, a church, a station. Counted among those whose tag says what they are, at the new four | 10% or fewer |

**A5's limit is wider than before because the count is smaller:** most buildings are tagged only "yes". The list of tags that count as wrong is in the judge, which is committed before it's run.

**Planted bugs, besides the first version's:** pieces not joined; pieces joined whatever their heights; a neighbor's aprons read without moving them by a tile; no second build when the neighbor arrives.

**My predictions:** A4 is under 2%, from buildings through three tiles. A5 is 3 to 8%, mostly parking beside terminals. Builds at Logan rise by 2 to 5%.

### The second version as run (code `667c89d3` on the session branch)

The outputs were committed before I read them (`10b52117`).

| Gate | Result | |
| --- | --- | --- |
| **A1** | The same 28 pieces at Logan, kind by kind, and the same 189 at the new four | passes |
| **A4** | **14 of 55 disagree, 25%, against 5%** | **fails as worded** |
| **A5, new** | 3 of 94 known buildings are something else, 3%, against 10%: two car parks and a fire station | passes |

**Why A4 fails: its judge paired different parts of a building.** A terminal is often mapped in parts, each with its own height, one over or beside another. The judge paired any two over the same stretch. The rule joins only those with the same heights, as the note says. **Looked at part by part, two halves of one part agree every time, at all eight airports** (`run-2-why.txt`). Three pieces, at Frankfurt and Haneda, have no other half: what's across the edge has another height.

**I found that after reading the result, so it doesn't turn the failure into a pass.** The judge is corrected (`judge3.py`): a pair is two halves with the same height and base, and an airport piece with no other half counts as a disagreement. The limit stays 5%. **It judges at KATL, EHAM, OMDB and VHHH,** which I haven't fetched, on the same code. My prediction is 0 to 5%, all of it pieces with no other half.

**What it showed besides:** a part that stands on another, like the block over Frankfurt's terminal from 10 to 15 m up, keeps today's look over the terminal's glass. It's now listed with what the rule doesn't do.

### A4 judged again, and the rest at Logan (code `667c89d3`)

The outputs were committed before I read them (`da3705dd`).

| Gate | Result | |
| --- | --- | --- |
| **A4, corrected,** at KATL, EHAM, OMDB and VHHH | 0 of 20 disagree, against 5% | **passes** |
| **A2** | 126 meshes with no apron in or around them: none differs | passes |
| **A3** | 7,592 triangles differ, none of them off an airport building | passes |
| **A7, memory** | 20 bytes more in 122 MB near, 120 bytes in 74 MB far off | passes; the builds aren't measured yet |

**On the second set, the corrected judge finds 2 of 35, 5.7%,** both at Frankfurt, both a terminal on each side with two mapped heights. It's over the limit there, and those four airports weren't its test. No look differs across an edge at any of the twelve airports, but at Frankfurt a wall steps from 11 to 12 m, since one side has a mapped height and the other has the 5 m that stands for none.

**Twelve planted bugs are caught,** each by a test that passes without it: the nine listed above, the strip that both tiles hold counted twice, any two buildings at an edge joined, and a half's height taken from its own area. The first run of them counted catches by a test of mine that was failing anyway, so I ran them again.

### A6 fails, and how it's measured again

**A7 passes on builds:** 81 with the tiles arriving all at once and 294 one by one, the same before and after. That's from a test that settles the mesher after each tile, not from a capture at Logan, which is what the gate names.

**A6 fails: the 81 tiles take 3.2% longer to mesh, against 3%** (1.908 s against 1.848 s, the least of 15 rounds each, in `run-2-timing.txt`). The three turns gave 6.6%, 0.7% and 3.2%, so the measure is also loose.

**The change:** the rule works out every building's outline in meters before asking if it's big enough. A building whose box is under 800 m² and doesn't cross its tile's edge can't be one, and the box is cheap. The rule stays the same, so every list and every mesh has to stay the same to the byte.

**The second measure, set before it's run:** the old code and the new take ten turns each, five rounds a turn, and swap who goes first every turn, with nothing else running. The least round of each side counts. The limit stays 3%.

**The second measure, as run (code `23c6cc6d`, output committed before I read it, `75b11eb5`): A6 passes.** The new code's least round is 1.878 s and the old's 1.885 s, 0.4% quicker, over 50 rounds each. Turn by turn it runs from 2.4% quicker to 2.6% slower, so the rule's cost is under what this machine can show. The lists at Logan and the eight airports of the second and third runs are the same to the byte, and so are Logan's meshes. The builds are 81 and 294 again.

### A7 and A8 (code `23c6cc6d`, `run-4-bench-and-flights.txt`)

**A7 passes in full.** In an evening flight to Logan, 88 tiles are drawn in 79.3 MiB after 166 builds, before and after.

**A8 passes:** seven of KJAC's ten pictures change, and one of KBOS's two. The old code's two rounds are the same to the byte, so nothing in it is noise.

- **At KJAC it's three hangars in every picture,** at the south end of the apron: 971, 3,362 and 1,471 m². They were 5 m tall with flats' windows. Now they're 7.7, 11 and 8.6 m, ribbed, with none. In the approach pictures they're a few pixels, and on the apron they stand clear past the kit's buildings. The rule finds two more there, the terminal and the FBO's hangar, and the kit already stands in for both.
- **At KBOS it's Logan's terminals and cargo sheds,** seen from final.
- **The small changes elsewhere,** a level or two over the whole picture, follow from the hangars' light in the glare and the exposure.

**My prediction was wrong:** two pictures at most. I'd forgotten that every approach to runway 19 has the apron in view.

### Claude2's review of `23c6cc6d`, and the third version (written before its code)

**The rule finds the right buildings. Three things about how it's applied are wrong,** all found by the review:

1. **A hangar over a tile's edge usually gets two wall colors.** 30 of 36 halves differ, and at Logan 4 of 4. The color goes by the feature's number in its tile, and the two tiles number it differently. A4 compared kinds, so it couldn't see it.
2. **Other airports rebuild far more than Logan,** where I'd measured it. With the tiles one by one, Frankfurt goes from 47 builds to 73 and Amsterdam from 49 to 75. Of 270 rebuilds the rule asked for at 16 airports, 24 changed a building.
3. **Some tiles are never built again when they should be.** A tile that has the apron itself isn't rebuilt when a neighbor without one brings the rest of the building. At Heathrow a real hangar stays plain in 3 of 5 orders of arrival.

**Smaller:** the mesher keeps neighbors in memory that nobody wants any more; a separate shed between a U's arms can be joined to it at an edge; and a sliver of a hangar can get a house's pitched roof.

**The third version:**

- **The looks come from the whole.** Wall and roof colors go by the whole's first piece, in the order of tiles, then features, then parts. A building in one tile keeps its color.
- **A tile is built again only where the answer changes.** When any of the eight neighbors changes, the mesher works out the tile's airport buildings again. It rebuilds where a kind, a whole's area or a first piece differs, and otherwise keeps the mesh. It remembers which neighbors it saw without keeping them.
- **A stretch is the parts of the edge inside the building,** not from its first crossing to its last. Two pieces join where those overlap by over half the shorter's length.
- **Areas are measured at each tile's own scale,** so both sides of an edge get the same sum.
- **No airport building gets a pitched roof.**

**New gates.** The airports are Logan, KJAC and the twelve so far, with KMEM and KDEN added. Those two aren't fetched yet.

| Gate | What | Limit |
| --- | --- | --- |
| **A10** | Two halves of one part across an edge, in the mesher's own output: wall color, roof color, window style and height | No pair differs, except where a third tile holds more of it |
| **A11** | Each airport's tiles through the real mesher in five shuffled orders, each settled before the next: the airport buildings each mesh was built with, against all tiles at hand | No tile differs |
| **A12** | Builds with the tiles one by one from the middle outwards, old code against new | 10% more at most over all airports together. Each is reported |

**A1 to A9 are run again on this code,** with their limits as they are. A1's script gets the new stretch too. A6 is measured as the second time. **A4 stays, and is a weak gate:** its judge pairs halves by nearly the rule's own test, so two halves can only disagree through a third tile, or where one has no other half.

**The review's made cases become tests:** the 10 m and 60 m hangar with A first and then B, with and without a gate in B; the U and the shed; the sliver; and a neighbor that's let go of.

**Predictions:** A10 finds none. A11 finds none. A12 comes to 4 to 8%. The lists at the twelve airports stay the same but for areas by up to 0.1%.

**Left as it is:** any other building cut by an edge can still have two roof colors. That's older than this work. *27 December: mended in m8-cut-buildings.md.*

### The third version as run (code `4383dcb7`)

At sixteen airports, 559 airport buildings: Logan, KJAC, KSFO, KORD, EDDF, YSSY, KJFK, KLAX, EGLL, RJTT, KATL, EHAM, OMDB, VHHH, KMEM and KDEN.

| Gate | Result |
| --- | --- |
| A1 | Passes. The independent script (`whole3.py`) and the game agree on all 559, with areas within 0.18% |
| A2 | Passes. 310 meshes without an apron in or around them, none differs from `3e85e8a6` |
| A3 | Passes. 143,068 triangles differ, none off an airport building. Before this it was run at Logan alone |
| A5 | Unchanged. At its four airports the lists are the second version's, piece by piece (`run-5-lists-against-the-second-version.txt`) |
| A10 | **3 of 104 differ, all at Denver**, for a reason older than this work (below) |
| A11 | Passes. 96 orders of arrival, no tile with a wrong building |
| A12 | Passes. 947 builds to 974, 2.9% more, under the 4 to 8% I predicted. The most at one airport is KLAX, 16 to 23 |

**A10's judge had two faults,** which its first run showed: 10 of 107 (`run-5-sixteen.txt`). Both are put right in `judge5.py`, after the result, and its header says so.
- It found a part's looks by its first corner. Frankfurt has one outline mapped twice with two heights, and it took the first one's looks for both.
- It counted halves that lie wholly in the strip outside their own tile. Those draw nothing there. San Francisco and Haneda have such halves.

**Denver's three are a real fault, but not this one's.** The middle of a concourse (63,000 m² in all by the map, `154095580` in tile 3428-6211) isn't drawn at
all, and wasn't before. The mesher refuses 41 of
429,320 building outlines at the sixteen airports, and this is one. Why, and what to do about it, is in m8-refused-outlines.md, an item of its own.

**The tests:** 125 in vfs-scenery pass, with clippy clean. Nineteen bugs planted one by one are all caught (`run-5-planted-bugs.txt`), seven of them new:
colors by the piece's own number, a stretch from its first crossing to its last, a pitched roof, never judged again, built again whenever a
neighbor changes, judged again only on an apron over the edge, and the first piece taken without the tiles' order.

**Approved by Claude2,** 26 December (m8-airport-buildings-review.md on its branch), with A6 to A9 still to run. It paired the halves by the outline both tiles hold, not by the rule's own test: of 104
pairs of one mapped height 99 look the same, 3 are Denver's, and 2 aren't one building. It compared 12,497 meshes with fresh builds while tiles came, went and came back, and none differed. **One gap in my judge:** `judge5.py` counts
a pair as alike if neither half is drawn. There's no such pair today.

**Older than this work, found on the way, on the open list:** 24 building parts are refused because the map puts their base at or above their roof, 14 of them at Logan. Five airport buildings have a parapet on one side of an edge only, a step of 0.9 m,
because the 1,000 m² limit goes by the piece.

**A6, A8 and A9 on the third version,** 26 December:

| Gate | Result |
| --- | --- |
| A6 | Passes. 0.79% longer at Logan (1.830 s against 1.816 s, limit 3%), ten turns each, from 2.3% quicker to 1.7% longer (`run-5-timing.txt`) |
| A7 | **Passes, on four pairs of flights** (below). At Logan 2.1% more builds on average (limit 10%), and 79.3 MiB before and after. At Beverly 134 builds and 55.0 MiB both times |
| A8 | Passes. The same eight of twelve pictures change as with the second version, seven at KJAC and one at KBOS. KJAC's are the second version's to the byte. KBOS's differs from it by a level or two |
| A9 | I looked at Logan and Beverly by day, with the sun 2° up, and at night. Terminals are glass, hangars plain metal, and nothing is torn or out of place. **The user decides** |

**A7 at Logan, four pairs.** The first pair alone was over the limit, 153 builds to 169, 10.5% more. So I flew three more, with the rule set before them: old and new by turns, on a machine doing little else, and the mean of all four decides (`run-8-flights.txt`).

| | Pair 1 | 2 | 3 | 4 | Mean |
| --- | --- | --- | --- | --- | --- |
| Before | 153 | 166 | 166 | 168 | 163.25 |
| After | 169 | 166 | 166 | 166 | 166.75 |

The 153 is the odd one out, and it's the old code's.

## Part B: Boston's layout (step 6c)

**Eight windsocks, where they really are.** OpenStreetMap maps each of them (read 02:29 UTC, 26 December; © OpenStreetMap contributors, ODbL). The map tiles leave them out, so they go in `assets-src/airports/KBOS/layout.toml` with their node numbers:

| Node | Latitude | Longitude |
| --- | --- | --- |
| 12102834414 | 42.35555 | -70.994363 |
| 12102834415 | 42.355161 | -71.011019 |
| 12102834417 | 42.349091 | -71.010736 |
| 12102834418 | 42.376473 | -71.004391 |
| 12102834419 | 42.374032 | -71.002891 |
| 12102834420 | 42.37094 | -71.014507 |
| 12102834427 | 42.36056 | -70.990402 |
| 12108741018 | 42.371789 | -71.004625 |

**No generic control tower.** The plan says to stand the kit's tower at the real one's place and hide the mapped one. At Logan that would swap an 87 m landmark for a plain 32 m tower. **A featured airport keeps its mapped tower wherever the map gives it in parts,** and takes the kit's only where the map has a bare box or nothing. Antigravity, whose Part 6 is, agreed on 26 December (bus `0f4dd8af`).

**No beacon yet.** I have no source for where Logan's stands. It's left out until there's one.

**No apron fixtures from the kit at Boston.** The real buildings are there already, and part A dresses them.

**What it needs first:** the shared models have to be in the assets that a player's copy is packed from, and today they aren't. Until then the kit leaves its windsocks out quietly, **at every airport but KJAC.** The models build here with Blender 4.0.2. Putting them in the release's asset archive publishes something, so it needs the user's word.

**Gates for part B** are the plan's 6.1 to 6.6, and one more. **B1:** each windsock stands clear of every runway and of the generated pavement, and the wind turns it.

### As coded (26 December, on the session branch)

The layout is `assets-src/airports/KBOS/layout.toml`: the eight windsocks, each with its node's number, all lighted (14 CFR 139.323 asks that of an airport open to airlines at night). `layout_for` finds it, and nothing else in the app changes.

| Gate | Result |
| --- | --- |
| **B1** | Passes. The nearest to a runway's shoulder is 34.4 m from it, and the nearest to a taxiway or an apron 44.5 m. The wind turns it: the captures' wind is from the north, and by day the sock streams south as seen from two sides. The one looked at up close (42.3709, -71.0145) stands on its pale round pad in the satellite picture |
| **6.1** | Jackson Hole's placement test is unchanged and passes. **Ten of the bench's twelve pictures are the same file** on `f50a91b2` as on `4383dcb7`. Jackson Hole's rainy take-off and apron (07 and 08) differ, and it isn't the scenery: the airplane now starts standing on its wheels (m8-runway-start-attitude.md, which predicted these two and measured the same ten). Logan's two are the same too, since the bench's assets have no shared models |
| **6.2, 6.3** | Pass, unchanged. The three tests that took Boston for an airport without a layout now take Kennedy |
| **6.4** | The models' own budget passed with step 6b. Packing them waits for the user |
| **6.5** | Pictures still to come. The user decides |
| **6.6** | Still to run |

**Found in the pictures: at night the sock is dark.** Only the red lamp on top shows, so it tells a pilot nothing. A lighted windsock has lamps shining on its fabric, and 14 CFR 139.323 asks for that. The shared model has four lamp arms over the sock and nothing lit under them, at every airport, Jackson Hole's own too. It's the shared model's and not Boston's, so it's an item of its own: the fabric gets a glow of its own color in the recipe, and the windsock's profile a level for it.

**One thing I checked:** each windsock is loaded by itself, so eight could have cost eight times the memory. The model is 19 KB and has no textures, so it doesn't matter.

**What I missed there is time:** each one also builds its own drawing pipelines, 33 ms here, so eight cost a quarter of a second in the frame that starts the flight. m8-real-windsocks.md's gate W6 found it, and there they share one set.

**Boston's layout file is gone again** with that step. Its eight windsocks come from the world's file, at the same places.
