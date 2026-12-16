# M8 part 1: locations

The lead's note for part 1 of `docs/design/m8-plan.md`, 12 December 2026. The gates below were
frozen with this note at `479ce942`, before any code. Antigravity has sent nothing since 11
December, so the code is written after the gates were frozen but before the note's review. It
lands only once Antigravity approves both.

**Status: landed on main (16 December, in the fast-forward to `58bbb559`).** Antigravity approved
the note and asked for one Windows test fix in the code (`b154f14d`, bus `ba2fb58c`). The fix
(`a2446be7`) was approved in bus `828f021f`.

Two clarifications, made before any code (12 December, evening): case 7 names the path the
first mutation needs, and case 8 applies to the default cache, since an override stays exact
(gate 2).

## The problem

The native app finds its files only through environment variables, with defaults that work
only in a checkout of the repository. These are the production reads (test-only reads aren't
listed; they keep their variables):

| Where | Reads | Without it |
| --- | --- | --- |
| `vfs-app/src/world.rs` `assets()` | `VFS_ASSETS` | the repository's `public/assets`, a path fixed at compile time |
| `vfs-app/src/world.rs` `World::new` | `VFS_CACHE` | elevation streams with no disk cache |
| `vfs-app/src/scenery.rs` | `VFS_CACHE` | no buildings, with a warning in the log |
| `vfs-app/src/main.rs` (two places) | `VFS_CACHE` | snow maps aren't cached |
| `vfs-app/src/dev.rs` `fetch_metar` | `VFS_CACHE` | METAR cached under the system's temp folder, in `vectorfs/metar` |
| `vfs-app/src/model.rs`, `cockpit.rs`, `kit.rs` | `VFS_ASSETS_OUT` | no fitted exterior, no cockpit model, no KJAC kit |
| `vfs-terrain/src/lib.rs` `Terrain::new` | `VFS_CACHE`, `VFS_ASSETS_OUT` | land cover uncached, no baked detail materials |

`crash.rs`'s log folders and the developer overlay's `~/Documents/VectorFS` already resolve by
platform. They stay as they are.

## The change

**One resolver in `vfs-app`, `locations.rs`.** It computes a `Locations` once at startup:

```rust
pub struct Locations {
    /// Bundled data: the geoid and the rest of `public/assets`.
    pub data: PathBuf,
    /// Authored assets: the trainer's exterior and cockpit, the kit, terrain detail materials.
    pub assets: Option<PathBuf>,
    /// Streamed data's disk cache.
    pub cache: Option<PathBuf>,
}

fn resolve(install: &Install, env: &dyn Fn(&str) -> Option<OsString>, platform: Platform) -> Locations
```

`resolve` is a pure function of the install, the environment and the platform, so every
platform's case is tested on Linux.

**The install, from the executable's own path:**
- **Bundle:** the executable is in a folder named `MacOS`, inside `Contents`, inside a folder
  ending `.app`. Resources is `Contents/Resources`.
- **Portable:** the executable's folder holds a `data` folder (part 2's Windows and Linux
  layout).
- **Checkout:** anything else.

The compile-time manifest path isn't the test, since a bundle built on the user's Mac would still
find its checkout.

**The defaults, with each environment variable an override in every install:**

| | Checkout | Bundle | Portable |
| --- | --- | --- | --- |
| `data` (`VFS_ASSETS`) | the repository's `public/assets`, as today | `Resources/data` | `data` beside the executable |
| `assets` (`VFS_ASSETS_OUT`) | none, as today | `Resources/assets` if it's there | `assets` beside the executable if it's there |
| `cache` (`VFS_CACHE`) | none, as today | the platform's cache folder | the platform's cache folder |

**The platform's cache folder:**
- macOS: `$HOME/Library/Caches/VectorFS`.
- Windows: `%LOCALAPPDATA%\VectorFS\cache`.
- Linux: `$XDG_CACHE_HOME/vectorfs`, else `$HOME/.cache/vectorfs`.
- None when those variables are missing. The app logs it and runs without a cache, as a checkout
  does today.

