# What every frame sends to the card, without the allocator

2 January 2027, 16:10 UTC, the lead. **Status: plan, before any code. It builds on the ground thread's revision 2 (`89912c13`), so it's coded once that has its verdict, and lands after it.** Claude2 reviews this note, and flies SW4 when its machine is free.

## Why

Each `queue.write_buffer` makes a buffer of its own and lets it go a frame or two later, however few bytes it is. Every one goes to the card's allocator, which looks through its free chunks one by one. A frame makes some 15 of them even when nothing arrives.

Claude2 timed it over a flight of 30 minutes at 1440 x 900 ([m8-ground-off-the-main-thread.md](m8-ground-off-the-main-thread.md), the end): **0.5 to 0.65 ms of every frame from the sixth minute on, and 1.0 to 1.6 ms in 99% of them.** The view's buffers are 7 of them a frame, the airport kit's 7, and the ground's draw list is the dearest at 74 µs. It's the same search on Windows. On a Mac there's no such search, but each is still a new Metal buffer; what that costs can't be measured here.

## The change

**`Gpu::write(&buffer, offset, bytes)`**, for what a frame writes anew each time. The bytes go straight into a buffer that's kept from frame to frame (revision 2's `Belt`), and the copy is recorded into an encoder of its own. The renderer hands that encoder in just before the frame's own, in the same `submit`.

- **That's when `write_buffer`'s bytes arrive today too:** wgpu puts them into an encoder of its own before the next `submit`. So nothing changes in the order, also for the passes that write after the frame's encoder is begun (clouds, occlusion, the exposure, the smoothing over frames).
- **Who uses it:** the renderer's view, light and cascade views, lamps and tone map; exposure, occlusion, smoothing, clouds and their shadow, stars, rain; the ground's, the buildings', the cockpit's and the kit's draw lists; the runways' lights.
- **Who doesn't:** whatever is written once (meshes, catalogs), and the panel, which hands in commands of its own in between. They stay with `queue.write_buffer`.
- **One buffer, one way.** Within a frame `write_buffer`'s bytes come before `Gpu::write`'s, whatever the order in the code. So no buffer may be written both ways.

**Revision 2 gets simpler by it.** With the copies going in before the frame, the ground can write a piece's points as soon as it has a place. `GeometryPass::upload`, the list of pieces that wait and the points they hold until then all go. A frame that's prepared and not drawn loses nothing, as its copies wait in the encoder. If a place is given again before they're handed in, both copies are there in their order, and the later one stays.

The pictures' second part (Claude2, [m8-picture-uploads.md](m8-picture-uploads.md)) can use the same encoder and belt for its levels.

## Gates

| | What | Passes if |
| --- | --- | --- |
| **SW1** | The captures at Jackson Hole, Kennedy, Amsterdam and Boeing Field, by day and by night | the same bytes as before |
| **SW2** | A test with the renderer, the ground, clouds and rain: 30 frames, then the allocator's report straight after a frame is handed in | no "(wgpu internal) Staging" buffer in it. The same test sees some with today's code |
| **SW3** | A test: a buffer written twice in a frame; at an offset; in a frame that's prepared and not drawn; 100 frames handed in without waiting, each with other bytes | the last bytes, in their place, and each frame's own |
| **SW4** | Three pairs of flights from Jackson Hole at 1440 x 900, 12 minutes each, and one pair with the allocator timed | the allocator's time in a frame from the sixth minute on is under 0.1 ms in the middle frame. The middle frame over the parts that don't change: at most 1% longer passes, over 2% fails, in between three more pairs decide at 1% |
| **SW5** | OG20, OG21, OG22 and OG23 on the simpler ground | as they are. Only the calls that go away change in them |

**Bugs to plant:** the writes' encoder handed in after the frame's; it isn't handed in at all; the belt not handed back; one pass still with `write_buffer`; the offset left out; an encoder dropped when a frame isn't drawn; a place given again with the earlier points written last.

**What I expect:** 0.4 to 0.6 ms off every frame at 1440 x 900 after the first minutes on this machine, less on a faster one. At 3456 x 2160 more, as the draw list is three times as long. Nothing anyone sees.

**If it fails:** SW1 or SW3, and it stays out until the reason is known. SW4's first half, and some caller was missed: find it by name in the timed flight. SW4's second half, and the encoder more a frame costs more than it saves: then only the draw lists and the lights go this way.
