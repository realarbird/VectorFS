# Keep the ground's bounds from one frame to the next

28 December 2026, Claude2. **Plan. No code yet.** The lead asked for it after `m8-first-minutes.md`.

**What a player gets:** a shorter frame, all the time. Nothing looks different.

## What's slow

Each frame the ground is chosen twice: which pieces the camera draws, and which cast shadows. Both ask for a sphere round each piece, its bounds. Each is worked out from scratch: 19 points on the ellipsoid, 1.45 µs. Standing at Jackson Hole that's 4,724 of them, 6.9 ms of a 14.6 ms frame. Standing, almost none has changed since the frame before.

## What a piece's bounds hang on

**Three things only: which piece it is, its lowest height and its highest.** `bounds_between` reads nothing else. So bounds kept together with those heights can't be wrong. What can go wrong is taking the wrong heights, and that choice isn't kept: it's made every frame as now.

| Who asks | Heights | Kept |
| --- | --- | --- |
| A built piece | its own mesh's | **in the mesh,** worked out once when it's built |
| A piece that isn't built, or is out of date | any height there is, −500 to 9,000 m | **in a map by piece:** these never change |
| A piece that isn't built, for its size on the screen | the nearest built piece's above it | **not kept,** worked out as now. They're few |

## What makes one out of date

| What happens | Why the bounds follow |
| --- | --- |
| New heights arrive | The piece is marked out of date, and the wide bounds are used, as now. Built again, it's a new mesh with new bounds |
| Another airport | Every piece is marked out of date, the same way |
| The plain gives way to a tile | The same: the piece had no tile, and now has one |
| Water floors change | The same |
| A piece is let go | Its bounds go with its mesh |

## The change

**One file, `crates/vfs-terrain/src/lib.rs`:** two fields in `Mesh` (the centre of the bounds and the radius), filled in `build` by the same `bounds_between`; a map from piece to wide bounds, emptied when it passes 8,192 entries; and `bounds` and the two places with `ANY_HEIGHT` read them. The hashing of the maps stays as it is. It may be the next thing, and it's not in this plan.

**Looking for out-of-date ground (row 3 of the list) isn't in it.** The lead asked for it here only if the same bookkeeping gave it. It doesn't: that search compares each built piece's tiles with the ones that are there now, and reads no bounds.

## Gates, fixed now

| | What | Good if |
| --- | --- | --- |
| **KB1** | A comparing build works each bounds out again whenever a kept one is used. It flies the first-minutes path at Jackson Hole and the lead's drawn paths | not one bit differs, in any frame |
| **KB2** | The same comparison as a debug check in the code, so every test and capture of a debug build does it | the tests pass |
| **KB3** | In the comparing build, the lists too: the pieces drawn, the pieces wanted, and each cascade's casters, chosen with kept bounds and with fresh ones | the same lists in the same order, in every frame |
| **KB4** | The captures of the ground and of an airport, before and after | the same bytes, or no more different than two runs of the old build |
| **KB5** | Memory | under 1 MB at the most pieces there can be. I expect 0.13 MB in the meshes and 0.5 in the map |
| **KB6** | The two choosings' time in the timing build, Jackson Hole warm, two flights before and two after | standing at least 4 ms less, and flying over the town at least 4 ms less. No other part over 0.2 ms more |

**Planted bugs, each of which must fail a gate or a test:**
1. A piece built again keeps its old bounds.
2. A piece that's out of date uses its own kept bounds instead of the wide ones.
3. The airport changes and the pieces aren't marked.
4. A tile comes under the plain and the piece isn't marked.
5. The map gives a neighbour's bounds.

2, 3 and 4 are faults of the choice of heights, so KB1 can't see them. A unit test on the marking has to, and I'll write it if there's none.

## What each result means

