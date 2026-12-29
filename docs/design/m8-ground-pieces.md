# How many pieces of ground are kept: as many as the window needs

28 December 2026, Claude2. **Plan, approved by the lead at 23:38 UTC with two changes, marked below. Nothing is coded.** It's limit 2 of `m8-ground-full-screen.md`, after limit 1 and the pictures' two commits. The rule is the lead's (20:54 UTC), with one word changed, below.

**What a player gets:** in a large window, looking to the side and back no longer shows coarse ground each time.

## What's wrong

The game keeps 4,000 pieces of ground. One that isn't used goes when there are more. At 3456 x 2234 the view alone uses 4,476. So nothing just out of view is kept, and each look to the side builds the whole view again. Then looking back does it once more.

## The rule

**The limit follows what's in use: twice the pieces used in this frame, never under 4,000 and never over 12,000.** It goes up at once. **It comes down by at most 60 pieces a second,** by the time between frames. A pause counts as a quarter of a second at most. So a glance at the sky costs nothing.

*The lead's change.* I had 4 a frame. This machine's 15 frames a second make 60 a second of that, and GN3 would pass here. A Mac at 120 frames would make it 480 a second: over half the limit gone in ten seconds.

**The word changed: "in this frame" where the lead wrote "in the last two".** A frame's list already has all that the next one needs, since the flash's second commit. Two frames together would count a piece and the four that replace it. That's by reasoning; I counted only the rule as I have it here.

**A piece in use is never let go,** as now, even if that takes more than the limit.

## Counted without a card (`limit.rs`)

The real choosing of pieces, on Jackson Hole's real heights, 12 pieces built a frame. Ten looks of 60 degrees to the side and back, 600 frames:

| Window | Limit | Frames that wait for finer ground | Pieces built | Kept at most |
| --- | --- | --- | --- | --- |
| 1440 x 900 | 4,000 | 54 | 634 | 1,934 (75 MB) |
| | follows | 54 | 634 | the same |
| 3456 x 2234 | 4,000 | **600 of 600** | 7,200 | 4,500 (175 MB) |
| | follows | **249** | 2,982 | 7,458 (290 MB) |
| 3840 x 2160 | 4,000 | 600 | 7,200 | 4,588 (178 MB) |
| | follows | 236 | 2,818 | 7,382 (287 MB) |
| 5120 x 2880 | 4,000 | 600 | 7,200 | 5,064 (197 MB) |
| | follows | 561 | 6,726 | 11,766 (458 MB) |

- **What still waits** is the first look to each side: that ground is new. At 5120 x 2880 the first look takes most of the 600 frames.
- **Two seconds at the sky, then three at the ground, twice:** 24 to 28 pieces built with the rule at the three large sizes, and 1,796 to 4,408 without it.
- **It doesn't swing:** 8,776 to 9,116 over the looks at 3456 x 2234. These counts still have the 4 a frame, so they're redone with the 60 a second.
- **No frame falls back to coarse ground** that was fine the frame before, in any row. That's the flash's second commit, and it stays so.

**Is a plain number better?** A plain 8,000 does nearly the same up to 3840 x 2160, and holds 310 MB in a small window that flies far enough. The rule holds 155 MB there. So I'd keep the rule.

**Letting go isn't timed at 8,000 to 10,000 kept yet.** With 4,000 it took 0.3 ms in the middle and 0.8 ms at worst, on a machine with other work. It looks at each kept piece, in each frame that builds one while the limit is reached.

## Gates, fixed with the lead's word

Flown with the stand-in for the pictures, on top of limit 1 and the pictures' two commits.

| | What | Good if |
| --- | --- | --- |
| **GN1** | Ten looks to the side and back, in the game at 3456 x 2234 and at 3840 x 2160, before and after: frames that wait, and pieces built | after the first look to each side, none waits for a piece it had |
| **GN2** | The time to let go, with 8,000 to 10,000 kept | at most 0.7 ms in the middle and 2 ms at worst (the lead's) |
| **GN3** | A test: the same ten seconds at 15 and at 120 frames a second (the lead's). And the limit over a flight: Jackson Hole's start, the looks, and a climb to 3,000 m | the same limit within 1% in the test. In the flight it never rises and falls by over 10% within 10 seconds, but for the first rise |
| **GN4** | What the card holds in all, and for the pieces, at the five sizes | the pieces at most 470 MB |
| **GN5** | The recorded flights at 1440 x 900, Jackson Hole and Kennedy | *The lead's:* in the count without a card, the same to the piece. In the flights, pieces built and let go within the spread of two flights of the old build |
| **GN6** | The ordinary frame at 1440 x 900 and 3456 x 2160, four pairs each | at most 0.3 ms longer, and at most 1% |
| **GN7** | The six airport pictures and the five of the ground | the same bytes |

**Planted bugs, each caught by a test:** the limit doesn't follow; it falls at once; it falls by the frame (the lead's); it has no lower end; it has no upper end; a piece in use counts against it and goes.

## What each result means

- **GN2 fails:** letting go looks at the pieces only every few frames, a few dozen at once. That gets its own measurement before it's chosen.
- **GN3 fails:** a plain number, as the lead said, with the numbers beside it.
- **GN4 fails:** the upper end comes down to what fits.
