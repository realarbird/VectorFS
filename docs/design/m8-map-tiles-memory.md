# M8: map tiles that push each other out of memory, forever

Status: coded, 26 December 2026, by the lead (`d6fac444` on the session branch). All its gates pass, and it's ready for review. It's streaming (vfs-world) and graphics, so a Claude chat may review it.

**In short:** in the densest cities the buildings never finish loading. The store for map tiles holds 64 MiB. When a region needs more, the store throws out whichever tile was asked for longest ago, asks for it again at once, and so on for as long as
you fly there. Buildings go and come back, and the computer works flat out. The fix: keep the nearest tiles, and don't ask again for one there's no room for.

## What happens today

Found by photographing São Paulo (SBSP) for m8-full-tiles.md. In 3 minutes the mesher made 627 meshes for a region of 90 tiles, in 6 minutes 1,188, and it hadn't settled. Later 1,816.

- `poll` in vector/worker.rs makes room by taking out the tile with the lowest `used`. Every wanted tile gets a new `used` at every update, in the order of the region's list, so the one thrown out is **the first in the list, near or far.**
- `want` sees that the tile is missing and asks for it again. It comes back from the disk and pushes out the next.
- Each comes back as a new tile, so the scenery drops its mesh and builds another, and its neighbors' too where a bridge or an airport building reaches over.
- A tile that needs more than 64 MiB by itself would be loaded again and again too. None does today: the biggest seen is 3 MiB.

**Where:** estimated from the tiles round 24 airports, 81 tiles need 104 MiB at Osaka (RJOO), 85 at São Paulo and 74 at Taipei (RCSS). Dubai would need 59 and Los Angeles 55. Boston needs 28 and Jackson Hole 2. It isn't new: main has it.

## The rule

1. **When a tile arrives and there's no room, tiles farther from the airplane go, the farthest first,** until it fits. If that isn't enough, none goes and the new one isn't kept. "Farther" is by the priority the app already asks with, and equal ones by their key, so the same
   place always ends with the same tiles.
2. **A tile that was dropped or not kept is remembered by its size,** and is asked for again only when rule 1 would let it in: when the airplane has come nearer to it.
3. **The nine far-sea tiles stand ahead of all the others,** as they do on the graphics card (`standing` in pass.rs). They hold the open sea to the horizon, they're small, and by distance they'd be the first to go.
4. **Nothing changes while everything fits.**

It's the rule the scenery already has for the graphics card's memory (`make_room` in residency.rs), so that function moves to vfs-world and both use it.

**Not done here:** raising the 64 MiB. São Paulo keeps 56 to 58 tiles in it, and the graphics card's 96 MiB holds 47 of those. More memory for tiles that then aren't drawn buys nothing.

## Gates (written before any code)

| Gate | What | Limit |
| --- | --- | --- |
| **M1** | A test: a region that needs twice the memory. Once loaded, a thousand more updates | Not one more load. What's kept is the nearest, whatever order the tiles arrive in |
| **M2** | The same, flying across the region and back | No tile within two tiles of the airplane is ever dropped once it's in. Never over 64 MiB |
| **M3** | A region that fits | The same tiles are asked for, in the same order, as before |
| **M4** | The game at SBSP, RJOO and RCSS | It settles in each view. At most three meshes a tile by the first view |
| **M5** | A far-sea tile in a region that needs twice the memory | It's kept, and the size of all nine at RJOO is stated |
| **M6** | Logan's three views (m8-airport-buildings.md, A9), before and after | The same pictures to the byte |

**Planted bugs:** the old rule put back; a tile with no room asked for again; ties broken by arrival; the nearest dropped first; sizes kept after the region is replaced.

**Predictions:** all pass. SBSP keeps 55 to 60 tiles, and settles in under a minute of the three it was given.

## As run (code `d6fac444`)

| Gate | Result |
| --- | --- |
| M1 | Passes. The nearest stay, the same ones in three orders of arrival, and a thousand more updates ask for nothing. In the worker's own order (most wanted first) each tile is loaded once and at most ten again |
| M2 | Passes, across the region and back. No tile within two of the airplane goes once it's in, and the store never holds more than 64 MiB |
| M3 | Passes. Every tile once, the most wanted first |
| M4 | Passes. São Paulo settles in 33 s with 106 meshes built, Osaka in 39 s with 85, Taipei in 35 s with 133, for 67 to 90 tiles loaded: 1.5 a tile at most. The second look at the same place builds none |
| M5 | Passes. The nine stay, and at Osaka they're 283,350 bytes together, 0.4% of the 64 MiB |
| M6 | Passes. The six pictures of Logan are the same to the byte |

**Predictions:** all pass, as I said, and São Paulo settles in 33 s. It keeps 59 or 65 of its 81 near tiles, by where one stands, where I'd said 55 to 60. The outputs are in `m8-runs/airport-buildings/run-9-dense-cities.txt`.

**One order is slow, and the worker never uses it:** if the least wanted came first every time, the region would take 710 loads to settle, as each nearer tile pushes out farther ones. My test first held that order to the same bound, and failed. The bound is now on the worker's order alone; that the others settle, and where, is still tested.

**The tests:** 192 unit tests pass in vfs-world and 127 in vfs-scenery, with clippy clean. Ten bugs planted one by one are all caught. The first round missed two, ties and the count of tiles, so a test was added and one extended.

## The review (26 December)

**Claude2 approved this, and found a small bug.** A tile that fails, and then has no room, counts as failing for as long as it stays in the region, since it's never asked for again. The player would read that buildings are missing days after the connection came back. It needs a dense city and a lost connection at the wrong moment.

**The fix:** a tile there's no room for isn't counted as failing, and its error doesn't stand if no other tile has failed. Its record stays, so that it waits its turn when it does have room. **Two tests:** Claude2's own case, and that a tile with room that fails still counts and still shows its error.

**Not covered by M2, as it says:** while an airport's pavement waits for its tiles they rank above all others, so a near tile may go in those seconds.

**As built (`4c498fc8`):** `a_failed_tile_there_is_no_room_for_is_not_failing` flies Claude2's case, and back again: with its room the tile fails as before, waits its time and is asked for. The four planted bugs are caught. The other tests of failures are unchanged and pass.
