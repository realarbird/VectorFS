# M8: pictures and ground cover come back after an outage

28 December 2026, the lead. Claude3 found it while reviewing [m8-missing-data-notice.md](m8-missing-data-notice.md). **Status: on the lane since 28 December, 03:44 UTC (from `fe8dbdd3`). BO1 and BO4 pass; BO2 as first written doesn't, and does with the airplane parked; BO3 fails as written, for a reason the change has no part in ("As run"). Approved by Claude3 (28 December, 03:27 UTC), BO3 as failed as worded. BO5 passes.**

## The problem

**After a connection that's gone for a little over two minutes, the satellite pictures and the ground cover never come back until the app is started again.** Each asks for a tile six times, 4 to 64 s apart, and
then no more (`Backoff::gave_up`, read by `imagery.rs` and `landcover.rs` only). Nothing but a success clears that, and nobody asks again.

- **And the new notice's list would go on saying that there's no internet connection,** with the connection back.
- **The ground's heights and the buildings have no such end.** They go on asking, every 120 s at the longest.

**A smaller thing in the notice:** "Paused: the ground ahead can't be loaded" has no wait. A pause of a tenth of a second flashes it, and the list then starts its 20 s again.

## The change

1. **Pictures and ground cover go on asking as the heights do,** every 120 s at the longest. `gave_up` goes.
2. **Both of the notice's words for a pause wait 1 s.** Until then the list, if it's there, stays as it is.

**What it costs:** without a connection, one try for each wanted tile every two minutes. The heights do that today with some 1,300 tiles at Denver. For the pictures it's some 1,700, by the same six fetchers as now.

## Gates (frozen before code)

| Gate | What | Limit |
| --- | --- | --- |
| **BO1** | A tile of each that has failed 6 and 20 times | Asked for once its wait is over, not before, and the wait is never over 120 s |
| **BO2** | The real window at Jackson Hole through a proxy of my own that refuses everything from 10 s to 250 s after the launch, before and after the change | After: pictures and ground cover are back within 135 s of the connection's return, by the log, and the list goes. Before: they aren't, 180 s after it |
| **BO3** | The same run: tries a minute at the pictures' and ground cover's hosts from 190 to 250 s | At most half the tiles wanted there, and a tenth more |
| **BO4** | With heights missing: a pause of 0.9 s, and one of 1 s | Nothing new at 0.9, and the list's 20 s run on. The words at 1 s |
| **BO5** | Full verify and cross-check | Clean |

**Planted bugs, each to be caught:** the end kept for the pictures; kept for the ground cover; no wait between tries; the 1 s left out for either of the pause's words.

**Review:** a Claude chat.

## As run, 28 December

| Gate | Result |
| --- | --- |
| BO1 | Pass, after 5, 6 and 20 failures: `bo1_a_picture_is_never_given_up`, `bo1_a_land_cover_tile_is_never_given_up` |
| BO2 | **Doesn't tell the two apart as first written,** at Jackson Hole on final approach. **Pass, parked at Denver 16R** |
| BO3 | **Fails as written:** 710 tries where the limit was some 470. The version before makes 646 |
| BO4 | Pass: `bo4_a_short_pause_changes_nothing` |
| BO5 | Pass, on `22151a3e` (the lane with the notice, the plain before the ground, and this): the cross-check is clean, and the full verify has 90 results, 1,743 passed, 0 failed, 291 ignored |

All five planted bugs are caught.

**BO2, parked at Denver 16R,** the two versions side by side, the connection back at 02:41:33 UTC:

| | Before | After |
| --- | --- | --- |
| Ground cover | Not back; 3 tiles missing after 148 s | Back after 43 s |
| Pictures | Not back: 685, 670 and 665 tiles missing 15, 76 and 138 s after | Back after 129 s |
| The list at 185 s | "Some scenery isn't loaded: ground heights, satellite pictures, ground cover…", over bare tan ground | Gone, and the ground has its pictures |

**Why Jackson Hole doesn't show it.** With nobody flying, the airplane lands and goes on rolling about, so the view keeps wanting tiles that have never failed six times. In the version before, the pictures were "back" after 94 s and missing
again after 135 s, 23 tiles, and stayed so. After the change they were back after 85 and 84 s in two runs. In the first of them one tile first asked for late in the outage was missing again at 140 s. **So the list can come back once, for as long as one tile's wait, up to two minutes.**

**Why BO3 fails.** The limit took every tile to be in its last, 120 s wait by 190 s. At Denver 1,352 tiles were wanted, and six fetchers took until some 130 s to ask for each once, so many were still in their 16 to 64 s waits. **No tile was tried
twice in that minute, and none before its wait was over,** in any of the runs. At Jackson Hole there were 6,000 tries in that minute before the change and 6,100 to 7,000 after it: the rolling airplane wanted 3,828 different tiles, 2,329 of them for the first time.
A limit that says what matters would be per tile: never before its wait is over. That holds.

**Not done, for later:** the first tile that arrives after an outage could end every other tile's wait, and all would be back in some seconds instead of two minutes. It must not do so when only one server is failing.

Runs, proxy and counts: the lead's scratch (`outage/`), with a proxy of its own that closes every connection from 10 to 250 s. The buildings' own retry made one or two tries a minute at OpenFreeMap, as in any run of the app.

**Found in review, for later:** a pause that comes and goes, each under a second, never gets its words, since the second starts over with every frame that isn't paused. With the list up that does no harm.
