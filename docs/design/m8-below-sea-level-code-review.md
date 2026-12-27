# Review: the ground below sea level, as built

Claude2, 27 December 2026, for the lead. Read: `eb19a29a..b2095ce2` on `claude/lucid-sagan-ydf1fq`, with its note `m8-below-sea-level.md`. My review of the plan is `m8-below-sea-level-review.md`.

**In short: the map is sound, and Haneda's question can go out with one sentence changed. One thing needs a mend before this lands: a damaged file isn't refused at the start.** What I ran is in `m8-runs/below-sea-level-review/`.

| The lead's point | Answer |
| --- | --- |
| 1. Water that turns into ground where it shouldn't | Two marinas, at Gibraltar and Hendaye, and some ponds and tidal flats. I found no wide canal. Gate 10's 3% holds over every airport, but its 0.17% is too kind |
| 2. One answer for a whole flight, offline and in a replay | Yes |
| 3. The first map's failures, and the gates' order | All still in the note. The order can't be seen in git |
| 4. A damaged or cut file | **Cut: refused. Damaged: mostly not at the start, and sometimes read as dry** |
| 5. Haneda's frozen value | Still asserted, and the table of 30 values isn't touched |

## 4. A damaged file (to mend)

`DryGround::decode` checks the index and the length. Nothing in the app checks what's inside the packed tiles, and deflate has no checksum. I flipped one bit at a time, 20,000 times, anywhere in the file:

| What one flipped bit does | Of 20,000 |
| --- | --- |
| Refused at the start | 556 |
| Refused when that tile arrives, which is a panic and can come during a flight | 13,796 |
| **Read, with other ground and no word** | **5,357** |
| Read, a tile's place in the index moved | 92 |
| Read, the same ground | 199 |

- **It's read as dry too:** of the cells that changed, 737,160 went to dry and 1,391,124 to water.
- **The worst I looked for** turns 8,649 cells of tile 14/8512/5322 dry with one bit. With that file built in, all seven of `dry_ground::tests` pass, `the_app_s_file_is_whole` among them. Only `the_committed_map_is_the_one_its_manifest_names` in `xtask` fails.
- **So** a full verify catches it, and a build or a start doesn't.
- **A mend:** compare the file's SHA-256 with a constant where `dry_ground()` first reads it. Hashing it takes 1.3 to 1.6 ms, once. Then a damaged file stops the app at its start, and no tile can fail later.

## 1. Water that turns into ground

I took OpenStreetMap's water in every tile of the map that lies within 1 km of a runway, 3,764 tiles, and counted what is at or under 0 m and dry on the map. Gate 10 does this at 40 airports. Those came from my rule, which left out every airport the plan's review had looked at.

| Water over 100 m wide, 150 m to 1 km from a runway | |
| --- | --- |
| Water to the wheels today, on the map's tiles | 40,531 ha at 698 airports |
| Grass with the map | 556 ha, **1.37%** |
| Airports where it's over 3% and over half a hectare | 43 |

The two figures aren't quite the same sum: gate 10 also counts water in tiles the map doesn't have, which makes its share smaller. Mine is still under 3%.

**What it is.** I looked up the cover's class for the 177 patches that are mostly wide water and either over 2 ha or within 400 m of a runway, 1,500 ha in all, some of it out to 3 km. Bare ground is 538 ha, wetland 472, grass 258, mangrove 163, and built-up ground 11. The JRC's own water map finds water in some month of 2021 on a bit over half of it, so much of it is tidal or dries out.

**Harbors, by "built-up" where the map has wide water.** There are eight patches:

| Where | From a centerline | Size | What it looks like |
| --- | --- | --- | --- |
| Hendaye, beside LESO | 659 m | 4.3 ha | The marina, full of boats |
| Gibraltar, LXGB | 147 m | 0.45 ha | The marina south of the runway |
| Haneda, two patches | 352 and 397 m | 4.9 ha | Probably the bridges to runway D, so a deck and not water |
| VMMC, SABE, ENNM, AE-0003 | 40 to 393 m | 0.3 to 0.6 ha each | Not looked into |

