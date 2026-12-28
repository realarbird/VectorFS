# No more flashes of flat ground (plan)

28 December 2026, Claude2. The fault is in `m8-ground-flash.md`. The lead gave it to me, with the first three rules below. The fourth is mine.

**Approved by the lead on 28 December, as two commits,** so that the first can land without waiting for the second ("The lead's word", below). What follows down to "What each result means" is the plan as it was before the code. **The first is `b37c6e3f`, and passes every gate of its own** ("As run, the first commit", at the end). **The second is `73df2399`, and passes** all but one limit, which the lead has accepted ("As run, the second commit").

## The rule to prove

**A piece that was replaced by its four smaller ones in one frame can be replaced in the next, if it still should be.** Then the ground can't fall back.

## The change

**One file, `crates/vfs-terrain/src/lib.rs`.**

1. **Closed upward.** A built piece isn't let go while a built piece below it is there. Each piece counts as last used when it or any piece below it was. Those used longest ago go first, and of two the same age the smaller one.
2. **Asked for is used.** The camera's choosing marks every built piece that it looks at, all four below each piece it goes through. Today only the drawn ones are marked.
3. **The shadows' choosing marks the same way.** Today it marks only those that cast.
4. **All four are built before a piece is replaced,** the ones out of sight too. Today one out of sight may be missing. The ones out of sight ask for heights and not for pictures, as the shadows' pieces do now.

**Why it holds for the camera.** Say a piece was gone through in the last frame. By 4 all four below it were built, and by 2 they were marked used in that frame. Nothing used in the last two frames is let go, and pieces go nowhere else in the code. So all four are there now, and by 4 it can be gone through. **1 isn't needed for that.** It keeps ground out of sight whole, so that it comes back at once when the camera turns.

**For the shadows** 2 and 3 end the falls by a piece let go, in the same way. The ones by a piece out of date stay: 7 or 8 frames a flight here, when heights arrive. That's another matter. None came from a piece never built, so 4 isn't done for them.

**More than 4,000 in use:** nothing used in the last two frames is let go, as now. So more than 4,000 are kept for as long as they're needed. I expect about 2,500 in use at the most.

## What it costs

- **More pieces built,** by 4: the ones beside, out of sight. I expect up to a third more in the loading, and little in flight.
- **Letting go takes longer:** each piece's age goes up the tree. I expect under 0.5 ms, in frames that let go.
- **The ground may sharpen a frame or two later,** as a large piece waits for all four.

## Gates, fixed now

| | What | Good if |
| --- | --- | --- |
| **GF1** | The camera's falls, counted by a separate count in the timing build, over whole flights with nothing left out: Jackson Hole, Kennedy, one flight of 10 minutes, and a turn of 360° on the spot | **0** in each. The same flights before the change are told beside |
| **GF2** | The shadows' falls by a piece let go, in the same flights | **0** |
| **GF3** | A test of the letting go alone, on made-up trees: closed upward, nothing used in the last two frames, no more than needed, the oldest first | passes |
| **GF4** | A test of the choosing with the letting go, without a card: a camera and a shadow's box fly and turn over a tree with a small limit | no fall in any frame, but the shadow's by a piece never built |
| **GF5** | The captures of the ground and of an airport, before and after | the same bytes, or no more different than two runs of the old build |
| **GF6** | The most pieces in use, and kept | in use at most 3,500 |
| **GF7** | Time, Jackson Hole warm, two flights before and two after | the middle frame no more than 0.3 ms longer in any part of the path; the release no more than 1 s later |

**Planted bugs, each of which must fail GF3 or GF4:**
1. By age alone, as now.
2. The pieces beside the drawn ones not marked.
3. The shadows' pieces not marked.
4. A piece replaced with one of the four missing out of sight, as now.

## What each result means

- **GF1 isn't 0:** the proof has a hole, and nothing lands until it's found.
- **GF5 fails:** the settled ground should be the same pieces. What's different is found first.
- **GF6 or GF7 fails:** the lead decides, with the numbers.

## The lead's word (28 December, before any flight)

| | Holds | GF1 is |
| --- | --- | --- |
| **First commit** | rules 1 to 3 | 0 falls **by a piece let go**, camera and shadows |
| **Second commit** | rule 4 | 0 falls of any kind, for the camera |

