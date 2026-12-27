# M8: no gray ground where the satellite pictures run out

Status: built, 25 December 2026, and every gate passes ("As run", at the end). On the lane at `dae71d04`. Found while reviewing the airport kit, at Saba (TNCS).

## The problem

Close to the ground we ask Esri for zoom 18, about half a metre a pixel. Some places have no picture that fine. Esri
then sends a pale gray tile that says "Map data not yet available", with status 200, and we draw it as the
ground. At Saba the ground beside the runway is brown until the tile comes, and then nearly white.

**19 of 240 airports picked at random have it (8%),** so perhaps a thousand of the 13,348. All 19 have zoom 17.

## The change

1. **We ask with `blankTile=false`.** It's the map server's own option: a tile it hasn't got is then a 404, and
   the rest are as before.
2. **A 404 means there's no such picture.** The loader remembers it while the app runs, and asks for the next coarser tile
   over the same ground, and so on up. It doesn't ask for the missing one again.
3. **It isn't missing data.** The best picture there is gets drawn, so nothing is reported as failing.
4. Every other failure is as it was: asked for again later, and reported.

**Gray tiles already on players' disks:** there are none. Esri's terms for storing its pictures are unconfirmed, so they're kept in
memory only and go when the app closes.

| File | What |
| --- | --- |
| `vfs-world/src/error.rs`, `stream.rs` | A 404 is told apart from other failures |
| `vfs-terrain/src/imagery.rs` | The option, and which tile a piece of ground wants |

No choice here is the user's, but the look changes at those airports, so pictures from before and after go to them before it lands.

## Gates (frozen before code)

1. **The same pictures.** Forty tiles, zoom 12 to 18, are the same bytes with the option as without.
2. **The loader.** A missing zoom 18 tile is asked for once. Zoom 17 is asked for next, and zoom 16 if that's missing
   too. None of them is failing. The four tiles under one missing parent share the coarser one.
3. **Other failures.** A 500, a timeout and a picture that doesn't decode are asked for again, and count as failing, as today.
4. **Elsewhere nothing changes.** Ground whose zoom 18 comes asks for the same tiles as before.
5. **At Saba, in the real window,** the ground beside the runway is the satellite's, and no pixel of the gray tile is drawn.
6. **The full verify and the cross-check.**

**Planted bugs, each caught by the gate named:** the coarser tile never asked for (2); a missing tile counted as failing (2); one asked
for again (2); a 500 taken for a missing picture (3); the option left off (5).

## As run

25 December, in the cloud container, with a software GPU.

| Gate | Result |
| --- | --- |
| 1 | Pass: forty of forty the same. |
| 2 | Pass, with zoom 18 there, missing, and missing along with zoom 17. Each tile is asked for once. |
| 3 | Pass. Only a 404 counts: a 500, a 410 and a closed connection fail as before. |
| 4 | Pass: where zoom 18 comes, the four tiles asked for are the four before. |
| 5 | Pass. Before, the ground beside Saba's runway turned pale gray within 25 s. After, it's the satellite's to the end of a 15 s flight, after starting there, going to Jackson Hole and coming back. 88 tiles had no picture. |
| 6 | Pass, by the lead's run on the lane's `cec61fee`, which is `9f4bdf20`'s code: 1,513 tests passed, none failed, 140 ignored, and the cross-check is clean for Windows and macOS. |

**Planted bugs:** five of five caught, but the option left off by a test of the address, not by the pictures. The gate names
those, and the run before the fix shows what they'd look like.

**Not looked at:** how many airports have no zoom 17 either. None of the 240 did.