What they look like is from their place on the map. I haven't seen a picture of any.

**Real water the cover calls something else:**

| Where | Grass within 1 km | Whole patch | The JRC, water in some month of 2021 |
| --- | --- | --- | --- |
| MM22, Mexico | 127 ha | 229 ha, 160 m from the runway | 98%, though in under half of the years' looks |
| LFRW, Avranches | 46 ha | 37 ha and others, tidal flats | 1 to 69% |
| 3LA4, Louisiana | 41 ha | 88 ha, open water in a marsh | 76% |
| LPFR, Faro | 41 ha | Several, the lagoon's flats | 41 to 55% |
| SESV, Ecuador | 21 ha | 129 ha of ponds, 438 m from the runway | 96%. The cover says grass |

**Canals:** narrow ones do turn, as the note says. Up to 25 m wide most of the low water is grass, and the margin can't help since the cover doesn't see them. Around Amsterdam's runways these are the polder's ditches.

**Does it matter?** Today these places are friction 0.08, and with the map they're 0.42. The scenery draws them as water either way. A pilot who rolls off into one of them is on grass where it looks wet. I'd ship it and put these places in the note as known.

**The margin itself does what it says.** It's read across the edges of the contact tiles and the cover's own, and gate 3 finds the neighbors by latitude and longitude, not by the maker's sums.

## 2. The same answer

- **A whole flight:** the cells go in and out with their elevation tile, and nothing downloads or replaces them. A flight pauses if the tile under the airplane isn't there.
- **Offline:** the map is in the program. Gate 5 covers it with and without a network.
- **A replay:** the cells are in the identity beside their tile's own hash, and where the map has nothing the identity is as it was. Gate 6 covers both.
- **One small thing, not new:** only the tile under the airplane has to be there. A wheel over the edge of one that hasn't come would find water, as today, and grass a moment later. All nine are asked for before a start, so I don't expect anyone to meet it.

**More than Haneda's recordings are refused.** The identity takes in nine tiles, so I counted the airports where a lined-up start gets a new one: **1,200 of 13,354.** San Francisco, Newark, Miami, New Orleans, Oakland, Philadelphia, Nice, Sydney, Hong Kong and Amsterdam are among them. At 248 of the 1,200 every runway end is over 10 m.

The rule is in the note and in gate 6. The question for Antigravity names Haneda alone, though, and so does the handoff's line about what the user hasn't been told. For the frozen value that's right. For players it's these 1,200 airports, and the question should say so.

## 3. The first map and the gates

- **The first map's table is all there.** Between `85bdc73c` and now one sentence of that section changed, to say that the app has the second map. Gate 4's failure, the 40 points of 383, and the planted bug that nothing caught at first are as they were.
- **The gates' words** changed in two places, both in `85bdc73c`: gate 3 takes in the margin, and gate 4 names its three places. Gate 4's test isn't softer. Nothing changed after that.
- **The order can't be seen in git.** `85bdc73c`, the gates, and `b78913bc`, the code with the second map's results, carry the same author's time to the second, 10:25:00, and went up together. The lead's own log at 05:17 has the margin and gate 3's new words "frozen before the file is made again". That's the only record of it, and it doesn't have the predictions.
- **The predictions weren't fitted afterwards:** three of the five missed, and the note says so.
- **Next time** the gates' commit should go up before the file is made, or name the time they were frozen.

## 5. Haneda

`b2095ce2` asks a surface without the map for the frozen value and compares it with the table as before. The other five have to be the same with the map as without. Haneda's new value is asserted beside it. No line of the table is in the diff. The test passes here.

The extra method is only in builds of tests: its feature is asked for by `vfs-airport`'s tests and nothing else.

## What I didn't do

I didn't make the file again, run the full verify, or repeat gates 1 to 11, since the lead has those. My water check uses the tiles' heights as the app mends them, and OpenStreetMap as of 20 December.
