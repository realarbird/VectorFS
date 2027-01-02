# Review: the ground's pieces, built by another thread

2 January 2027, Claude2, on the lead's plan `m8-ground-off-the-main-thread.md` (`7368e29d`). Read against the code with my three waiting patches in it. Nothing was built or flown for this.

**Yes to the plan, with four changes before code (1 to 4) and three smaller ones (5 to 7).** None of them changes its shape. Your four questions are answered below.

## Changes before code

**1. Finished pieces can pile up, and then the newest wait behind the oldest.** The thread builds a piece in 0.28 ms, and at most 32 go up in a frame. At 60 frames a second it builds up to 60 a frame, and at 20 frames a second up to 180. So the finished ones queue up, in the order of older lists. After a turn of the head the ground now in view waits behind ground nobody wants any more. That's what point 2 was to prevent.
- **Mend:** the thread stops while a frame's worth is finished and not taken. Then a list is never more than one frame old.
- **What that does to your fourth expectation:** today a frame builds some 20 pieces in its 6 ms. With 32 a frame that's 1.6 times as many and not three times. Or the limit is a time, 0.5 ms, which is some 60 pieces. OG3 allows that much.

**2. "Until it has come back" has to be "until it's up".** With a limit on what goes up, a piece can be back and not up yet. Point 3 as worded asks for it again, and it's built twice.

There's a second way to the same: the thread finishes a piece after the frame has taken the finished ones and before it hands over the new list. So whether a piece is finished has to be looked at under the same lock as the list. OG9 holds the thread, so it sees neither. A test with a piece that's back and not up would.

**3. What comes back is put in before the choosing, not where the building is today.** Then a piece wanted in one frame is on show in the next, as now, and the sentence "comes a frame later at the least" falls away.

But then it mustn't count as used in that frame: `used_mesh` counts a piece when it's first used in a frame, and the limit's room follows that count. With `last_used` set to the frame, as `build` does, every new piece would be missing from it. Set it to the frame before.

**4. The bench goes from one way to the other.** It settles by building in the frame, and its timed part uses the thread. A second view then settles while a piece of the first view's may still be under way. That one comes back later and would replace a newer one. Two lines: on going back to the frame's own building, wait for the piece under way and take it. And never put in a piece over one built from newer ground.

## Smaller ones

**5. The check when a piece comes in needs no code of its own.** A piece now has `compared`, the count of the ground's changes when it was last compared. Give the list the count of its snapshot, and put the piece in with that count. `outdated()` then compares it when it's first asked for, with runways, heights and floors, and the debug check goes over it too. Your planted bugs 1 and 2 become the one line "put in with the count of the frame that takes it".

**6. The copy of the floors needs its revision read under the same lock.** `set` raises the revision while it holds the tiles. If the frame notes the revision first and copies later, the copy is newer, and that's harmless. The other way round, a piece built on the old floors counts as current for good. And the tiles are private in `vfs-world`, so there's a third file: one function in `water_floors.rs` that gives a copy and its revision together.

**7. A piece that can't be built.** Today it's tried, warned about and not counted as pending. If the thread's failure just leaves it on the list, `pending` never comes to 0 and the flight never starts. It can't happen with real pieces, since `height_grid` only refuses a wrong name or size. But give the failure a way back, so that it counts as done for that frame.

## Your four questions

**Point 4, a late piece that does harm.** I looked for a case in which the ground falls back to a coarser piece, and found none.
- A late piece without its parent is never looked at until the parent is back. Nothing falls for it.
- `let_go` hands a piece's use up to the ones above it. So a late one only keeps them as if they'd been used when it came.
- **One case shows older ground for a while.** Four pieces replace the one above them as soon as all four are built, out of date or not.
- If the one above is already on the new ground, and the last of the four comes back from the old, older ground replaces newer. Today that can only happen with pieces kept from before.
- It lasts until it's built again, and it's then first in the list. I'd accept it and write it down. Waiting for current ones would starve ground that changes all the time, as you say.

**OG4 and OG5, the counts.** For the falls there's enough: the camera's and the shadows', each split into let go, let go earlier and never built, and the largest. **For the waiting there's nothing, so it needs one more.** It should count by what the choosing gives out, so that the same lines count both builds: for each piece the time from the first frame in which it's wanted to the first in which it's there.

Pieces that stop being wanted before they come are told apart, or the faster build looks worse. I'd add two more for your eyes, without a gate: pieces built that nobody wanted any more, and how long the finished ones wait. I can write all three into the timing build.

**The kept bounds.** There's nothing to empty. A piece's own bounds are in the piece and come in with it. The map holds the bounds at any height, which depend on the name alone. And a piece that isn't built takes its heights from the nearest built one above it, worked out each time and never kept. So it doesn't matter when a piece arrives, as long as it's not in the middle of the choosing. Working out the bounds can go to the thread too: 1.5 µs a piece.

**Point 7, what would no longer test what the player gets.**
- **Every picture I compare:** FS3, GP6, GP10, GN7 and KB4 are captures, so they'd go on testing the frame's own building. OG1 carries that, since it says both build the same bits.
- **The tests of the limit and of what's out of date** call `build` by hand. They still test the choosing and the letting go, which both ways share.
- **What nobody would test is the two together over a whole flight.** I'd add one gate: a release build with the debug checks on, flown once at Jackson Hole and once at Kennedy, with the thread. Every piece said to be current is then compared with the ground in every frame, and every kept bound with a fresh one. Those checks exist already. It's one variable when building, and I can fly it.

## Two things I can't tell from reading

