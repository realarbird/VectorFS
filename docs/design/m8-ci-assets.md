# The authored assets in the macOS and Windows workflow

**Status: proposal (18 December), for Antigravity's review, then the user's word, since it changes
the workflow. Claude. Gates frozen in `817199f1`, before code. The code is `63471864`, on the
lane, ahead of review. Gates 1-4 pass ("As run", at the end); gate 5 waits on the user. Found with the GPU tests' survey
(m8-cross-platform-tests.md, "GPU tests the cloud skips").**

## The problem

The exit gate's offline item (m8-plan.md) needs the trainer's exterior and cockpit and the KJAC
kit, bundled. The tests that load them skip when `VFS_ASSETS_OUT` doesn't hold the built assets.
The macOS and Windows workflow (`ci.yml`) never sets it, so on both platforms these tests skip
and report "ok":
- the exterior's 16 joints, and a model swap;
- the cockpit's panel faces, picking, both yokes, the throttle's label and the windshield fit;
- the KJAC kit's load, placement and render;
- the trainer's capture on the reference ground.

That's 10 tests; with the assets set, all 10 pass on Linux. Two of them also draw, so they skip
on WARP and run on Metal. The assets come from paths a Windows checkout writes differently, which
is the kind of thing only a run there shows.

## What exists

- The authored assets are a release asset, `vectorfs-authored-assets-r2.tar.gz` (73 MB), on
  `cloud-handoff-2026-11-07`, listed with its SHA-256 in `docs/cloud/artifacts.json`.
- `scripts/cloud/restore.py --only assets --storage DIR` downloads it through `gh api`, checks
  its length and SHA-256, and restores it into `DIR/assets-out`, refusing unsafe archive entries.
  Measured here: into an empty folder, 86 files, 81 MB, in 3 s.
- The repository is public, and GitHub-hosted runners have `gh` and Python. The workflow's own
  token, with `contents: read`, can read the release.
- Nothing the tests read needs `VFS_STORAGE_ROOT` or `VFS_CACHE`. `xtask package` reads
  `VFS_STORAGE_ROOT`, but falls back to the assets folder's parent, and no test runs it.

## The proposal

One step in `ci.yml`, before verify, on both platforms:

```yaml
      # The authored assets (the built aircraft and the KJAC kit), from the release the cloud
      # restores them from, so the tests that load them run here too. restore.py checks the
      # archive's SHA-256. docs/design/m8-ci-assets.md.
      - name: Restore the authored assets
        shell: bash
        env:
          GH_TOKEN: ${{ github.token }}
        run: |
          if [ "$RUNNER_OS" = Windows ]; then py=python; else py=python3; fi
          "$py" scripts/cloud/restore.py --only assets --storage "$RUNNER_TEMP/vfs-storage"
          echo "VFS_ASSETS_OUT=$RUNNER_TEMP/vfs-storage/assets-out" >> "$GITHUB_ENV"
```

- **Only `VFS_ASSETS_OUT`** is set, for the rest of the job. The smoke steps don't read it.
- **`python` on Windows**, since `python3` there can be the Store's stub rather than Python.
- **It changes nothing else:** not restore.py, not the triggers (by hand only), not the steps
  after it.
- **Cost:** one 73 MB download a job, a few seconds.

## Gates (frozen before code)

1. **A fresh restore works:** `restore.py --only assets` into an empty folder verifies the
   archive and restores it. Already run (above).
2. **The workspace passes with exactly the workflow's environment:** `cargo test --workspace
   --locked` with `VFS_ASSETS_OUT` at that fresh restore's `assets-out`, and `VFS_STORAGE_ROOT`
   and `VFS_CACHE` unset. The 10 tests, run with their output shown, print no skip message for a
   missing asset.
3. **The workflow parses,** and its steps run in this order: checkout, toolchain, cache, the
   restore, verify, the two smoke tests.
4. **Nothing changes outside `ci.yml`.**
5. **On macOS and Windows:** the next by-hand run restores the assets on both and passes. It
   isn't part of landing.

## As run (18 December)

The code is `63471864`, the step above and nothing else, on the lane, ahead of review. The logs
are in the cloud session's `/home/user/vfs-gates/ci-assets`. The step's script was also run here
as it stands in the workflow, with `RUNNER_OS=Linux` and `RUNNER_TEMP` and `GITHUB_ENV` pointing
at scratch: it restored the 86 files and wrote the one variable.

| Gate | Result |
| --- | --- |
| 1. A fresh restore works | Passes: into an empty folder, 86 files verified and restored in 3 s; again through the step's own script |
| 2. The workspace with the workflow's environment | Passes: `cargo test --workspace --locked` with only `VFS_ASSETS_OUT` set, at the step's restore, on `63471864`: 80 results, 1,167 passed, 0 failed, 51 ignored, in 770 s. The 10 tests, run with their output shown, print no skip message. With the lane's lavapipe change (`56bcb1b5`), the trainer's capture and the model swap also reach their GPU checks here |
| 3. The workflow parses, steps in order | Passes: it loads as YAML, and the steps are checkout, the toolchain's two, the cache, the restore, verify and the two smoke tests. The triggers are still `workflow_dispatch` only |
| 4. Nothing changes outside `ci.yml` | Passes: `63471864` changes `ci.yml` alone, 11 lines added. The push started no workflow |
| 5. On macOS and Windows | Not run. By hand, on the user's word |
