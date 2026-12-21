# M8 part 3: settings that persist

**Status: gates frozen before code (13 December); step 1 landed on main on 16 December.**
It's the lead's. Antigravity approved the note (bus `8003abfc`), step 1 (`aa9de3f7`, bus
`0362b5b7`) and the sweep (`4f21d3aa`, bus `6a7519da`). Step 2 is coded in the local UI stack
(`eb32d017`, `5bf63e39`, kept in the 16 December bundle) and passes gates 9 and 10 (15 December,
"Step 2 as run"). It goes for review with the stack, after the user's look at UI step 2's screens.
The code comes in two steps:
- **Step 1, the store.** It doesn't depend on UI step 2, so it can be written now.
- **Step 2, the wiring.** It waits for UI step 2's `UiSettings` to land.

Nothing lands until the note and the code are approved.

## What it's for

The plan's exit gate 4: "The UI's settings, controls calibration and last flight survive a quit
and relaunch." Gate 6 adds: "Nothing asks again for what the first run settled."

UI step 2 (`docs/design/m8-ui-step2.md`, section 3.6, approved) defines what's kept: `UiSettings`
in `crates/vfs-app/src/settings.rs`, `serde`-enabled, with `schema_version`, `first_run_completed`,
the graphics preset and overrides, `audio_muted`, the full `AxisMapping`, and the last airport,
runway and start state. It leaves to this note:
- the file's format;
- the atomic write;
- the quarantine rule;
- `Locations::config` and `VFS_CONFIG`.

Its banner shows the notice this note's quarantine produces, verbatim.

This note doesn't change what `UiSettings` holds. Adding a field is a schema change (below).

## Where the file lives

`Locations` (part 1, `crates/vfs-app/src/locations.rs`) gains
`config: Option<PathBuf>`, resolved like `cache`:

| Install | `config` |
|---|---|
| A checkout | none |
| A bundle or a portable folder, macOS | `$HOME/Library/Application Support/VectorFS` |
| A bundle or a portable folder, Windows | `%LOCALAPPDATA%\VectorFS\config` |
| A bundle or a portable folder, Linux | `$XDG_CONFIG_HOME/vectorfs`, else `$HOME/.config/vectorfs` |

- **`VFS_CONFIG`** overrides every default, as `VFS_CACHE` does, in a checkout too.
- **A variable that's missing or relative** gives no folder, judged by `absolute_on` as for the
  cache.
- **A bundle never keeps its config inside itself.** A default under the `.app` is dropped, as
  the cache's is.
