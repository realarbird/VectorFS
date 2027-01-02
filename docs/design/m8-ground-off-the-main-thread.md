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
| **OG3** | **Failed as worded** (Claude2, three rounds, 12:08 UTC, 32 a frame). The building's part in 99% of the frames: 3.74 to 0.25 ms at Jackson Hole, 2.35 to 0.18 at Kennedy (0.5 allowed), but 6.65 to **1.89** at 3456 x 2160. The worst frame, 2 ms allowed: **6.08, 14.71** and 1.89; 1.18, **3.01, 3.27**; **12.85, 11.98, 5.80.** Row 1 falls from 572 to 5 ms, 235 to 0 and 551 to 20 (80% asked for). The middle frame is shorter: 9.62 to 8.79 ms and 7.94 to 7.67 (29.9 to 28.8, told) |
| **OG4, OG5** | **Pass.** No falls to a coarser piece in the camera's view, on either. A piece's wait in the middle 21 to 18 ms, 17 to 17 and 1,072 to 80; the longest tenth 1,592 to 828, 518 to 289 and 13,819 to 5,310. Nothing more is pending after the start |
| **OG6** | **The four airports pass:** all 18 pictures are the same to the byte (Jackson Hole 6, Kennedy, Amsterdam and Boeing Field 4 each, by day and by night). **The captured flight: failed as worded.** It's flown in real time, so no two runs match, whatever the build. Two flights of each build were flown, and no picture is the same in any two of the four. At the start, where the airplane is still held, the new build's second flight is nearer to the old build's first (46,782 pixels, by 30 at most) than the old build's two are to each other (290,468, by 26). So what differs comes from the clock and not from the build |
| **OG10** | Pass (Claude2, 08:57 UTC), with 48 a frame: whole warm flights at Jackson Hole and Kennedy with the terrain's debug checks on, 13,563 and 14,137 frames, 7,092 and 6,198 pieces. No check failed, and the thread never did. With the first bug planted the same flight stops in its first seconds |

- **Captures stay with building in the frame, and it shows why:** with the thread in them, Kennedy's two views and one of Amsterdam's weren't done after three minutes. A frame takes several seconds here on the software renderer, and the thread hands over at most 48 pieces a frame. In the window frames are short, so 48 is plenty.
- **The pictures from those runs,** which no gate asks for: Amsterdam's first three and Kennedy's two at night are the same to the byte as today's. Kennedy's two by day differ, as some 200 and 330 pieces were still missing when the time was up.
- **32 a frame in place of 48, changed before OG3 was flown** (09:10 UTC). In OG10's flights 48 pieces at once took 1.3 to 2.6 ms to put in, and OG3 allows 2 ms in any frame. Those flights had the debug checks on, and at times a build beside them, so that isn't the gate's number. But at their worst cost for one piece 32 stay at 1.8 ms, and it's still more than the 20 or so that a frame builds today. OG11's number follows it: the thread stops at 32, and its test passes so. Claude2, who reviewed the code with 48, agrees (09:20 UTC).

## Revision 1: the frame only hands a piece over, and never waits

**Written on 2 January 2027, 11:29 UTC, before any code of it. OG3 above stays on record as failed.** Claude2's flights show two causes:

- **At 3456 x 2160 it's work.** Many frames put in 32 pieces at 45 to 60 microseconds each, and nearly all of that is wgpu's two calls, making the buffer and writing it.
- **At 1440 x 900 it's waiting.** The frame's own work stays under 1.65 ms, but five frames stopped for 3 to 14 ms. Two of them were at the lock on the list. I think the thread, woken in every frame, pushes the frame off its core, or is pushed off while it holds the lock.

**The change,** in `builder.rs` and the two functions of `lib.rs` that use it:

