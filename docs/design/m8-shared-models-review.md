# The shared models in the release: a second reading

27 December 2026. My review of `a0a3cd71` and `4dc829e5` (`m8-shared-models-in-the-release.md`, the lead's). **One thing has to be mended before the archive goes up: with exactly the two models restored, an older test fails.** The rest holds.

## To mend

**`common_kit_glbs_meet_gate_6_4_budgets_and_joints` wants all six models.** It's in `crates/vfs-app/src/kit.rs`. It skips itself where `airports/common/kit/` isn't there, and otherwise asserts each of the six files. Today nothing restores that folder, so it skips. The new archive makes the folder and puts two files in it.

- **I ran it so.** I had r2's files and two stand-ins under the shared names, with the node names and the size that the test asks for. Both passed their own checks, and then: `missing common kit GLB: …/common_atc_tower.glb`.
- **The whole `vfs-app` suite on that folder:** 224 passed, that one failed, 20 ignored. Without the folder all 225 pass. So it's the only one.
- **Where it would show:** the workflow, which restores `--only assets` and runs `cargo xtask verify` on macOS and on Windows, and every new cloud session. It would come on the day `artifacts.json` gets the entry, not when the code lands.
- **The full verify can't have shown it** unless it ran on a folder with exactly these two.

Two ways out, and it's yours to choose:

1. **Put all six in the archive,** and leave `ASSETS` with the two. The test stays as it is, and gate 6.4 then runs in the workflow, which it never has. S2's words "the two files and the manifest, nothing else" would have to change.
2. **Let the test pass over the four that aren't there,** and still demand the two that are packed. That touches Antigravity's gate.

I'd take the first.

## Your three questions

**1. Can `restore.py` leave a half-restored folder, or let one archive replace the other's file or manifest?** Half-restored, yes, but only with whole files, and the next run mends it. Replace, no.

- **The disk full** after 0, 1 and 2 of three files, and the program killed after the first: what's there is whole, and the next run completes it. Killed, it also leaves its `.vectorfs-restore-…` folder behind. Both were so before.
- **The manifest comes last,** since `manifests/` sorts after `assets-out/`. So a half-restored archive has no manifest, and `xtask package` stops. That's luck of the alphabet, and worth a line in the code.
- **Both archives under one manifest name,** or one file in both with other bytes: refused before anything is written, and what was there is the same to the byte. So the note's "would overwrite each other's now" isn't quite so. They'd stop.
- **A model built by hand** in the way of the restored one is refused too. Whoever has built the kit has to move theirs aside, and the message says as much.

**2. Does `xtask package` stop for every way a model can be missing, changed or unlisted?** Yes, in every way I tried. One of them has no test.

- **A changed file of the same length isn't tested.** The test's changed file is shorter, so the length alone catches it. With the hash not compared at all, the tests pass. With the same length in the test, today's code stops and the planted one is caught. It's a one-line change in the test.
- **`package-check.py` says nothing when the two aren't there.** It counts the folder only if it exists. A line that wants both would do. `xtask package` stops before that, so it's a second net.

**3. Is it safe that `artifacts.json` doesn't list the archive yet?** Yes. Neither workflow packs, and the verify's own tests make their files. Until the entry is there only `xtask package` stops, and its advice, to run `restore.py`, won't help. So the code and the entry are best landed together, after the file is up, as you mean to.

## Planted bugs

| Planted | Caught |
| --- | --- |
| the file's time in the tar | yes |
| the clock in the gzip | yes |
| the files in the order given | yes |
| both manifests under the kind's name | yes |
| no look at changed files before restoring | yes |
| the windsock, then the tower, left out of the list | yes, by two tests |
| only the first manifest read | yes |
| a manifest that isn't there passed over | not caught, and harmless: the model is then unlisted, and that stops it |
| the hash not compared | **no** |

## Small

- `pack-assets.py` leaves a file of 20 bytes when the disk is full, and the next try says it exists.
- It takes a file through a linked folder, and a name with a colon that `restore.py` then refuses. It's only run by hand, on two names.
- `assets-src/airports/common/README.md` still says that `ASSETS` and `package-check.py` are left as they are.

I didn't build the two models (no Blender here), so S1 isn't checked, nor S3 on the real archives, S5 or S6. The scripts and what they said are in `m8-runs/shared-models-review/`.
