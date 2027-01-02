# M8 part 7: the windowed smoke test

**Status: gates frozen before code (15 December, `58bbb559`), the code (`c6b6bcc0`), and all five
gates passed on Linux (15 December, "As run"). A change to vfs-app (a `--smoke-window` flag and
a small `smoke.rs`), a Linux script that runs it under Xvfb, and two CI steps that can't run until
Actions billing is fixed. For Antigravity's review.**

## What the plan asks

The M8 exit gate's Windows item (m8-plan.md, "The exit gate, made concrete"): on Windows with a
software GPU (WARP), the release build
- runs `vectorfs --smoke`, which renders offscreen and exits 0;
- starts windowed, reaches the home screen and quits cleanly.

The first exists: `ci.yml`'s native job runs `cargo run --locked -p vfs-app -- --smoke` on
`windows-latest` and `macos-latest`, though in the dev profile rather than release. The second
has no command at all. A person would have to open the app, look, and close it.

## What exists to build on

Measured on the cloud VM (15 December), with the lane's release build and no code change:
- `Xvfb` and `xvfb-run` are installed. With `libxkbcommon-x11-0` added, `vectorfs --ui` opens
  its window under Xvfb on lavapipe ("GPU: llvmpipe ... (Vulkan, Cpu)").
- It places the KJAC kit about 10 s after launch, and the window draws the flight. There's a
  screenshot from `import -window root`.
- With no sound device, it logs "no sound" and carries on.
- SIGINT ends it within a second. That's the default signal action, not the app quitting: no
  exit path runs.

So the windowed path works on a software GPU without a desktop. What's missing is a way for the
app to say "I got to the screen" and then leave by its own quit path, with an exit code a job can
read.

## The change

### `--smoke-window`

`vectorfs --smoke-window` is a normal windowed `--ui` launch with three additions:
1. **It counts frames.** After each frame the presenter presents with the product UI in it, the
   app counts one. The UI's screen at that moment is the screen it opened on.
   - Today, before UI step 2, that's whatever `--ui` opens on.
   - After UI step 2, it's `initial_ui_screen`'s choice: First Run on a fresh profile.
   - So "the home screen" is the screen the UI opens on, whatever later notes make it. The smoke
     doesn't name one.
2. **After the third such frame, it quits** through the same `event_loop.exit()` that the
   window's close and Quit to Desktop use. It logs one line at info level, and prints it to
   stdout:
   `smoke-window: <screen> drawn in 3 frames, 12.4 s after launch; quitting`.
   `main` then returns `Ok` and the process exits 0. Every drop runs on the way out, as when a
   person closes the window.
3. **A watchdog thread** gives each stage a time limit and ends the process with its own code
   if one runs over. A hung GPU, a stuck event loop or a blocking drop can't turn into a job
   that sits until CI's 75-minute timeout. The limits:
   - **300 s from launch to the third frame**, or it exits 2 with "smoke-window: no frame of
     the UI within 300 s". lavapipe takes about 10 s. The rest is room for WARP compiling
     shaders on a slow runner.
   - **20 s from the quit request to the process ending**, or it exits 3 with "smoke-window:
     still running 20 s after quitting".

`--smoke-window` implies `--ui`, since the dev path has no screen to reach. It takes no other
flag's place, and any other flag still applies. Without a display, the launch fails as it does
today: `main` returns the window error and exits 1.

Settings: once part 3 step 2 lands, `--ui` reads and saves `<config>/settings.json`. The smoke
does too, so the Linux script points `VFS_CONFIG` at an empty temporary folder, and a CI runner's
profile is fresh anyway. The smoke doesn't mark the first run completed, because nothing on the
First Run screen is pressed.

### The pure part, `smoke.rs`

The counting and the limits are one small state type, tested without a window:

```rust
pub struct Smoke { launched: Instant, frames: u32, quit_at: Option<Instant> }
impl Smoke {
    /// A frame with the UI was presented. True once: when the third one is, which asks to quit.
    pub fn presented(&mut self, now: Instant) -> bool;
    /// The watchdog's verdict at `now`: `None` while within the limits, or the exit code and
    /// message for the stage that ran over.
    pub fn overdue(&self, now: Instant) -> Option<(i32, String)>;
}
```

The watchdog thread holds the `Smoke` behind a mutex and checks `overdue` every 250 ms, calling
`std::process::exit` on a verdict. It never touches the window or the GPU.

### The Linux script

`scripts/cloud/smoke-window.sh [BINARY]` runs the release build's `--smoke-window` under
`xvfb-run`. It defaults to the claude target's release binary, and uses a temporary
`VFS_CONFIG`. Agents can then run the windowed check here, as cross-check.sh stands in for
Windows linting. It's evidence, not the Windows gate.

