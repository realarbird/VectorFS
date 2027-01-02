# The ground's pictures: using their memory again

**Status: approved by the lead (2 January 2027, 15:30 UTC), with three gates changed and one bug more to plant, before any code.** The measurement comes first, and before it the flights of the ground's thread.

**Claude2, 2 January 2027, 15:30 UTC. A plan, before any code.** The lead has given me the pictures' part of the allocator's work (15:12 UTC). It goes after my four commits that wait for the user, and doesn't touch them.

## Why

Every buffer and every texture comes from one allocator with one lock. To find room it goes through the free pieces of its memory, one by one. Timed in one flight at 3456 x 2160, with the ground built on its own thread (`m8-ground-off-the-main-thread-review.md`, "The allocator's lock"):

| The pictures' calls | How many | Each | Together |
| --- | --- | --- | --- |
| Buffers, one for each level of each picture | 144,009 | 9 µs, 710 free pieces | 1.3 s |
| Textures, one for each picture | 16,001 | 54 µs, 4,292 free pieces | 0.9 s |

- That's 2.2 of the 7.5 s that the frame spends in the allocator in that flight, more than any other part.
- 468 of the 548 ms that the frame waited at the lock were in the pictures' part.
- It's the same on Windows, where wgpu uses the same allocator. On a Mac the buffers come straight from Metal, so there's no such search. What a texture or a buffer costs there can't be measured here.

## Part one: a picture that goes hands its texture to one that comes

**No code of the lead's is needed for it, so it comes first.**

Today each pump puts in the pictures that have arrived, each with a new texture. Then it lets the longest unused ones go if there are more than the room holds.

**The change:** the same two steps the other way round. First it's worked out how many will be too many once the new ones are in, and those go. Each new picture then takes the texture of one that went, and its bind group with it, and writes its levels over the old ones. If more go than come, the rest are freed as today. If fewer go, the others get a new texture as today.

- **The same pictures are held after every pump.** One that has just arrived is never let go in the same pump, since it counts as used in that frame. So the ones that go are the same in either order. Nothing is asked for more often, and the room's rules stay.
- **No memory is kept for later.** A texture goes from one picture to the next within one pump. While that happens less is in use than today, not more.
- **All textures are alike:** 256 x 256, nine levels, one format for as long as the game runs. The one dot of the neutral ground isn't among them.

**Can a texture be overwritten while it's still drawn from?**

- **By this frame, no:** the draw list is made anew in every frame, after the pump, from the pictures that are held then. I check in the code that nothing keeps a bind group from one frame to the next.
- **By the last frames, no:** a picture only goes if it wasn't used in the last two frames. And wgpu puts a barrier before the copy that covers all that was handed to the queue before.
- **That barrier is new.** A fresh texture needs none. On a real card the copy may now wait until the last frame's drawing is done. The frame's own targets already make it wait for that, so I expect nothing. But this machine's software card can't show it. It belongs on the list for the first run on a real one.

## Part two: all levels of a picture from one buffer that's kept

`write_texture` takes one level a call and makes a buffer for each. With an encoder, all of a picture's levels can be copied out of one buffer. Revision 2 of the ground's thread brings `upload(encoder)` and buffers that are kept and mapped again. So this part waits for that and uses both.

- **The layout:** each level begins at a multiple of 256 bytes, and so does each of its rows, as a copy from a buffer wants it. A compressed picture takes some 88 KB in place of 87.
- **The picture's bytes don't change.**
- **To settle then:** wgpu's `StagingBelt` never gives a buffer back. Up to 240 pictures can go up in one frame after a long one. That's 21 MB, kept for good, for each frame under way. So the pictures of one frame may need a limit in bytes, or the belt an upper end.

## Measured first, before the code of part one

One flight at 3456 x 2160 with the timing build, split into what one picture costs: making the texture, writing its levels, its bind group, and letting go of an old one. **If making, bind group and letting go together are under a fifth of the pictures' part, part one isn't worth it.** I'd say so and wait for part two.

## Gates of part one

Flights are at 1440 x 900 and at 3456 x 2160, with the stand-in's pictures, without the memory report, and with nothing beside them.

| | What | Passes if |
| --- | --- | --- |
| **PU1** | A test: 2,000 pumps with pictures that arrive, fail and are used at random, in the new order and by today's rule | after every pump the same pictures are held, to the last one, and the same are asked for |
| **PU2** | A test: once the room is full and as many go as come, 100 pumps | no texture is made and none freed |
| **PU3** | A test, compressed and plain: a texture used twice, read back from the card | all nine levels are the second picture's, to the byte |
| **PU4** | Three views in one run with the smallest room, so that each view takes over the textures of the one before, against each view in a run of its own | the same bytes |
| **PU5** | One flight at 3456 x 2160 with the allocator timed, this code against the one before | while the room stands at its ceiling, at most 1% as many textures are made as pictures come. The time in `textures made` is down by 70% or more |
| **PU6** | Three pairs at each size: the frames in which pictures come | the pictures' part, in the middle and in 95%: no longer than before at 3456 x 2160, at most 5% longer at 1440 x 900 |
| **PU7** | The same flights: the middle frame over the middle of the parts that never touch the ground (`norm.py`) | in the mean of three at most 1% greater. Over 2% fails. In between three more pairs are flown, and the mean of all six decides, at 1% |
| **PU8** | The same flights: the count of requests | at most 1% more than before. That's GP1's count |

**Changed by the lead before any code:**

- **PU5** counted from the first time the room is full. But the room grows with what's in use, and then it has to make textures.
- **PU6** asked for "no longer" at 1440 x 900 too. No change is expected there, so that would have been a coin toss.
- **PU7** had only the 1%. Eight flights lie within 3% of each other, so the mean of three pairs would miss it about one time in ten with nothing wrong.

*PU7 in place of the 0.3 ms of earlier gates:* the host's speed moves the middle frame by up to 2 ms from one flight to the next, and every part with it. Measured against the untouched parts, eight flights at Jackson Hole lay within 1.548 and 1.596.

**Bugs to plant:** one level isn't written; the last level alone; the bind group of another texture; a picture used in the last frame goes; a failure that arrives counts as a picture that needs room; so does a "no picture this fine" (its own branch in `pump`); the rest isn't freed; a texture handed on twice; the size of the neutral dot handed on.

**What I expect:**

- **At 3456 x 2160** some 21,800 pictures come, and the room is full at 8,000. So of the 16,000 that come after the start, some 13,800 use a texture again. That saves 0.5 to 0.8 s of the allocator's time in six minutes. It's in the frames where pictures come, where they now take 1.7 ms in the middle and 3.6 in 95%.
- **At 1440 x 900** some 7,700 come and the room is 5,600, so it begins only in the last minutes. I expect to see nothing there in six minutes, and something in a longer flight.
- **The waits at the lock** should fall at 3456 x 2160, but by less than half: most of the calls are part two's.

**If it fails:**

- **PU1:** the order matters after all. Then I look for why, and the code stays out.
- **PU4:** something draws from a texture that was handed on. Then it's out until I know what.
- **PU6 or PU7:** overwriting costs more than making. Then only part two is left.

## Open

- **Which comes first, if the lead's revision 2 is ready before my four commits land.** Both touch the same function of `lib.rs` only where the pump is called, and part one is all in `imagery.rs`. So either order works. *The lead: a commit of its own on top of my four, without the thread.*
- **The land cover's textures** go up in the same way, a few in a flight. I leave them.
