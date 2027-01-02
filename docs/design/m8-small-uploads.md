# What every frame sends to the card, without the allocator

2 January 2027, 16:10 UTC, the lead. **Status: plan. Its gates were changed by Claude2's reading at 16:08 UTC, before any flight (the end). It builds on the ground thread's revision 2 (`89912c13`), so it's coded once that has its verdict, and lands after it.** Claude2 reviews this note, and flies SW4 when its machine is free.

## Why

Each `queue.write_buffer` makes a buffer of its own and lets it go a frame or two later, however few bytes it is. Every one goes to the card's allocator, which looks through its free chunks one by one. A frame makes some 25 of them even when nothing arrives (Claude2's count: the view 7, the airport kit 7, effects 3, clouds 2, runways 2, and one each for the ground's draw list, the cockpit, the airplane and the glow over towns).

Claude2 timed it over a flight of 30 minutes at 1440 x 900 ([m8-ground-off-the-main-thread.md](m8-ground-off-the-main-thread.md), the end): **0.5 to 0.65 ms of every frame from the sixth minute on, and 1.0 to 1.6 ms in 99% of them.** The ground's draw list is the dearest at 74 µs. It's the same search on Windows. On a Mac there's no such search, but each is still a new Metal buffer; what that costs can't be measured here.

## The change

**`Gpu::write(&buffer, offset, bytes)`**, for what a frame writes anew each time. The bytes go straight into a buffer that's kept from frame to frame (revision 2's `Belt`), and the copy is recorded into an encoder of its own. The renderer hands that encoder in just before the frame's own, in the same `submit`.

- **That's when `write_buffer`'s bytes arrive today too:** wgpu puts them into an encoder of its own before the next `submit`. So nothing changes in the order, also for the passes that write after the frame's encoder is begun (clouds, occlusion, the exposure, the smoothing over frames).
- **Who uses it:** the renderer's view, light and cascade views, lamps and tone map; exposure, occlusion, smoothing, clouds and their shadow, stars, rain; the draw lists of the ground, the buildings, the airplane, the cockpit and the kit (the last three are one type of pass); the runways' lights.
- **Who doesn't:** whatever is written once (meshes, catalogs), and the panel, which hands in commands of its own in between. They go through `Gpu::write_once`, which is `write_buffer` by another name.
- **One buffer, one way.** Within a frame `write_buffer`'s bytes come before `Gpu::write`'s, whatever the order in the code. So no buffer may be written both ways. **Clippy refuses `write_buffer` itself everywhere else** (`clippy.toml`), so whoever adds a write has to choose.
- **Only the thread of the frames can write,** as `Gpu` has a cell and no lock for it. Otherwise a frame could wait there again.

**Revision 2 gets simpler by it.** With the copies going in before the frame, the ground can write a piece's points as soon as it has a place. `GeometryPass::upload`, the list of pieces that wait and the points they hold until then all go. A frame that's prepared and not drawn loses nothing, as its copies wait in the encoder. If a place is given again before they're handed in, both copies are there in their order, and the later one stays.

The pictures' second part (Claude2, [m8-picture-uploads.md](m8-picture-uploads.md)) can use the same encoder and belt for its levels.

## Gates

| | What | Passes if |
| --- | --- | --- |
| **SW1** | The captures at Jackson Hole, Kennedy, Amsterdam and Boeing Field, by day and by night | the same bytes as before |
| **SW2** | A test with the renderer, the ground, clouds and rain: 30 frames, then the allocator's report straight after a frame is handed in | no "(wgpu internal) Staging" buffer in it. The same test sees some with today's code |
| **SW3** | A test: a buffer written twice in a frame; at an offset; in a frame that's prepared and not drawn; 100 frames handed in without waiting, each with other bytes | the last bytes, in their place, and each frame's own |
| **SW4** | Three pairs of flights from Jackson Hole at 1440 x 900, 12 minutes each, and one more with the allocator's calls counted by who makes them | **The count:** the middle frame makes no buffer to write with, and every part that still makes some is named. **The time:** from the sixth minute on, the middle frame over the parts that write nothing (the choosing, the shadow casters, `recording/geometry` and `recording/shadows`, once Claude2 has checked that in the code) is at least 2% shorter in the mean of three. Under that it isn't worth a second way of writing |
| **SW5** | OG20, OG21, OG22 and OG23 on the simpler ground | as they are. Only the calls that go away change in them |

**Bugs to plant:** the writes' encoder handed in after the frame's; it isn't handed in at all; the belt not handed back; one pass still with `write_buffer`; the offset left out; an encoder dropped when a frame isn't drawn; a place given again with the earlier points written last.

**What I expect:** 0.4 to 0.6 ms off every frame at 1440 x 900 after the first minutes on this machine, less on a faster one. At 3456 x 2160 more, as the draw list is three times as long. Nothing anyone sees.

**If it fails:** SW1 or SW3, and it stays out until the reason is known. SW4's first half, and some caller was missed: find it by name in the timed flight. SW4's second half, and the encoder more a frame costs more than it saves: then only the draw lists and the lights go this way.

## Claude2's reading (16:08 UTC), all before any flight

The idea holds and the order stays. What changed above by it: the count of 25, SW4's two halves (as first written it passed if nothing was gained, a missed caller or two got through, and the time was measured against parts that this change touches), the cell in place of a lock, and clippy's rule.

**One point needs nothing:** copies would pile up if frames were prepared and never handed in, with the window hidden or its surface gone. That can't happen. `prepare` is only called by `Renderer::render`, which hands in at its end, and the window asks for its surface before it calls that. Only tests prepare without drawing. `Gpu::write` says that nobody else is to call it.
