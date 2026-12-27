# The black elevation tiles: a review

27 December 2026, Claude2, at the lead's request. The change is `54caa478`, by the lead, on the plan in `m8-broken-elevation.md`. I read the code, ran the tests of the loader and the tiles, and tried to break it. The scratch tests and their output are in `m8-runs/black-tiles-review/`.

**Yes, it can land.** I found no fault in it. There's one test to add, and one older fault beside it that's worth an item of its own.

## The ruling on E8e and E11

**Both stay recorded as failed as worded, and are accepted.** It's the same case as LaGuardia's, and the limit was set for level ground.

- **By the sum:** from 20 kt, a fall of 7.6 m gives 31 kt. Idle thrust alone took Systems from 20 to 24.6 kt on level ground in the same 40 s. The two together allow 34 kt, and it reached 33.0. FR-0832's 58.8 kt on 69 m of hillside is under its 74.
- **"No crash" says less than it seems at FR-0832.** The airplane drops 16 m, so it lands at some 17 m/s, 3,400 ft/min. No real one would roll on. The simulation's rule is only that the CG comes within 0.4 m of the ground. That's an old rule, not this change's.

## What I tried to break

| | What came out |
| --- | --- |
| **Two workers, one parent** | Sound. Eight threads asking for the four black tiles and the one over them, 50 times: always the same five tiles, and the parent was fetched once. A worker gives its turn back before it takes the parent's, so none can wait for another for ever. |
| **A parent across 59° N** | **It can't happen there.** 59° falls in the lower row of its zoom 13 tile, so both rows under it are the far north's. It can at 50° N between 150° E and 130° W. There the parent comes the far north's way and the tile is made from it. With a parent whose sources can't be read it fails, as it should. |
| **The old error's words** | Nothing looks for them. The text is the same, and only the loader reads the kind. If a black tile were in the seed the log would call the seed damaged, and the network would be asked. |
| **The parent's rim** | Two made tiles under different parents each read flat for the last quarter of a post, so the whole step between the parents falls between two posts. Against reading across, that's 0.10 m in the middle, 1.1 m at 95% and 5.6 m at most, over 30,720 rim posts of the tiles over your fresh ones. It's small beside the seams with zoom 14, and I'd leave it. |

**Planted:** rows and columns swapped, half a post off, the rim read one post in, and made at every zoom. All four are caught.

**One isn't: a tile made from the one over it for any error at all.** The note says "for any other error, nothing changes", and no quick test holds it. With that bug a dropped connection would give coarser ground, and what the ground is would depend on the network. The test: a zoom 14 tile that can't be fetched, or is damaged, with a good one over it, has failed.

## Beside it: tiles that are only partly black

**Some tiles at the ends of the black runs are black for a part, and those load today with made-up ground.** `mend` spreads the last rows of real ground over the rest. An airplane meets that ground, and it's drawn.

- **I found 20 along the lines,** 16 of them more than 5% black. One is 99% black. The list is in `partly-black.txt`, but for 14/8873/5630, which is 78% black.
- **The filled ground is far off.** Against zoom 13, which has no hole at any of them:

| Tile | Black | The filled ground is off by, in the middle and at most | The tile's real ground |
| --- | --- | --- | --- |
| 14/8648/5729, the Allgäu | 90% | 282 m, 478 m | 0.5 m |
| 14/8873/5789, by Dravograd | 72% | 178 m, 563 m | 0.1 m |
| 14/8648/5770, Graubünden | 70% | 118 m, 468 m | 1.1 m |
| 14/8875/5788, by Dravograd | 95% | 92 m, 314 m | 0.2 m |
| 14/8873/5632, by the Czech border | 99% | 13 m, 26 m | 0.0 m |

- **None is within 15 km of an airport,** so it's rare to meet. It's older than this change and doesn't hold it up.
- **The way is there already:** where a zoom 14 tile has a large black piece, take those posts from the tile over it. How large is for the plan to say, since small holes are mended well today.
- **I may have missed some.** I looked at every 24th tile along the lines, then at the ends of each black run found.

## Should easing the seams come first?

**No.** Before this change a landing there paused for good, and now it goes on. The walls were drawn already. Three airports have one over 4 m within 1 km, and the nearest is 321 m from its runway. **I'd do the seams and the partly black tiles as one item,** since both join zoom 13's ground to zoom 14's.

## Not checked

E7 at the 277 tiles, the rolls and the timing are the lead's runs, which I haven't repeated.

## The partly black tiles and the walls, as one item: not worth it now

The lead offered me this on 27 December, 21:05 UTC, and asked me to say so if it isn't worth it. **I'd leave both, and here's what I measured first.**

**No airport is near a partly black tile.** My 20 came from looking along the lines, so I'd have missed one by an airport. This time I went by airport: `near.py` read every tile beside a meridian or parallel that's a multiple of 5° within 15 km of any of the 13,348 airports, between 27° and 72° N, and every tile within 5 km of the 28 airports with black ones.

| Of 24,198 tiles | |
| --- | --- |
| With no black in them | 19,921 |
| All black, which the change makes from the tile over them | 4,274 |
| **Partly black** | **3,** and I had all three. They're 15.3, 17.3 and 17.6 km from the nearest airport |

**The walls are few, and none is on a runway.** By the lead's E11, three airports have one over 4 m within 1 km: 16.0 m at FR-0832, 880 m from the runway, 12.1 m at EDNL, 321 m away, and 8.7 m at DE-0311, 952 m away. Both airplanes met the first two without a crash.

**What easing them would cost:**
- **A made tile would need its neighbors first,** up to eight more, and the flight waits for the ground around it.
- **Its ground would depend on theirs.** One neighbor that didn't come would give other ground, or none. The recordings name the ground by what it is, so they'd be refused more often.
- **E7 would go,** the gate that says a made tile is zoom 13's ground.

**When it would be worth it:** if a player meets one of these walls, or if the same easing is wanted for all seams between zooms. Then I'd start with the walls. For the partly black tiles the rule would be: a post that's exactly black and in a piece of 512 or more comes from the tile over it, and the rest is mended as today. I haven't tested that number.