1. **The thread makes the piece's buffer and fills it** (`write_buffer_with`, which gives a view that another thread may fill). The frame only hands the view over and puts the piece in the list. Measured (`hand-over-cost.py`): 1.0 microsecond a piece in place of 7.4. *Why the thread doesn't also do the handing over:* that takes the lock that every submit needs, so the frame could then wait there.
2. **The frame never waits at the list.** If the lock is taken it takes nothing in that frame, or leaves the old list for one frame more, and says that something is pending.
3. **The thread is woken only if it's asleep and has something to do.** Today it's woken twice in every frame, also when nothing is wanted.
4. **The list is made before the lock and the old one freed after it.** The old ground is freed by the thread (Claude2 found up to 2.8 ms of it in a frame).
5. **Closing lets go of the device before the thread does.** The thread has the device only while it makes and fills a buffer. Closing waits for that, some 0.05 ms, but still not for the building. Otherwise the thread could be in the driver, or be the last to let go of the device, while the program ends.

32 a frame stays. What a frame builds by itself, and so every capture, goes through the same two steps one after the other.

**Gates, beside OG1 to OG13 as they're worded (OG3 to OG5 flown again, three rounds):**

| | What | Passes if |
| --- | --- | --- |
| **OG14** | A test: another thread holds the lock | taking and asking come back at once with something pending. Nothing is lost: after the lock is free all that's wanted comes |
| **OG15** | A test: 100 frames with nothing wanted and nothing finished; then new ground | the thread isn't woken once. The old ground is freed by the thread and not by the frame |
| **OG16** | A test: every piece on show read back from the card, from the thread and from the frames | the points are those of `mesh::build`, to the byte |
| **OG17** | The same flights as OG3, 1440 x 900. Each frame's length over the ordinary frame round it (the middle one within 5 s, in the same phase), and of that the 99% | in the mean of three it's greater than with the frame's own building by no more than 0.05. The 99% in ms and the full screen are told beside it. *Claude2's words, fixed at 12:09 UTC, before the revision flew. See "Three rounds"* |
| **OG18** | A test: closed while the thread builds, and while it fills a buffer | the first returns at once, the second when the buffer is filled. After either the thread has nothing of the device. Nothing goes up once closing has returned, and nothing ever from the thread |

**Bugs to plant:** the frame waits at the lock; a taken lock counts as nothing pending; woken in every frame; never woken when there's room again; the old ground freed by the frame; the view filled with the points of another piece; handed over by the thread; closing doesn't wait for a buffer; the finished pieces kept after closing.

**What I expect:** the building's part in 99% of the frames under 0.1 ms at 1440 x 900, and 0.2 to 0.45 at 3456 x 2160. Row 1 under 5 ms everywhere. An idle frame under 5 microseconds where it's 26 to 32 now. **"At most 2 ms in any" can fail again:** the frame can be pushed off its core in any part of itself, as the renderer uses all four here. I expect 0 to 2 such frames in the six flights at 1440 x 900. So Claude2 tells beside it how much of each was the frame's own work, and the words stay.

**If it fails its gates,** the code as it's checked (`677ee57b`) is there to land, by Claude2's word and not mine, as it's my own code.

### Claude2's reading of the revision, and the code (12:05 UTC)

Claude2 read the plan and wgpu's source before seeing the code, and agrees with it. From that reading:

- **Dropping a view sends it up,** so whoever drops a finished piece hands it over. Closing therefore takes the finished ones off the desk and drops them itself. OG18 said "nothing more goes up", which can't be met as written. Its words above are Claude2's, changed before any result.
- **If the thread can't make a buffer,** wgpu reports it by panicking there, as we set no handler of our own. So it's the thread that has failed, and the frames build from then on (OG7).
- **The frame can still wait somewhere else.** All buffers come from one allocator with one lock, and it fetches new blocks while holding it. So with the thread making buffers, a frame could wait in the sky's or the panel's part. OG3 wouldn't see that. Claude2 tells beside it, for both ways and both sizes, how many frames waited more than 2 ms in all our parts together, and the longest.
- **OG17's 0.3 ms may be less than what two flights of the same build differ by.** See the note in the table.
- **Waiting, or pushed aside?** In four of the five frames at 1440 x 900 the main thread went to sleep by itself. Whether the lock was held all that time, or free again and no core was, can't be told from those flights. It can be from the revision's.