The other gates hold for each. **The second lands only if it costs little.** Its limits, against the first commit, warm and cold at Jackson Hole and at Kennedy:

| | What | At most |
| --- | --- | --- |
| **RC1** | The time until the start is ready | 10% or 1 s longer, whichever is more |
| **RC2** | The ordinary frame, standing and flying | 0.3 ms longer |
| **RC3** | Requests in a flight | a third more for heights, none more for pictures |
| **RC4** | Pieces in use | under 4,000 in every frame |
| **RC5** | Offline at Jackson Hole, on the seed alone | the start still gets ready, within RC1 |

If one fails, the lead gets the numbers, and then we look at asking only for the pieces just out of sight.

**How the flights are flown.** Three builds of the app, the lane at `e990ad41` as it is, with the first commit, and with both. Each has the frames' times and a separate count of the falls, taken from what the choosing gives out and not from the code that's changed.
- **The turn on the spot:** 500 ft above the runway's end at Jackson Hole. 30 s still, 360° in 30 s, 5 s still, 360° in 4 s, 10 s still.
- **The 10 minutes:** from Jackson Hole's runway over the town and straight on, 600 s after the release.
- **Kennedy, the long flight and every cold one are flown without the map's tile server.** The build sends those requests to a closed port on this machine. So there are no buildings and no taxiways, and the start waits its 15 s for them. RC1 is read there from when the ground is ready.
- **Pictures and heights asked for** are counted by piece, each once a flight.

## As run, the first commit (28 December)

**`b37c6e3f`: rules 1 to 3, one file, on the lane as it was at 18:13 UTC.** It was flown on `e990ad41`, whose ground code is the same.

**The faults of a flight, by the frame.** "Let go": a piece that was there the frame before was let go, and the ground fell back.

| Flight | Frames | Camera, let go | Shadows, let go | Camera, never built |
| --- | --- | --- | --- | --- |
| Jackson Hole, warm, **before** (two flights) | 13,123 and 13,857 | **137 and 134** | **21 and 23** | 2 and 3 |
| the same, **after** | 14,039 and 15,466 | **0 and 0** | **0 and 0** | 2 and 3 |
| 360° on the spot, before | 7,039 | 4 | 0 | 1 |
| after | 8,319 | **0** | **0** | 2 |
| 10 minutes, before | 22,321 | 231 | 35 | 4 |
| after | 23,760 | **0** | **0** | 6 |
| Kennedy, cold, after | 19,162 | **0** | **0** | 1 |
| Kennedy, warm, before (two) | 17,386 and 13,018 | 182 and 176 | 27 and 23 | 6 and 3 |
| after (two) | 17,491 and 13,797 | **0 and 0** | 1 by the first count (below), and **0** | 2 and 3 |

**One count had to be made finer, after a result.** The first counter called a missing piece "let go" if it ever had been. By that count the first warm flight at Kennedy after the change had one shadow fall, at 381 s, and the gate is 0.
- **So the counter now tells "let go in the frame before" from "let go earlier",** and both builds flew Kennedy again. The same fall came back at 381 s as "let go earlier". The piece was gone before the camera first went through the one above it. That's a piece not built yet, as in the last column, and not one in use that was let go.
- By the first count too, the other six mended flights have none.
- The old build has 8 such frames for the camera and 5 for the shadows in the last flight, which its row leaves out. The rows of the other old flights hold both kinds.

| Gate | Result |
| --- | --- |
| **GF1** | **Pass:** 0 in seven flights, camera |
| **GF2** | **Failed as worded: 1 fall in 1 of the 7 flights, shadows, by the first count. 0 by the finer one (above). Accepted by the lead on 28 December:** that piece wasn't in use when it went, and the rule to prove is about pieces that stood in the frame before |
| **GF3, GF4** | **Pass.** And a third test, that the terrain itself marks what's asked for. The crate's tests: 44 pass |
| **GF5** | **Pass, the same bytes.** Six pictures of the airport as the app takes them. Five of the ground with a fixed exposure. With the automatic one, two runs of the old build differ too, by up to 2 steps of 255, and the new one's differ from the old one's by the same |
| **GF6** | **Pass:** in use at most 2,504 (the turn on the spot), and 1,984 elsewhere. The old build marked fewer, some 950 to 1,670. Kept at most 4,015 at any moment, as before |
| **GF7** | **Pass:** the middle frame changes by −0.1 ms standing and by −1.3 to −2.1 ms in the other parts, and the release comes 0.25 s sooner. **It can't see 0.3 ms, though:** two flights of one build differ by up to 2.9 ms |