### CI

In `ci.yml`'s native job, on both `windows-latest` and `macos-latest`:
- `cargo build --release --locked -p vfs-app`, then the existing smoke as
  `target/release/vectorfs --smoke` (the plan says the release build);
- then `target/release/vectorfs --smoke-window`.

The job can't run until Actions billing is fixed (no job has started since 5 November). The
steps are written now so the first run after that checks the gate. Until then, the cross-check
and the Linux script are the evidence.

## Gates (frozen before code)

1. **`Smoke`'s rules** (unit tests in `smoke.rs`, times given directly):
   - (a) `presented` is false for the first and second frames, and true for the third. It's
     false for every frame after that, so there's one quit request.
   - (b) `overdue` is `None` at launch + 299 s with fewer than three frames, and `(2, ...)` at
     launch + 300 s.
   - (c) After the quit request at time q = launch + 10 s, `overdue` is `None` at q + 19 s and
     `(3, ...)` at q + 20 s.
   - (d) Once quit is requested, the launch limit no longer applies. With q = launch + 290 s,
     `overdue` is `None` at launch + 305 s, past the 300 s limit, since q + 20 s hasn't come.
2. **The Linux run.** `scripts/cloud/smoke-window.sh` on the lane's release build, three times
   in a row. Each run:
   - exits 0;
   - prints the `smoke-window:` line once, naming the screen, the frames and the time;
   - writes no crash report: the crash folder's file count is the same before and after.
   Record each run's time to the line, and from the line to the exit.
3. **The failures are caught** (each run once, recorded, then reverted):
   - M1: `presented` never returns true. The run must exit 2 within 300 s + 5 s.
   - M2: `main` sleeps forever after `run_app` returns, as a drop that blocks would. The run
     must exit 3 within 20 s + 5 s of the line.
   - No display (`DISPLAY` unset, no `xvfb-run`): the run must exit non-zero within 30 s,
     without hanging. This is a run, not a mutation.
4. **The rest is unchanged.** The existing vfs-app tests pass unchanged, and a launch without
   `--smoke-window` draws as before. Its window code changes only by the counting, which is
   behind the flag.
5. **Verify and the cross-check** are clean on the code commit. `ci.yml` parses: GitHub's
   `actionlint` isn't installed, so `python3 -c "import yaml"` loads it, and the two new steps
   are read in review.

## Not in this change

- **A Windows run.** That waits on Actions billing or a lent Windows machine (plan part 7).
  When there is one, also read what the ground's pictures take under DX12 (`m8-ground-pictures.md`, GP4).
- **Pressing anything on the First Run screen**, or flying. The smoke reaches the screen and
  leaves. A deeper scripted launch can follow once UI step 2 and part 3 step 2 have landed.
- **Comparing the screen's pixels.** The UI captures (`ui.rs`'s capture test) already check
  what each screen draws. The smoke checks that the windowed app gets there and back out.

## As run (15 December)

On the code commit `c6b6bcc0`, on the cloud VM: the release build, Xvfb, and lavapipe.

1. **Gate 1 passes.** `smoke.rs`'s four tests (a) to (d) pass.
2. **Gate 2 passes.** `scripts/cloud/smoke-window.sh`, three runs in a row:

   | Run | Exit | Line | To the line | Line to exit | Crash reports |
   | --- | --- | --- | --- | --- | --- |
   | 1 | 0 | once: "InFlight drawn in 3 frames, 3.4 s after launch" | 3.5 s | 0.2 s | 1 before, 1 after |
   | 2 | 0 | once, 3.2 s | 3.3 s | 0.2 s | 1, 1 |
   | 3 | 0 | once, 3.3 s | 3.4 s | 0.2 s | 1, 1 |

   - The one crash report predates the runs: the first try, before `libxkbcommon-x11-0` was
     installed.
   - On the lane, `--ui` opens on InFlight. After UI step 2 a fresh profile opens on First Run,
     and the line will name it.
   - The script, not the app, failed two earlier sets, so the table is the third. The first set
     counted the log's copy of the line as well as stdout's. The second counted M2's
     "still running 20 s after quitting", which also ends in "quitting". Both times the app did
     what the gate asks (exit 0, the line printed once). The script now counts only stdout's
     "drawn in ...; quitting" line.
3. **Gate 3 passes.** Each mutant was built, kept as its own binary, and the source restored
   before the next step.
   - **M1** (`presented` never true): exit 2 after 301 s, "smoke-window: no frame of the UI
     within 300 s". The bound is 305 s.
   - **M2** (`main` sleeps after `run_app`): the line at 2.2 s, then exit 3 20.2 s later,
     "smoke-window: still running 20 s after quitting". The bound is 25 s.
   - **No display:** exit 1 at once, with winit's "neither WAYLAND_DISPLAY nor WAYLAND_SOCKET nor
     DISPLAY is set".
