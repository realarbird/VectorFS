# Jackson Hole's own buildings, put on their ground by another thread

28 December 2026, Claude2. **Plan, approved by the lead (21:50 UTC) with two additions, marked below. Being coded; it lands after the ground's limits (`m8-ground-full-screen.md`).** The lead asked for it after `m8-first-minutes.md`, row 2. Two rules came with it: the result may come late, but never for ground that has changed since. And no coarser sampling, since that moves buildings.

**What a player gets:** no pause of a tenth of a second when ground arrives under the airport. Nothing looks different.

## What's slow

Jackson Hole has seven buildings of its own. Each stands on the lowest ground under its footprint, read every half meter: 39,429 heights. That's done in one frame on the main thread, 87 to 110 ms each time, whenever the ground under them has changed, at most every 2 s.

**How many are left, once the ground no longer flashes flat** (the lead's question), Jackson Hole cold, from the start frame on:

| | How many | When, seconds after the start |
| --- | --- | --- |
| Before the flash's mend | 8 | 0, 2, 53, 55, 70, 73, 155, 157 |
| With its first commit | 5 | 0, 54, 105, 107, 114 |
| With both | 6 | 54, 78, 80, 91, 99, 113 |

So most are left. They follow the ground as it arrives, which the mend doesn't change. Two or three more come while the flight loads. On a warm cache there are none after the start.

Other airports have a few small fixtures. All of an airport's take up to 8 ms, once, in the start frame. They stay as they are.

## The change

**`crates/vfs-app/src/kit.rs`, and one line where the flight starts (`main.rs`).**

1. **Another thread does the reading.** `place_kit` needs the layout, the airport and one snapshot of the ground, and nothing else. None of the three changes once it's made. So the thread gets copies and gives back what `place_kit` gives now.
2. **One at a time.** While one is out, no other is asked for.
3. **A result is taken only if the ground under the buildings is still the one it read.** The kit already has a number for that ground (`content_over`), and it's worked out again for the ground of the frame that takes the result. If it differs, the result is dropped and a new one is asked for at once.
4. **The start waits for them.** Until the flight starts, each change is asked for at once and not every 2 s. The flight starts when the buildings stand on the ground as it is, or after the loading's 15 s limit as for everything else. So nobody sees them come or move in the first frame.
5. **Where a caller says "now", it's done in that frame as today:** the captures, and the fixtures of other airports in their start frame.
6. **If the airport changes, a result that's still out is dropped** when it comes. If the thread fails, the log says so, and the buildings stay where they are until the ground changes again.

7. **A quit doesn't wait for the thread** (the lead's): if it's out, the app closes at once.

**`content_over` stays as it is.** It also counts coarse tiles, which often change nothing here. That costs the other thread some work and the player nothing.

## What could go wrong

| | Why it can't, or what's done |
| --- | --- |
| **Never a result, because the ground keeps changing** | It changes when a tile arrives over the buildings, some fifteen tiles in all, once each. A placement takes a tenth of a second. After the start the 2 s between two stay |
| **Buildings on old ground for longer** | By the time of the reading, a tenth of a second. Today they stay on it for up to 2 s |
| **The thread takes time from the main one** | One thread for a tenth of a second. KP3 measures it |
| **The start comes later** | By a tenth of a second at most, and the start frame loses its 87 to 110 ms. KP4 |

## Gates, fixed now

| | What | Good if |
| --- | --- | --- |
| **KP1** | The seats from the thread against `place_kit` in the same frame, on the test suite's Jackson Hole ground | not one bit differs |
| **KP2** | A test holds the thread, changes the ground, and lets it go. The same with the airport changed. **The lead's: the same with the flight started again at the same airport** | the old result is never seen, and the buildings end on the new ground |
| **KP3** | The timing build, Jackson Hole cold and warm, two flights each | "standing on the ground" is under 1 ms in every frame. The middle frame of the seconds round each placement is no more than 1 ms longer |
| **KP4** | The same flights | the release at most 0.5 s later. In the first frame after it all seven stand, on the ground as it is then |
| **KP5** | The captures of the airport, and the captured flight | the same bytes as before |
| **KP6** | A test in which the thread fails | the app goes on, the log has one line, and the next change places them |
| **KP7** (the lead's) | A test that closes the buildings while the thread is held | it returns at once |

**Planted bugs, each caught by a test:**
1. The result is taken without looking at the ground again.
2. It's compared with the ground of the frame that asked, not of the frame that takes it.
3. A second one is asked for while one is out, and the older comes last.
4. The airport changes and the result is taken.
5. The start doesn't wait.

## What each result means

- **KP1 fails:** the thread gets something other than the frame does. Nothing lands.
- **KP3's second part fails:** the machine has too few cores for it, and the lead decides with the numbers.
- **KP4 fails:** the start waits for something that keeps changing, and I look for it first.