**What letting go costs:** 0.29 to 0.32 ms in a frame that lets go, against 0.26 to 0.34 before. The worst is 1.1 against 0.9. My first version took 0.95 ms, with a hashed list of every piece. It now sorts the pieces in the order of a walk down the tree and hands each one's age up in one pass. It gives the same answer as the first on 2,400 made-up cases.

**The limit is reached less often.** Pieces built in a flight: 7,818 and 7,864 against 8,950 and 8,349, and over 10 minutes 11,657 against 12,429.

**Planted bugs, all caught:** by age alone; the coarser first; one used last frame let go; one too few let go; the walk's order wrong; only the drawn ones marked; the ones beside not marked; the shadows' not marked (`planted-1.txt`).

**Not done by me:** the whole `verify` and the recordings' corpus. The change is in the ground's drawing alone, which the simulation doesn't read. *The lead, 28 December: both done on `b37c6e3f`. Cross-check clean, full verify 90 results, 1,766 passed, 0 failed, 301 ignored, the corpus unchanged. Approved, and on the lane since 19:28 UTC.*

**Programs and numbers,** in `m8-runs/ground-flash/`: `flights.patch` (the timing build with the paths, on `e990ad41`), `count-falls.py` (puts the counter in), `read-flights.py` and `flights-1.txt` (each flight's numbers; the first eleven flights' "let go" holds "earlier" too), `pngdiff.py`, `plant.py`.

## As run, the second commit (28 December)

**`73df2399`: rule 4, on top of the first.** Flown on `e990ad41` with both.

**The camera's falls of any kind: 0 in all seven flights.** By flight, the first commit alone against both:

| Flight | Camera, never built | Shadows, never built | In use at most | Heights asked for | Pictures asked for |
| --- | --- | --- | --- | --- | --- |
| Jackson Hole, warm (three and two flights) | 2, 3, 4 and **0, 0** | 104, 0, 15 and 0, 0 | 1,848 and 1,988 | 3,116 and 3,248 | 7,039 and 6,882 |
| the same, cold | 2 and **0** | 148 and 0 | 1,842 and 1,996 | 3,136 and 3,264 | 6,959 and 6,791 |
| 360° on the spot | 2 and **0** | 0 and 0 | 2,504 and 2,644 | 3,032 and 3,164 | 3,602 and 3,461 |
| 10 minutes | 6 and **0** | 138 and 0 | 1,844 and 1,988 | 3,148 and 3,280 | 9,747 and 9,592 |
| Kennedy, warm (two flights and one) | 2, 3 and **0** | 44, 6 and 1 | 1,984 and 2,154 | 1,547 and 1,608 | 5,652 and 5,628 |
| the same, cold | 1 and **0** | 4 and 2 | 1,984 and 2,166 | 1,551 and 1,612 | 5,706 and 5,653 |

One of the first commit's warm flights at Jackson Hole also had a camera fall of the kind "let go earlier" (at 363 s). None has "let go" in the frame before, before or after.

| Limit | Result |
| --- | --- |
| **RC1, warm** | **Pass.** Until the ground is ready, means of three starts: Jackson Hole 5.7 s and 6.5 s (+0.8; the limit is 1 s), Kennedy 4.1 s and 4.2 s |
| **RC1, cold** | **Pass.** Until the ground is at rest: Jackson Hole 14.0 s and 14.2 s, means of five starts, each from 12.5 s to 18.2 s. Kennedy 9.8 s and 9.2 s, two starts each. In one of Jackson Hole's five the app started after its 15 s limit, with the first commit as with both |
| **RC2** | **Pass.** Standing 0.31 ± 0.29 ms shorter, taking off 0.72 ± 0.87 ms shorter: means of four pairs of flights, one build after the other. The ground's own part: 0.35 ± 0.11 and 0.38 ± 0.40 ms shorter |
| **RC3** | **Pass.** Heights +4%. Pictures up to 4% fewer |
| **RC4** | **Failed as worded at a full screen's size** (below): 4,872. The first commit fails there too. At the flights' size it passes, 2,644 at most. **Accepted by the lead on 28 December:** the 4,000 was a guess |
| **RC5** | **Pass.** Offline at Jackson Hole on the seed alone the start gets ready after 4.4 and 4.7 s, against 3.5 and 4.2 s (+0.7) |