4. **Gate 4 holds** by construction, and verify (below) runs the existing tests. Without the
   flag, `Shell::smoke` is `None`, so the counting and the quit never run. The only other change
   is that `--smoke-window` also turns on `ui`.
5. **Gate 5 passes.** `cargo xtask verify` on `c6b6bcc0` exited 0 in 770 s: 1101 passed (the
   lane's 1097 and gate 1's four), 0 failed, 50 ignored. `scripts/cloud/cross-check.sh` is clean
   for both targets. `ci.yml` loads with `yaml.safe_load`, and the native job's last two steps
   are:
   - `cargo run --release --locked -p vfs-app -- --smoke`;
   - `cargo run --release --locked -p vfs-app -- --smoke-window`.

## Follow-up: a fresh `HOME` (19 December, before code)

Found while retiring the web build (m8-web-retire.md, "As run", gate 5): `smoke-window.sh` exits
1, with no output and nothing launched, when `$HOME/.local/state/vectorfs` doesn't exist. It
counts crash reports with `find` in that folder under `set -euo pipefail`. On a missing folder
`find` fails, so the count's command substitution fails and `set -e` ends the script. The app
makes the folder itself (crash.rs), so the script only works once something else has run the
app.

**The change.** `count_crashes` prints 0 when the folder doesn't exist, and runs `find` as now
when it does, so an unreadable folder still stops the script. Nothing else in the script
changes. A new test, `scripts/cloud/tests/test_smoke_window.py`, runs the script against a fake
`xvfb-run` and a fake app, in a temporary `HOME`. The fake `xvfb-run` drops its own options and
runs the rest; the fake app prints, exits and writes what each case asks. The agent-tools
workflow already runs every test in that folder. The test skips off Linux (the script uses GNU
`date`).

**Checks, frozen here:**
1. **The cases.** Each runs the script and checks its exit code:
   - (a) no state folder, the line once, exit 0: the script exits 0;
   - (b) the folder there, the line once, exit 0: 0;
   - (c) the line twice: 1;
   - (d) the app writes a new `crash-*` report, with the folder there before: 1;
   - (e) the same with no folder before, so the app makes it: 1;
   - (f) the app exits 7: 7;
   - (g) the app exits 0 without the line: 1.
2. **The test catches the bug and the fix's mistake.** With the change undone, (a) fails and the
   rest pass. With `count_crashes` always printing 0, (d) and (e) fail. Each is a throwaway,
   undone afterwards.
3. **The folder's tests pass:** `python3 -m unittest discover -s scripts/cloud/tests`, and
   `bash -n` on the script.
4. **A real run:** the release build of the lane's head, with `HOME` a new empty folder: exit 0,
   the line once, crash reports 0 before and 0 after.
5. **Scope:** only `scripts/cloud/smoke-window.sh` and the new test change.

### As run (19 December)

On the code commit `c1253cf0`, on the cloud VM.

1. **Check 1 passes.** All seven cases, (a) to (g), give the exit codes listed.
2. **Check 2 catches both, though not only with the case predicted.**
   - **The change undone:** (a), (e) and (f) fail, and the rest pass. The note predicted (a)
     alone. (e) and (f) also start with no state folder, so the old script exits 1 before
     launching in them too, which is the bug the check is for. (c) and (g) pass only because
     they expect exit 1, which the old script gives for the wrong reason. Once the change is in,
     they test the line count.
   - **`count_crashes` always printing 0:** (d) and (e) fail, as predicted.

   Each was a throwaway: the script's SHA-256 before and after is the same, `2a853106…`.
3. **Check 3 passes.** `python3 -m unittest discover -s scripts/cloud/tests`: 22 tests, OK. `bash
   -n` on the script, and on the three the agent-tools workflow checks: no errors.
4. **Check 4 passes.** The release build of `c1253cf0`, run with `HOME` a new empty folder: exit
   0, "FirstRun drawn in 3 frames, 7.0 s after launch", one line, crash reports 0 before and 0
   after, 0.1 s from the line to the exit.
5. **Check 5 holds:** the code commit changes `scripts/cloud/smoke-window.sh` (5 lines) and adds
   the test, nothing else.

**A correction to the note above.** It says the app makes the folder itself. It does, but
only to write a crash report or, in a packaged install, its log (log_file.rs). Run from a
checkout without crashing, it never makes it. So, on a fresh `HOME` in a checkout, the old
script failed every time, not only before the app's first run. Check 4's run shows this: the
folder still didn't exist after the run.
