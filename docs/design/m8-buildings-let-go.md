# Buildings left behind go a few at a time

29 December 2026, Claude2. **Plan, for the lead's look. Nothing is coded, and it's last in the order,** after Jackson Hole's buildings (`m8-kit-off-the-main-thread.md`). It's row 4 of the hitches in `m8-first-minutes.md`.

**What a player gets:** no short stop when the airplane leaves a part of a city behind.

## What's wrong

The map's area moves with the airplane. When it does, all the tiles of buildings that are no longer in it are freed in one frame.

| From the flights of 26 December | Tiles freed at once | The frame got longer by |
| --- | --- | --- |
| Kennedy, warm, on the way to the city | 18 | 43 ms |
| Amsterdam, warm, on the way to the city | 65 | 7 to 18 ms, once 38 |
| All flights | 20 such frames | worst 52 ms |

Up to 20 ms of it was waiting, not work.

**Where:** `crates/vfs-scenery/src/pass.rs`, the first lines of `prepare`. A tile that isn't wanted any longer is removed from the list, and with that everything it holds goes: up to five buffers on the card (walls, their indices, lamps, trees, roads) and, if nothing else holds it, the map's own data for the tile, which is thousands of small pieces of memory.

**Not known:** which of the two takes the time. The buffers' part may be this machine's, since its card is a program. On a Mac freeing a buffer is short, as far as I know. The map's data costs the same work everywhere.

## First, one measurement

One warm flight at Kennedy, with the two parts timed apart. **If over 80% is the buffers,** the gain on a real card is doubtful, and I say so before any code.

## The change

1. **Out of the picture at once, as today:** a tile that isn't wanted is neither drawn nor casts a shadow from that frame on.
2. **What it holds waits in a list,** oldest first. Each frame frees from it for at most 1 ms, and one tile at least.
3. **The map's data goes to the loader's thread to be freed,** if the measurement says that it's a large part.
4. **Room on the card:** what waits still counts as used when a new tile asks for room. If there isn't enough, as much of the list is freed at once as is needed.
5. **A new airport frees all at once,** behind the start screen, as today.

## Gates, to be fixed after the measurement

| | What | Good if |
| --- | --- | --- |
| **LG1** | The frames that free buildings, at Kennedy, three warm flights, before and after | none over 3 ms for the freeing |
| **LG2** | What the card holds | at most 60 MB more than before, and the same again 2 s later |
| **LG3** | The buildings drawn in each frame, in a test that moves the area | the same tiles as before, in each frame |
| **LG4** | The six airport pictures and the city's | the same bytes |
| **LG5** | The ordinary frame at 1440 x 900 and 3456 x 2160 | at most 0.3 ms longer, and at most 1% |

**Planted bugs, each caught by a test:** a waiting tile is still drawn; it doesn't count as used; the list never empties; one that's wanted again while it waits is drawn from the old copy.

**Which flights:** I still have Kennedy's map tiles from the earlier flights, and Jackson Hole's. Amsterdam's are gone, and getting them again would be some hundred requests to the map's server. So the flights are Kennedy's, unless the lead wants Amsterdam too.

**The lead, 29 December, 02:22 UTC: the measurement is approved, on Kennedy alone,** when this comes up in the order. The gates are fixed after it, with the lead. Two things for then: a tile that's wanted again while it waits may be taken back from the list rather than built again, if that's simpler; and LG1 is also given without the waiting, since up to 20 of the 43 ms were waiting.

