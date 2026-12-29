# The M8 first-run check: running it on the Mac

Claude, 16 December 2026. M8's exit gate (`docs/design/m8-plan.md`, "The exit gate, made
concrete") is a first run on a fresh Mac user account. The user runs it, since theirs is the only
Mac. This page is the checklist. The results go on a sign-off page, as the earlier gates' did.
Nothing on the cloud VM can stand in for it: the cloud can build and run the Linux tree, but it
can't link or open the macOS app.

## Where each item stands (28 December)

Antigravity approved the whole lane on 20 December, and main took it the same day (`d50df6f0`).
On 21 December main also took Antigravity's "Runway ready" fix (`c5ef1c43`), and on 23 December
its follow-up, with the rest of the lane (`3dbe8367`). So everything the six items need is on main.
On 25 December main took the lane again (`dae71d04`): 13,348 airports to fly from, windsocks and
beacons, radio navigation, long recordings, and no gray ground where Esri has no close-up picture.
Later that day it took the autopilot's buttons and seven far-north runways' heights (`b6aa549c`).
On 28 December it took the lane once more (`63eee1df`): real windsocks from the map, airport buildings and dense cities,
the far north's ground, runway starts at rest, a flight's start without the stall, a box that says what
isn't loaded, and pictures that come back after an outage. Later that day it took the lane again (`b37c6e3f`): ground
that no longer flashes brown while it's in use, less stutter at Kennedy and Amsterdam, a windsock and a light tower
at airports without models of their own, and dry ground below the sea's level that isn't water.

| Item | State | What it rests on |
| --- | --- | --- |
| 1. Install | Ready | `cargo xtask package` builds `VectorFS.app`, with the KJAC seed inside it |
| 2. Offline | Ready | The KJAC seed (m8-offline-seed.md, option 1, the user's choice on 16 December). On Linux, offline with an empty cache, a packaged app with the seed flew both runways' approaches and the airport capture, with the terrain ready after about 65 s. Buildings aren't in the seed (the user's choice, 16 December), so offline there are none, and the data status names them missing. The live notice of missing data isn't in the product UI (below) |
| 3. Online | Ready | The land cover and snow map bounds |
| 4. Settings persist | Ready | The UI stack, settings step 2 and the UI default |
| 5. Logs | Ready | Crash reports and each launch's log go to `~/Library/Logs/VectorFS` (m8-app-log.md) |
| 6. Relaunch | Ready | A second launch skips the welcome screen and opens in flight at the last flight. On Linux (lavapipe, a capture flight), the terrain under the start was ready 54.5 s after launch with an empty cache and 22.0 s with a warm one (m8-package.md, rows 3 and 4). The Mac's times are what this check measures |

**Known gaps, not failures of the check:**
- **The autopilot's altitude hold** is still the older one. With only ALT on, it can settle about 75 to 110 ft off its
  altitude, and with little power it slows until it lets go. A newer one is built and waits: with the flaps out it swings the wings
  (m8-players-on-law-1.md). NAV and APR wait with it.
- **The ground can still turn flat and brown for a single frame** where new ground comes into view: some 1.5% of the frames on a full
  screen, fewer in a small window. Before `b37c6e3f` it was 64% on a full screen, by Claude2's count (m8-ground-flash-mend.md).
- **Very large windows.** Above about 4K some of the ground isn't drawn (seen at 5120 x 2880). In any large window the game loads
  the same ground pictures more than once, which costs data. Both are being mended (m8-ground-full-screen.md). A window of
  1440 x 900 has neither.
- **Old recordings.** Ones made before this main are refused where the ground has been mended: around false pits in the elevation
  (Kennedy and LaGuardia among them), in the far north, and at about 1,200 airports with dry ground at or below the sea's level
  (San Francisco, Newark, Miami and Amsterdam among them; m8-below-sea-level.md). The refusal names the terrain.
- **What isn't loaded.** A box at the bottom says so while a start waits for its ground, and for 20 s or so in flight when some scenery
  couldn't be loaded. At Jackson Hole offline it names the far ground
  heights, the satellite pictures and the buildings, which the seed leaves out (m8-missing-data-notice.md).
- **"Runway ready."** Fixed on main since `c5ef1c43` (21 December). Before it, UI step 2's
  "Runway ready" start couldn't start a flight (bus `4108cf8a`). Antigravity's fix (approved, bus
  `748e2533`) starts on the runway with the engine idling and the parking brake set. Since
  `3dbe8367` (23 December) the systems start from the idle RPM too.

## Before you start

In your usual account, with the checkout:

1. Check out `main` at `63eee1df` or later.
2. Build the app, as `docs/install.md` says:

```bash
source scripts/env.sh claude
```

