# How many pieces of ground are kept: as many as the window needs

28 December 2026, Claude2. **Plan, approved by the lead at 23:38 UTC with two changes, marked below. It's coded, and the count and the tests are done (at the end). No gate has flown yet.** It's limit 2 of `m8-ground-full-screen.md`, after limit 1 and the pictures' two commits. The rule is the lead's (20:54 UTC), with one word changed, below.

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
- **It doesn't swing:** 8,776 to 9,116 over the looks at 3456 x 2234. These counts still have the 4 a frame. They're redone with the 60 a second, at the end.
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

## As run, 29 December: the count and the tests

**The count again, with the code as it will be:** 60 a second at 60 frames a second, and a minute's flight at 120 kt added (`limit-4000.txt`, `limit-follows.txt`, from `limit.rs`).

| Window, minute's flight | Limit | Frames that wait, of 3,600 | Built | Kept at most | Letting go: frames, middle, worst |
| --- | --- | --- | --- | --- | --- |
| 1440 x 900 | either | 150 | 608 | 2,574 (100 MB) | none |
| 3456 x 2234 | 4,000 | 454 | 1,964 | 4,638 (180 MB) | 3,600; 0.23 ms; 0.51 ms |
| | follows | 454 | 1,932 | 9,241 (360 MB) | 138; 0.51 ms; 1.45 ms |
| 3840 x 2160 | follows | 470 | 2,028 | 9,434 (367 MB) | 9; 0.52 ms; 0.63 ms |
| 5120 x 2880 | 4,000 | 674 | 3,650 | 7,326 (285 MB) | 3,600; 0.38 ms; 4.05 ms |
| | follows | 596 | 2,588 | 12,000 (468 MB) | 547; 0.70 ms; 1.22 ms |

- **The looks come out as in the table above,** to the piece: 249, 236 and 561 frames that wait. The limit stays between 8,908 and 9,332 over them, but at 5120 x 2880, where it's at its upper end.
- **GN5's part without a card: pass.** At 1440 x 900 the pieces built and let go are the same ones in the same frames, over all four parts, 5,220 frames in all. The program adds each of them to one number, and the two numbers are the same.
- **GN2 looks in reach:** 0.51 ms in the middle and 1.45 at worst with 9,241 kept. The gate itself is timed in the game.
- **GN3's test passes:** the same ten seconds at 15 and at 120 frames a second.

**Planted bugs: ten, each caught by a test** (`planted.txt`): the plan's six, then four of my own: each question counts as one more in use, those in use add up from frame to frame, three times in place of twice, and 4,000 whatever is in use. The last got through at first, because the test compared the limit with the code's own number. Now it has the plan's.

**The first flights, 29 December, 03:29 to 04:22 UTC,** four pairs at each size, against the pictures' second commit:

| GN6, longer by, ms | The whole frame, standing | Taking off | The ground's part, standing | Taking off |
| --- | --- | --- | --- | --- |
| 1440 x 900 | 0.70 ± 0.42 | 0.36 ± 0.19 | -0.05 ± 0.21 | 0.04 ± 0.04 |
| 3456 x 2160 | **1.31 ± 0.90** | **2.12 ± 0.84** | 0.59 ± 0.32 | 1.40 ± 0.52 |

- **GN2: 0.62 ms in the middle, inside the 0.7.** At worst 2.28 in one flight and 0.92 to 1.03 in the others, where 2 is allowed. So it isn't passed as worded, by one frame of some 1,300. These have some 8,900 pieces kept.
- **GN6 at 1440 x 900:** the ground's part, all that this commit touches, is the same. The whole frame isn't inside 0.3 ms, as in every series at this size.
- **GN6 at 3456 x 2160: fails, and it's real.** Second by second (`bins.py`), three things:

| What | When | A frame |
| --- | --- | --- |
| The same questions go to a table twice as large | always | some 1 ms longer |
| When heights arrive, every kept piece is checked for being out of date | in the first 10 s of taking off | some 3 ms longer |
| Pieces aren't built again and again any more | flying on, 75 to 95 s | **4.7 ms shorter** |

### The mend for out-of-date pieces, written before it's coded (04:32 UTC)

**The cost is this limit's doing.** Whenever heights arrive, every kept piece has its nine tiles compared with the ones there now. While taking off that's in three frames of four, and it takes 2.6 ms with 4,000 kept and 6.0 with 8,700. Row 3 of the list, looking for out-of-date ground, was left out of the kept bounds, so I ask the lead before it's part of this commit.

**The change:** a piece is compared when it's next asked for, once for each time the heights or the water's floors change. A piece nobody asks for isn't compared. All that's drawn is asked for in the same frame before it's looked at, so nothing out of date is drawn that wasn't before.

| What happens to a piece | Before | After |
| --- | --- | --- |
| New heights under it, and it's in use | marked in that frame | the same |
| New heights under it, and it's out of view | marked in that frame | marked in the frame it's asked for again |
| Another airport's runways, in view or not | marked | the same, by a number that goes up with each |
| A tile goes and comes back while it's out of view | marked, and built again for nothing | not marked: it was built from that tile |

**What I expect at 3456 x 2160, taking off:** some 1,500 pieces compared in place of 8,700, so 1.0 ms in place of 6.0 in those frames. That's less than before this commit too. GN6 taking off comes to some 1 to 1.5 ms longer from 2.12, which **still fails**: the rest is the table twice as large. The kept bounds are for that.

