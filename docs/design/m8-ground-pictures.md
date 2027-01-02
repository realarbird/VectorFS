# The ground's pictures at a full screen: asked for once, in a quarter of the memory

28 December 2026, Claude2. **Plan, approved by the lead at 22:40 UTC: compressed pictures (B), without C, in two commits.** Both are coded. What has flown is at the end. It's limit 3 of `m8-ground-full-screen.md`. Limit 1 goes to main only together with it.

**What a player gets:** the game stops asking for the same pictures again and again in a large window. That's data and work. It also stops taking more of the card's memory the larger the window is.

## What's wrong

The game keeps 1,400 pictures of the ground. One that no piece showed in the last two frames goes when there are more. They aren't stored on disk, so what goes has to be asked for again.

**A picture that arrives before its piece is built counts as not used, and goes after two frames** (the lead's guess, and it's right). Then it's asked for again, until the piece is there. In the flights at 3456 x 2160, second by second (`m8-runs/ground-pictures/standing.txt`):

| Standing at Jackson Hole | Pieces being built | Pictures loaded |
| --- | --- | --- |
| Before the flash's mend | all of the 44 s | some 290 a second, all of the 44 s |
| Each of the two mended builds | the first 24 s | some 290 a second, the first 24 s |
| | none after that | **none after that** |

**The same in a count without a card or a network** (`pictures.rs`): the real choosing of pieces, on Jackson Hole's real heights, with 5 pictures and 2 pieces a frame. The first 40 s at 3456 x 2234:

| | Asked for | Different ones |
| --- | --- | --- |
| Today's rule | 11,701 | 4,093 |
| A picture counts as used when a piece wants it, built or not | 4,093 | 4,093 |

**But that alone isn't enough.** In a large window more are in use than the limit, so everything out of use goes at once. A look to the side and back asks for the whole view again.

## How many, and how much memory

A picture is 256 x 256 with its smaller copies: 350 KB as it is now. "In use" is with the rule above.

| Window | In use at rest | In use at most, while it loads | Memory for those |
| --- | --- | --- | --- |
| 1440 x 900 | 694 | 912 | 320 MB |
| 2880 x 1800 | 1,975 | 2,554 | 890 MB |
| 3456 x 2234 | 2,722 | 3,531 | **1,240 MB** |
| 3840 x 2160 | 2,828 | 3,657 | 1,280 MB |
| 5120 x 2880 | 4,506 | 5,808 | **2,030 MB** |

**Today's 1,400 aren't a real limit either:** what's in use is never thrown out, so the game already holds 960 MB at rest at 3456 x 2234.

That's over your 700 MB at every size but the small one.

## The choice

| | What | In use at most, 3456 x 2234 | 5120 x 2880 | What it costs |
| --- | --- | --- | --- | --- |
| **A** | Pictures as they are, room for what's in use | 1,240 MB | 2,030 MB | Memory. A card with 2 GB can't do the last |
| **B** | **Compressed pictures** (BC7, a quarter of the size) | **310 MB** | **510 MB** | Some 3 ms more for each picture, on the loader's thread. The picture's bytes change |
| **C** | The next coarser picture where a piece is under 128 pixels wide | 1,000 MB | 1,650 MB | A fifth fewer requests too. But the ground there gets softer in theory, and it isn't enough alone |

**I'd take B,** and leave C.

- **What it looks like:** I compressed a piece of the one real 5K picture I have. The difference is 45 dB, and 0.07% of the values are off by more than 8 of 255. `m8-runs/ground-pictures/plain-and-compressed.jpg` shows both at three times their size, and I can't tell them apart. The older BC1 takes half of that again, but it's at 39 dB, with 0.8% off by more than 8.
- **The time:** 2.3 to 5.4 ms for a picture with its smaller copies, measured beside the running gates, so it's less on a quiet machine. It's on the six loader threads, not in the frame. Sending to the card gets four times less.
- **No new library:** one kind of block (mode 6) is enough for photographs, some 100 lines. The experiment is `bc7.rs`.
- **Which cards can't:** nearly every desktop card can, Apple's own too. Where the card says it can't, the pictures stay as they are now, with today's limit for what's not in use.

## The change, in two commits

**The first is the rule alone,** points 1 and 4, with the pictures as they are and the limit at 1,400. No picture's bytes change. **The second is points 2 and 3.** On main they go together with limit 1, unless the second gets stuck.

