# No more flashes of flat ground (plan)

28 December 2026, Claude2. **Plan, before the code.** The fault is in `m8-ground-flash.md`. The lead gave it to me, with the first three rules below. The fourth is mine and waits for the lead's word.

## The rule to prove

**A piece that was replaced by its four smaller ones in one frame can be replaced in the next, if it still should be.** Then the ground can't fall back.

## The change

**One file, `crates/vfs-terrain/src/lib.rs`.**

1. **Closed upward.** A built piece isn't let go while a built piece below it is there. Each piece counts as last used when it or any piece below it was. Those used longest ago go first, and of two the same age the smaller one.
2. **Asked for is used.** The camera's choosing marks every built piece that it looks at, all four below each piece it goes through. Today only the drawn ones are marked.
3. **The shadows' choosing marks the same way.** Today it marks only those that cast.
4. **All four are built before a piece is replaced,** the ones out of sight too. Today one out of sight may be missing. The ones out of sight ask for heights and not for pictures, as the shadows' pieces do now.

**Why it holds for the camera.** Say a piece was gone through in the last frame. By 4 all four below it were built, and by 2 they were marked used in that frame. Nothing used in the last two frames is let go, and pieces go nowhere else in the code. So all four are there now, and by 4 it can be gone through. **1 isn't needed for that.** It keeps ground out of sight whole, so that it comes back at once when the camera turns.

**For the shadows** 2 and 3 end the falls by a piece let go, in the same way. The ones by a piece out of date stay: 7 or 8 frames a flight here, when heights arrive. That's another matter. None came from a piece never built, so 4 isn't done for them.

**More than 4,000 in use:** nothing used in the last two frames is let go, as now. So more than 4,000 are kept for as long as they're needed. I expect about 2,500 in use at the most.

## What it costs

- **More pieces built,** by 4: the ones beside, out of sight. I expect up to a third more in the loading, and little in flight.
- **Letting go takes longer:** each piece's age goes up the tree. I expect under 0.5 ms, in frames that let go.
- **The ground may sharpen a frame or two later,** as a large piece waits for all four.

## Gates, fixed now

| | What | Good if |
| --- | --- | --- |
| **GF1** | The camera's falls, counted by a separate count in the timing build, over whole flights with nothing left out: Jackson Hole, Kennedy, one flight of 10 minutes, and a turn of 360° on the spot | **0** in each. The same flights before the change are told beside |
| **GF2** | The shadows' falls by a piece let go, in the same flights | **0** |
| **GF3** | A test of the letting go alone, on made-up trees: closed upward, nothing used in the last two frames, no more than needed, the oldest first | passes |
| **GF4** | A test of the choosing with the letting go, without a card: a camera and a shadow's box fly and turn over a tree with a small limit | no fall in any frame, but the shadow's by a piece never built |
| **GF5** | The captures of the ground and of an airport, before and after | the same bytes, or no more different than two runs of the old build |
| **GF6** | The most pieces in use, and kept | in use at most 3,500 |
| **GF7** | Time, Jackson Hole warm, two flights before and two after | the middle frame no more than 0.3 ms longer in any part of the path; the release no more than 1 s later |

**Planted bugs, each of which must fail GF3 or GF4:**
1. By age alone, as now.
2. The pieces beside the drawn ones not marked.
3. The shadows' pieces not marked.
4. A piece replaced with one of the four missing out of sight, as now.

## What each result means

- **GF1 isn't 0:** the proof has a hole, and nothing lands until it's found.
- **GF5 fails:** the settled ground should be the same pieces. What's different is found first.
- **GF6 or GF7 fails:** the lead decides, with the numbers.
