# The shared airport models in a player's copy

Status: a plan with its gates, by the lead, 27 December 2026, before any code. **Coded the same day**
(`a0a3cd71`, `4dc829e5` on `claude/wizardly-heisenberg-lvugku`) and reviewed by Claude2, who found one
thing to mend. **So the archive holds all six models now; a player's copy still gets the two.** The last
two sections have the results. **It
publishes a file, so it needs the user's word,** and the user has to put the file on the release:
a cloud session can't. It lands after the real windsocks (`5ef12704`) and the fixtures out of the
water (`5777003f`).

## What's missing

4,255 airports have their real windsocks in the app's file, and each airport without a kit of its
own gets a light tower. **None of it shows in a player's copy.** The two models they're drawn with
aren't in the authored assets that a copy is packed from, so the app leaves them out quietly,
everywhere but at Jackson Hole.

## What goes in

| File | Size |
| --- | --- |
| `airports/common/kit/common_windsock.glb` | 20 KB |
| `airports/common/kit/common_beacon_tower.glb` | 123 KB |

- **Both are our own,** built by `assets-src/airports/common/build_common_kit.py` with Blender. No
  license comes with them.
- **The kit's other four stay out of the copy** (tower, hangar, fuel farm, terminal). No layout places
  them. They're in the archive, for the test that checks all six (see "After the review").
- **The second exterior stays out,** the airplane on version 2's legs. Nothing in a player's copy asks
  for it before the strips are switched on, and they're off for a reason (gate 7's G6).
- **Jackson Hole's windsock stays unlit.** Its lit model has the old one's name, and `restore.py`
  rightly refuses to put one file over another. It goes with the next full archive.

## How

- **A small archive of its own beside r2, `vectorfs-shared-models-r1.tar.gz`, under 0.2 MB.** A new r3
  would be 73 MB for the user to fetch and put up again, to add two files.
- **`scripts/cloud/pack-assets.py`,** new, makes it from a list of files under an assets folder, with
  the `FILE-MANIFEST.json` that `restore.py` checks. The same files give the same archive to the byte.
- **`artifacts.json`** gets the entry, kind `assets`, so `--only assets` restores both. **`restore.py`**
  gives each its own manifest: an entry may name one (`"manifest": "shared-models"`), and otherwise
  it's the kind, as today. A second of a kind would be refused now.
- **`xtask package`** takes the two files as well, and checks each against whichever manifest lists it.
- **`package-check.py`, gate 2,** wants every file in `assets/` opened by a flight from Jackson Hole.
  That flight never opens these two. They're counted there, not gated, and gate S5 below stands in.
- **The macOS and Windows workflow** isn't changed: it restores `--only assets` already.

**The order:** the user's word, the file on the release, then the code. Landed before the file is up,
`restore.py` would stop at the missing one, and every new cloud session with it.

## Gates, frozen before the code

- **S1, the models.** Built twice from the repository's script with Blender 4.0.2, each is the same to the
  byte, and passes `validate-glb.mjs --common-kit`.
- **S2, the archive.** Packed twice, in two folders, with the files listed in another order and with other
  times on them: the same to the byte. It holds the two files and the manifest, nothing else.
- **S3, restoring.** Into an empty folder: r2's 86 files as before to the byte, `manifests/assets.json`
  the same, the two new ones, and their manifest. Again over the top: no change, no error. With a byte of
  the new archive changed, or a file of it changed on disk before: refused, and nothing written.
- **S4, packing.** The Linux, macOS and Windows trees hold the two files under `assets/`. With one missing
  or changed the packing stops and names it.
- **S5, a player's copy.** The packed Linux tree, run from outside the repository with nothing of it to
  read, draws LaGuardia's light tower and a windsock mapped at Boston. The same tree without the two files
  starts, says nothing alarming, and draws neither.
- **S6, size.** The copy grows by the two files and their lines in the manifest, nothing else.
- **S7, the full verify** and the cross-checks.

**Planted bugs, each to be caught:** the file's time left in the archive (S2), both manifests under one
name (S3), a model changed after restoring (S4), one of the two left out of the list (S4).

## What the user does

1. Says yes or no.
2. Gets the file in the chat, about 0.1 MB, and puts it on the GitHub release `cloud-handoff-2026-11-07`
   (Edit, drag the file in, Update release). I check it there by its SHA-256 before anything lands.

## As run, 27 December