1. **In use is what a piece wants,** drawn or still being built, and what a drawn piece shows meanwhile. *Added while coding:* also what a built piece wants that waits for the ones beside it. A piece gives way to its four smaller ones only when all four are there, and until then the built ones are in no list. The test found it: 358 requests for 222 pictures without that, and 222 with it. My count above builds two pieces a frame and didn't see it.
2. **The loader compresses** each picture and its smaller copies, where the card can. `vfs-render` asks the card for it: one line.
3. **The room is 5,600 pictures, 490 MB: as much memory as today.** If twice what's in use is more, the room is that, but never over 8,000 (700 MB). What's in use is kept in any case. It follows as the pieces' limit does: up at once, and down by at most 60 a second, by the time between frames (the lead's, 23:38 UTC; the counts here have 4 a frame).
4. **A line in the log, once a minute at most,** when pictures are asked for again within a minute of the first time, with how many (the lead's).
5. The order in which pictures are asked for stays.

**Why not just what's in use:** a look away and back must cost nothing. With this room the look to the side and back asks for nothing twice, at every size. At 5120 x 2880 it needs the 8,000 for that: with 5,600 it asks for 3,922 where 1,961 are new.

**What's left over:** a minute's turn over new ground right after the start and the look, all counted together, asks for some twice.

| All of it together: loading, standing, looking, turning | Asked for | Different ones | Over |
| --- | --- | --- | --- |
| 3456 x 2234, today's rule | 34,505 | 10,774 | 220% |
| 3456 x 2234, room for 5,600 | 13,265 | 12,363 | 7.3% |
| 3456 x 2234, room for 8,000 | 12,664 | 12,363 | **2.4%** |
| 2880 x 1800, 5,600 and 8,000 | 8,996 and 8,802 | 8,775 | 2.5% and 0.3% |
| 5120 x 2880, 8,000 | 20,868 | 19,403 | 7.6% |

So your 2% is missed in that turn at the larger sizes, even with 700 MB. **I'd keep the 2% for the recorded flights,** since those are what players do. And I'd print this turn's number beside them without a limit.

## Gates, fixed at 23:20 UTC on 28 December, before any flight

All flights with the stand-in (`m8-runs/stand-in/pictures.py`), whose own log is the count. The first commit is held to GP2, GP3, GP7, and to GP6 as "the same bytes". Its GP1 and GP4 are told without a limit.

| | What | Good if |
| --- | --- | --- |
| **GP1** | The recorded flight to Jackson Hole at the five sizes, and Kennedy at 1440 x 900 | requests at most 2% over the number of different pictures. The minute's turn is printed beside them, without a limit |
| **GP2** | The same flights, a minute standing once all is loaded | no request |
| **GP3** | The same flights: requests for heights, ground cover and the map | told, no limit |
| **GP4** | What the card holds in all, at the five sizes, from the graphics library's own report | the pictures at most 700 MB, and at 1440 x 900 no more than before |
| **GP5** | The encoder against a decoder of its own, on photographs and on hard blocks: one color, black and white, a sharp edge | at least 42 dB on photographs, and one color within 1 of 255 |
| **GP6** | The six airport pictures and the five of the ground, with the real pictures, before and after | none of the ground's dots off by more than 12 of 255 but for 0.1% |
| **GP7** | The ordinary frame at 1440 x 900 and 3456 x 2160, four pairs each | at most 0.3 ms longer, and at most 1% |
| **GP8** | From the launch to the start at Jackson Hole, cold and warm, three each | at most 0.5 s later |
| **GP9** | The frames in which pictures arrive | no longer than before |
| **GP10** | A card that can't: the feature turned off in a test | the ground is the same bytes as before the change, and the log says so once |

**The lead's additions to the second commit:**
- **The encoder counts in whole numbers,** so a picture comes out the same on every machine. A test pins a few blocks' bytes.
- **Seams (GP6):** two neighboring pictures are compressed apart. The dots along their edges may not differ more than those inside. One picture for the eye where edges meet on flat water or snow.
- **Alpha** comes back as 255, or no shader reads it.
- **The smallest copies,** 2 x 2 and 1 x 1, take a whole block. They're tested by reading them back.
- **GP6's before and after go to the lead first,** as crops at full size for the user: Jackson Hole's final, a city, water and snow.

**A test that fails on today's code** (the lead's): more pictures wanted than the limit, some of their pieces not built, standing still. No picture is asked for twice.