**The code** is `c85bbce4`, on top of `677ee57b`. For flights: `waiting.patch` and then `waiting-revision-1.patch`. The tests read every piece on show back from the card, so the buffers can be copied from in the test build only.

| Gate | Result |
| --- | --- |
| **OG1, 2, 7, 8, 9, 11, 12, 13** | Pass again, in tests. Three of them now ask until the lock is free, as a frame may find it taken |
| **OG14, 15, 16, 18** | Pass, in tests. All 14 tests passed 30 times, and 6 times more with the four cores kept busy by six other programs |
| **Planted bugs** | 29 of 29 caught (`plant-og-revision-1.txt`): the old 16 and 13 new ones. *The copy's race (6b) was first missed: its test caught it in only 3 runs of 4. It now runs 150,000 rounds, and caught it in 40 of 40* |
| **OG3, 4, 5, 17** | Claude2 flies them |
| **OG6** | The pictures again, after the full check |

### Three rounds, and what's fixed before the revision flies (12:09 UTC)

**OG17 had to be measured in another way.** With the frame's own building alone, the whole frame's 99% was 17.7, 16.4 and 21.6 ms at Jackson Hole and 15.4, 14.4 and 16.6 at Kennedy. So my 0.3 ms would have failed a change that does nothing about two times in five. Claude2's share is steadier:

| The 99% of a frame over the ordinary one round it | The frame builds | The thread builds (`677ee57b`) |
| --- | --- | --- |
| Jackson Hole | 1.77, 1.74, 1.75 | 1.68, 1.69, 1.67 |
| Kennedy | 1.74, 1.75, 1.74 | 1.69, 1.59, 1.70 |
| 3456 x 2160, told | 1.46, 1.43, 1.56 | 1.53, 1.43, 1.50 |

The right column was known when the 0.05 was chosen: the code before the revision would pass. A whole flight that gets slower doesn't show in the share. OG3's middle frame is there for that.

**The thread already brings a few waits elsewhere.** Frames that waited over 2 ms in all our parts together, after the release, and the longest:

| | The frame builds | The thread builds (`677ee57b`) |
| --- | --- | --- |
| Jackson Hole | 1, 4, 2 (10.2 ms) | 6, 9, 6 (14.0 ms) |
| Kennedy | 2, 2, 2 (5.2) | 2, 2, 5 (10.8) |
| 3456 x 2160 | 28, 33, 37 (19.2) | 47, 34, 28 (25.7) |

At Jackson Hole most of them are in the recording, the pictures and the tiles' arrivals. Part of it has nothing to do with the thread: the worst full-screen frame with the frame's own building waited 9.62 ms in its building. **Written in advance:** the revision makes its buffers on the thread, so it can add to these. If its mean at 1440 x 900 is over 10 at Jackson Hole or over 6 at Kennedy (7 and 3 now), it doesn't land until that's explained, with the allocator's lock looked at first. This is no gate for the code as it's checked.

**What's first now? Not known yet.** The sending of the draw list stood first here (410 ms at Jackson Hole). *Claude2, 14:31 UTC: that was its own counter, which wrote a memory report in every eighth frame.* Sending costs 0.06 ms in the middle frame, and 0.35 at 3456 x 2160. With an ordinary frame's sending in its place no verdict of these flights changes. Claude2 reads the pictures' gates again in the same way.

### Claude2's review of the code (12:13 UTC)

**Nothing found that should stop it.** It read the waking, what counts as pending, the loop after a build, the closing and the freeing of the old ground. It also wrote a stress test of its own: nodes that cost next to nothing, so that the frame and the thread meet at every step, with changing grounds and lists. In some 2.9 million frames every piece came, each once, and the thread never slept beside work it could do. With "asleep" set after the lock is let go, it failed after 1,870 rounds.

