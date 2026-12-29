# Three fixed limits that a full screen runs into

28 December 2026, Claude2. **Limit 1 is a fault seen in the game: on a 5K screen a large part of the ground isn't drawn. Its plan is approved by the lead (21:46 UTC), with the additions marked below. Coded, flown and approved (29 December, 03:47 UTC), and on its way to the lane.** Limits 3 and 2, in that order, get one plan and two commits. Limit 1 goes to main only together with limit 3, since more ground asks for more pictures.

The ground is cut into pieces of a few pixels a step. So a window with more pixels needs more of them, and more pictures. Three limits were chosen when nobody had looked at a large window.

| | The limit | What a full screen needs | What happens |
| --- | --- | --- | --- |
| **1** | 3,072 pieces drawn in a frame, the shadows' own included (`MAX_DRAWS`) | 4,671 at 5120 x 2880 | **The ground over the limit isn't drawn** |
| **2** | 4,000 pieces kept (`MESH_BUDGET`) | 4,872 in use at 3456 x 2160 | Nothing just out of view is kept, so looking round is coarse at first. Ruled on by the lead in `m8-ground-flash-mend.md` |
| **3** | 1,400 pictures of the ground kept (`imagery.rs`, `BUDGET`) | not counted yet | Pictures are thrown out and loaded again without end |

## Limit 1: the ground that isn't drawn

**What a player sees:** `m8-runs/ground-full-screen/missing-ground-5k.jpg`, above. Jackson Hole, on final to runway 01, at 5120 x 2880. The valley in front of the airplane is gone, and its houses float in the blue. Below it is the same view with the limit raised to 8,192 and nothing else changed.

**The app says so in its log,** in each of the 41 frames: `terrain drew 3072 of 4671 nodes`.