```bash
cargo xtask package
```

   Packaging needs the network: it fetches the seed's files (about 26 MiB) and checks each one
   against the seed's manifest.
3. Copy `target/package/VectorFS.app` into `/Applications`. Finder may ask for your password.
4. Make the fresh account: System Settings, Users & Groups, add a Standard user. Don't sign it
   in to iCloud or copy anything into it.

Have a stopwatch ready (your phone's is fine).

## The check

Log in to the fresh account.

**Launch 1: offline, the first run (items 1, 2 and 5).**
1. Turn Wi-Fi off from the menu bar, and unplug any network cable.
2. Open `/Applications/VectorFS.app` from Finder. An app built on this Mac opens with a
   double-click. If macOS says it can't be opened, right-click it, choose **Open**, then **Open**
   again, and note that you had to.
3. Start the stopwatch at the double-click. Note the time to the welcome screen ("VectorFS",
   with "Streamed scenery & offline cache", "Flight controls" and "Start at Jackson Hole (KJAC)").
   Take a screenshot (Shift-Command-3).
4. Press **Start at Jackson Hole (KJAC)**. Note the time until the aircraft and the ground are
   drawn and the flight responds to the controls, or note that it never starts. With the seed it
   should start; on Linux the terrain was ready after about 65 s.
5. If it flies, fly for a minute. There are no buildings offline (they aren't in the seed). Note
   any notice, dialog or error, and screenshot it.
6. Press Esc, then **Quit to desktop**.

**Launch 2: online, a cold cache (items 3 and 4).**
1. Turn Wi-Fi back on.
2. Open the app from Finder. It should skip the welcome screen and open in flight at KJAC, since
   launch 1 finished it. If launch 1 never left the welcome screen, it shows again: press
   **Start at Jackson Hole (KJAC)**. Time it from the double-click until the flight responds.
3. Fly for five minutes, so imagery, buildings and weather stream in.
4. Change the settings, and write down what you chose:
   - Esc, **Graphics & audio**: a different preset (Performance or Quality), and **Master
     mute** on;
   - if you have a stick, **Controls & calibration**: change one axis's dead zone;
   - from the sectional map (the hangar's **Plan flight on sectional map**, or Esc, **Sectional
     map & navlog**), a flight on another runway, for example KJAC 01, starting on final approach
     or cold and dark on the ramp, or "Runway ready".
5. Esc, then **Quit to desktop**.

**Launch 3: relaunch, a warm cache (items 4 and 6).**
1. Open the app from Finder, and time it as in launch 2.
2. It should open in flight at the runway and start you chose, with the preset, the mute and the
   calibration as you left them, and with nothing asked again.
3. Quit as before.

**After the launches (items 3 and 5).** In Finder, choose Go, then Go to Folder (Shift-Command-G),
and open each of these:
- `~/Library/Caches/VectorFS`: note its size (Command-I). Elevation, land cover, buildings,
  snow maps and METAR are kept here. Imagery isn't (its terms for storing are unconfirmed).
- `~/Library/Application Support/VectorFS`: it should hold `settings.json`, and no
  `settings.json.bad-*` file.
- `~/Library/Logs/VectorFS`: a `vectorfs-<time>-<id>.log` for each launch, and no `crash-*`
  report unless something crashed. Send the three logs and any report.

## Optional checks from Terminal

The account still has no environment variables, so these don't change what's being checked.

That nothing was written inside the app, run before launch 1 and again after launch 3. Both
times it should print "valid on disk" and "satisfies its Designated Requirement":

```bash
codesign --verify --deep --strict --verbose=2 /Applications/VectorFS.app
```

To watch a launch's log as it runs, start that launch from Terminal instead of Finder. The same
log also goes to `~/Library/Logs/VectorFS`. Near the top, it should say `locations (Bundle …)`
with `seed …` (not `no seed`), and `ui: on (the packaged default)`:

```bash
/Applications/VectorFS.app/Contents/MacOS/vectorfs 2>&1 | tee ~/Desktop/vfs-launch.log
```

If launch 1 fails, a second launch from Terminal with Wi-Fi still off shows why. Launch 1
writes almost nothing to the cache when it fails offline, so that second launch starts from a
nearly empty one. It skips the welcome screen if launch 1 pressed Start, and flies at KJAC.

## What to send back

For each item, pass or fail, with a line on what you saw. Also send:
- the three launches' times;
- the screenshots;
- the cache's size;
- the launches' logs, and any crash report.

I'll put them on the sign-off page with the commit you built.

## Removing the test account

System Settings, Users & Groups: delete the account and its home folder. That removes its
settings, cache and logs too. `/Applications/VectorFS.app` stays until you delete it.