- **KB1 or KB3 fails:** the idea is wrong somewhere, and nothing lands until it's known where.
- **KB4 fails and KB3 doesn't:** something else moved the picture, and it's looked for first.
- **KB6 fails:** the note says so, and the lead decides whether what's gained is worth the code.

## What I expect

The two choosings go from 7.9 ms to about 1.5 at Jackson Hole, standing. A lookup in a map costs some 20 to 50 ns here, against 1,450.

## As run, 2 January 2027

**On top of limit 2,** as the lead ruled on 29 December: the two land together, in two commits.

**KB1 and KB3: pass.** The comparing build (`kb-compare-8.py`) works out every kept bound again when it's used, and chooses every list a second time with fresh ones, in every frame:

| Flight | Frames | Bounds compared | That differ | Lists compared | That differ |
| --- | --- | --- | --- | --- | --- |
| Jackson Hole, the whole flight, 1440 x 900 | 8,400 | 40.1 million | none | 58,797 | none |
| Kennedy, 200 s, 1440 x 900 | 6,000 | 30.2 million | none | 41,997 | none |
| Jackson Hole with the minute's turn, 3456 x 2234 | 1,600 | 13.7 million | none | 11,197 | none |

**KB5, by sizes: 0.78 MB at most, under the 1 MB, after one change.** With limit 2 there can be 12,000 pieces, 0.38 MB of bounds. The map of 8,192 would have taken 0.80 MB, and both together 1.18. A map doubles its memory at 7,169, so it's now emptied at 7,168 and takes 0.40 (measured with the same types). In the flights above it held 7,065 at the most.

### GN6 and GN2 for limit 2 and the kept bounds together, 2 January 2027 (06:14 to 07:07 UTC)

**GN6: pass, and the frame takes half as long.** Warm flights at Jackson Hole on a quiet machine, four rounds, the three builds one after the other in changing order (`gn6.py`, `gn6.txt`). "Before" is the pictures' second commit.

| Both together, ms | The whole frame before | After | Longer by | The ground's part | All the rest |
| --- | --- | --- | --- | --- | --- |
| 1440 x 900, standing | 16.47 | **8.38** | -8.09 ± 0.35 | 8.74 to 1.28 | -0.65 ± 0.12 |
| 1440 x 900, taking off | 18.77 | **9.82** | -8.95 ± 0.58 | 9.55 to 1.42 | -0.86 ± 0.19 |
| 3456 x 2160, standing | 46.75 | **24.67** | -22.08 ± 2.57 | 28.98 to 6.55 | -0.35 ± 1.25 |
| 3456 x 2160, taking off | 47.39 | **31.18** | -16.22 ± 1.43 | 29.58 to 12.65 | 1.47 ± 0.61 |

- **Limit 2's own cost, without the kept bounds:** the ground's part is 0.26 ± 0.05 ms longer at 1440 x 900 standing and -0.30 ± 0.36 taking off. At 3456 x 2160 it's -0.11 ± 1.27 and 0.20 ± 0.38. In December, before the mend for out-of-date pieces, the last one was 1.40 ± 0.52.
- **One part is longer:** at 3456 x 2160, taking off, all that isn't the ground takes 1.47 ± 0.61 ms more. 1.30 of it is finishing the recorded commands for the card, which takes 8.2 ms there. Part of the cause: frames come faster, so the finer ground is there sooner. In those seconds 7% more is drawn, 1,971 draws for 1,847 (`draws6.py`). That accounts for some 0.6 ms. The rest I can't explain.
- **This machine draws without a graphics card,** and its processor is slower than a Mac's. So the milliseconds are this machine's. What's saved is arithmetic on the main thread, and that's saved on any machine.

**GN2: fails as worded,** timed again on this code. Flights at 3456 x 2160 with some 8,900 pieces kept, 9,284 at the most:

