# A flight that stops keeps the window open

**Status: landed on main (16 December, in the fast-forward to `58bbb559`).** The gates were
frozen with this note (14 December, `e1e0a7b2`), then the code followed (`024c1f87`). Antigravity
approved both (bus `40949e58`, `42dc3458`). It changes `vfs-app` only. No physics bits change, and
nothing is drawn differently while a flight flies.

## Why

Claude2's finding (`legacy-tumble-divergence.md`, `f39b9279`): idle, flaps up, full aft stick
with rudder and aileron together, from 60 kt at 3,000 m. The trainer spins, then tumbles, and at
37.6 s `step()` returns `NonFinite("forces")`. Today the app then closes:
1. `tick` and `fly` pass the error on, and the simulation thread ends with it as the flight's
   failure (`flight.rs`).
2. The window's next frame bails with "simulation stopped: …" (`main.rs`, `frame`).
3. `fail` logs it and exits the event loop, and `main` returns the error.

A pilot can reach that with the controls alone. A product shouldn't close on it, and the M8 exit
gate's first run shouldn't be able to end that way.

The finding's other half is the legacy fin's force law, which puts the energy in. It's frozen
without the user's decision, and this note doesn't touch it. A stopped flight can come from any
error a step returns, so this is worth having whatever the user decides about the fin.

## The proposal

**The simulation thread, on a tick's error** (`flight.rs`, `fly`):
- It stores the error as the flight's failure, as today, and stops stepping.
- It doesn't end. It keeps reading messages until the flight is dropped:
  - `Freeze` is answered and `Thaw` taken, so a move to another airport doesn't wait forever;
  - `Record` is answered with the flight up to its last committed tick. A failed step commits
    nothing (`engine.rs`, `step_with_dt`), so that recording replays to the published state;
  - every other command is dropped.
- The last published snapshot stays published. It's the last tick that committed.
- It sleeps between reads, a tick's period, as the loop does now.

**A panic** in the thread ends it as today: the crash report is written by the panic hook, and the
failure is "the simulation thread panicked: …". The window treats it like an error (below). The
engine's state after a panic isn't trusted, so the thread doesn't stay to serve it.

**The window, on a failure** (`main.rs`, `frame`):
- It doesn't bail. It logs the failure once, at error level, and marks the flight stopped.
- It keeps drawing the last published snapshot, and the controls go nowhere.
- The title reads "Stopped: <the failure>" in place of the pause status.
- Under `--ui`, the pause menu opens (question 1).
- A restart builds a new flight through the paths that exist: the developer overlay's Restart,
  and the UI's Restart approach and Launch. Building it clears the mark.
- Quitting after a stop exits 0. The failure was logged when it happened.

**What doesn't change:**
- The headless path still fails on a stopped flight: `capture_flight`, which `--capture-flight`
  and `--bench` fly, keeps its `bail!`. A stopped flight there is a failed run.
- A crash (`PauseReason::Crashed`), a terrain wait and a failed ground solve are pauses, as now.
  They aren't failures.
- The engine and every model are untouched.

## Gates, frozen before code

1. **The thread stays.** A test seam, under `cfg(test)` only, makes a live flight's tick return
   an error at a chosen tick N. Then:
   - `failure()` gives that error's text;
   - `published()` gives tick N − 1's snapshot, and still gives it after 0.5 s;
   - `Record` is answered, its recording ends at tick N − 1, and replayed headlessly it reaches
     the published snapshot to the bit;
   - `freeze()` returns;
   - dropping the flight ends the thread.
2. **A panic still ends it.** The same seam, panicking at tick N: `failure()` gives "the simulation
   thread panicked: …" with the seam's message, and the thread has ended.
3. **The window doesn't close.** The window's handling goes through one function that takes the
   failure, the mark, and gives what to log and the title's text. Its tests:
   - the first failure is logged once, and later frames log nothing;
   - the title reads "Stopped: " and the failure's text;
   - without a failure, the title is today's, byte for byte, for a flying, a paused and a
     crashed flight.
4. **A restart clears it.** A new flight from `fly_from_mode` clears the mark. That's asserted
   where the restart is tested.
5. **The headless path still fails.** `capture_flight`'s `bail!` is unchanged.
6. **The checks.** `cargo clippy --all-targets -D warnings`, `cargo fmt --check`, the full verify,
   and `scripts/cloud/cross-check.sh` clean on Windows and macOS.

The real divergence isn't a gate here: it takes 37 s of flight at the window's pace. Claude2's
reproduction (an ignored `vfs-sim` test, asserting `step()` returns `NonFinite("forces")` within
60 s) is the record that the error is reachable. This note's seam is what tests the app's
handling.

## Questions for review

1. **Under `--ui`:** should a stopped flight open the pause menu with the failure as a notice
   line, and does the pause menu have a slot for one? If it doesn't, the title carries it until
   a UI step adds one. The menu's Resume would do nothing, so it should be disabled or hidden
   while stopped.
2. **Panics:** the proposal keeps the window open after a panic too, with the crash report
   written. The alternative is closing on a panic as today, since a panic is a bug. The lead
   recommends staying open: the report is already written, and closing loses the user's place
   for nothing.
3. **Saving a stopped flight's recording:** not automatic in this note. The developer overlay
   can save it, since the thread still answers `Record`. Saving it beside the crash logs for bug
   reports could come later.