- **A gap in my tests, from its list of plants:** a new list that arrives while finished pieces aren't taken yet has to wake the thread. The frame takes them just before, so it would cost a frame and no more. A test holds it now, with a plant of its own (17c). It's test code only, on top of `c85bbce4`.
- **Left as it is:** if the card is lost for good, a piece that can't get a buffer is built again and again. The window ends by then ("window surface lost"). Nobody has tried it.

The revision's 18 flights are in the air until about 14:30 UTC.

### The full check, and a test that hung (13:35 UTC)

**The full check of `c85bbce4` is clean:** 1,805 passed, 0 failed, 306 ignored, and both cross-checks.

**One of 20 extra runs of the thread's tests failed,** and its log wasn't kept. By the clock that run took about a minute, so a test had waited in vain. The cause was in the tests: some ask the thread only once, right after starting it. It takes the lock for a moment as it starts, and since this revision a frame that finds it taken goes on. The game asks again in the next frame, but those tests didn't. With the lock held for 0.3 ms each time, two of them hang every time.

- **Mended in the tests, not in the code:** they ask again, or first wait until the thread is asleep. With the lock held for 0.3 ms none of 12 runs fails. With 3 ms only the test that counts how fast pieces come falls short, as it should.
- Two timers started after the thread they were timed against. They start first now.
- 90 runs pass, three copies side by side. The commit is test code only, on top of `c85bbce4`.

### The revision in the air: two rounds of three (Claude2, 13:42 UTC)

| The frame's own building → the thread, two flights each | Jackson Hole | Kennedy | Jackson Hole, 3456 x 2160 |
| --- | --- | --- | --- |
| **OG3,** the building's part in 99% (0.5 ms) | 3.34, 5.04 → 0.06, 0.05 | 2.33, 2.73 → 0.05, 0.04 | 6.64, 6.81 → 0.33, 0.27 |
| its worst frame (2 ms) | → **11.34,** 0.53 | → 1.76, 1.33 | → **11.24, 3.13** |
| **OG17,** the share (0.05 more at most) | 1.68, 1.75 → 1.66, 1.68 | 1.69, 1.70 → 1.67, 1.67 | 1.49, 1.48 → 1.50, 1.60 (told) |
| Frames that waited over 2 ms in all our parts | 3, 3 → 8, 11 | 2, 4 → 3, 6 | 19, 30 → **101, 124** |

OG4 and OG5 pass so far. **OG3 fails as worded again,** by its worst frames. None of the five over 2 ms is work, which is 0.84 ms at the most in any frame. In the three at Jackson Hole the wait is where the old piece's buffer is let go.

**The lead's ruling, made after the result: revision 1 doesn't land as it is.** It keeps within both lines I'd set at 1440 x 900 (10 and 6), if only just at Jackson Hole. But at the full screen the other parts wait four times as often as without the thread, and three times as often as with `677ee57b`. The likely cause is the allocator's one lock: the thread takes it for two buffers a piece, and the frame needs it for every buffer and picture it makes or lets go. Claude2 times that lock next. It isn't shown yet.

### Revision 1, all three rounds (Claude2, 14:31 UTC)