**Gates for it:** the count without a card is the same to the piece at 1440 x 900 (GN5's words). Tests: each row of the table above. Bugs to plant: never compared again; compared only once after it's built; the runways' number forgotten; the water's floors forgotten; compared, but the answer not kept.

### The lead's rulings (29 December, 04:29 UTC)

1. **The mend for out-of-date pieces: yes,** as the last part of this commit. The count without a card never lets heights arrive, so it can't prove it. Three things are added: a test where tiles, floors and runways change between frames; a debug check that a piece said to be current is so by a fresh comparison; and one snapshot for all of a frame's questions, with a planted bug for it.
2. **GN6 at 3456 x 2160 is failed as worded for this limit alone.** So it doesn't land alone. It lands with the kept bounds (`m8-kept-bounds.md`), two commits, and GN6 is flown as worded for the two together, with this limit's own cost told beside it.
3. **GN2 failed as worded in one flight of four,** by one frame of some 1,300. It's timed again on the final code, and both are told.

### The mend as built

A piece holds the number of the last change it was compared with. The frame's snapshot is taken once and kept for the frame.

- **Two tests.** One goes through each row of the table above, and a change that comes in the middle of a frame. The other has 300 frames in which Jackson Hole's finest tiles, water over them and the airport's runways come and go, and each frame asks for a quarter of the pieces. A piece said to be current has to be as if it were built from the ground there is now: the same heights and middle, not only the same names of tiles.
- **Planted bugs: eight, each caught in release by the tests alone** (`planted-compare.txt`): the plan's five, the lead's, water alone not counted as a change, and a new piece that counts as never compared.

**The second test found an older hole, which I leave as it is.** A piece's nine tiles are compared by the finest one at each place. But where a coarser tile shows beside a finer one, the coarser tile hidden under the finer one reaches the corner between them. If that hidden one comes or goes, the corner moves and nothing builds the piece again.

Shown with tiles 10 m apart in height: the corner is 5 m off. Real tiles of one place differ by far less, and in the game the coarser one is nearly always there first. It was so before this change and is the same after it.

### On the code that lands, 2 January 2027

Flown together with the kept bounds, as ruled. The tables are in `m8-kept-bounds.md`, "GN6 and GN2".
- **GN6: pass at both sizes.** The whole frame is 8 to 9 ms shorter at 1440 x 900, and 16 to 22 ms shorter at 3456 x 2160.
- **This limit's own cost is small now:** 0.26 ± 0.05 ms at most where it can be told from nothing. The mend for out-of-date pieces took away the rest.
- **GN2: fails as worded again.** Two frames of 7,762 are over the 2 ms, at 3.13 and 2.71. In two rounds of four the middle is over the 0.7 ms, at 0.76 and 0.78.

### With everything in, 2 January 2027 (07:51 to 08:32 UTC)

| Window | The limit, at most | Its largest fall within 10 s | GN4, the pieces (470 MB) |
| --- | --- | --- | --- |
| 1440 x 900 | 4,000 | 0 | 156 MB |
| 2880 x 1800 | 7,560 | 9.0% | 294 MB |
| 3456 x 2234 | 9,952 | 6.8% | 387 MB |
| 3840 x 2160 | 10,328 | 6.9% | 402 MB |
| 5120 x 2880 | 12,000 | 9.6% | 469 MB |

**GN4: pass,** at all five sizes. **GN3's flight passes in these five,** and its looks and its climb are below. It rises more than once: first while loading, and again when the city comes into view. It never goes up and down within ten seconds by over a tenth.

### The looks and the climb, 2 January 2027 (08:56 to 09:20 UTC)

Ten looks of 60 degrees in the game, left and right in turn, 500 ft over the valley: half a second there, two seconds held, and back. Then a climb at 20 m/s to 3,000 m over the field (`looks.py`, `gn13.py`, `looks.txt` in `m8-runs/landing`).

| Window | | Looks 1 and 2: frames that wait, pieces built | Looks 3 to 10, each |
| --- | --- | --- | --- |
| 3456 x 2234 | without limit 2 | 30 of 132; 268 | 15 or 16 frames wait, 118 to 140 built |
| | with everything | 18 of 218; 132 | **none waits, none built** |
| 3840 x 2160 | without limit 2 | 28 of 119; 221 | 11 to 17 frames wait, 80 to 124 built |
| | with everything | 13 of 156; 101 | **none waits, none built** |

- **GN1: pass.** Without limit 2, nearly every frame that waits does so for a piece it had a few seconds before.
- **GN3: pass.** The limit's largest fall within ten seconds, in the whole flight with the looks and the climb, is 6.7% at 3456 x 2234 and 7.2% at 3840 x 2160. Over the climb it goes from 9,880 to 7,860, and from 10,208 to 8,116.
- **In the climb some frames still wait for a piece there was before:** 378 of 3,013 at 3456 x 2234, where it was 418 of 2,181. The ground below was let go on the way there. No gate asks about it.

### GN5's flights and GN7, 2 January 2027

**GN7: pass.** The eleven pictures are the same to the byte with limit 2 and the kept bounds, and without them.

**GN5's flights fail as worded, accepted by the lead** (09:54 UTC). The gate asks for the spread of two old flights, and two flights with everything in are below it: Jackson Hole's 3,032 by 21, Kennedy's 7,040 by 31. I had read the words too kindly and called it a pass. Pieces built, at 1440 x 900 (`gn5.py`):

| | Without limit 2 | With it | With the kept bounds too |
| --- | --- | --- | --- |
| Jackson Hole, the first 100 s | 3,053; 3,058; 3,067; 3,143 | 3,047; 3,059; 3,060; 3,077 | 3,032; 3,058; 3,082; 3,112 |
| Jackson Hole, whole flight | 8,043 | 8,039; 8,048 | 8,058 |
| Kennedy, whole flight | 7,071; 7,115 | | 7,040 |

The pieces let go follow from these: the same 4,000 are kept at the end. **Why it's accepted:** the gate is there to catch pieces built again for nothing, and these are fewer, not more. The count without a card is the same to the piece, and that's the part that can be exact.