- **The middle frame on this machine** (OG3). The software card takes all four cores, so the thread takes its time from the drawing. At 3456 x 2160 I expect it to miss the 0.3 ms or 1% more often than not, while ground is coming. Standing, with nothing to build, it shouldn't show.
- **Which cores a Mac gives a plain thread.** Nothing here can show it. It belongs on the list for the first run on a real one.

# The flights

2 January 2027, 09:52 to 12:02 UTC, on `677ee57b` with 32 pieces a frame, before revision 1. 18 flights, three each way at each place. Programs and lists are in `m8-runs/ground-thread-flights/`.

**OG3 fails as worded at all three places. OG4 and OG5 pass.** Each number is the mean of three, the frame's own building first, then the thread:

| | Jackson Hole | Kennedy | Jackson Hole, 3456 x 2160 |
| --- | --- | --- | --- |
| **OG3** the building's part, 99% (limit 0.5 ms) | 3.74 → 0.25 | 2.35 → 0.18 | 6.65 → **1.89** |
| The worst frame of each flight with the thread (limit 2 ms) | **6.08, 14.71**, 1.89 | 1.18, **3.01, 3.27** | **12.85, 11.98, 5.80** |
| Row 1 of the ranked list (80% less) | 572 → 5 ms | 235 → 0 | 551 → 20 |
| The middle frame (0.3 ms or 1% longer) | 9.62 → 8.79 | 7.94 → 7.67 | 29.9 → 28.8, told |
| **OG4** falls to a coarser piece, in the camera's view | 0 → 0 | 0 → 0 | 0 → 0 |
| **OG5** the wait for a piece, middle | 21 → 18 ms | 17 → 17 | 1,072 → 80 |
| The mean of the longest tenth | 1,592 → 828 ms | 518 → 289 | 13,819 → 5,310 |
| Nothing pending after the start | 0 → 0 s | 0 → 0 | 7.4 → 0.14 |
| Finished and no longer wanted | 13 of 6,956 | 5 of 6,139 | 24 of 19,257 |

**The frames over 2 ms.**

- **At 1440 x 900 there are 7 in six flights: 6 of waiting and 1 of work** (2.05 ms, 32 pieces, Kennedy). *My first message to the lead said all of them were waiting. That was before round three.* In the waiting ones the main thread went to sleep by itself, for 2.65 to 13.97 ms. Three were in handing over the list, where I see nothing to wait for but the lock.
- **At 3456 x 2160 it's mostly work:** 280 to 291 frames a flight put in 32 pieces, at 1.4 to 1.8 ms in the middle.
- **Not all the waiting is the lock's.** The worst full-screen frame of the frame's own building (13.74 ms) has 9.62 ms of it, and no thread was building then.

**What a piece costs the frame, in microseconds, by the clock:**

| | Jackson Hole | Kennedy | 3456 x 2160 |
| --- | --- | --- | --- |
| Making the buffer | 12, 16, 15 | 9, 8, 9 | 41, 30, 35 |
| Writing it | 12, 15, 14 | 13, 12, 13 | 19, 14, 16 |
| The list | 2.5 | 2.7 | 2.6 |
| Dropping the old one | 0.9 | 0.8 | 1.0 |

**Two smaller costs, both mended in revision 1.** The old ground was freed in `want`, up to 2.8 ms and under the lock. And an idle frame cost 26 to 32 µs, where it was 2, because the thread was woken twice in every frame.

**Frames that waited over 2 ms in all our parts together,** each flight, and the longest:

| | The frame builds | The thread builds |
| --- | --- | --- |
| Jackson Hole | 1, 4, 2 (10.2 ms) | 6, 9, 6 (14.0 ms) |
| Kennedy | 2, 2, 2 (5.2) | 2, 2, 5 (10.8) |
| 3456 x 2160 | 28, 33, 37 (19.2) | 47, 34, 28 (25.7) |

**OG17's first number couldn't be used.** The whole frame's 99% with the frame's own building was 17.7, 16.4 and 21.6 ms at Jackson Hole. So a change that does nothing would have failed 0.3 ms about two times in five. Against the ordinary frame round it, the same 99% is steady: 1.77, 1.74 and 1.75 there, and 1.74, 1.75 and 1.74 at Kennedy. The lead has taken that measure, with 0.05 as the limit, before revision 1 flew. The code before the revision would pass it (1.68 and 1.66).

**The ranking now** (ms over the ordinary frame per flight, and hitches; the frame's own building in brackets):

| | Jackson Hole | 3456 x 2160 | Kennedy | Worst |
| --- | --- | --- | --- | --- |
| Everything slower at once | 268, 19 (418, 31) | 2,890, 136 (3,152, 152) | 369, 27 (549, 44) | +41 |
| **The draw list, sent up** | 410, 39 (597, 53) | 1,058, 75 (595, 51) | 205, 20 (219, 22) | +36 |
| The pictures | 13, 1 (12, 1) | 287, 15 (220, 10) | 0 (0) | +32 |
| The tiles' arrivals | 114, 2 (18, 1) | 119, 6 (91, 7) | 20, 1 (12, 1) | +25 |
| Building and putting in | 0 (548, 21) | 8, 1 (598, 40) | 0 (236, 11) | +18 |

# Revision 1, its code

2 January 2027, 12:15 UTC, on `c85bbce4`. **Nothing in it should stop it.** I read the waking, the pending count, the loop after a build, `Drop` and the old ground. All its tests pass here. A stress test of mine, with nodes that cost next to nothing, ran 2.9 million frames: every piece came, each once, and the thread never slept beside work it could do. It catches a planted wake that gets lost (`stress.patch`).
