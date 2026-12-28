# M8: pictures and ground cover come back after an outage

28 December 2026, the lead. Claude3 found it while reviewing [m8-missing-data-notice.md](m8-missing-data-notice.md). **Status: the gates below are frozen before any code.**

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
