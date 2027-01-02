# The runways' mesh sent up in parts: the lead's review

2 January 2027. Review of `8216bd48` against its plan `4fba31a6` (`m8-runways-upload.md`, Antigravity's). **Not approved yet: one thing has to change, and one should.** The rest holds.

**The way it's done is right:** the old mesh stays drawn until all of the new one is there, the cursor's ranges are right, the other mode is as it was, and it stays inside one crate.

## What I measured

The request said no real tiles of Kennedy were there to time it with. This container has them, so I did, in a software renderer, at two airports with the layout the game makes itself (`m8-runs/runways-upload-review/`).

| | Kennedy | Amsterdam |
| --- | --- | --- |
| The mesh | **38.0 MB** | 35.3 MB |
| Sent whole, as today | 20.5 ms in one frame | 20.8 |
| In parts of 512 KiB | **73 frames,** 0.1 ms each, the last one **4.4** | 68 frames, the last one 6.0 |
| In parts of 2 MiB | 19 frames, 0.9 ms at most, the last one 4.3 | 17 frames, the last one 6.2 |
| In parts of 4 MiB | 10 frames, 1.8 ms at most, the last one 4.3 | 9 frames, the last one 6.3 |

The gate's stand-in for Kennedy was 9 MB, a quarter of the real one.

## 1. Has to change: the runways may never appear

While map tiles come in, the game lays the runways on the new ground at most every 2 s (`main.rs`, `runways_laid`). Each time the mesh is made again, and the plan drops what was being sent. 73 frames take 2.4 s at 30 frames a second. So where the ground goes on changing, no mesh is ever finished.

Kennedy, the ground changed every 2 s for 21 s:

| Frames a second | Whole, as today | 512 KiB | 2 MiB | 4 MiB |
| --- | --- | --- | --- | --- |
| 30 | shown 11 times | **never** | 10 times | 11 |
| 20 | shown 11 times | **never** | 10 times | 11 |

**Two changes to the plan, which I make as its reviewer, before the code is written again:**
- **What has been started is finished.** A newer mesh waits for it, and a still newer one takes the waiting one's place. `Clear` still drops both. `mark_shown` gets the number of the mesh that was finished, so `built()` stays false until the newest is there. That's what the game does today: the last whole mesh is drawn until the next one. RU3's "drops the older one" and "a stale one is dropped" go.
- **The parts are 2 MiB.** That's 0.9 ms a frame here, and 0.6 s at Kennedy at 30 frames a second.

**A new gate, RU8:** with a small part's size, and a new mesh coming every few frames, fewer than one upload takes, meshes still go on being shown, each whole, and in the order they came. Planted bug: the started one dropped.

## 2. Should change: the last frame

It takes 4.4 ms at Kennedy and 6.0 at Amsterdam, whatever the parts' size. 3.9 and 5.5 of that is `light_ups`, one direction for each of 6,632 and 8,285 lights, and 0.5 is letting the mesh go. The directions can be worked out where the mesh is built, on the other thread, and come with it. The synchronous way then does the same.

**A new gate, RU9:** no step over 2 ms at either airport, the last one included. I time it with the same patch, so nobody else needs the tiles.

## 3. Small

- RU4 compares pictures at Jackson Hole with 512 KiB parts. Give the test a part's size of its own, 16 KiB say, so that real buffers are put together from many parts.
- Neither airport here has a grass runway or floodlights in its mesh, so `TurfMesh::from_buffers` and the flood buffer are only tested by their ranges. One picture of a made-up airport with a grass runway and a floodlight, both ways, closes that.
- `Chunk::first_for_buffer` is read by tests only. It can go.
- The note's "about 10 MB" and the 18 frames want the real numbers above.

## After that

I read the new commit, time RU9, and run the full check and the other two systems' check myself before it lands.