**RC2 was flown a second time.** The whole flights can't settle 0.3 ms, since two flights of one build differ by up to 5 ms. So I flew the four pairs, with the measure written down before the first: the mean difference of the middle frames. A frame draws the same pieces with both commits (704 to 728 on average, the two within 0.3%).

**Why it isn't slower:** a piece out of sight that isn't there costs 18 points on the ground in each frame, to ask whether it could be seen. Built once, it costs nothing.

**GF5, the pictures:** the same bytes with both commits, as with the first. **GF3 and GF4 hold,** and GF4's test is now the stricter one: no piece falls back for any reason. The crate's tests: 44 pass. Clippy and the format are clean. The planted bug of rule 4, a piece out of sight that may be missing, is caught (`planted-2.txt`), and so are the eight others again.

**Not done by me:** the whole `verify` and the corpus on this commit. *The lead, 28 December: both done on `73df2399`. Cross-check clean, full verify 90 results, 1,766 passed, 0 failed, 301 ignored, the corpus unchanged. Approved, and on the lane since 22:25 UTC. Read for it: all four pieces are marked as used in the frame that replaces the one above them, and `let_go` takes nothing used in the last two frames, so none can be missing in the next. A piece can fail to build only for an impossible address, which `children` never gives, so nothing holds the one above back for good.*

## At the size of a full screen (28 December)

**The lead asked for the pieces in use at the size a player flies, and that changed the picture.** All of the flights above have a window of 1440 x 900.

**The game at 3456 x 2160, Jackson Hole, the scene at half scale. Frames with a fall of the camera's, of any kind:**

| Flight | Before | First commit | Both |
| --- | --- | --- | --- |
| Runway and to the city, 4 minutes | **1,781 of 2,781 (64%)** | 43 of 2,826 and 33 of 2,695 | **0 of 2,645** |
| 360° on the spot | **1,269 of 2,224 (57%)** | 39 of 1,976 | **0 of 1,899** |

- **So on a full screen the old ground flashed most of the time,** standing still too (323 frames of 518). In the small window it was 1.1% of the frames. The cause is the same: more pieces are in use than were kept.
- These flights run at 10 to 20 frames a second here. A faster machine builds more in a second, so its share will be another.
- The first commit leaves 1 to 2%, all pieces "let go earlier" or never built. Rule 4 ends those.

**The most pieces in use in a frame,** from a count without a card on the real heights (settling, a turn on the ground, a flight, a turn at 900 m), Jackson Hole and Kennedy:

| Window | Drawn | In use, first commit | In use, both |
| --- | --- | --- | --- |
| 1440 x 900 | 712 | 1,457 and 1,440 | 1,538 and 1,522 |
| 2880 x 1800 | 1,996 | 3,385 and 3,357 | 3,570 and 3,550 |
| 3456 x 2234 | 2,760 | 4,501 and 4,461 | 4,742 and 4,694 |
| 3840 x 2160 | 2,865 | 4,645 and 4,597 | 4,886 and 4,838 |
| 5120 x 2880 | 4,529 | 7,085 | not counted |

- The game's own count at 3456 x 2160 is 4,603 and 4,872.
- **A piece takes 39 KB on the card,** so 4,000 are 156 MB, and rule 4 adds 9 to 12 MB.
- **Over the limit nothing in use goes, but all else goes at once.** Ten looks 60° to the side and back at 3456 x 2234, with 12 pieces built a frame: in all 600 frames some ground waits for finer pieces, and 7,200 are built. With a limit of 8,000 it's 249 frames and 2,982 pieces.

**The lead's rulings, 28 December:** the limit gets a commit of its own after this one. It follows what's in use. **And every gate on the ground's drawing is flown at 1440 x 900 and at a full screen from now on.** We both missed this at the small size.

**What else has a fixed limit at that size** is in `m8-ground-full-screen.md`. One of those makes the ground itself go missing.

**Programs and numbers:** `flights-2.txt`, `starts.py` and `starts.txt` (RC1), `pairs.py` and `pairs.txt` (RC2), `anyfall.py` and `full-screen.txt`, `window-size.rs` and `looking.rs` (the counts, as tests to paste in) with `window-size.txt` and `looking.txt`.