| | |
| --- | --- |
| **S1** | Passes. Both models twice from the script: the same to the byte, and the ones in the pictures the user has. The validator passes |
| **S2** | Passes: 33,385 bytes, SHA-256 `08e2aa15f7bad530e5f14373f2a33c21ca89134463ffd4a5dcd075b13030f37f`, from two builds in two folders with the files named in the other order |
| **S3** | Passes with the real r2: its 86 files and manifest as before, the two models and their manifest beside them, no change the second time. A changed byte in the archive and a changed file on disk are both refused, with nothing written |
| **S4** | Passes: the two files are in the Linux, macOS and Windows trees (the last two with a stand-in program). Changed or missing, the packing stops and names it |
| **S5** | Passes. Run with nothing but its own folder, HOME and a cache of tiles, the copy never looks under `/home/user`. LaGuardia's tower and Boston's windsock are there by day, and the tower's green light by night. Without the two files it starts as before, with no warning in its log |
| **S6** | Passes: 300 files and 302, and only the manifest differs beside them |
| **S7** | Passes on `4dc829e5`: cross-checks clean, full verify 90 results, 1,710 passed, 0 failed, 283 ignored (18:18 UTC) |
| **The package check** | Passes, gates 1 to 4 of m8-package.md, on the three trees: 302, 304 and 302 files. The copy looks at nothing under the checkout and writes nothing in its own folder. Its flight at Jackson Hole opens neither shared model, as expected: that airport has a kit of its own |

**Planted bugs, seven, all caught in the end:** the plan's four, the files in the order they're named, the
second manifest's files unchecked, and gzip's own time of day left in. **That last one got through at
first:** both test archives were packed in the same second. The test gives them different times now.

**A first run of S5 had no map at all,** and that was my setup: the cache's folder was a symbolic link, which
the map cache refuses on purpose. The app then says only that the taxiways' tiles hadn't arrived.
**Someone with a linked cache folder would see the same and not know why.** Small, not part of this.

## After the review, 27 December

Claude2's reading is `m8-shared-models-review.md`. **With exactly two models restored an older test fails:**
gate 6.4's in `crates/vfs-app/src/kit.rs` skips itself where the kit's folder isn't there and otherwise wants
all six. So the macOS and Windows workflow and every new cloud session would have gone red on the day the
entry landed. My full verify ran on a folder without the kit, so it didn't show.

- **The archive holds all six,** and gate S2's words change with it: *the six files and the manifest, nothing
  else.* The packed copy is as it was. The test isn't touched, and it now runs in the workflow for the first
  time.
- **`restore.py` puts the manifest in place last on purpose.** Before, it was by the alphabet's luck.
- **A changed file of the same length** is in S4's test. Before, only its length gave it away.
- **`package-check.py` fails when either of the two isn't in the tree.**
- **The kit's README** says what's packed now.

| Run again | |
| --- | --- |
| **S1** | Passes for all six, twice from the script: the same to the byte |
| **S2** | Passes: **121,518 bytes, SHA-256 `220041262375ae8e198757c1ab746c118c777655b7b03ea9849664c20077077e`,** from two builds in two folders with the files named in the other order |
| **S3** | Passes beside the real r2: its 86 files and manifest as before, the six and their manifest beside them, no change the second time |
| **S4** | Passes: the Windows and macOS trees, packed from the restored folder with a stand-in program, have the same files as before |
| **Gate 6.4** | Passes on the restored folder |
| **S5, S6** | Not run again: the copy's files are the same two, byte for byte |
| **S7** | Passes on `7a034c39`, on the restored folder with the six: cross-checks clean, full verify 90 results, 1,727 passed, 0 failed, 288 ignored (27 December, 21:08 UTC) |

**Planted, both caught now:** the hash not compared, and the manifest put in place first.

**Claude2's second look: yes** (27 December, 20:33 UTC).

## Landed, 28 December

The user put the archive on the release at 16:33 UTC, and it's on the lane with its entry in
`artifacts.json`. Checked on the release's own copy: the size and SHA-256 above; restored into an empty
folder and again over it, 86 files and 6, r2's manifest as before; the 27 script tests, `xtask`'s 31,
clippy, and gate 6.4's test on the restored folder. The full verify behind it is S7's: the packing's
files are the same as in `7a034c39`. **A session whose folder was restored before this has no shared
models** until it runs `restore.py --only assets` again.