**Planted bugs, each caught by a test:**
1. The pictures of unbuilt pieces don't count as used, or those of pieces that wait for the ones beside them.
2. The room doesn't follow: 5,600 whatever is in use.
3. The room falls at once after one frame with few pieces, or by the frame and not by the second (the lead's).
4. The smaller copies aren't compressed right: a wrong row length.
5. The two ends of a block's colors are swapped, and the order of its dots isn't.
6. The log's line comes in every frame.

## What each result means

- **GP1 fails at the small size:** something else throws pictures out, and I look for it before anything lands.
- **GP6 fails:** the lead and the user decide with the pictures. The fallback is A with the coarser pictures of C.
- **GP8 fails:** the pictures go to the card uncompressed first and are compressed later, or the start doesn't wait for the finest.

## As run, 29 December

### GP7, the first flights: the first commit failed, and why

Four pairs at each size, against the build with limit 1 alone:

| Longer by, ms | The whole frame, standing | Taking off | The ground's part, standing | Taking off |
| --- | --- | --- | --- | --- |
| 1440 x 900 | **1.29 ± 0.20** | **0.68 ± 0.31** | 1.42 ± 0.05 | 1.29 ± 0.08 |
| 3456 x 2160 | **6.06 ± 2.31** | **2.73 ± 2.57** | 5.48 ± 1.31 | 2.64 ± 1.60 |

**All of it is in choosing the pieces:** 1.46 ms more in each of the four pairs. The new rule asks if a piece is in view one more time than before, and each time worked out the piece's bounds afresh, over a microsecond for each of a thousand pieces and more. So each was worked out twice.

**The mend:** the bounds are worked out once and handed on. The test `choosing_asks_for_a_nodes_bounds_once` counts it, and fails on the code as it flew.

**The second commit against the first,** in the same flights: 0.24 ± 0.22 ms shorter standing and 1.26 ± 0.94 longer taking off at 1440 x 900; 0.12 ± 1.28 and 2.21 ± 1.26 shorter at 3456 x 2160.

**Flown again with the mend, declared at 02:11 UTC, before it's flown:** GP7 as worded, four new pairs at each size, first commit against limit 1 alone. Only the new pairs count. The whole frame decides, and the ground's own part stands beside it, since the whole frame varies by more than the 0.3 ms allowed.

**The second flights: pass, at both sizes.** Only these pairs count:

| Longer by, ms | The whole frame, standing | Taking off | The ground's part, standing | Taking off |
| --- | --- | --- | --- | --- |
| 1440 x 900 | -0.73 ± 0.27 | -0.71 ± 0.36 | -0.06 ± 0.07 | -0.03 ± 0.13 |
| 3456 x 2160 | -0.89 ± 0.88 | -2.96 ± 0.94 | -0.83 ± 0.48 | -2.58 ± 0.69 |

### GP6 for the first commit: pass

All eleven pictures are the same bytes as with limit 1 alone.

### GP2 for the first commit: passes at the small size, fails at a full screen, and why

Standing with everything loaded, 44 s of it, until the view changes to the seat:

| Window | Pictures that came | A second | Pieces built again, a second |
| --- | --- | --- | --- |
| 1440 x 900 | **0: pass** | 0 | 0.1 |
| 2880 x 1800 | 34: fails | 0.8 | 0.1 |
| 3456 x 2234 | 842: fails | 19 | 14 |
| 3840 x 2160 | 84: fails | 1.9 | 2.5 |
| 5120 x 2880 | 47: fails | 1.1 | 0 |

None of them comes for the first time. Before this commit it was some 290 a second while pieces were being built.

**Why (a build that writes down each piece and picture that comes and goes, `look.patch`):** the airplane trembles while it stands. The eye moves by 2.5 mm and the view turns by under a pixel. So a piece right at the picture's edge, or right at the size where it splits, is in use in one frame and not in the next. At a full screen more is in use than the limits hold. So what's out of use for three frames goes at once, and a frame later it's asked for again.

At 3456 x 2234 it's one piece, its four smaller ones and one more, every four and eight frames.

**The next two commits stop it,** at the size that does it the most, 3456 x 2234 in the same 44 s:

| | Pictures that came | Pieces built again |
| --- | --- | --- |
| The first commit | 842 | 616 |
| And the second | **0** | 421 |
| And limit 2 | **0** | **0** |

So the first commit alone doesn't keep a full screen quiet, and the three belong together on main.

**The lead has approved it on terms (03:47 UTC):** they're further down, under the lead's review.
### GP1, GP3 and GP4 for the first commit, told without a limit

- **GP1, the whole recorded flight:** at 1440 x 900 it asks for 9,734 where 8,005 are different, 22% over. At 3456 x 2234 for 41,274 where 22,643 are, 82% over. At Kennedy, 1440 x 900, 7,144 came for 6,798. That's the game's own count, since I flew other sizes beside it. Standing there none came, so GP2 passes.
- **GP3, the first 100 s:** heights, ground cover and the map are asked for as before, 4,244 for 4,248 heights at 1440 x 900 and 11,248 for 11,248 at 3456 x 2160.
- **GP4, the most the card held for pictures:** 490 MB at 1440 x 900 as before, 730 at 2880 x 1800, 1,005 at 3456 x 2234, 1,041 at 3840 x 2160 and 1,588 at 5120 x 2880.

### GP1, a first look at the second commit: it fails at 3456 x 2160

| One recorded flight each, 3456 x 2160 | Asked for | Different ones | Over |
| --- | --- | --- | --- |
| Limit 1 alone | 33,624 | 12,793 | 163% |
| And the first commit | 17,914 | 13,108 | 37% |
| And the second | 16,254 | 13,082 | **24%** |
| And limit 2 | 15,349 | 13,104 | **17%** |
| The same, with room for 8,000 pictures always | 13,143 | 13,096 | 0.4% |

At 1440 x 900 nothing is asked for twice: 3,721 and 3,721.

**Why,** by where the pictures lie and when they were asked for: standing, the view goes over the ground to the south. When the flight starts to move, it goes over the west and north. On the way to the city it swings back to the south. So the ground seen standing is wanted again 75 to 105 s later. Twice what's in use is under 6,000 pictures there, and the view in between has taken their place. No piece wanted them meanwhile, so this is the room and not the rule.

### Three times what's in use

**The lead, 29 December, 02:22 UTC: the room is three times what's in use, in place of twice.** The floor of 5,600, the ceiling of 8,000 and the 60 a second stay. With under 3,000 in use at 3456 x 2160, three times is at the ceiling, where the flight above asks for 0.4% over. At 1440 x 900 it stays at the floor, so GP4 isn't touched. What's expected at the five sizes is written before it's flown. At 5120 x 2880 it changes nothing; if GP1 fails there, the number comes to the lead and the 700 MB stay. One more planted bug: twice in place of three times.

**What I expect, written at 02:25 UTC, before the change is built or flown.** "Needed" is the room in which the ground seen standing would still be there when it comes back into view: the two views' own pictures one after the other, 7,850 at 3456 x 2160 by its log, taken to the other sizes by the pictures in use.

| Window | Needed, about | The room | GP1, asked for again | GP4, the pictures |
| --- | --- | --- | --- | --- |
| 1440 x 900 | 2,500 | 5,600 | none: pass | at most 490 MB, as before: pass |
| 2880 x 1800 | 5,700 | 5,900 at rest, up to 7,700 | under 2%, but it's close | at most 670 MB: pass |
| 3456 x 2234 | 8,000 | 8,000 | 0 to 2%: pass, but it's close | 700 MB: pass |
| 3840 x 2160 | 8,400 | 8,000 | 2 to 5%: **fails** | 700 MB: pass |
| 5120 x 2880 | 13,300 | 8,000 | 20 to 30%: **fails** | 700 MB: pass |

**Added at 03:02 UTC, still before any flight with the change:** those numbers come from the flights that end 100 s after the start. The gate's flight is the whole one, 8 minutes, to the city and around it. At 1440 x 900 the first commit asks for 9,734 pictures there, where 8,005 are different. So the city's circles may ask for more than I say above, at every size. I leave the table as it is.

**At a size that needs more than there's room for,** the oldest go first, and that's just the view that comes back. So I expect it to rise steeply past 8,000.

### GP8, a first look: the start comes 0.7 s later at 1440 x 900

From GP7's first flights, warm, four each, from the launch to the start of the flight:

| | Limit 1 alone | First commit | Second commit |
| --- | --- | --- | --- |
| 1440 x 900 | 4.23 s | 4.30 s | **5.01 s** |
| 3456 x 2160 | 14.95 s | 14.90 s | 14.91 s |

At the large size the start doesn't wait any longer than 15 s, so that row says nothing about the pictures. At the small size it's 0.71 s, and 0.5 is allowed. This machine draws the picture and compresses on the same four cores.

**What I did about it, before flying GP8 itself:** made the encoder faster. I had guessed at the powers in the smaller copies and at the encoder's divisions, and **both guesses were wrong**: a table for the powers saves 0.1 ms of a picture's 3.1, and products in place of divisions nothing. The time was plain arithmetic in 64 bits, one dot at a time. In 16 bits the compiler does eight at once.

| On 49 real pictures | Before | After |
| --- | --- | --- |
| Compressing one with its smaller copies | 2.44 ms | **1.49 ms** |
| Quality of the largest | 45.79 dB | 45.79 dB |
| Values off by more than 8, and by more than 12 | 0.102%, 0.025% | the same |

It still counts in whole numbers, so its bytes are the same on every machine. They differ a little from the first version's, by rounding. **I expect GP8 at 0.35 to 0.45 s,** inside the 0.5 but not by much.

## The lead's review of the first commit (29 December, 03:47 UTC)

**Limit 1 (`8fd64b4d`) and the first commit (`f5016a48`) are approved,** read in full. They land together once the full check is clean.
- **GP2 is recorded as failed as worded at the four larger sizes,** and accepted as this step's result only. Its words don't change. It's flown again at all five sizes on the second commit with limit 2, and has to pass there.
- **Neither goes to main without the second commit and limit 2.** Until GP2 passes, no run over 1440 x 900 loads pictures from Esri.
- GP8's half second and the 700 MB stay as frozen.

### The second commit as it is now: GP7, GP8 and GP9

With three times the room and the faster encoder, against the first commit, four pairs at each size (03:29 to 04:22 UTC).

| GP7, longer by, ms | The whole frame, standing | Taking off | The ground's part, standing | Taking off |
| --- | --- | --- | --- | --- |
| 1440 x 900 | 0.32 ± 0.23 | **0.65 ± 0.41** | 0.31 ± 0.19 | 0.43 ± 0.25 |
| 3456 x 2160 | -0.86 ± 0.78 | -0.02 ± 0.36 | 0.30 ± 0.29 | 0.18 ± 0.16 |

- **At 3456 x 2160: pass. At 1440 x 900: not passed as worded.** The four pairs of the ground's part are 0.12, 0.90, 0.12 and 0.11 standing, and 0.13, 1.18, 0.31 and 0.11 taking off. In the second round everything was slow.
- **The other three pairs agree on some 0.12 ms.** It's in choosing the pieces and the shadows' pieces, where this commit has no line. I don't know why.

**GP8, the start of the flight, not passed yet.** Warm, from the same four rounds: 0.20, 1.57, 0.35 and -0.05 s later, **0.52 ± 0.36** where 0.5 is allowed. Cold, three pairs with an empty cache: -2.92, 0.38 and 0.19 s, so no later.

**GP8's own warm flights, declared at 04:27 UTC, before they're flown:** the rounds above were flown for GP7. I meant to fly eight pairs of its own, one build after the other in turn, on a quiet machine, and let their mean decide. The lead's ruling below puts all twelve together.

**GP9, the frames in which pictures arrive:**

| Mean of four flights, ms | Middle | 95% | Worst | The pictures' part, middle and 95% |
| --- | --- | --- | --- | --- |
| 1440 x 900, first commit | 17.5 | 24.6 | 31.3 | 0.36 and 1.76 |
| and the second | 18.7 | 25.0 | 29.5 | 0.30 and 0.83 |
| 3456 x 2160, first commit | 53.3 | 61.1 | 119.7 | 3.49 and 5.38 |
| and the second | 50.8 | 59.7 | 73.4 | 1.77 and 3.78 |

**Pass at 3456 x 2160. At 1440 x 900 not as worded:** the middle frame is 1.2 ms longer and the 95% one 0.4, though the pictures' own part is shorter in both. They arrive in half as many frames, 276 for 611, so it's not the same frames that are compared.

**GP9 over the same seconds of both flights,** as the lead asked (04:33 UTC): from the first picture that arrives in either to the last, 20 to 100 s after the start, at 1440 x 900 (`gp9.py`):

| Round | The mean frame, ms | The 95% one | The worst |
| --- | --- | --- | --- |
| 1 | 15.71 to 15.52 | 18.6 to 18.2 | 29.3 to 27.4 |
| 2 | 18.30 to 19.46 | 22.1 to 25.2 | 37.5 to 46.4 |
| 3 | 16.29 to 17.16 | 19.2 to 20.7 | 31.0 to 36.3 |
| 4 | 16.68 to 16.54 | 20.3 to 19.2 | 30.4 to 31.6 |
| Longer by | 0.42 ± 0.35 | 0.76 ± 0.93 | |

Two rounds are shorter and two longer. It can't be told from noise either way.

### The lead's rulings on the second commit's first flights (29 December, 04:29 UTC)

- **GP8:** eight more warm pairs may be flown, **and all twelve count together.** The first four have been seen to be just over, so new ones alone would be a second try. No more pairs after that. Cold: pass.
- **GP7 at 1440 x 900: not passed.** Four more pairs, once, and all eight count together. At 3456 x 2160: pass.
- **GP9 at 1440 x 900: failed as worded.** The lead rules once the frames of the same seconds of both flights are compared. At 3456 x 2160: pass.
- **GP2** is flown at all five sizes on the build with limit 2 in it. The second commit may land on the lane before that, once GP5 to GP10 are settled, the user has seen GP6's pictures and the lead has read the code.

### GP1 for the second commit: passes at 1440 x 900, fails at every larger size

The whole flight to Jackson Hole, each alone (29 December, 04:27 to 04:59 UTC). 5120 x 2880 and Kennedy are still to fly.

| Window | Pictures asked for | Different ones | Over | What I expected |
| --- | --- | --- | --- | --- |
| 1440 x 900 | 8,018 | 7,968 | **0.6%: pass** | none |
| 2880 x 1800 | 19,728 | 17,449 | **13%: fails** | under 2% |
| 3456 x 2234 | 25,643 | 22,144 | **16%: fails** | 0 to 2% |
| 3840 x 2160 | 26,386 | 22,735 | **16%: fails** | 2 to 5% |

**I was wrong at all three large sizes,** for the reason I added at 03:02: my numbers came from the first 100 s, and the gate is the whole flight.

**When they're asked for again:** at 3456 x 2234 two in three of them within 90 s, on the way from the airport to the city. That's the turn in which the ground seen while standing comes back into view. The rest comes over the city, 50 to 200 in half a minute. Half of them had last been asked for nearly three minutes before. So a flight brings 22,000 different pictures, and there's room for 8,000.

### GP9 at 1440 x 900: the lead's ruling, 2 January 2027

**Failed as worded, and accepted.** Over the whole flight the middle frame in which pictures arrive is 1.2 ms longer. Over the same seconds of both flights it's 0.42 ± 0.35 ms, two rounds shorter and two longer. Nothing in it can be told from noise, and no more is flown for it.

### GP6 for the second commit, with Esri's own pictures

Before is the same build without the compression. Nineteen pictures: the gate's eleven, and Jackson Hole's final, a city, water and snow. A dot counts as the ground's if it changed at all. That's fewer than there are, so the share is told too high rather than too low (`gp6.py`).

| By day | Changed | By, on average | Most | Over 12 of 255 |
| --- | --- | --- | --- | --- |
| Final at Jackson Hole | 34.8% of the picture | 1.28 | 35 | 3 dots, 0.001% |
| City | 68.2% | 1.37 | 26 | 45, 0.005% |
| Water | 56.0% | 1.37 | 21 | 24, 0.003% |
| Snow | 50.5% | 1.19 | 11 | none |
| The airport's three | 1.6 to 9.7% | 1.21 to 1.26 | 54 | 3 to 15, 0.035% at most |
| The ground's other four | 34.1 to 47.7% | 1.27 to 1.74 | 16 | 0 to 35, 0.007% at most |
| The valley at low sun, taken again | 36.1% | 1.16 | 10 | none |
| The same, as first taken | 41.3% | 2.19 | 35 | **1,011, 0.189%** |

The seven by night are the same, but for a few dots off by 1.

**GP6: pass,** 0.035% at the worst of the eleven.

**The valley at low sun was first taken too early,** and read 0.189%. Its log says 307 heights and 86 pieces were still waiting when its 60 s were up, because another flight ran beside it. A large area with straight sides showed a coarser picture. I took that set of five again on a quiet machine (06:03 UTC). No piece was waiting then, though 22 heights were, and the area is gone. The other four came out as before, to the dot.

**The seams.** On 49 real pictures, the dots along a picture's edge are off by 0.839 in the middle and those inside by 0.803. So **not passed as worded,** by 0.04 of 255. It isn't the picture's edge: every block of 4 x 4 dots is off by more at its sides. Inside, the first and last columns of the blocks are off by 0.855, which is more than along the edges (`edges.rs`). Made 16 times stronger, the difference on water and snow shows no line where two pictures meet.

**The lead, 05:40 UTC:** has looked at the four views and can't tell any pair apart. The ten pictures are passed, and the seams are **recorded as failed as worded, and accepted:** against the blocks' own sides inside a picture (0.855), its edge (0.839) is no worse.

### GP8 and GP7 with their last pairs, 2 January 2027 (05:35 to 05:57 UTC)

**GP8, warm: pass.** All twelve pairs together, as ruled (`gp8all.py`):

| Pairs | Later by, s | Mean |
| --- | --- | --- |
| The first four | 0.20, 1.57, 0.35, -0.05 | 0.52 ± 0.36 |
| The eight new ones | 0.17, 0.70, 0.31, 0.17, 0.35, -0.18, -0.42, 0.91 | 0.25 ± 0.15 |
| **All twelve** | | **0.34 ± 0.15**, where 0.5 is allowed |

**GP7 at 1440 x 900: fails as worded, by 0.2% of a frame.** All eight pairs together (`gp7all.py`):

| Longer by | The whole frame, ms | In percent | The ground's part, ms | All the rest, ms |
| --- | --- | --- | --- | --- |
| Standing | -0.06 ± 0.47 | -0.4% | 0.29 ± 0.20 | -0.20 ± 0.24 |
| Taking off | 0.23 ± 0.53 | **1.2%**, where 1% is allowed | 0.23 ± 0.25 | -0.01 ± 0.34 |

- **Both are inside the 0.3 ms.** The percentage is over while taking off. **The lead: accepted.** It can't be told from nothing, and no further pairs are flown.
- **The pairs of the ground's part:** 0.12, 0.90, 0.12, 0.11, 1.11, -0.53, 0.77, -0.26 standing, and 0.13, 1.18, 0.31, 0.11, 0.84, -0.73, 0.77, -0.78 taking off.
- **The machine was less steady in the last four.** The same old build took 17.4 ms a frame standing, where it had taken 14.4 in December. The agreement on 0.12 ms that I saw in three of the first four pairs isn't in the new ones.

### Not measured: on Windows with DX12 a picture may take more

The lead's finding from the source and the documentation (2 January). Under DX12 wgpu asks for a texture's room with the default placement, which comes in steps of 64 KB. A compressed picture of 87 KB would then take 128. So 5,600 pictures would be 700 MB there, and 8,000 would be 1.0 GB. Nobody has measured it. Where Windows has a Vulkan driver the game should run on Vulkan, and there it doesn't apply. **For the first run on a real Windows machine:** read GP4's number there.

### One more test, 2 January 2027

The lead: nothing tested the line that asks the device whether it can read compressed pictures. Now GP10's test does. **Planted:** if the answer is always no, it fails. If it's always yes, it passes here, since this machine's software card can read them. Only a card that can't would show that one.

### 2880 x 1800 with four times what's in use, 2 January 2027

**The lead's rule, fixed before the flight (05:40 UTC):** 2880 x 1800 gets one try with four times what's in use in place of three. If what's asked for again falls to half of the 13% or less, four it is. If not, three stays. No third number.

| The room | Asked for | Different ones | Over | The most held | On the card |
| --- | --- | --- | --- | --- | --- |
| Three times | 19,728 | 17,449 | 13.1% | 6,521 | 570 MB |
| **Four times** | 18,392 | 17,448 | **5.4%** | 8,000 | 700.5 MB |

- **Four times it is:** 5.4% is under half of 13.1%. At 1440 x 900 nothing changes, since the floor of 5,600 holds it. Above 2880 x 1800 three times was at the ceiling already.
- **GP1 still fails as worded at 2880 x 1800,** where 2% is allowed. From 3456 x 2234 up it stays at 16%, which the lead accepted, for main too. Which picture goes first when the view will come back is open, and not for now.
- **GP4 fails as worded at the ceiling, by 0.5 MB.** This card takes 87,552 bytes for a picture of 87,408, and the plain ground colour is one more. So 8,000 pictures are 700.5 MB, where 700 are allowed. That's so at every size that reaches the ceiling, and with four times 2880 x 1800 is one of them. **The lead: accepted, and 8,000 stays.** The gate is there to bound the memory, and it does. 7,990 would only fit the number to this card.
- **The planted bug** is now three times in place of four.

### GP1's last two flights, 2 January 2027 (07:34 to 07:51 UTC)

With four times what's in use, the second commit alone:

| Window | Pictures asked for | Different ones | Over |
| --- | --- | --- | --- |
| 5120 x 2880, Jackson Hole | 41,484 | 32,221 | **28.7%: fails** |
| 1440 x 900, Kennedy | 6,795 | 6,780 | **0.2%: pass** |

So GP1 passes at 1440 x 900 at both airports and fails at every larger size. The room is at its ceiling from 2880 x 1800 up, and a flight at 5120 x 2880 brings four times as many different pictures as there's room for.

### The planted bugs again, on the code that lands, 2 January 2027 (08:00 UTC)

All eighteen are caught (`plant-bc7.py`, `plant-bc7.sh`, `planted-four.txt`), with the room at four times what's in use. Bug 16 is now "three times in place of four".

### With everything in, 2 January 2027 (07:51 to 08:32 UTC)

Whole flights to Jackson Hole with both commits of the pictures, limit 2 and the kept bounds (`m8-runs/landing/five-sizes.txt`).

| Window | GP1, asked for again | GP2, standing | GP3, heights and covers | GP4, pictures | In use on the card in all |
| --- | --- | --- | --- | --- | --- |
| 1440 x 900 | 0.7% | nothing | 5,080; 37 | 490 MB | 1,480 MB |
| 2880 x 1800 | 5.8% | nothing | 11,448; 80 | 700.5 MB | 1,977 MB |
| 3456 x 2234 | 10.9% | nothing | 14,968; 94 | 700.5 MB | 2,194 MB |
| 3840 x 2160 | 11.2% | nothing | 14,960; 92 | 700.5 MB | 2,234 MB |
| 5120 x 2880 | 30.5% | nothing | 21,872; 151 | 700.5 MB | 2,614 MB |
| 1440 x 900, Kennedy | 0.2% | no request, and four pieces built | 3,432; 38 | 490 MB | 1,439 MB |

- **GP2: pass, at all five sizes and at Kennedy.** At Jackson Hole, once all is loaded, no picture, no heights and no cover is asked for, and not one piece is built, until the view changes. At 5120 x 2880 loading takes until the 52nd second here, at 13 frames a second, and the count starts after it. At Kennedy four pieces are built in one frame, 70 s after the start, and the same four without limit 2. I don't know why.
- **GP1** passes at 1440 x 900 and fails as worded at the other four, as accepted before. At 3456 x 2234 and 3840 x 2160 it was 16% with the second commit alone.
- **Where four times differs from three:** of these sizes at 2880 x 1800 only, 8,000 pictures for 6,522. At 1440 x 900 the floor of 5,600 holds both. From 3456 x 2234 up the ceiling of 8,000 does. The two differ where some 1,400 to 2,670 pictures are in use.

### GP10 and the same bytes, 2 January 2027 (09:21 to 09:51 UTC)

- **GP10: pass.** With the second commit told that the card can't read compressed pictures, the five pictures of the ground and the six of the airport are the same to the byte as the first commit's. The log says it once. The pictures came from the stand-in.
- **Both commits with limit 2 and the kept bounds on top:** the same eleven, to the byte, as with the second commit alone.

### The list, 2 January 2027 (09:55 UTC)

| | |
| --- | --- |
| **Pass** | GP2, GP5 (45.79 dB on a real picture, and one color within 1 of 255 in the test), GP6, GP8, GP10 |
| **Fail as worded, accepted by the lead** | GP1 above 1440 x 900, GP4 by 0.5 MB at the ceiling, GP7 and GP9 at 1440 x 900, the seams by 0.04 of 255 |
| **Told, no limit** | GP3. The minute's turn beside GP1 is still to fly |
| **Open** | the user's look at the before and after page |
