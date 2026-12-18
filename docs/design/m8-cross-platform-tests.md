# The first full test run on macOS and Windows: what it would hit, measured on Linux

**Status: findings and one proposal (18 December), for Antigravity's review. Claude, measured
in the cloud on Linux with the taxiway fix (`d3296b6b`). The proposal, a `.gitattributes`, had
its gates frozen in `4ca1b9c2`, before code. The code is `ba64757a`, on the lane, ahead of
review. Gates 1-4 pass ("As run", at the end); gate 5 waits on the user. The GPU section was
added later the same day; its proposal has a note of its own, m8-lavapipe-gpu-tests.md.**

## Why now

On 16 December's run (main `58bbb559`), the only tests that ran on macOS and Windows were
vfs-airport's unit tests. Cargo runs that test binary first. Its one failure, the taxiway test
(m8-taxiway-seams.md), stopped `cargo test` before the other 79 test runs (binaries and doc-tests). Before that,
`cargo xtask verify` last passed on both platforms in GitHub Actions on 4 November (`97a7b526`),
and on the user's Apple M4 on 7 November (Codex, `a678796`, 358 tests). Since then the CI jobs
either failed to start (billing) or stopped at the taxiway test, and no Mac verify is recorded.
The workspace now has 1,166 tests and 51 ignored. *(Corrected 18 December: this paragraph said
the workspace's tests had never run on either platform.)* Once the taxiway fix lands, the next
run, by hand on the user's word, is the first full one since November. Each failure found here
first saves one more round trip.

Three kinds of difference were tried on Linux: another maths library, Windows' line endings,
and file names and paths. A fourth, added later the same day, is the GPU tests that the cloud
and Windows skip but a Mac runs ("GPU tests the cloud skips", below).

## Another maths library

**Method.** On Linux, std's `sin`, `cos`, `hypot`, `pow`, `atan2`, `exp` and the like are calls
into glibc at run time. A preload shim stood in for another library:
- it calls glibc, then moves a share of the results by one ulp, picked by a hash of the inputs
  and a seed;
- results any decent library returns exactly are left alone: 0, ±1, an input, or an integer
  from integer inputs;
- only calls from the test executable change, not Mesa's software GPU in the same process.

Cargo's target runner preloads it for the test binaries only, so the compiler is untouched and
nothing is rebuilt. The shim's source and runner are in the cloud session's
`/home/user/vfs-gates/cross-platform-audit`.

**Check.** On the taxiway fix's parent, the shim reproduces the real failure:
- `asphalt_covers_the_taxiways_and_fills_the_aprons` fails under 1 of 12 seeds with 10% of
  results moved, and 5 of 30 with 50%;
- on the fix it fails under none of those 42;
- run through cargo with the same runner, the parent fails and, without the runner, passes.

**Results, the whole workspace on `d3296b6b`, `--no-fail-fast`:**

| Results moved | Seed | Passed | Failed | Ignored |
| --- | --- | --- | --- | --- |
| 10% | 1 | 1,166 | 0 | 51 |
| 50% | 2 | 1,165 | 1 | 51 |

The one failure is vfs-render's `the_uniform_keeps_usable_lamps_relative_to_the_eye_up_to_the_limit`
(lamps.rs:197). It compares `lamp.outer.cos()`, a call at run time, with
`20f32.to_radians().cos()`, which the compiler folds to a constant. The shim moves only the run
time call, so this is mostly the method's own artefact. In a native build, the compiler's folding
and the run time call normally use the same library. Not certainly, though: if the compiler folds
with its own implementation, a Mac could still differ by an ulp. That is low risk, and the
hardening is a test change (compare through `std::hint::black_box`, or within an ulp). It isn't
proposed here.

**Not covered:**
- the compiler's constant folding;
- the GPU tests on Metal and WARP, which are different rasterisers altogether;
- `mul_add` and the C runtime's `fma`;
- differences of more than one ulp.

## Windows' line endings

**Method.** The repository has no `.gitattributes`, and the workflow's checkout doesn't set line
endings. Git for Windows installs with `core.autocrlf=true`, which rewrites every text file to
CRLF on checkout. The 16 December log shows Git for Windows 2.56.1 but not that setting, so
whether the runner keeps the default is not confirmed. To emulate it, the verify worktree was
checked out again with `git -c core.autocrlf=true`, which left 693 text files with CRLF (692
rewritten, and the one committed that way). Then
the whole workspace's tests ran there, and the worktree was restored.

**Results:** 1,161 passed, 5 failed, 51 ignored. All five compare bytes against a checked-in text
file that now ends its lines in `\r\n`:

| Test | Where | Compares |
| --- | --- | --- |
| `absent_flight_models_keep_all_legacy_json_bytes` | vfs-core tests/flight_model.rs:12 | serde's output with `m3-legacy/*.json`, less the last `\n` |
| `absent_systems_preserve_the_old_json_bytes_and_decoding_behavior` | vfs-core tests/systems.rs:17 | the same, for the systems |
| `legacy_trainer_factory_bytes_and_recording_hashes_are_unchanged` | vfs-sim tests/systems_contract.rs:30 | the trainer factory's JSON with `m3-legacy/aircraft.json` |
| `kjac_bake_is_deterministic_and_retains_all_ways_and_inference` | tools/vfs-bake src/pavement.rs:186 | the bake's output with `data/pavement/KJAC/pavement.json` |
| `gate_10_version_1_reads_back_with_the_full_axis_mapping` | vfs-app src/settings.rs:367 | the settings written with `fixtures/ui-settings-v1.json` |

None of them would show up on the Mac, whose Git doesn't rewrite line endings. They are what
Windows would hit after the taxiway test.

## Names and paths

Nothing found:
- no tracked names differ only in case (APFS is case-insensitive by default);
- none are names Windows refuses;
- the longest tracked path is 78 characters;
- the file names the app makes from the time avoid `:` (`%Y%m%d-%H%M%S`);
- the locations code already judges each platform's paths by that platform's rule, with a test
  of the host's own.

Read, not run:
- **File locking.** Windows' locks are mandatory, so a locked file can't be read through another
  handle. The vector cache locks a separate `.lock` file, used only as a token, and its sweep
  skips it. Rust's own file handles on Windows allow deletion and renaming over, so the cache's
  write-then-rename holds there too.
- **Timing.** The tests' time limits are timeouts of 10 to 60 s, or windows in which something
  must not happen. None depends on a timer finer than a Windows runner's 15.6 ms.

Not covered: the runners' own environment, and anything only a run there shows.

## GPU tests the cloud skips

*Added 18 December, after the rest of this note.* Two kinds of test skip in every cloud verify
and report "ok". Both counts come from a run of the whole workspace on the lane (`200fb960`) with
its output shown, one test at a time (1,166 passed, 0 failed, 51 ignored, 27 skip messages).

**On any software GPU.** 127 tests open a GPU. 18 of them return early when the adapter is a CPU
device. That's Windows' WARP, the reason for the skip: on 3 November WARP crashed in Vello's
compute shaders (docs/rendering.md, "Checks"). It's also Mesa's lavapipe, the cloud's GPU, which
reports itself as `(Vulkan, Cpu)`. So these 18 skip on Linux and on Windows, and run only on a
Mac's Metal GPU. They check the cockpit's instrument atlas (3 tests), the aircraft model and its
panels (6), temporal antialiasing (3), the aircraft's shadow, a cloud layer, the scenery's
G-buffer (2) and the UI's captures (3).

- **When they last ran:** on the M4 on 7 November, at the latest. 4 of the 18 didn't exist yet in
  `a678796`, and the other 14 have changed since. The code they check has changed more.
- **With the skip lifted, all 18 pass on lavapipe.** As a throwaway change, restored after,
  `is_software_adapter` answered false, as on a Mac. That also put the cockpit atlas on Vello's
  GPU path, the Mac's. Run with the authored assets set, all 18 passed. Lavapipe runs Vello's
  compute shaders anyway: the product UI draws through them in every cloud capture.
- **What that shows:** lavapipe is a conformant Vulkan rasteriser, not Metal. Most of the checks
  are structural: pixel counts, ratios, no bleed outside a rectangle. Two compare UI colours
  within 2 levels at fixed points. So the Mac's first run of them is lower-risk than six weeks
  untested suggests, but not risk-free.

**Without the authored assets.** 10 tests skip when `VFS_ASSETS_OUT` doesn't hold the built
aircraft and the KJAC kit: GLB loading, cockpit picking, the windshield fit, the throttle's label,
and the kit's render. CI doesn't set it, so they skip on macOS and Windows too. Neither did
Claude's verifies this week, which set only `VFS_STORAGE_ROOT` rather than sourcing
`scripts/env.sh` as the handoff's recipe says. Run with the assets set on `200fb960`, which
holds every commit those verifies covered, all 10 pass.

**Will the run fit its time limit?** The workflow stops a job at 75 minutes, and the next run
builds cold: the cache is saved only from main, and every main run since November failed before
saving. On 16 December, cold, verify took 19.6 minutes on Windows and 9.3 on macOS up to the
taxiway test, so its build and lint were done. Here, the 80 test runs take 739 s in all (the
slowest two about 4 minutes each), and a cold release build of the app takes 161 s. So the
Windows job should need roughly 45 to 55 minutes, if WARP isn't much slower than lavapipe. No
change is proposed.

**The proposal** is to narrow the first skip to the adapters it's for, so lavapipe runs the 18 in
every cloud verify: `docs/design/m8-lavapipe-gpu-tests.md`, with its gates frozen in `40415e85`.
Its code is `56bcb1b5`, ahead of review; gates 1-6 pass there.

## The proposal: a `.gitattributes`

```
# Every checkout has LF line endings, Windows' too: some tests compare generated JSON with
# checked-in files byte for byte (docs/design/m8-cross-platform-tests.md).
* text=auto eol=lf
# Committed with CRLF, and kept as it is.
crates/vfs-ui/fonts/B612-OFL.txt -text
```

- **It changes no fixture and no test.** The five tests guard frozen legacy bytes and fixtures,
  which stay as they are. The attributes only decide how a checkout writes the files.
- **Linux and Mac checkouts don't change.** Measured: with the file present, `git add
  --renormalize .` stages nothing. The only file committed with CRLF, the font licence, is kept
  as it is.
- **A Windows checkout becomes byte-identical to Linux's.** Measured: with
  `core.autocrlf=true` and the attributes, all 887 tracked files have the same SHA-256 as a
  plain Linux checkout. So the five tests see what they see on Linux.
- **The Windows VM's scripts** (`scripts/cloud/windows-vm`) are LF in the repository today and
  stay so. The one batch file has four lines and no labels, so LF is safe in `cmd.exe`.
  PowerShell reads LF.

## Gates (frozen before code)

1. **No file renormalises:** with the committed `.gitattributes`, `git add --renormalize .` stages
   nothing.
2. **A Windows-style checkout matches Linux's:** a checkout of the commit with
   `core.autocrlf=true` has every tracked file byte-identical to a plain checkout (SHA-256 of all
   files).
3. **Without the attributes, the five fail:** the CRLF checkout above, already run. It shows the
   attributes are what makes gate 2 hold for these tests.
4. **The usual checks:** `cargo xtask verify` on Linux passes.
5. **On Windows itself:** the next by-hand run, on the user's word. It isn't part of landing.

Gates 1 and 2 need no build. Gate 2 stands in for running the five tests on the CRLF checkout
again: their inputs are byte-identical to Linux's, where they pass.

## As run (18 December)

The code is `ba64757a`, the five lines above and nothing else. The logs are in the cloud
session's `/home/user/vfs-gates/cross-platform-audit`.

| Gate | Result |
| --- | --- |
| 1. No file renormalises | Passes: `git add --renormalize .` with the file committed stages nothing, in the lane checkout and again in the verify worktree |
| 2. A Windows-style checkout matches Linux's | Passes: `ba64757a` checked out with `core.autocrlf=true` and plainly; all 889 tracked files have the same SHA-256. 694 text files are LF in both, and the font licence is CRLF in both |
| 3. Without the attributes, the five fail | Passes: the CRLF run above, on `d3296b6b`: 1,161 passed, 5 failed, 51 ignored, the five in the table |
| 4. `cargo xtask verify` on Linux | Passes on `ba64757a`: 80 results, 1,166 passed, 0 failed, 51 ignored |
| 5. On Windows itself | Not run. By hand, on the user's word |

