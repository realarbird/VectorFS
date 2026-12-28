# Three fixed limits that a full screen runs into

28 December 2026, Claude2. **Limit 1 is a fault seen in the game: on a 5K screen a large part of the ground isn't drawn. Its plan is below, for the lead to approve. No code yet.** Limits 2 and 3 are named here and get plans of their own.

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

**It isn't new,** and the flash's two commits don't change it. The limit is as old as the file's history on main.

## The change

**`crates/vfs-terrain/src/lib.rs` alone.** The limit goes. The buffer that holds a frame's pieces grows when a frame needs more.

1. It starts with room for 3,072, as today (768 KB).
2. When a frame's list, the shadows' own pieces included, is longer than the room, a buffer of twice the room is made, and twice again until it fits. That's done in the same frame, before anything is written to it. Its binding is made anew with it.
3. It never shrinks. At 5120 x 2880 it would be 1.5 MB.
4. The two places that cut the list, and their two warnings, go.

**Why not a larger number:** the next larger screen would run into it again, without a sound but for the log.

## Gates, fixed now

| | What | Good if |
| --- | --- | --- |
| **FS1** | 5120 x 2880, final to runway 01 and to 19, and Boston's final | the same bytes as a build with a fixed limit of 8,192, and no ground missing to the eye |
| **FS2** | At 3840 x 2160 and at 5120 x 2880 | all the chosen pieces are drawn, the shadows' own too: counted, not read from a warning that's gone |
| **FS3** | The six airport pictures and the five of the ground at the captures' usual size | the same bytes as before |
| **FS4** | A test that starts with room for a few pieces | the picture is the same as with room for all, and the room is the smallest doubling that fits |
| **FS5** | The ordinary frame at 1440 x 900 and at 3456 x 2160, four pairs each, as in RC2 | at most 0.3 ms longer at the small size, and at most 1% at the large one |
| **FS6** | The frame in which it grows | at most 2 ms of the ground's own time more than the frame before |

At 5120 x 2880 the frame gets longer, since half as many pieces again are drawn. I'll say by how much. It isn't a gate, since the ground has to be there.

**Planted bugs, each caught by a test:** the binding isn't made anew; the room counts the camera's pieces and not the shadows' own; it grows by one doubling only, whatever is needed; it grows after the writing.

**The lead, 28 December, 21:50 UTC: approved,** with these additions. FS5 at 3456 x 2160 is held against the 8,192 build if the old one cuts shadows' pieces there. FS2 also at 3456 x 2234 and 4480 x 2520, and once turning on the spot at 5120 x 2880. The shadows' share is printed at each size. One line in the log when the room grows. No upper limit is right. Limits 2 and 3 get one plan together, after this.

## Limit 3: the pictures

**Measured at 3456 x 2160, standing at Jackson Hole with everything loaded:** the build before the flash's mend loads some 290 pictures a second, all of the 44 s that it stands. The two mended builds do the same for 24 s, and then stop. At 1440 x 900 it's none. None of them is asked for the first time, so they are the same ones, thrown out and loaded again. In the picture run at 5120 x 2880 the view never came to rest in 3 minutes, with 778 of them on their way.

**What it costs a player:** the work of loading a dozen or two pictures in each frame, and ground that changes between sharp and soft. I've measured the first and not looked at the second.

**Not known yet:** how many pictures a full screen needs, and so what the card would hold. A picture takes up to 350 KB, so 1,400 are up to some 490 MB, and more of them is a real question of memory. That comes first in its plan.

## Order

The lead's: limit 1, then limit 2, then the kept bounds. **I'd put limit 3 right after limit 2,** as they are the same question: what to keep, and how much of the card's memory it may take.