**The call sites** read the `Locations` instead of the environment:
- The table's `vfs-app` reads use the resolved paths.
- `vfs-terrain`'s `Terrain::new` takes the cache and assets as arguments, from its four callers
  in `vfs-app`.
- `fetch_metar` keeps its temp-folder fallback when `cache` is none.

**What a checkout sees.** A checkout's `Locations` is exactly today's, with or without the
variables. So the cloud runs, the bench, the captures and every test see no change, and nothing
is drawn differently. The bundle and portable defaults take effect only in part 2's layouts.

## The gates (frozen)

1. **The resolver's table test** (`locations::tests`), one case per row:
   1. checkout, no variables: `data` is the repository's `public/assets`, and `assets` and
      `cache` are none;
   2. checkout, each of `VFS_ASSETS`, `VFS_ASSETS_OUT` and `VFS_CACHE` set alone, then all three:
      each field is exactly the variable's path, and the others are as in 1;
   3. bundle at `/Applications/VectorFS.app/Contents/MacOS/vectorfs`, macOS, `HOME=/Users/u`:
      - `data` is `/Applications/VectorFS.app/Contents/Resources/data`;
      - `assets` is `…/Resources/assets` when that folder exists, and none when it doesn't (the
        resolver takes the existence check as a function);
      - `cache` is `/Users/u/Library/Caches/VectorFS`;
   4. the same bundle with all three variables set: each variable wins;
   5. portable at `/opt/VectorFS/vectorfs` with `data` beside it:
      - Windows with `LOCALAPPDATA=C:\Users\u\AppData\Local` gives `cache`
        `C:\Users\u\AppData\Local\VectorFS\cache`;
      - Linux with `XDG_CACHE_HOME=/x` gives `/x/vectorfs`;
      - Linux with only `HOME=/h` gives `/h/.cache/vectorfs`;
   6. a bundle or portable install whose platform variables are all missing: `cache` is none,
      with no panic. So it is when they aren't absolute on the platform: on Windows
      `AppData\Local`, `\l`, `/l` and `C:l`; on macOS a relative `HOME`;
   7. these are all checkouts:
      - a folder that's named `MacOS` but not inside `Contents` of a `.app`, including
        `/x/Foo.app/Other/MacOS/vectorfs`;
      - a portable folder without `data`;
   8. in a bundle, the default `cache` never lies inside the `.app`: a `HOME` inside the bundle
      gives none. An override is the user's choice and stays exact (gate 2).
   - Corrected after Antigravity's review of the code (bus `ba2fb58c`): case 5 first used
     `LOCALAPPDATA=/l`. The resolver judged absoluteness with `Path::is_absolute`, which is the
     host's rule, and `/l` isn't absolute on Windows, so cases 3, 5 and 6 would fail there and
     case 8 would pass for the wrong reason. The resolver now judges each platform's variables by
     that platform's rule, from their text, and on the platform itself the rule is
     `Path::is_absolute`'s. A table test checks both. Cases 5 and 6 now use Windows paths.
2. **Overrides are exact.** Case 1.2 and case 1.4 assert path equality, not a prefix.
3. **No production code reads the three variables outside `locations.rs`.** A scratch grep over
   `crates/*/src`, excluding `#[cfg(test)]` modules, is run once and its output is quoted in the
   commit message, as M7's "nothing evaluates" checks are.
4. **Mutations.** Each is run once and must fail a case in gate 1:
   - the bundle test without its `Contents` check;
   - the override order reversed for `cache`;
   - the Linux `XDG_CACHE_HOME` branch removed.
5. **The full `cargo xtask verify`, with fmt and clippy `-D warnings` on the touched crates, and
   `scripts/cloud/cross-check.sh` clean on Windows and macOS.**

No capture or bench is part of the gate. A checkout's behavior is unchanged by construction, and
gate 1's first two cases show it.

## Not in part 1

- Settings (part 3).
- The bundle itself, and any change to what a bundle contains (part 2).
- The cache size bounds (`VFS_VECTOR_CACHE_MB`, `VFS_TERRARIUM_CACHE_MB`), which stay as they
  are.
- Test-only reads of these variables, such as the scenery and model tests' captures.
