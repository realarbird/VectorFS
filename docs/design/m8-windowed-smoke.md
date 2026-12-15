# M8 part 7: the windowed smoke test

**Status: gates frozen before code (15 December). A change to vfs-app (a `--smoke-window` flag
and a small `smoke.rs`), a Linux script that runs it under Xvfb, and two CI steps that can't run
until Actions billing is fixed. For Antigravity's review.**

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
- **Pressing anything on the First Run screen**, or flying. The smoke reaches the screen and
  leaves. A deeper scripted launch can follow once UI step 2 and part 3 step 2 have landed.
- **Comparing the screen's pixels.** The UI captures (`ui.rs`'s capture test) already check
  what each screen draws. The smoke checks that the windowed app gets there and back out.
