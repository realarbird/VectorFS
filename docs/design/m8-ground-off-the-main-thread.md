# The ground's pieces, built by another thread

2 January 2027, the lead. **Status: plan, approved by Claude2 with seven changes ([m8-ground-off-the-main-thread-review.md](m8-ground-off-the-main-thread-review.md)), all taken in below on 2 January, 06:17 UTC. No code yet.** It's row 1 of Claude2's ranked list ([m8-first-minutes.md](m8-first-minutes.md)), the largest of all: 5 s of extra frame time over five flights' first minutes. Its worst case, one piece of 14.6 ms at Kennedy, is already mended ([m8-nearest-edges.md](m8-nearest-edges.md)). What's left is the 6 ms.

**What a player gets:** frames that don't get 6 ms longer whenever new ground comes into view, and ground that sharpens sooner. Nothing looks different once it's there.

**It's coded on top of Claude2's three waiting patches** (the pictures, the pieces' limit, the kept bounds), since all of them change the same function. It lands only after them.

## What's slow

The ground is drawn in pieces of 33 by 33 points. When a new one is wanted, or the heights under an old one change, it's built on the main thread. A frame may spend 6 ms on that, and then goes on with the piece it has begun. 140 to 660 frames of a flight's first minutes use that time nearly up.

Measured here in release, 2 January (`m8-runs/ground-off-the-main-thread/`), on ground without pavement:

| | Each piece, ms |
| --- | --- |
| Building it | 0.28, at most 0.40 |
| Giving it to the graphics card, 38 KB | 0.008 |

With pavement under it the building takes more: 0.72 at Kennedy in the mean at zoom 17, 1.71 at the worst (NE4). **So 97% or more of the work can leave the main thread.**

## The change

**`crates/vfs-terrain/src/lib.rs` and a new `builder.rs` beside it, one function in `vfs-world/src/water_floors.rs`, and two lines in the app.** `mesh::build` itself isn't touched.

1. **One thread builds.** `mesh::build` reads the ground's snapshot, the water's floors and the piece's name, and nothing else. A published snapshot never changes. The floors do, so the thread gets a copy of their list, made once each time they change. Their tiles are shared and not copied. The copy and its revision are read under one lock, so neither can be newer than the other.
2. **The list of what's wanted is replaced every frame.** The main thread works it out as today, in today's order: pieces on show whose ground is out of date, then the new ones by size, then the shadows'. The thread always takes the first one of the newest list.
3. **The thread stops while 48 finished pieces haven't been taken.** So nothing that's finished is more than a frame old, and the ground now in view never waits behind ground that nobody wants any more. 48 go up in some 0.4 ms. Today a frame builds about 20 in its 6 ms. *(Since 2 January, 09:10 UTC: 32, in place of 48, see the end.)*
4. **A piece isn't asked for again until it's up.** The list, the piece under way and the finished ones are under one lock. So a piece that's finished between the taking and the new list isn't built twice.
5. **The finished ones are put in at the start of a frame, before the choosing.** So a piece wanted in one frame is on show in the next, as today. They're put in as last used in the frame before. Otherwise the pieces' limit wouldn't count them as used (`used_mesh`).
6. **What comes back is shown, even if the ground has changed since.** It's put in with the count of changes of the snapshot it was built from. The code that's there compares it when it's first asked for (`outdated`), finds what has changed, and it's wanted again at once. If it were dropped instead, ground that changes all the time would never show.
7. **Never an older one over a newer.** A piece keeps the count it was built at, and one with a lower count isn't put in over it.
8. **What isn't there yet counts as pending:** what's on the list, what's under way, and what's finished and isn't up. The start, the captures and the bench read that number.
9. **A piece that can't be built comes back as refused.** The log says so once. It doesn't count as pending, and isn't asked for again before the ground has changed. (Today it's tried in every frame.)
10. **The window builds this way from its first frame,** and so does the bench's timed part. **The captures, the bench's settling and the tests build within the frame, as today.** So what's compared to the byte can't depend on a thread's speed. Going back to the frame's own building waits for the piece under way and takes it.
11. **If the thread fails,** the log says so once, and the frame builds as today for the rest of the run.
12. **A quit doesn't wait for it.**

**One thread, and not more.** With 48 a frame it does up to 2.4 times what a frame does today. More threads would take time from the simulation and the pictures on a machine with few cores.

## What could go wrong