| Round | The middle, ms, 0.7 allowed | The worst, 2 allowed | Frames over 2 ms |
| --- | --- | --- | --- |
| 1 | 0.76 | **3.13** | 1 of 1,967 |
| 2 | 0.78 | **2.71** | 1 of 1,762 |
| 3 | 0.63 | 1.15 | none of 2,002 |
| 4 | 0.62 | 1.09 | none of 2,031 |

- **Two frames of 7,762 are over,** by 1.1 and 0.7 ms. The middle is over 0.7 in the first two rounds as well.
- **The same code without the kept bounds** had 0.61 to 0.64 in the middle and 1.53 at the worst, in the same four rounds.
- **A frame that lets pieces go is still shorter than before,** since the choosing takes some 20 ms less at this size.
- **The lead: accepted as failed as worded** (07:18 UTC). Looking only every few frames can follow as a measurement of its own, after Jackson Hole's buildings.

### KB6, 2 January 2027 (07:07 to 07:34 UTC)

Whole warm flights to Jackson Hole at 1440 x 900, two without the kept bounds and two with, in turn (`kb6.py`):

| Phase | The two choosings, ms | Less by | 4 ms asked | The whole frame, ms |
| --- | --- | --- | --- | --- |
| Standing | 7.54 to 0.78 | 6.76 | **pass** | 14.55 to 8.07 |
| Taking off | 7.99 to 0.87 | 7.12 | | 15.98 to 9.64 |
| To the city | 8.38 to 0.85 | 7.53 | | 14.66 to 6.83 |
| Over the city | 8.70 to 0.87 | 7.83 | **pass** | 16.42 to 7.21 |

- **I expected 1.5 ms standing,** and it's 0.8.
- **"No other part over 0.2 ms more" fails as worded, by 0.04 ms,** in one part and one phase. Taking off, finishing the recorded commands takes 0.24 ms more in the middle. It's the same part as above, and in all the other phases it's under the 0.2. **The lead: accepted** (07:37 UTC). The whole frame is 5 to 9 ms shorter in the same seconds.

### KB2 and the planted bugs, 2 January 2027 (07:36 to 08:01 UTC)

**KB2: pass.** The terrain crate's 63 tests pass in a debug build, 416 s, where each kept bound that's used is worked out again and compared. They pass in release too, 408 s. Two tests are left out as always, since they're run by hand.

**No test that measures time runs in debug in this crate.** There's one that does, PG6's in `mesh.rs`. It's run by hand, in release.

**Planted bugs, each in release and in debug** (`plant-bounds.py`, `planted.txt`): the plan's five, one of them in both places where it can be made, and one of my own, that the map is never emptied. **Six of the seven were caught, and one got through:**
- **The plan's second bug** is that a piece out of date uses its own kept bounds. It was caught where the shadows' pieces are chosen, and not where it's asked what's in view.
- **The test was too narrow, and now it isn't** (`f7fb6e4b`, a commit of its own, test code only). It looks from just over a piece that's out of date, so that only higher ground is in view. The piece has to count as in view until it's built again. Planted again, the bug is caught in release and debug.

### How often the map is emptied, 2 January 2027 (the lead's question beside KB5)

| Window | Emptied in a whole flight | of frames | Bounds asked for a frame: middle, most | Worked out a frame: middle, most |
| --- | --- | --- | --- | --- |
| 1440 x 900 | 1 | 27,416 | 251; 1,764 | 0; 402 |
| 2880 x 1800 | 3 | 12,259 | 193; 4,307 | 0; 916 |
| 3456 x 2234 | 4 | 9,808 | 197; 5,420 | 0; 1,665 |
| 3840 x 2160 | 4 | 8,456 | 236; 5,584 | 0; 1,196 |
| 5120 x 2880 | 7 | 5,717 | 252; 7,799 | 0; 1,368 |

So 7,168 places are enough. The most asked for in a frame, 7,799, counts a node each time it's asked for, and not each node once.

**KB4: pass,** 2 January 2027, 09:51 UTC. The five pictures of the ground and the six of the airport are the same to the byte, before and after.
