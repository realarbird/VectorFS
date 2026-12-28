# M8: a cache folder behind a link, and saying why there's no map

The lead, 27 December 2026. Found while taking pictures; shown in the real app the same day.

## The problem

**With any link on the way to the cache's folder, the app has no map at all, and never says so.** Ground, sky and airplane are there. Buildings, trees, water and taxiways aren't. With `VFS_CACHE` at `home/.cache/vectorfs`, where `home/.cache` is a link to another folder, a picture of Jackson Hole never finishes (stopped after 150 s; 90 of 90 tiles with the folder itself). The log has no line about it.

A player can have that by default: some Linux systems keep `/home` as a link to `/var/home`, and people move `~/.cache` or `~/Library/Caches` to a bigger disk by a link.

Two causes:
1. `vector/cache.rs` refuses a link anywhere in the path. That's right for what is **inside** the cache: a link there could have the app write or delete elsewhere. For the way to it, the choice is the user's own.
2. When the map's worker can't open its folder, it leaves a text and ends. No tile counts as failing, so the window's notice and the log never show it. **Any other reason goes the same way:** a folder without permission, a full disk, a file where the folder should be.

## The change

1. **`locations.rs` finds the cache's real folder once, at the start:** only if some folder on the way to it, or it itself, is a link. Then it's the real path of the part that exists, with the rest after it. Without a link the path stays as it is, to the byte. `vector/cache.rs` doesn't change, so a link inside the cache is refused as today.
2. **A worker that can't start says so for good.** While it's stopped, every tile the last `want` asked for counts as failing, with its reason. The developer view's line for missing buildings and the log's warning then come by themselves after their usual wait. *(Corrected 28 December: this said "the window's notice". A player without `--dev` sees nothing yet: m8-missing-data-notice.md.)* A capture's log says the reason beside the tiles still queued.

Nothing else changes: no picture, no request, no recording.

## Gates (frozen before code)

- **LC1:** a cache folder behind a link, one that is a link, and one whose last parts don't exist yet: each gives the real path, and the map's cache opens there.
- **LC2:** with no link the path is the same to the byte: one that exists, one that doesn't, and a relative one. A link to nothing leaves the path as it was.
- **LC3:** `symlinks_in_cache_and_pack_are_rejected` passes unchanged, and `vector/cache.rs` has no change. After LC1's step, a link at the map's own folder is still refused.
- **LC4:** with a folder that can't be opened, every wanted tile is failing with the reason, after `want`, `move_region`, `refresh_source` and `set_region` alike, and `DataStatus` has it as missing after its usual wait.
- **LC5:** in the app: Jackson Hole's day and night pictures with the link are the same to the byte as without. With a file in the folder's place, the log says why.
- **LC6:** the full verify and the cross-check.

**Planted bugs:** the real path taken always (LC2); only the folder itself looked at, not those over it (LC1); the reason cleared by `move_region` (LC4).

## As run, 27 December

| Gate | Result |
| --- | --- |
| LC1, LC2 | Pass: `a_cache_behind_a_link_is_found_and_a_link_inside_it_still_refused`, `a_cache_with_no_link_on_the_way_stays_as_it_is` |
| LC3 | Pass: `vector/cache.rs` is unchanged, and so is its test |
| LC4 | Pass: `a_worker_that_can_t_start_says_so_for_good`, and in `DataStatus` `a_map_that_can_t_open_its_folder_is_missing`. After `refresh_source` and `set_region` nothing is asked for until the next `want`, so nothing is failing until then either |
| LC5 | Pass: Jackson Hole's two pictures are the same to the byte with the folder, with the link, and with the folder again. With a file in the folder's place the log says "streamed data missing: buildings, 90 tiles (last error: vector IO: Not a directory (os error 20))". The picture itself still never finishes then, as before |
| LC6 | Pass: cross-checks clean, full verify 90 results, 1,727 passed, 0 failed, 288 ignored, on `7a034c39` (27 December, 21:08 UTC) |

**The three planted bugs are caught,** each by the test it was meant for.

**Not tested:** Windows' links. There the real path comes with the `\\?\` prefix, which the map's cache already takes (`native_cache_startup_primitives`). Only a player with a link gets it.

**Reviewed by Claude2, 27 December, 21:00 UTC: yes** (m8-linked-cache-review.md). A link inside the cache, or one put there later, is still refused, and the
lasting reason only shows where the worker ended before it began. The line in `get()` that calls `followed` has no test of its own.