| | Why it can't, or what's done |
| --- | --- |
| **Ground falls back to a coarser piece more often** | A piece is replaced only once all four below it are built (`73df2399`), and a finished one is put in before the choosing. OG4 counts the falls |
| **Older ground replaces newer for a while** | It can, in one case that Claude2 found: the piece above is already on the new ground, and the last of its four comes back from the old. It lasts until that one is built again, and it's then first on the list. **Accepted:** to wait for current ones would starve ground that changes all the time |
| **The ground shown lags behind the one under the wheels** | It does today, until the 6 ms reach it. OG5 compares the wait |
| **An old snapshot is kept alive by the thread** | One at the most, until its piece is done. The tiles in it are shared |
| **The water changes while a piece is built** | The thread's copy doesn't. Today's check finds the change afterwards |
| **Two cores only, or a software renderer that uses them all** | OG3 is flown here, where the renderer takes all four cores. That's harder than a Mac. Which cores a Mac gives a plain thread can't be seen here: it's for the first run on a real one |
| **A piece comes back that was let go, or whose airport has changed** | It's put in as any new one and checked as in 6. If nobody uses it, the limit lets it go |

## Gates, fixed now

"Today" is the lane with Claude2's three patches. Flights that count or time use the stand-in for Esri's pictures, by the rule in `docs/cloud/COORDINATION.md`.