- **A checkout keeps nothing**, so a checkout runs exactly as before. That's part 1's rule for
  the cache (the user's choice 2). A developer who wants persistence sets `VFS_CONFIG`.
- **Windows: Local, not Roaming.** The calibration's axis indices belong to this machine's
  devices, so a roaming profile shouldn't carry them to another machine. The folder sits beside
  the cache's (`%LOCALAPPDATA%\VectorFS\cache`), not inside it.
- **Clearing the cache never touches it.** `vfs_world::cache::clear` removes only the cache's
  known folders and files. On every platform's defaults, the config folder isn't under the cache.
  Under overrides that nest them, a `settings.json` in the cache root is a foreign file and is
  kept (UI step 2's gate 8.2.2).

## The file

- **The path:** `<config>/settings.json`.
- **The format:** UTF-8 JSON, written by `serde_json::to_string_pretty` with a trailing newline.
  - The fields are in `UiSettings`' declaration order, so the same value writes the same bytes.
  - `schema_version` comes first.
  - JSON needs no new dependency: `serde_json` is already in `vfs-app`. The file is readable, but
    it isn't meant to be hand-edited.
- **Strict reading.** A file of version N must be exactly version N's shape: every field
  present, no unknown field, and every value valid.
  - The store checks the shape generically: the value it reads, written again, must read back
    as the file's JSON did. So a missing field, an unknown one or a number that rounds fails,
    whatever the settings type's own serde attributes.
  - `UiSettings` gets a `validate` method that is checked on every read and every save. A value
    that isn't valid isn't written, so the next launch doesn't set its file aside. It rejects,
    for example:
  - a render scale that isn't finite or is outside the Graphics sheet's range;
  - an axis curve that isn't finite;
  - an empty airport code.

  Anything else is unreadable, and is quarantined (below).
- **Versions:**
  - `schema_version` starts at 1.
  - Changing `UiSettings` raises it and adds a migration from the version before, as a pure
    function on the JSON value. A file of an older version is migrated in memory. It's
    rewritten on the next save, never on the read.
  - A file of a newer version is quarantined, not migrated down. That's the case when a newer
    VectorFS ran here and then an older one.
  - Each version's file is committed as a test fixture, and every later version must still read
    it (gate 2).

## Reading, once per launch

It runs at startup, after `locations::get()` and before the first frame, and it never fails the
launch. The outcomes:

1. **No config folder** (a checkout without `VFS_CONFIG`): the defaults, kept in memory. Saving
   does nothing.
2. **No file** (the first run): the defaults. No notice.
3. **A file that reads and validates:** its settings.
4. **Anything else is quarantined.** That covers:
   - an I/O error other than not-found;
   - bytes that aren't UTF-8, or aren't JSON;
   - the wrong shape, or a failed validation;
   - a newer version, or a version that isn't a number;
   - a folder in the file's place.

   The file is renamed in place to `settings.json.bad-YYYYMMDD-HHMMSS`, in UTC, with `-2`, `-3`
   and so on added if that name is taken. The defaults are used, and a notice names the new
   file:
   - "Previous settings file was unreadable and saved as settings.json.bad-20261213-201500."
   - Or, for a newer version: "Settings from a newer VectorFS were set aside as
     settings.json.bad-20261213-201500."
5. **The rename fails:** the defaults are used, and saving is off for this run, so the file is
   never overwritten. The notice says so: "Settings couldn't be read or set aside; they won't be
   saved this session."

The notice is a plain `String` for UI step 2's banner. It's also logged at warn.

## Saving

**What triggers it:**
- after a frame in which `UiSettings` changed (compared by value, so a frame without a change
  costs one comparison), coalesced to at most one write a second;
- on a clean quit.

UI step 2's "requests Part 3 to save settings" is the same path.

**The write is atomic:**
1. Create the folder (`create_dir_all`).
2. Write `settings.json.tmp-<pid>` beside the file, and `sync_all` it.
3. Rename it over `settings.json`. `std::fs::rename` replaces an existing file on every
   platform; on Windows it uses `MoveFileExW` with `MOVEFILE_REPLACE_EXISTING`.
4. On Unix, `sync_all` the folder.

A crash before the rename leaves the old file whole. A temporary file left by a crash is
ignored when reading. The next successful save removes any `settings.json.tmp-*` in the folder
last changed 10 minutes ago or more.
- **Why the age** (changed after Antigravity's review of step 1, bus `0362b5b7`): a second
  instance's save in progress has its own `settings.json.tmp-<pid>`. Removing it between that
  instance's write and its rename would fail its save. A save takes well under a second, so a
  file 10 minutes old is a crashed run's. A file whose time can't be read, or is in the future,
  is left.

**When a save fails:** it's logged and nothing else happens. The next change tries again.
- A notice appears once per run: "Settings couldn't be saved: <reason>."
- The settings in memory stay as they are.

**Two copies running at once:** the last one to write wins. The rename means neither reads a
torn file.

## Only under `--ui`

Until the product UI is the default, settings are read and saved only under `--ui`. Without
`--ui`, nothing is read or written and nothing changes, as with UI step 1. This includes the
calibration: the legacy dev UI's controls are as they are today.

## Step 1: the store (now)

`crates/vfs-app/src/settings_store.rs` is generic, so it doesn't wait for `UiSettings`:

```rust
pub trait Stored: Serialize + DeserializeOwned + PartialEq + Clone + Default {
    const VERSION: u32;
    fn validate(&self) -> Result<(), String>;
    /// One step up from `from` (< VERSION), on the file's JSON.
    fn migrate(from: u32, value: serde_json::Value) -> Result<serde_json::Value, String>;
}

pub struct Store<T> { /* the file or none, the value it holds, the last save tried */ }
pub struct Opened<T> { pub settings: T, pub notice: Option<String> }
impl<T: Stored> Store<T> {
    pub fn open(config: Option<&Path>, now: SystemTime) -> (Self, Opened<T>);
    /// Coalesced; a notice the first time a save fails.
    pub fn changed(&mut self, value: &T, now: Instant) -> Option<String>;
    pub fn quit(&mut self, value: &T) -> Option<String>;
}
```

It also adds `Locations::config` and `VFS_CONFIG`, with part 1's tests extended.

Step 1's tests use a small test type, and step 2's use `UiSettings`. File operations go through
the real filesystem, in temporary folders. One test seam injects a failure between the write and
the rename, and another injects a failed rename.

## Step 2: the wiring (after UI step 2 lands)

- `UiSettings` implements `Stored`.
- `main.rs` opens the store under `--ui`, hands the loaded settings and any notice to the UI,
  calls `changed` each frame and `quit` on exit.
- The settings are applied at startup: the axis mapping to the input, the preset and overrides
  to the renderer, mute, and the last flight to the world map's selection.

### Step 2's reading of "the last flight" (15 December, before step 2's code)

"The last flight to the world map's selection" can't be done literally on UI step 2 as it was
approved. The world map's selection is its active launch, and `UiController::sync_live_screens`
sets that every frame to the flight the window holds. A selection set at startup would be
replaced on the first frame. So, under `--ui`, the window's first flight is the last flight:
- **When no flag names the start** (`--airport`, `--runway` or `--cold-and-dark`), the held
  flight the window starts with is at the saved airport and runway, in the saved start state
  (cold and dark, ready on the runway, or 3 nm final). The world map, the hangar's card and the
  preflight's start state then show it, as they show any held flight.
- **A flag names the start:** the flags decide it all, as today. Like the render flags, they're
  for that run.
- **A saved airport that isn't in the table, or a runway it doesn't have:** the airport's
  default runway, or the default start (KJAC 19 on final), with an info line in the log.
- **Which flights are recorded:** every flight started, as UI step 2 does today, the window's
  first flight included. The first flight is the saved one, so recording it changes nothing.
- **Without `--ui`,** the start is the flags' as today.

This adds to gate 10, before its code: its relaunch test also checks the start that a saved
last flight gives with no flags, and that a flag keeps today's start.

## Gates, frozen before code

Step 1:
1. **Locations.** The config folder for each install and platform, as in the table.
   - `VFS_CONFIG` overrides it, in a checkout too.
   - A checkout without it has none.
   - A missing or relative `HOME`, `LOCALAPPDATA` or `XDG_CONFIG_HOME` gives none, or falls back
     as the table says.
   - A bundle's default is never inside the `.app`.
   - On each platform's defaults, the config folder and the cache are never one inside the
     other.
   - Part 1's existing cases keep every assertion. Where a case compares a whole `Locations`,
     its expected value gains the `config` it resolves.
2. **Round trip and stability.**
   - The defaults saved and read back are equal.
   - Saving the same value twice writes the same bytes.
   - A committed version 1 fixture reads to the expected value. Every later version must still
     read it, through its migrations.
3. **Quarantine.** Each of these is moved to the `.bad-` name with its bytes unchanged, gives
   the defaults, and gives a notice naming the new file:
   - an empty file;
   - bytes that aren't UTF-8;
   - truncated JSON;
   - a field of the wrong type;
   - an unknown field;
   - a missing field;
   - a failed validation;
   - a newer version;
   - a version that isn't a number;
   - a folder in the file's place.

   Two quarantines in the same second get distinct names.
4. **A failed rename.** The defaults and the notice are given, saving is off, and a later
   `changed` and `quit` leave the original file's bytes unchanged.
5. **Atomic save.** A failure injected between the write and the rename leaves the old file's
   bytes unchanged. A stale `settings.json.tmp-*` is ignored when reading, and removed by the
   next successful save.
   - *Changed after review (14 December), disclosed:* "stale" now means last changed 10 minutes
     ago or more. The test sets one file's time to 10 minutes and 5 s ago, which the save
     removes, and another's to 9 minutes ago, which it leaves with its bytes. Two mutations fail
     it: no age check, and an age check that never matches.
6. **No folder.** With `config` none, `changed` and `quit` create no file anywhere: the test's
   temporary root stays empty.
7. **Coalescing.** Changes within a second write once, a change after it writes again, and
   `quit` always writes the last value.
8. **Hygiene.** fmt, clippy with `-D warnings`, the full verify, and `scripts/cloud/cross-check.sh`
   for Windows and macOS.

Step 2:
9. **Without `--ui`, nothing.** A test of the decision function shows no store is opened without
   `--ui`. Headless runs (the bench, captures and smoke) never open one either.
10. **`UiSettings`.**
    - Its own version 1 fixture reads back, with the full `AxisMapping` (UI step 2's gate 8.2.2).
    - `validate` rejects each case named above.
    - A relaunch in a temporary `VFS_CONFIG` comes back with the first run completed, the preset,
      the mute and the last flight as they were left.
11. **The first-run check** (exit gates 4 and 6) on the user's Mac, with part 2's bundle: quit,
    relaunch, nothing asked again. That's the user's check, with the bundle's.

## Questions for review

1. **The format:** JSON, so no new dependency (proposed), or TOML for hand-editing (`toml` would
   become a direct dependency of `vfs-app`)?
2. **Strict reading:** a field missing or unknown within a version quarantines the file
   (proposed), or defaults fill what's missing?
3. **Windows:** `%LOCALAPPDATA%` for the calibration's sake (proposed), or `%APPDATA%`
   (roaming)?
4. **A checkout:** no persistence without `VFS_CONFIG` (proposed, as for the cache)?
5. **Saving:** on change, coalesced to one write a second, and on quit (proposed)?

## Step 2 as run (15 December)

Commit `632a5f4c` ("M8 part 3 step 2: the UI's settings kept between launches"), on UI step 2's
trial merge with the lane (`631b244f`). It's local until UI step 2 lands on the lane, and it
lands after it. Four files: `main.rs`, `settings.rs`, `settings_store.rs` (the step 1
`dead_code` allowance goes) and the fixture `crates/vfs-app/fixtures/ui-settings-v1.json`.

**What it does:**
- `UiSettings` implements `Stored`: version 1, and `validate` rejects another version, a render
  scale that isn't finite or is outside `vfs_ui::RENDER_SCALES`' range, an axis mapping the
  controls' clamp would change (so a curve or dead zone that isn't finite, or is out of range),
  and a blank last airport or an empty last runway. `migrate` has nothing before version 1.
- Under `--ui`, and not in a headless run (`--smoke`, the captures, the bench suite), `main`
  opens the store before the window, and the shell calls `changed` after each frame and `quit`
  in `exiting`. A failed save's notice goes to the UI's banner, as the quarantine's does.
- At startup: the preset and its values go through `presets::startup` (a named preset takes the
  table's values, Custom keeps the saved ones), the mute (`--mute` or the saved one), and the
  calibration (UI step 2 already applied `axis_mapping` to the input when the window opens).
- The last flight, as the reading above says: with no `--airport`, `--runway` or
  `--cold-and-dark`, the window's first flight is the saved airport, runway and start state.

**Found while coding, disclosed: a saved start that can't fly.** UI step 2's "Runway ready"
start can't start today. vfs-sim trims a running start only in the air, so a running start on
the runway fails with "trim failed with residual 11.67" (KBOS 22R; 11.17 at KJAC 19). The
preflight sheet saves the start state when it's picked, before any launch, so picking "Runway
ready" and quitting would make every later launch exit 1. Step 2 guards it: a resumed start
other than final that fails to start falls back to final at the same runway, with a warning in
the log. A flag's start is never changed. The bug itself is UI step 2's, sent to Antigravity
(bus `4108cf8a`), with three ways to fix it. Step 2's guard stays whichever is chosen.

**Gates:**
- **9.** `gate_9_settings_are_kept_under_ui_only`: no store without `--ui` (with no flags,
  `--dev` or `--airport`), and none under `--ui` with any of the six headless flags. `--ui` and
  `--smoke-window` (a windowed run under `--ui`) keep them. Passes.
- **10.** Pass:
  - `gate_10_version_1_reads_back_with_the_full_axis_mapping`: the fixture reads to the expected
    value, all seven axis fields included, and this build writes the fixture's exact bytes.
  - `gate_10_validate_rejects_what_the_app_never_sets`: 14 cases, each rejected. A file with
    render scale 1.5 is set aside whole with a notice naming it. An invalid value isn't
    written, and the failed save's notice comes once.
  - `gate_10_a_relaunch_comes_back_as_it_was_left`: in a temporary config folder, Performance,
    muted, the first run done and KBOS 22R runway-ready are saved and come back equal. The
    screen is in flight, the graphics are Performance's, the mute holds, and the start is KBOS
    22R runway-ready. Each flag keeps today's start; an unknown airport gives KJAC's default
    start, and a runway the airport doesn't have its default runway.
- **The fallback to final:** windowed runs a and d below show it. A follow-up commit,
  `95129bc7`, makes its condition `Start::falls_back_to_final` and tests it in gate 10's
  relaunch test. A resumed runway-ready or cold-and-dark start falls back. A resumed final, a
  flag's start and an unknown airport's default start don't. Two mutations, each dropping one
  half of the condition, each fail the test.
- **Mutations,** each caught (one of the four tests fails), and each file restored byte for byte:
  - `keeps_settings` without its headless check;
  - `resume` ignoring the flags;
  - `validate` without the axis mapping check;
  - the airport check without the trim, so a blank airport passes.
- **Windowed runs** (`--ui --smoke-window` under Xvfb, `VFS_CONFIG` a fresh folder each,
  on this commit's build). All six exit 0, each drawing its screen in 3 frames, 4.6-5.0 s after
  launch:
  - **a.** The fixture (KBOS 22R, runway-ready): the warning above (residual 11.67), then in
    flight on final. The file keeps every value but the start state, which is now final.
  - **b.** A file holding `{`: set aside as `settings.json.bad-20261215-140355`; the first-run
    screen.
  - **c.** No file: the first-run screen. No file is written, since nothing changed.
  - **d.** KJAC 19, runway-ready: the same fallback (residual 11.17), in flight.
  - **e.** KBOS 22R on final: in flight, and the file's bytes are unchanged.
  - **f.** The fixture with `--airport KJAC`: the flag's start, in flight at KJAC. The file then
    records KJAC 19 on final.
- **Hygiene:** fmt and clippy (`-D warnings`) clean. The full verify: exit 0 in 1208 s, 1117
  passed, 0 failed, 50 ignored (UI step 2's trial merge alone: 1113). The cross-check
  (`scripts/cloud/cross-check.sh`, Windows and macOS): clean on both.
- **11** is the user's, with the bundle.
