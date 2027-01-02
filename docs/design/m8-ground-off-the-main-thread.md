# The ground's pieces, built by another thread

2 January 2027, the lead. **Status: plan, for Claude2's review. No code yet.** It's row 1 of Claude2's ranked list ([m8-first-minutes.md](m8-first-minutes.md)), the largest of all: 5 s of extra frame time over five flights' first minutes. Its worst case, one piece of 14.6 ms at Kennedy, is already mended ([m8-nearest-edges.md](m8-nearest-edges.md)). What's left is the 6 ms.

**What a player gets:** frames that don't get 6 ms longer whenever new ground comes into view, and ground that sharpens sooner. Nothing looks different once it's there.

**It's coded only after Claude2's three waiting patches have landed** (the pictures, the pieces' limit, the kept bounds), since all of them change the same function.

## What's slow

The ground is drawn in pieces of 33 by 33 points. When a new one is wanted, or the heights under an old one change, it's built on the main thread. A frame may spend 6 ms on that, and then goes on with the piece it has begun. 140 to 660 frames of a flight's first minutes use that time nearly up.

Measured here in release, 2 January (`m8-runs/ground-off-the-main-thread/`), on ground without pavement:

| | Each piece, ms |
| --- | --- |
| Building it | 0.28, at most 0.40 |
| Giving it to the graphics card, 38 KB | 0.008 |

With pavement under it the building takes more: 0.72 at Kennedy in the mean at zoom 17, 1.71 at the worst (NE4). **So 97% or more of the work can leave the main thread.**

## The change

**`crates/vfs-terrain/src/lib.rs` and a new `builder.rs` beside it, and two lines in the app.** `mesh::build` itself isn't touched.

1. **One thread builds.** `mesh::build` reads the ground's snapshot, the water's floors and the piece's name, and nothing else. A published snapshot never changes. The floors do, so the thread gets a copy of their list, made once each time they change. Their tiles are shared and not copied.
2. **The list of what's wanted is replaced every frame.** The main thread works it out as today, in today's order: pieces on show whose ground is out of date, then the new ones by size, then the shadows'. The thread always takes the first one of the newest list. So nothing waits behind pieces that nobody wants any more.
3. **A piece that's being built isn't asked for again** until it has come back.
4. **What comes back is shown, even if the ground has changed since.** It's newer than what's there. It's then checked against the ground of the frame that takes it (the heights' sources, the runways' patches, the water under it), and if it differs, it counts as out of date and is wanted again at once. If it were dropped instead, ground that changes all the time would never show.
5. **At most 32 pieces go up in a frame,** some 0.3 ms. The rest wait for the next one.
6. **What isn't there yet counts as pending:** what's on the list, what's being built, and what has come back and isn't up. The start, the captures and the bench read that number.
7. **The window builds this way from its first frame,** and so does the bench's timed part. **The captures, the bench's settling and the tests build within the frame, as today.** So what's compared to the byte can't depend on a thread's speed.
8. **If the thread fails,** the log says so once, and the frame builds as today for the rest of the run.
9. **A quit doesn't wait for it.**

**One thread, and not more.** Today the building has 6 of each 16.7 ms. A thread has all of them, so it's nearly three times as fast as now. More threads would take time from the simulation and the pictures on a machine with few cores.

## What could go wrong

| | Why it can't, or what's done |
| --- | --- |
| **Ground falls back to a coarser piece more often**, since a piece comes a frame later at the least | A piece is replaced only once all four below it are built (`73df2399`). OG4 counts the falls |
| **The ground shown lags behind the one under the wheels** | It does today, until the 6 ms reach it. OG5 compares the wait |
| **An old snapshot is kept alive by the thread** | One at the most, until its piece is done. The tiles in it are shared |
| **The water changes while a piece is built** | The thread's copy doesn't. Today's check finds the change afterwards |
| **Two cores only, or a software renderer that uses them all** | OG3 is flown here, where the renderer takes all four cores. That's harder than a Mac |
| **A piece comes back that was let go, or whose airport has changed** | It's put in as any new one and checked as in 4. If nobody uses it, the limit lets it go |

## Gates, fixed now

"Today" is the lane with Claude2's three patches. Flights that count or time use the stand-in for Esri's pictures, by the rule in `docs/cloud/COORDINATION.md`.

| | What | Good if |
| --- | --- | --- |
| **OG1** | The thread's pieces against the frame's, from the same snapshot and floors: in the repository at Jackson Hole with its runways, pavement and water; by hand at Kennedy and Amsterdam, zoom 9 to 17 | not one bit differs, in any field |
| **OG2** | A test that holds the thread, changes the ground (heights, patches, water, each apart) and lets it go. And one that changes the ground before every frame, 200 times | the first ends on the newest ground. In the second, new pieces appear all along, and it ends on the newest |
| **OG3** | The timing build, warm, three flights each way, one after the other: Jackson Hole and Kennedy at 1440 x 900, Jackson Hole at 3456 x 2160 | The building's part on the main thread is at most 0.5 ms in 99% of the frames and at most 2 ms in any. Row 1 of the ranked list falls by 80% or more. The middle frame, in the mean of the three, is longer by 0.3 ms or 1% at the most, whichever is more |
| **OG4** | The same flights: falls to a coarser piece after the start | none more than today |
| **OG5** | The same flights: how long a wanted piece waits until it's on show, the middle and the longest tenth; and how long until nothing is pending after the start frame | none longer than today by more than one frame |
| **OG6** | The captures of four airports, and a captured flight | the same bytes as today |
| **OG7** | A test in which the thread panics, with a piece under way | the log has one line, every piece is built after all, and `pending` comes to 0 |
| **OG8** | A test that closes the ground while the thread is held | it returns at once |
| **OG9** | A test with the thread held: one piece wanted for ten frames | it's asked for once, and `pending` is never 0 before it's up |

**Planted bugs, each caught by a test:**
1. What comes back isn't checked against the newest ground.
2. It's checked against the snapshot it was built from.
3. It's dropped when the ground has changed.
4. A piece under way isn't counted as pending.
5. A piece under way is asked for again.
6. The list is added to and not replaced.
7. The thread reads the floors themselves, and not its copy.
8. After a panic nothing is built.

**Review:** Claude2, who knows this file best. Then the lead's full check.

## What each result means

- **OG1 fails:** the thread reads something that the frame doesn't. Nothing lands.
- **OG3's middle frame fails:** the machine has too few cores for it. Then a lower priority for the thread, or a pause between pieces, is a new plan and not a change to this one.
- **OG4 or OG5 fails:** the frame's own building stays for the pieces on show that are out of date, and the thread takes the new ones. That's a new plan too.

## What I expect, written before any code

1. The building's part on the main thread falls from up to 6 ms to 0.1 to 0.3.
2. Row 1 falls by 90 to 95%.
3. The middle frame stays within 0.3 ms at 1440 x 900. At 3456 x 2160 I'm less sure, since the software renderer has no core to spare.
4. Pieces wait less: a frame more when few are wanted, and a half to a third of today's wait when many are.
5. No more falls than today.
