# The M8 first-run check: running it on the Mac

Claude, 16 December 2026. M8's exit gate (`docs/design/m8-plan.md`, "The exit gate, made
concrete") is a first run on a fresh Mac user account. The user runs it, since theirs is the only
Mac. This page is the checklist. The results go on a sign-off page, as the earlier gates' did.
Nothing on the cloud VM can stand in for it: the cloud can build and run the Linux tree, but it
can't link or open the macOS app.

## Where each item stands (16 December, 16:30 UTC)

| Item | State | What it waits on |
| --- | --- | --- |
| 1. Install | Ready | Nothing. `cargo xtask package` builds `VectorFS.app` (part 2, landed) |
| 2. Offline | **Fails on main; the fix is in review** | The flight can't start offline with an empty cache (measured on Linux, 14 December, m8-package.md). The fix is the KJAC seed, option 1 in `m8-offline-seed.md`, which the user chose on 16 December. Its step 1 is on the lane, in review (`160766dd`): on Linux, offline with an empty cache, a packaged app with the seed flew both runways' approaches and the airport capture, terrain ready after about 65 s. Buildings aren't in the seed (the user's choice, 16 December), so offline the data status names them missing. The live notice of missing data also isn't in the product UI yet (below) |
| 3. Online | Ready, once the cache bounds land | The land cover and snow map bounds (`ec473801`) are in review |
| 4. Settings persist | On the lane, in review | The user passed UI step 2's screens 05-10 (16 December), so the UI stack is on the lane (`d3405b16`). Settings step 2 and the UI default are with Antigravity (bus `9f1bb84a`, `458bc395`) |
| 5. Logs | Ready, with the log-file change | Crash reports go to `~/Library/Logs/VectorFS`. So does each launch's log, with m8-app-log.md's change (on the lane, in review). Without it, a Finder launch keeps no log (below) |
| 6. Relaunch | On the lane, in review | With the UI stack, a second launch skips the welcome screen and opens in flight at the last flight. On Linux (lavapipe, a capture flight), the terrain under the start was ready 54.5 s after launch with an empty cache and 22.0 s with a warm one (m8-package.md, rows 3 and 4). The Mac's times are what this check measures |

So the check can't pass all six until the UI stack lands and the seed is built. It's
still worth running earlier: everything but item 2 can be checked once the UI stack is on the
lane, and item 2's failure is already known.

**Known gaps, not failures of the check:**
- **The offline notice.** The live status of streamed data (m8-data-status.md) reaches the log
  and the developer overlay. The product UI hides the overlay unless `--dev` is given. The UI
  itself shows only the welcome screen's fixed note ("VectorFS continues offline using any cached
  tiles") and the weather sheet's "METAR offline" line. The live notice's words and place are
  Antigravity's (M8 part 3), not started.
- **"Runway ready."** UI step 2's "Runway ready" start can't start a flight yet (bus `4108cf8a`).
  Use "Final approach" or "Cold & dark" in this check.
- **The ordinary log.** macOS discards a Finder-opened app's standard error, where the app
  logs. With the log-file change (m8-app-log.md, on the lane, in review), each launch also
  writes its log to `~/Library/Logs/VectorFS`. A build without it keeps no log of a Finder
  launch: start that launch from Terminal instead (below).

## Before you start

In your usual account, with the checkout:

1. Check out the lane, `claude/sweet-mayer-b39vzs`, at `d3405b16` or later: the UI stack is on
   it from there.
2. Build the app, as `docs/install.md` says:

```bash
source scripts/env.sh claude
```

```bash
cargo xtask package
```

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
   drawn and the flight responds to the controls, or note that it never starts. Today, without
   the seed, it never starts: that's the known failure.
5. If it flies, fly for a minute. Note any notice, dialog or error, and screenshot it.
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
     or cold and dark on the ramp. Not "Runway ready" (above).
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

With a build before the log-file change, to keep a launch's log, start that launch from Terminal
instead of Finder. Near the top, the log should say `locations (Bundle …)` and
`ui: on (the packaged default)`:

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
