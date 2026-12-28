# M8: telling the player what isn't loaded

The lead, 28 December 2026. Plan and gates, before any code. *(Two corrections at 00:20 UTC, still before any code: what `Start` is, and "check the internet connection", which would be wrong advice for a full disk.)* It's the part of the first-run check's item 2 that nobody
had started: "Where streamed data is missing, the app says so in a notice" (m8-plan.md). It was kept for Antigravity's UI. This uses the box,
the colors and the place that Antigravity's UI already has for the taxiways' notice, and adds no new look.

## The problem

`DataStatus` has known since 14 December what's missing. **Only the log and the developer view (`--dev`) show it.** A player sees:

| When | What a player sees today |
| --- | --- |
| The start waits for ground that can't be fetched (no network, not Jackson Hole) | A still picture. "loading terrain" is in the window's title only |
| A flight pauses because the ground ahead hasn't come | A still picture. "waiting for terrain" is in the window's title only |
| Satellite pictures, land cover or buildings can't be fetched | Plain ground, no word why |
| Taxiways weren't made | The notice at the bottom right: this one exists |

In full screen there's no title at all.

**The taxiways' notice hardly shows either.** Found at 00:25 UTC while writing this. The in-flight screen hides when the pointer has been still for 2.5 s. `UiOverlay`, which the captures use, keeps drawing when there's a notice. The window's own
`UiOverlayState::is_active_screen_visible` doesn't look for one. So in the window that notice is there only while the pointer moves.

## The change

1. **`DataStatus::notice(waiting) -> Option<String>`** (vfs-app) makes the words. `waiting` is `Start`, `Ahead` or `No`. The first row that fits:

   | State | Words |
   | --- | --- |
   | `Start`, elevation missing | "The ground here can't be loaded, so the flight can't start yet. VectorFS keeps trying. This usually means there's no internet connection." |
   | `Ahead`, elevation missing | "Paused: the ground ahead can't be loaded. VectorFS keeps trying. This usually means there's no internet connection." |
   | `Ahead`, for 1 s or longer | "Paused until the ground ahead has loaded." |
   | Otherwise, anything missing | "Some scenery isn't loaded: *list*. This usually means there's no internet connection." |

   The list, in this order: elevation "ground heights", imagery "satellite pictures", land cover "ground cover", buildings "buildings, trees and water". Commas between, "and" isn't added, since one of them has its own.
   No tile counts and no error text: those stay in the log and the developer view.
2. **`Start`** is a flight still held for its start, with the ground under it not there. With that ground there, as at Jackson Hole from the seed, the start goes on after 15 s whatever else is missing, so it's `No`. **`Ahead`** is a flight that isn't held, whose snapshot is paused with `PauseReason::TerrainUnavailable`. Another pause isn't this notice's.
3. **The UI** keeps the taxiways' notice as it is, and draws this one in the same box style, over it when both are there. `set_data_notice` beside `set_pavement_notice`. In flight only, as that one.
4. **How long each stays** (added 00:25 UTC, before that code): the two words for a flight that waits stay as long as it waits. The list and the taxiways' notice show for 20 s from when they come or change, and after that only with the toolbar, so a flight without satellite pictures
   isn't flown behind a box. Both screens' copies follow this one rule.
5. **The times** are `DataStatus`'s: missing after 10 s without a break, back after 5 s. So a slow answer never shows.

Not in it: the weather sheet's own "METAR offline" line, the first launch's fixed note, any button, any sound, the words in the title and the taxiways' words.

## Gates (frozen before code)