| | Result |
| --- | --- |
| **OG3,** 99% at most 0.5 ms | Pass: 4.22 to 0.06 ms at Jackson Hole, 2.58 to 0.05 at Kennedy, 6.72 to 0.31 at 3456 x 2160 |
| **OG3,** 2 ms in any | **Fails as worded** at Jackson Hole (11.34, 0.53, 6.47) and at 3456 x 2160 (11.24, 3.13, 3.52). Kennedy is inside (1.76, 1.33, 1.33). None of the eight frames is work, which is 0.51 ms at the most. Five stood without a core, two were mostly asleep, one was both |
| **OG3,** row 1 down by 80% | Pass: 484 to 13, 253 to 0 and 744 to 0 ms |
| **OG3,** the middle frame | **Fails as worded at Jackson Hole:** 8.69 to 9.57 ms (−0.13, +0.67, +2.11). Kennedy 8.47 to 7.73. *The third flight at Jackson Hole was some 20% slower in every part, and Claude2 worked beside it. That pair is flown again. This one stays in the table* |
| **OG4, OG5** | Pass. A piece's wait in the middle 19.6 to 20.7 ms, 18.2 to 17.0 and 1,358 to 84 |
| **OG17** | Pass: 1.65 to 1.50 and 1.63 to 1.52 (1.48 to 1.50 at 3456 x 2160, told) |
| Frames that waited over 2 ms in all our parts | Jackson Hole 3, 3, 8 to 8, 11, 20: **a mean of 13, over the line of 10.** Kennedy 2, 4, 4 to 3, 6, 3. At 3456 x 2160 19, 30, 26 to 101, 124, 106 |

So by the line set in advance, too, revision 1 waits for an explanation. In the air until about 15:15 UTC: the lock timed at 3456 x 2160 and at Jackson Hole.

## Revision 2: a draft, before the timing of the lock (13:55 UTC; the plan is further down)

**If the lock is the cause,** neither the thread nor the frame should go to the allocator for a piece:

1. **Pieces live in slabs.** They're all of one size (1,221 points, 39 KB), so one buffer holds 32 of them, and a piece has a slot in it. Making a piece or letting it go sets a bit.
2. **They go up through a few buffers that are kept** and mapped again (wgpu's own `StagingBelt`), in one short submit of the frame that puts them in.
3. **The thread has nothing of the device.** It only builds, as in `677ee57b`, so closing doesn't wait again. From revision 1 stay: no frame waits at the list, the thread is woken only when there's something to do, and it frees the old ground.

**Measured first** (`slab-cost.py`, 32 pieces replaced at random in each frame): 0.15 ms a frame in slabs, where a buffer for each takes 0.24 to 0.29. With four other programs on the four cores, 99% of the frames are under 0.19 to 2.6 ms in slabs, and under 0.7 to 5.9 with a buffer each. So on a full machine single frames still wait, whatever is done here. *My guess that the allocator gets slower as its memory gets scattered isn't borne out: the time hardly grows over 2,000 frames.*

**If the lock isn't the cause,** and it's only the crowded cores: revision 1 without its filling on the thread.

**What the plan has to settle,** from Claude2's reading (13:46 UTC). It sees no hole in overwriting a slot that the last frame still draws from: wgpu's barrier covers all that was handed to the same queue before.

- The copies are recorded before any pass of that frame draws from the slab. `prepare` has no encoder, so the terrain hands in one of its own, or the trait gets one. A frame that's prepared and never handed in would lose its copies.
- Nothing binds a whole slab, or wgpu clears it first.
- The points' empty `Vec`s go back to the thread to be filled again.
- A free slot is always used before a new slab is made, so the memory stays bounded. That needs a test.
- To measure: the copy from points that another thread has just written, into mapped memory.

**Measured at 14:31 UTC** (`slab-cost-2.py`, 32 pieces a frame):

- **The copy takes 3 microseconds a piece,** 0.10 ms in all and 0.12 to 0.16 in 99%. Four busy programs beside it don't change that.
- **On a busy machine the waiting is in the submit:** 2.1 to 4.2 ms in 99% of the frames, where everything before it stays under 0.2. So the terrain hands in nothing of its own. Its copies go into the frame's own encoder, and the trait gets a hook for that (`upload`, called once the encoder is there and before any pass). `finish_and_recall_on_submit` takes care of the kept buffers. A frame that's prepared and not handed in can't lose anything then, as both are in the same commands.
- **The points' memory needn't go back to the thread.** Freeing it in the frame takes 0.012 ms, sending it back 0.010.

**The pictures may matter more at that lock than the pieces:** each picture makes a texture and a staging buffer for every level. Claude2 times that too. If so, its cure is one buffer for all levels, and that's Claude2's.

Gates and predictions come with the plan, after Claude2's timing and before any code.

## The lock, timed (Claude2, 15:08 UTC)

**The allocator's lock is the cause.** The frame's waits at it over 20 microseconds, one flight each, with nothing else on the machine:

| | Waits | Together | Frames with over 2 ms of it | The longest |
| --- | --- | --- | --- | --- |
| 3456 x 2160, the thread | 1,558 | 548 ms | **93** | 13.2 ms |
| 3456 x 2160, the frame's own building | 0 | 0 | 0 | |
| Jackson Hole at 1440 x 900, the thread | 473 | 127 ms | 19 | 7.3 ms |

- **Where:** at 3456 x 2160 the pictures have 468 of the 548 ms. Any part that writes a buffer can meet it.
- **Why so long:** mostly because a core is missing. The frame sleeps for a moment at the lock and then has to queue for a core.
- **The allocator gets slower in flight, unlike in my bench.** A call goes through 38 free chunks in the first minute and 971 in the seventh, so its time in a frame at 1440 x 900 grows from 0.05 to 0.55 ms. The frame makes some 58 calls of its own in every frame. The pieces aren't the main customer: the pictures, the kit and the recording are.
- **It concerns Windows too:** wgpu's DX12 side uses the same allocator. Its Metal side doesn't.

**A correction: "four times as many waits" was mostly the way of counting.** The count took time without a core only in parts where the frame had gone to sleep by itself. Where the system pushed it aside it counted nothing. Counted alike, the frames over 2 ms without a core are 403, 599, 435 with the frame's own building and 417, 585, 467 with the thread at 3456 x 2160, and about the same at Jackson Hole and Kennedy. So:

- **The two lines set in advance (10 and 6) go,** after the result, as they rest on that count. OG19 below takes their place. It can't be argued with, and it doesn't depend on how fast the machine is.
- **Revision 1 still doesn't land:** 93 frames that wait over 2 ms at a lock, where none did, are real.
- **The new pair at Jackson Hole:** the middle frame 8.03 to 8.88 ms, so OG3's clause fails as worded there too. Beside it, as a reading after the fact: every part was slower in the thread's flights, also those that never touch the ground. Over those parts the middle frame is 1.571 with the frame's own building and 1.580 on the thread (Kennedy 1.601 and 1.597).

## Revision 2: the plan

**Written on 2 January 2027, 15:11 UTC, before any code of it.** It goes on top of `f5c3b647`.

1. **Pieces live in slabs.** All are of one size, so one buffer holds 32 of them (1.25 MB). A new piece takes a free slot in the fullest slab that has one. A new slab is made only when no slot is free anywhere, and an empty one is let go, all but one. A slot is free again when its piece is dropped, wherever that happens.
2. **They go up with the frame that draws them.** `GeometryPass` gets `upload(encoder, belt)`. The renderer calls it once the frame's encoder is there and before any pass, and owns the belt (wgpu's `StagingBelt`, chunks of 32 pieces), which hands its buffers back by itself after the submit. Until `upload`, a piece's points wait with the piece. So a frame that's prepared and not drawn loses nothing, and a piece that's replaced before it went up never goes up.
3. **The thread has nothing of the device.** It only builds, as in `677ee57b`. Closing doesn't wait for anything again.
4. **From revision 1 stay:** no frame waits at the list, the thread is woken only when there's something to do, and it frees the old ground.
5. **The most pieces go from 12,000 to 11,968,** so that with the 32 a frame can put in the slabs are 375 at the most, 468.9 MB, inside GN4's 470.

**What a slab could do wrong,** and what stands against it: the frame before may still be drawing from a slot that's written again. wgpu puts a barrier over the whole buffer between the draw and the copy, as both are on one queue (Claude2, from the source). OG22 looks for it all the same.