| | What | Good if |
| --- | --- | --- |
| **OG1** | The thread's pieces against the frame's, from the same snapshot and floors: in the repository at Jackson Hole with its runways, pavement and water; by hand at Kennedy and Amsterdam, zoom 9 to 17 | not one bit differs, in any field |
| **OG2** | A test that holds the thread, changes the ground (heights, patches, water, each apart) and lets it go. And one that changes the ground before every frame, 200 times | the first ends on the newest ground. In the second, new pieces appear all along, and it ends on the newest |
| **OG3** | The timing build, warm, three flights each way, one after the other: Jackson Hole and Kennedy at 1440 x 900, Jackson Hole at 3456 x 2160 | The building's part on the main thread is at most 0.5 ms in 99% of the frames and at most 2 ms in any. Row 1 of the ranked list falls by 80% or more. The middle frame at 1440 x 900, in the mean of the three, is longer by 0.3 ms or 1% at the most, whichever is more. **At 3456 x 2160 the middle frame is told, and no gate** (decided before any code: the software renderer takes every core there, which no player's machine does) |
| **OG4** | The same flights: falls to a coarser piece after the start | none more than today |
| **OG5** | The same flights, counted by what the choosing gives out, so that the same lines count both builds: for each piece, the time from the first frame in which it's wanted to the first in which it's there, the middle and the longest tenth; and how long until nothing is pending after the start frame. Pieces that stop being wanted before they come are told apart | none longer than today by more than one frame |
| **OG6** | The captures of four airports, and a captured flight | the same bytes as today |
| **OG7** | A test in which the thread panics, with a piece under way | the log has one line, every piece is built after all, and `pending` comes to 0 |
| **OG8** | A test that closes the ground while the thread is held | it returns at once |
| **OG9** | A test with one piece wanted for ten frames: with the thread held; with the piece finished and not yet taken; and with it finished between the taking and the new list | each time it's built once, and `pending` is never 0 before it's up |
| **OG10** (Claude2's) | A release build with the debug checks on, a whole flight with the thread, at Jackson Hole and at Kennedy. Every piece said to be current is compared with the ground in every frame, and every kept bound with a fresh one | no check fails |
| **OG11** | A test with the thread held and then let go, and nothing taken: 200 pieces wanted | it stops at 48. And after a new list the next piece it builds is that list's first |
| **OG12** | A test that goes from the thread to the frame's own building with a piece under way, and changes the ground | the newer piece stays |
| **OG13** | A test with a piece that can't be built | one line in the log, `pending` comes to 0, and it's tried again once the ground has changed |

**Told, without a gate:** how many pieces are built that nobody wanted any more, and how long the finished ones wait.

**Planted bugs, each caught by a test:**
1. What comes back is put in with the count of the frame that takes it.
2. It's dropped when the ground has changed.
3. What's under way, or what's finished and not up, isn't counted as pending.
4. A piece under way is asked for again. The same for one that's finished and not up.
5. The list is added to and not replaced.
6. The thread reads the floors themselves, and not its copy. And the copy is made before its revision is read, each under its own lock.
7. After a panic nothing is built.
8. A piece is put in as last used in this frame.
9. The thread doesn't stop at 48.
10. An older piece is put in over a newer.
11. A refused piece counts as pending.

**Who does what:** the lead codes it. Claude2 writes OG5's count into the timing build, flies OG10, and reviews. Then the lead's full check.

## What each result means

- **OG1 fails:** the thread reads something that the frame doesn't. Nothing lands.
- **OG3's middle frame fails:** the machine has too few cores for it. Then a lower priority for the thread, or a pause between pieces, is a new plan and not a change to this one.
- **OG4 or OG5 fails:** the frame's own building stays for the pieces on show that are out of date, and the thread takes the new ones. That's a new plan too.

## What I expect, written before any code

1. The building's part on the main thread falls from up to 6 ms to 0.1 to 0.3.
2. Row 1 falls by 90 to 95%.
3. The middle frame stays within 0.3 ms at 1440 x 900. At 3456 x 2160 it gets longer by more than that while ground is coming, since the software renderer has no core to spare.
4. Pieces wait as long as today when few are wanted, and some 0.4 to 0.6 of today's wait when many are. (The first draft said a half to a third, without the limit on what goes up. Claude2 found it, before any code.)
5. No more falls than today.

## As run, 2 January 2027 (not finished)

On the lane's `6c5fe7b9` with Claude2's three commits (`69101f57`, `62313bd7`, `055359a3`) and the thread's code. *(A fourth, `f7fb6e4b`, came after: 15 lines of a test.)* Claude2 has read the code and approves it as it stands (07:35 UTC). Its flights are still to come.

| Gate | Result |
| --- | --- |
| **OG1** | In the repository: pass. By hand, every piece that came from the thread was built again in the frame, from the same ground (`compare.py`, `og1.txt`): **Kennedy 2,600 pieces, Amsterdam 3,000, Jackson Hole 3,400 and a flight there 3,000, zoom 2 to 18, all with the runways' ground and some 670, 920, 480 and 660 of them with water. None differs in any bit.** |
| **OG2, OG7, OG8, OG9, OG11, OG12, OG13** | Pass, as 11 tests. All 16 planted bugs are caught (`plant-og.txt`), the plan's 11 and five more |
| **The crates' own tests** | vfs-terrain 74, vfs-world 242, the app 246: all pass. Lints clean. **The full check on the landing (`677ee57b`, with 32 a frame): 1,802 passed, 0 failed, 306 ignored, and the cross-checks for Windows and the Mac are clean** |
| **OG3, OG4, OG5** | Still to come, with Claude2's count in the timing build, on a quiet machine, with 32 a frame |
| **OG6** | **The four airports pass:** all 18 pictures are the same to the byte (Jackson Hole 6, Kennedy, Amsterdam and Boeing Field 4 each, by day and by night). **The captured flight: failed as worded.** It's flown in real time, so no two runs match, whatever the build. Two flights of each build were flown, and no picture is the same in any two of the four. At the start, where the airplane is still held, the new build's second flight is nearer to the old build's first (46,782 pixels, by 30 at most) than the old build's two are to each other (290,468, by 26). So what differs comes from the clock and not from the build |
| **OG10** | Pass (Claude2, 08:57 UTC), with 48 a frame: whole warm flights at Jackson Hole and Kennedy with the terrain's debug checks on, 13,563 and 14,137 frames, 7,092 and 6,198 pieces. No check failed, and the thread never did. With the first bug planted the same flight stops in its first seconds |

- **Captures stay with building in the frame, and it shows why:** with the thread in them, Kennedy's two views and one of Amsterdam's weren't done after three minutes. A frame takes several seconds here on the software renderer, and the thread hands over at most 48 pieces a frame. In the window frames are short, so 48 is plenty.
- **The pictures from those runs,** which no gate asks for: Amsterdam's first three and Kennedy's two at night are the same to the byte as today's. Kennedy's two by day differ, as some 200 and 330 pieces were still missing when the time was up.
- **32 a frame in place of 48, changed before OG3 was flown** (09:10 UTC). In OG10's flights 48 pieces at once took 1.3 to 2.6 ms to put in, and OG3 allows 2 ms in any frame. Those flights had the debug checks on, and at times a build beside them, so that isn't the gate's number. But at their worst cost for one piece 32 stay at 1.8 ms, and it's still more than the 20 or so that a frame builds today. OG11's number follows it: the thread stops at 32, and its test passes so. Claude2, who reviewed the code with 48, agrees (09:20 UTC).
