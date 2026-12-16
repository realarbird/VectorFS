# Installing VectorFS on a Mac

VectorFS isn't signed with a Developer ID or notarized yet, so it's built on the Mac that runs
it. That takes one command in a checkout. The app it makes needs no checkout, Terminal or
environment variables afterwards.

## Building the app

In the checkout, with the Rust toolchain installed:

```bash
source scripts/env.sh claude
```

```bash
cargo xtask package
```

The command:
- builds the release binary;
- checks the trainer's models and the KJAC kit against the authored assets' manifest;
- bakes the terrain's detail texture if it isn't there yet, which needs the network once;
- writes `target/package/VectorFS.app` and signs it ad hoc.

If it says the authored assets or their manifest are missing, restore them first. That needs
`gh` signed in to GitHub:

```bash
python3 scripts/cloud/restore.py --only assets
```

## Installing

Copy `target/package/VectorFS.app` into `/Applications`, and open it from there.
- An app built on this Mac opens normally.
- An app copied from another Mac, or downloaded, needs Finder's right-click **Open** the first
  time, then **Open** in the dialog. macOS remembers the choice.

## Where it keeps things

- **The cache:** `~/Library/Caches/VectorFS`. Elevation, land cover, buildings, snow maps and
  METAR are kept there between flights. Imagery is fetched again each flight and kept in memory
  only. The cache is safe to delete; the app fetches again what it needs.
- **Logs and crash reports:** `~/Library/Logs/VectorFS`. There's a log for each of the last 10
  launches (`vectorfs-<time>-<id>.log`), and a report for any crash. They stay on this Mac. A log
  names folders on it and the airports you flew, so look before you send one.
- **Nothing is written inside the app.** Replacing `VectorFS.app` with a newer build keeps the
  cache.

## Removing it

Delete `/Applications/VectorFS.app`, `~/Library/Caches/VectorFS` and `~/Library/Logs/VectorFS`.

## Licenses

`VectorFS.app/Contents/Resources/licenses` holds the project's license and notices, the fonts'
and the data's licenses, and `THIRD-PARTY.txt`, which lists every Rust crate built into the app
with its license text.