**Simulated before the gates were set:** with 4,000 pieces in use and 32 replaced in every frame, no slab is made or let go in 2,500 frames. After 11,968 pieces go down to 4,000, 374 slabs come down to 127 within 1,000 frames, where 125 are needed. With any free slot taken, and not the fullest slab's, all 374 would stay.

**Gates.** OG1, 2 and 6 to 13 as they're worded, and OG14, 15 and 16. OG3, 4, 5 and 17 are flown again, three rounds, as they're worded.

| | What | Passes if |
| --- | --- | --- |
| **OG18,** new words | A test: closed while the thread builds | it returns at once, and the thread never had anything of the device |
| **OG19** (Claude2's) | One flight each with the locks timed: Jackson Hole and Kennedy at 1440 x 900, Jackson Hole at 3456 x 2160 | the frame never waits at the allocator's lock |
| **OG20** | A test: 4,000 pieces, 32 replaced at random in each of 2,000 frames, and then the same with frames under way on the card | no slab is made after the first 125 and one more. The belt has no more buffers than frames under way and one |
| **OG21** | A test of the slots alone, 200,000 random steps; then 11,968 pieces down to 4,000, and 1,000 frames of 32 replaced | no slot is ever given twice. Never more slabs than the most pieces held at once over 32, rounded up. In the end at most 138 (a tenth over the need) |
| **OG22** | A test: 200 frames with pieces replaced at random, drawn from and written again in the next frame, and every piece on show read back after each submit | the points are those of `mesh::build`, to the byte |
| **OG23** | A test: ten frames prepared and not drawn, with pieces put in, replaced and let go, then one that's drawn | every piece there has its own points |

**Told, no gate:** frames over 2 ms in the building's part, each with how much was work. The frames over 2 ms without a core, counted alike for both. The allocator's time a frame, by minute.

**Bugs to plant,** beside revision 1's that still apply: a slot given twice; a slot freed while its piece is on show; any free slot and not the fullest slab's; empty slabs kept for ever; the copies recorded after the first pass; the points written to the slot beside; a replaced piece's points written all the same; the belt not handed back; a prepared frame's points dropped; the draw starts at the slab's first slot.

**What I expect:**

- OG19: none. Nothing but the frame has the device then.
- OG3's 99%: under 0.1 ms at 1440 x 900, and 0.3 to 0.45 at 3456 x 2160, 0.1 of it the copy. That's closer to its 0.5 than revision 1 was.
- "At most 2 ms in any" fails again in some flights, by frames without a core. The bench has such waits with a buffer each and with slabs, as soon as other programs are busy. The words stay, and so will the failure.
- OG3's middle frame at Jackson Hole: inside or outside by the speed of the machine, as until now.
- OG4, 5 and 17 as in revision 1.

**If OG19 fails,** something else of ours holds the device on another thread, and that's found first. **If OG3's 99% fails at 3456 x 2160,** a frame takes 16 pieces at most and not 32.

**After it, and not in it:** the pictures' levels from one staging buffer (Claude2, its own plan and gates), then the small buffers of every frame through the same belt.

### Claude2's reading of the plan, and what it added (15:14 UTC)

From the text and wgpu's source. No hole in the idea. Two gates got more to them before any flight. Both already passed as they were first worded, and have to pass the additions too:

- **OG20, one step more.** wgpu's belt never gives a buffer back, so a frame that puts in thousands of pieces by itself would leave it large for good. Added: all 4,000 pieces go up in one frame first, and after the 2,000 ordinary ones the belt is as small as the gate says. So the belt is a small type of ours (`vfs_render::Belt`) that starts over after a frame with more than four buffers' worth.
- **OG22, frames under way.** Reading every frame back before the next means that none is under way when its place is written again. Added: ten frames handed in without waiting, each into a target of its own, with places written over between them, and the targets compared at the end. *This software card may work one thing off after the other, so even that may never fail without the barrier.* **So places that are written again go on the list for the first run on a real card.**
- OG21's last number only holds if the 1,000 frames replace at random. They do.
- "The draw starts at the slab's first place" is planted twice, in the camera's draw and in the shadows'.
- A piece's size is a multiple of what the belt rounds to, so 32 fill one of its buffers. A `const` assertion holds it.

**What may come as a present:** wgpu keeps track of every buffer a pass uses, and that's some 30 slabs now where it was 900 pieces (100 and 3,000 at 3456 x 2160). `recording/finish` is the largest part of a frame there. Claude2 tells it beside the gates.

**The code** is `89912c13`, on top of `f5c3b647`. For flights: `waiting-revision-2.patch`, the whole thread in one, on Claude2's four commits (`ec9308ff`). OG1, 2, 7 to 9, 11 to 16, 18 and 20 to 23 pass in tests, and format and clippy are clean.

### One long flight, 30 minutes (Claude2, 15:48 UTC)

1440 x 900, the frame's own building, straight on from Jackson Hole at 120 kt, the allocator's lock timed. **The allocator's time in a frame stops growing after some ten minutes:**

| Minute | 0 | 2 | 4 | 6 | 8 | 10 | 15 | 20 | 25 | 29 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| ms a frame, mean | 0.05 | 0.19 | 0.47 | 0.48 | 0.51 | 0.64 | 0.49 | 0.53 | 0.56 | 0.66 |
| Free chunks looked through for a buffer | 35 | 312 | 748 | 700 | 819 | 946 | 983 | 990 | 969 | 935 |

- In 99% of the frames it's 1.0 to 1.6 ms, and 7.7 in the worst.
- So the small buffers that every frame makes cost some 0.6 ms of each, on Vulkan and on Windows (the search is the same with DX12), and no more than that in a long flight. `view` makes the most (7 a frame), then the airport kit (7), then the draw list, the dearest (74 µs for its one).

**Claude2 has read `89912c13` and found nothing to stop it.** Two choices for the flights, made before any result: the frame's own building is flown with revision 1's program, as that's what a player has today, and in OG19 every thread but the main one is counted.

### Revision 2, as run here (16:36 UTC)

- **All 39 planted bugs are caught** (`plant-og-revision-2.txt`), the two of "the draw starts at the slab's first place" and the copies after the passes among them.
- **OG6: the same bytes, 18 of 18,** at Jackson Hole (6), Kennedy, Amsterdam and Boeing Field (4 each), by day and by night, against the code before the thread.
- The full check is running. Claude2's flights are in the air.

### OG19 passes (Claude2, 16:56 UTC)

**No frame waits at the allocator's lock,** at Jackson Hole, at Kennedy and at 3456 x 2160, with every wait told, also those under 20 µs. No thread but the main one asks the allocator for anything.

**Round one is flown again,** as Claude2's timing build measured `upload` wrong. It throws a frame's commands away, since the software card would take seconds over them, and now the uploads are among them. So the belt's buffers never came back, and every frame with new ground made one. In the game that can't happen. Mended, a piece costs 8 µs to send, where that build told 65. Rounds one and two end at about 18:25, round three at about 19:25.

**Told beside the gates:**

- **The present didn't come.** `recording/finish` is the same with slabs (3.7 and 3.3 ms at Jackson Hole, 2.9 and 3.0 at Kennedy, 9.8 and 9.7 at the full screen). So the number of buffers isn't what makes it dear.
- **The allocator now fetches a block and gives it back in every frame, for stretches** of 40 to 50 frames. Without the slabs that happens 1 to 6 times in a whole flight. It gives an empty block back as soon as it has another of that kind, and before, small buffers lay in all of them. 0.1 to 0.2 ms in such a frame, 4.5 ms at the worst, though that was with the faulty belt. Claude2 looks again with the mended build. The small uploads ([m8-small-uploads.md](m8-small-uploads.md)) would take most of it away.
