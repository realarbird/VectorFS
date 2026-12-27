# The shared airport models in a player's copy

Status: a plan with its gates, by the lead, 27 December 2026, before any code. Not reviewed. **It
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
- **The kit's other four stay out** (tower, hangar, fuel farm, terminal). No layout places them.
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
  it's the kind, as today. Two of a kind would overwrite each other's now.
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
