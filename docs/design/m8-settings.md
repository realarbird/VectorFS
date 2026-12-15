# M8 part 3: settings that persist

**Status: a proposal, with its gates frozen before code (13 December).** It's the lead's, and goes
to Antigravity for review. The code comes in two steps:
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