- **MN1, the words:** a test holds each row's text to the letter, each source alone, all four, and nothing missing (no notice).
- **MN2, the times:** from made-up times: nothing at 9.9 s, there at 10.0 s, still there 4.9 s after the last failure, gone at 5.0 s. The pause's own words come at 1.0 s and not at 0.9 s, and go with the pause at once.
- **MN3, only then:** a held start whose ground is there gives no `Start`; a flight held by the player, one that crashed and one paused by a solve that failed give no `Ahead`. The pause menu and the other screens draw as today.
- **MN4, nothing changes without it:** with no data notice, the in-flight screen's drawing is the same as before, and so is the taxiways' notice while the toolbar is there.
- **MN5, it fits:** at 1280 × 720, 1920 × 1080 and 3024 × 1964, at scale 1 and 2, the longest words of both notices stay inside the window, over each other without touching, and clear of the credits at the bottom left.
- **MN6, no cost:** over 1,000 frames with the same notice the screen is redrawn once.
- **MN7, in the real window, with no network** (`unshare -n`, Xvfb, an empty cache): at Denver the start's words come within 20 s of the window opening and stay. At Jackson Hole with the seed the flight starts, and the list names what isn't there. A picture of each for the user.
- **MN9, it's seen and it goes:** in the window's own state, with the pointer still: the taxiways' notice and the list are drawn at 19.9 s and not at 20.1 s, and come back with the toolbar. The words for a flight that waits are still drawn after 600 s. A changed list starts its 20 s again.
- **MN8:** the full verify and the cross-check.

**Planted bugs, each to be caught:** `Ahead` for any pause (MN3); the notice kept after the source is back (MN2); the two boxes on the same place (MN5); the setter marking the screen on every call (MN6); the window's state without the notice's rule, as it is today (MN9).

## As run, 28 December (`da06f0f5`, on the session branch)

| Gate | Result |
| --- | --- |
| MN1, MN2, MN3 | Pass: `mn1_the_notice_s_words`, `mn2_the_notice_s_times`, `mn3_only_ground_that_isn_t_there_is_waited_for`, `mn3_other_screens_draw_as_they_did` |
| MN4 | Pass at 940 points and wider; **fails as first written in a narrower window,** below. There: with the toolbar there, 8 drawings (four windows, with and without the taxiways' notice) have the same encoding before and after |
| MN5 | Pass, after one change to the code, below |
| MN6 | Pass: 1,000 frames, one drawing |
| MN7 | Pass, in the packaged app under Xvfb with no network and an empty cache. **Denver:** the start's words are there at 20 s and at 75 s. **Jackson Hole, from the seed:** the flight starts within 20 s of the launch, the list names ground heights, satellite pictures and buildings at 30, 40 and 55 s, and it's gone at 80 s |
| MN9 | Pass: `mn9_a_notice_is_seen_and_then_goes` |
| MN8 | Pass, on `12ec5d04` (the lane's code with this and two changes of the strips'): the cross-check is clean, and the full verify has 90 results, 1,740 passed, 0 failed, 292 ignored |
| Planted | Eight, each caught (`m8-missing-data-notice/planted.txt`): the plan's four, and four more. The notice kept after the source is back got through at first, since MN2's test gave the source no error text. It does now |

**Told as it was:**
- **MN5 failed at first,** at 1280 × 720 and scale 2, a window of 640 × 360 points: both boxes met the credits. The taxiways' notice always did there. Where a notice could meet the credits (a window under 940 points wide), both now stand over them.
  So MN4's "so is the taxiways' notice" doesn't hold in such a window; it can't, with MN5.
- **The list's words changed after the first run at Jackson Hole.** They were "Not loaded here: ground heights, ...", over ground that plainly had its hills: only the far part was missing. "Some scenery isn't loaded: ..." is true of both.
- **Two runs of MN7 showed nothing, by the run's own mistake:** from a checkout the player's screens are off without `--ui`, and the first launch's welcome screen covers the flight. The runs above have the screens on and the welcome done.
- **Seen beside it, not changed:** while a start waits without its ground, Denver's runways stand as tall walls over a sea-level plain, since their own heights are known and the ground's aren't.

## Review

Code by the lead, review by a Claude chat. The words and the place go to Antigravity in the next message sent for another reason: it can change them at any time without touching the rest.

**Approved by Claude3, 28 December 02:15 UTC, with nothing to change first.** It agrees with both departures. Two things it found for later are in [m8-back-after-an-outage.md](m8-back-after-an-outage.md): pictures and ground cover don't come back after a longer
outage, which is older than this, and a pause too short to read flashes its words.
