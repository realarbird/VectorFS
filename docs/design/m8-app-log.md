# M8: a log file in the packaged app

**Status: gates frozen before code (16 December, `bee8dd49`), then the code, as part 7's were
(see "As run"). It's the lead's. A small change to vfs-app (the logger's setup in `main`, a new
`log_file.rs`, and `locations::install()` taken from the local UI stack's identical lines). The
review request (bus `8cec42de`) first said no code before review. The gates are unchanged,
and the review covers the code too.**

## The problem

The app logs through `env_logger` to standard error, at `info` unless `RUST_LOG` says otherwise
(`main`). That's fine in a checkout, where it's started from a terminal. A packaged app is
opened from Finder, and macOS discards the standard error of an app opened that way. So a
packaged launch keeps no log. Only a panic leaves a file, the crash report (`crash.rs`).

That matters for the first-run check (`docs/m8-first-run.md`). If the user's first launch on a
fresh account fails, or an offline flight never starts, there's nothing to read afterwards. The
runbook's workaround is a second launch from Terminal, but the first launch can't be repeated
on that account. The same goes for any report from the user later: "it stopped loading" with
no log is hard to act on.

## What exists

- `crash::dir()`: the platform's folder for crash reports. That's `~/Library/Logs/VectorFS` on
  macOS, `%LOCALAPPDATA%\VectorFS\logs` on Windows and `~/.local/state/vectorfs` on Linux.
- `crash::write` names each report by its time, process id and a counter, opens it with
  `create_new`, and prunes to the newest 20 `crash-*.txt`.
- `locations::install()` tells a bundle or portable folder from a checkout. It reads only the
  executable's path and whether folders exist, and it logs nothing, so it can run before the
  logger starts.
- Since the data-status change (m8-data-status.md), the log is small. Elevation's per-tile
  failures are `debug`, and a missing source logs one line, then one a minute. A long online
  flight writes a few hundred lines.

## The change

**1. When.** In a packaged install (`Install::Bundle` or `Install::Portable`), every run writes
its log to a file as well as to standard error. A checkout builds the logger exactly as today.
That covers the cloud runs, the bench, the captures and CI.

**2. Where.** A new file each launch, in `crash::dir()`:
`vectorfs-<UTC yyyymmdd-hhmmss>-<pid>.log`, opened with `create_new` (a counter as
`crash::write` uses, if the name exists). One file per launch means two copies running at once
never share one.

**3. What.** The same lines as standard error, with the same filter (`RUST_LOG`, or `info`) and
format. A small writer sends each record to both standard error and the file. The file isn't
buffered, so a crash loses no line. Standard error loses its colors in a packaged app, which
nobody sees anyway.

**4. Kept.** After opening its own file, the launch prunes to the newest 10 `vectorfs-*.log`,
oldest first. Crash reports and every other file are left alone, as `crash.rs`'s prune leaves
logs alone.

**5. Bounded.** At most 32 MiB a launch. A record that would pass the limit isn't written to
the file. In its place goes one line: `log: 32 MiB reached; later lines go to standard error
only`. After that the file gets nothing. Standard error still gets every line. So 10 launches
keep at most 320 MiB, and a normal launch keeps a few hundred KiB.

**6. Never fatal.** If the folder can't be made, or the file can't be opened, the logger is
built as in a checkout, and its first line is a `warn!` naming the reason. A failed write to
the file later is ignored, and that record still reaches standard error.

**7. Said where.** The launch's first `info!` line names the file:
`log: writing to <path>`. `docs/install.md` adds the logs to "Where it keeps things" (they stay
on this Mac, like crash reports, and hold folder paths and the airports flown), and
`docs/m8-first-run.md` asks for the log files instead of the Terminal workaround.

## Gates (frozen before code)

1. **A checkout is unchanged.** A table test of the decision: `Checkout` gives no file;
   `Bundle` and `Portable` give `crash::dir()`. In a checkout the logger is built by the same
   call as today, so no line, format or filter changes.
2. **Both sinks get every line.** A unit test of the writer, with a `Vec` standing in for
   standard error and a file in a scratch folder: 1,000 records reach both, byte for byte the
   same, in order.
3. **Pruning.** A scratch folder with 12 old `vectorfs-*.log`, 3 `crash-*.txt` and one other
   file. After a launch's open and prune, the newest 10 logs remain (the new one among them),
   and the crash reports and the other file are untouched.
4. **The bound.** With the limit set to 4 KiB in the test: the file stops at or under the
   limit plus the one final line, which is there exactly once, and the `Vec` still has every
   record.
5. **Never fatal.** With the folder a read-only directory, or a path under a regular file: no
   file is made, the open returns the reason, the writer is the plain one, and records reach
   standard error.
6. **Two launches at once.** Two opens in the same second from the same process id, as
   `crash.rs`'s test does: two files, neither overwritten.
7. **The packaged tree.** On Linux, with `cargo xtask package`'s host tree and a scratch `HOME`:
   - `--smoke`: afterwards exactly one `vectorfs-*.log` is in `$HOME/.local/state/vectorfs`, and
     it holds the `log: writing to` line. (The headless smoke prints its result to standard
     output, not the log, and that's unchanged.)
   - `scripts/cloud/smoke-window.sh` with the tree's binary, under Xvfb: one more file, holding
     `log: writing to`, the `locations (Portable` line and the log's copy of the smoke-window
     line. Standard error held the same lines. The script still passes: it counts only
     `crash-*` files in that folder.
8. **The full verify** with no new failures, and `scripts/cloud/cross-check.sh` clean for
   Windows and macOS.

## Not in this change

- **The panic hook.** It keeps writing "crash report written to …" with `eprintln!`. Logging
  from the hook could deadlock if a panic happened inside the logger. The report's name already
  sorts by time beside the launch's log.
- **Windows' and macOS' own log viewers** (Console, the Event Log). The file is enough for the
  user to send.
- **A setting or a flag.** There's nothing to turn off. A checkout that wants a file can
  redirect standard error, as today.

## Questions for review

1. One file a launch, keeping 10, rather than one file that rolls over? One a launch makes
   "send me the log of the launch that failed" simple, and avoids two copies sharing a file.
2. 32 MiB a launch: enough headroom, and small enough? The data-status change made a normal
   launch a few hundred KiB.
3. Should a headless run in a packaged install (`--smoke`, the captures) write a file too, as
   proposed, or only a windowed one? Proposed: every run, since the rule is then one line and
   gate 7 can check it without a display.

## As run (16 December)

The code is `fe1f7507`: `log_file.rs` (`dir_for`, `open`, the prune and `Tee`), `start_logging`
in `main`, and `locations::install()`, line for line the local UI stack's, so the stack merges
it cleanly. The workspace's `chrono` has no clock, so the time comes from `SystemTime`, as
`crash.rs` takes it.

1. **Passes.** `only_a_packaged_install_writes_a_file`: a checkout gets none, a bundle and a
   portable folder get the crash folder, and no `HOME` gets none. In a checkout,
   `start_logging` calls `Builder::from_env(...).init()`, today's call.
2. **Passes.** `both_sinks_get_every_record`: 1,000 records, written as env_logger writes one
   (one `write_all`, then a flush; read in its 0.11.11 source), are byte for byte the same in
   the `Vec` and the file.
3. **Passes.** `pruning_keeps_the_newest_ten_and_nothing_else_is_touched`: of 12 older logs,
   the 3 oldest go, the new one stays, and the 3 crash reports and the other file are untouched.
4. **Passes.** `the_file_stops_at_its_limit`: at a 4 KiB limit, the file is whole records, then
   the final line once, within the limit plus that line. The `Vec` has all 1,000 records.
5. **Passes, for one of its two cases.** `a_folder_that_cannot_be_made_is_an_error_not_a_panic`
   takes the path under a regular file: `open` returns the error and makes nothing. The
   read-only folder isn't tested. The cloud runs as root, which writes into a read-only
   directory anyway, so that case can't fail here. The gate reads "or", and the fallback in
   `start_logging` is the same for any error.
6. **Passes.** `simultaneous_launches_get_their_own_files`: two opens in the same second with
   the same process id make two files, each with only its own text.
7. **Passes.** `cargo xtask package --out` built the tree outside the checkout, from the
   commit before `cargo fmt` rewrapped two lines (`3136aae3`; the code is otherwise the same).
   Each run had only an empty `HOME` and `PATH`:
   - `--smoke`: exit 0. One file, `vectorfs-20261216-042411-16491.log`, 399 bytes, holding
     `log: writing to …` and the two GPU lines. It's byte for byte the run's standard error.
     The smoke's result lines went to standard output, as before.
   - `scripts/cloud/smoke-window.sh`: exit 0, one smoke-window line, crash reports 0 before and
     0 after, 13.2 s to the line. One more file, 17 lines: line 1 `log: writing to …`, line 3
     `locations (Portable …)`, line 17 the smoke-window line. Standard error had the same 17.
8. **Passes.** The full verify of `fe1f7507` in a side worktree: 1,110 passed, 0 failed, 50
   ignored, exit 0. (The first run stopped at `cargo fmt --check` on two long lines; they were
   rewrapped, and nothing else changed.) `scripts/cloud/cross-check.sh`: clean for
   `x86_64-pc-windows-msvc` and `aarch64-apple-darwin`.