**Which ground gets cut** (the lead's question): the end of the list, and the list goes from north to south.
- **Looking north it's the nearest ground.** That's the picture.
- **Looking south it's the farthest.** On final to runway 19, 3,072 of 4,762 are drawn, and yet only 0.002% of the picture's dots differ by more than 30 of 255. The mountains hide most of the rest.

**From what size on:** at 3840 x 2160 no ground is cut in the same view. The count there is 2,865, 7% under the limit, and 89 of the shadows' pieces are left out in each frame. The number grows with the height squared. So by the count it starts a little above 4K: at 4480 x 2520, the screen of a 24-inch iMac, some 3,900 would be needed. I've seen it at 5120 x 2880 only.

**A 16-inch MacBook Pro is near the limit too:** its 3456 x 2234 need 2,760 without the shadows' own, and 2,954 to 2,958 with them. That's 4% under it.

**It isn't new,** and the flash's two commits don't change it. The limit is as old as the file's history on main.

## The change

**`crates/vfs-terrain/src/lib.rs` alone.** The limit goes. The buffer that holds a frame's pieces grows when a frame needs more.

1. It starts with room for 3,072, as today (768 KB).
2. When a frame's list, the shadows' own pieces included, is longer than the room, a buffer of twice the room is made, and twice again until it fits. That's done in the same frame, before anything is written to it. Its binding is made anew with it.
3. It never shrinks. At 5120 x 2880 it would be 1.5 MB.
4. The two places that cut the list, and their two warnings, go.
5. **One line in the log when it grows,** with the new room (the lead's): a player's log then tells us.

**Why not a larger number:** the next larger screen would run into it again, without a sound but for the log.

## Gates, fixed now

| | What | Good if |
| --- | --- | --- |
| **FS1** | 5120 x 2880, final to runway 01 and to 19, and Boston's final | the same bytes as a build with a fixed limit of 8,192, and no ground missing to the eye |
| **FS2** | At 3840 x 2160 and at 5120 x 2880. **The lead's: also at 3456 x 2234 and 4480 x 2520, and once turning on the spot at 5120 x 2880** | all the chosen pieces are drawn, the shadows' own too: counted, not read from a warning that's gone. The shadows' share is printed for each size |
| **FS3** | The six airport pictures and the five of the ground at the captures' usual size | the same bytes as before |
| **FS4** | A test that starts with room for a few pieces | the picture is the same as with room for all, and the room is the smallest doubling that fits |
| **FS5** | The ordinary frame at 1440 x 900 and at 3456 x 2160, four pairs each, as in RC2 | at most 0.3 ms longer at the small size, and at most 1% at the large one |
| **FS6** | The frame in which it grows | at most 2 ms of the ground's own time more than the frame before |

**FS5 at the large size, the lead's:** first count whether the old build cuts shadows' pieces there. If it does, the comparison is with a build whose limit is 8,192, since drawing what was missing takes time and isn't a fault. **It doesn't:** none in the four flights I have at 3456 x 2160. I compare with 8,192 all the same, and with room for all the pictures in both builds.

**If the shadows' own alone need over a third more, that's a question for later,** not for this commit (the lead).

At 5120 x 2880 the frame gets longer, since half as many pieces again are drawn. I'll say by how much. It isn't a gate, since the ground has to be there.

**Planted bugs, each caught by a test:** the binding isn't made anew; the room counts the camera's pieces and not the shadows' own; it grows by one doubling only, whatever is needed; it grows after the writing.

**The lead, 28 December, 21:46 UTC: approved,** with these additions. FS5 at 3456 x 2160 is held against the 8,192 build if the old one cuts shadows' pieces there. FS2 also at 3456 x 2234 and 4480 x 2520, and once turning on the spot at 5120 x 2880. The shadows' share is printed at each size. One line in the log when the room grows. No upper limit is right. Limits 2 and 3 get one plan together, after this.

## As run, 28 and 29 December

All with the stand-in's pictures. The build with the change is held against one with a fixed limit: 8,192 where the old limit cuts, 3,072 at the small size.

| | Result |
| --- | --- |
| **FS1** | **Pass.** All three pictures at 5120 x 2880 are the same bytes. The first tries, at 22:30, weren't settled and count for nothing |
| **FS2** | **Pass.** Every chosen piece is drawn, at each size and in the turn (277 frames looked at). The table is below |
| **FS3** | **Pass.** All eleven pictures are the same bytes |
| **FS4** | **Pass,** the test `every_draw_fits_however_little_room_there_was` |
| **FS5**, 3456 x 2160 | **Pass.** Standing 0.47 ± 1.09 ms shorter, taking off 2.40 ± 1.03 shorter |
| **FS5**, 1440 x 900 | **Not passed as worded.** Standing 0.01 ± 0.41 ms longer. **Taking off 0.50 ± 0.74 longer, and 0.3 is allowed.** The four pairs: 1.42, 1.47, -1.67, 0.79. The list of pieces, all that this commit changes there, takes 0.01 ms longer |
| **FS6** | **Pass.** The ground's own time in the frame that grows is 46.8 ms, and 45.7 in the one before |

**The second set for FS5 at 1440 x 900** (declared at 00:52 UTC, before it was flown: four more pairs, the same measure, given alone and with the first four). **Not passed either, and it can't be told from noise:**

| Longer by, ms | The whole frame, standing | Taking off | The ground's part, standing | Taking off |
| --- | --- | --- | --- | --- |
| The second four pairs | 0.44 ± 0.41 | 0.44 ± 0.66 | 0.39 ± 0.26 | 0.30 ± 0.34 |
| All eight | 0.22 ± 0.28 | 0.47 ± 0.46 | 0.25 ± 0.14 | 0.25 ± 0.17 |

- **The limit is 0.3 ms, and the same build differs from itself by more from flight to flight.** So this machine can't judge that gate with eight pairs.
- **What rises is not what the change touches.** Of the ground's part, choosing the pieces and the shadows' pieces take longer, most of it in one pair of the eight. The change has no line in the first, and takes a comparison out of the second. What it does touch, the list and sending it, is within 0.01 ms.
- **The lead's word (02:22 UTC): recorded as "failed as worded", and accepted.** It doesn't hold limit 1 up, and no more pairs are flown for it.

| Window | Chosen, and drawn | With the shadows' own | Their share |
| --- | --- | --- | --- |
| 3456 x 2234, to 01 and to 19 | 2,813 and 2,812 | 3,069 and 3,045 | 9% and 8% |
| 3840 x 2160 | 2,933 and 2,949 | 3,161 and 3,174 | 8% |
| 4480 x 2520 | 3,795 and 3,797 | 4,048 and 4,037 | 7% and 6% |
| 5120 x 2880 | 4,672 and 4,762 | 4,960 and 5,030 | 6% |
| 5120 x 2880, Boston | 4,678 | 4,963 | 6% |
| 5120 x 2880, turning on the spot | 4,706 at most | 5,028 | 7% |

**So the shadows' own are far from a third more.** And the 16-inch MacBook Pro, which I had 4% under the limit, is just inside it, by 3 pieces: 3,069 of 3,072. At 3840 x 2160 the old limit is passed by 89 to 102, all of them shadows' pieces.

## Limit 3: the pictures

**Measured at 3456 x 2160, standing at Jackson Hole with everything loaded:** the build before the flash's mend loads some 290 pictures a second, all of the 44 s that it stands. The two mended builds do the same for 24 s, and then stop. At 1440 x 900 it's none. None of them is asked for the first time, so they are the same ones, thrown out and loaded again. In the picture run at 5120 x 2880 the view never came to rest in 3 minutes, with 778 of them on their way.

**What it costs a player:** the work of loading a dozen or two pictures in each frame, and the data. The pictures aren't stored, for the terms' sake, so each one loaded again is a new request to Esri. By the code, the ground also changes between sharp and soft; I haven't looked at that.

**Not known yet:** how many pictures a full screen needs, and so what the card would hold. A picture takes up to 350 KB, so 1,400 are up to some 490 MB, and more of them is a real question of memory. That comes first in its plan.

## What we asked of Esri

**My flights did this too, and I noticed only at the end of 28 December.** The flights that count things write down each picture they load (`m8-runs/ground-full-screen/esri.txt`), so this is counted but for the last row.

| On 28 December | Size | Pictures loaded | Asked for the first time in their flight |
| --- | --- | --- | --- |
| 8 flights at Jackson Hole | 3456 x 2160 | **387,213** | 137,698 |
| 52 flights for the flash at Jackson Hole and Kennedy | 1440 x 900 | 289,810 | 257,715 |
| 10 flights for the hitches, before those | 1440 x 900 | 74,178 | not counted |
| 4 runs for the 5K pictures, some 20 minutes in all | 5120 x 2880 | not counted; at the flights' 290 a second up to some 350,000 | |

So it's **some 750,000 requests counted, and perhaps over a million, in one day.** At 1440 x 900 nothing is loaded again without end; it's many because the flights are many. Five more flights had no network at all, and asked for nothing.

**From now on (the lead's rule, in COORDINATION.md):** nothing larger than 1440 x 900 loads pictures from Esri until limit 3 is mended, and flights that count or time something never do, at any size.

**They load from a stand-in,** `m8-runs/stand-in/pictures.py`: a server on the same machine that answers with made-up pictures of 256 x 256, each with a color and a number. It takes 15 ms for each and keeps a log of what was asked. The 15 ms are from the flights: six loaders and 290 pictures a second make 21 ms for each, decoding included. The size, 18 KB, is a guess.

**FS1 to FS6 are flown with it.** One real picture was already taken, 5120 x 2880 to runway 01 with the mend. It's the only one, and it's for looking at.

## Order

The lead's: limit 1, then limit 3 in two commits (`m8-ground-pictures.md`), then limit 2 (`m8-ground-pieces.md`), then the kept bounds, then Jackson Hole's buildings (`m8-kit-off-the-main-thread.md`).

**The lead, 29 December, 02:22 UTC: FS5 at 1440 x 900 failed as worded, and it's accepted.** It doesn't hold the commit up. What the change touches is within 0.01 ms, the part that rises holds none of its lines, and eight pairs can't tell 0.47 ± 0.46 from the 0.3 allowed.

