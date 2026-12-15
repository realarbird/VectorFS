# M8: the product UI by default in a packaged app

**Status: the user chose (A), the proposal below, on 15 December (15:15 UTC).** Its gates were
frozen before code, and it's with Antigravity for review (bus a4a14375). It's the lead's. The code
is built on settings step 2, so it lands after that, and only once Antigravity approves.

## Why

The product UI is opt-in: only `--ui` (or `--smoke-window`) turns it on. A Mac user opens
`VectorFS.app` from Finder, and Finder passes no flags. So the packaged app today opens the
developer window:
- no first-run screen;
- no hangar, world map or sheets;
- no settings kept, because settings are read and saved only under `--ui` (m8-settings.md,
  "Only under `--ui`").

So two items of the M8 exit gate can't pass in the bundle:
- 4, "the UI's settings, controls calibration and last flight survive a quit and relaunch";
- 6, "nothing asks again for what the first run settled".

## The proposal

**On by default where the app is installed, off in a checkout.**
- In a **bundle** (`VectorFS.app`) or a **portable folder** (part 2's Linux and Windows trees),
  the product UI is on unless `--no-ui` is given.
- In a **checkout**, nothing changes: the UI is on only with `--ui`. The bench, the captures,
  the golden traces and every developer workflow keep today's window.
- **Headless runs are never windowed.** That's `--smoke`, `--capture-sky`, `--capture-terrain`,
  `--capture-airport`, `--bench-suite` and `--capture-flight`, the same six that never keep
  settings (m8-settings.md, gate 9). In a bundle they run as today.
- **The flags.** `--ui` still turns the UI on anywhere. `--no-ui` turns the packaged default
  off. If both are given, `--ui` wins, as the explicit request for the UI.
- `--dev` still adds the developer overlay under the UI (UI step 1).

**Settings follow the UI.** `keeps_settings` uses the same decision. So in a bundle with no
flags, settings are kept in the config folder: `~/Library/Application Support/VectorFS` on a
Mac. In a checkout, they're kept only under `--ui` with `VFS_CONFIG`, as today.

**How the app knows.** Part 1 already works out the install kind from the executable's path
(`locations::Install`), and the `locations` log line names it. It's computed once. The decision
is a pure function of it and the arguments:

```rust
fn ui_on(install: &Install, args: &[String]) -> bool
```

It's logged once at launch, for example: "ui: on (the packaged default)", "ui: on (--ui)",
"ui: off (a checkout)" or "ui: off (--no-ui)".

## The other choices, for the user

- **(B) On everywhere,** a checkout included, with `--no-ui` for the developer window. That
  changes every developer workflow at once. The captures and the bench aren't affected, since
  they're headless.
- **(C) Leave it opt-in.** Then exit gates 4 and 6 can't pass in the bundle until the UI is the
  default. The user would test the bundle from Terminal with `--ui`, which the exit gate's
  "no Terminal" rules out.

The lead recommended the proposal above, (A), and the user chose it.

## Gates, frozen before code

1. **The decision.** A table test of `ui_on` over:
   - each install kind (bundle, portable, checkout);
   - no flags, `--ui`, `--no-ui`, both, `--smoke-window`, `--dev`, and each of the six headless
     flags.

   The expected values are the rules above: on in a bundle or portable folder with no flags;
   off in a checkout with none; `--ui` wins over `--no-ui`; each headless flag gives off.
2. **Settings follow it.** Settings gate 9's test is restated over the same table:
   `keeps_settings` is `ui_on` and not headless. Its existing cases keep their expected values,
   since they're all a checkout.
3. **In a checkout, nothing changes.**
   - UI step 1's gate 8.3 key invariant still passes. Without `--ui`, every flight key reaches
     `flight_key` as today.
   - The full verify passes.
4. **On Linux, with part 2's portable tree**, under Xvfb, with a fresh temporary `HOME`:
   - (a) With no flags for 30 s, then SIGTERM, the tree's `vectorfs` logs "ui: on (the
     packaged default)". The same binary run from the checkout logs "ui: off (a checkout)".
   - (b) With `--smoke-window`, it exits 0 with "FirstRun drawn". Nothing is written outside
     the config folder (`HOME/.config/vectorfs`), `HOME/.cache/vectorfs` and lavapipe's shader
     cache: part 2's gate 2 rule, with the config folder added.
   - (c) The same, with settings step 2's version 1 fixture as `settings.json` in that config
     folder: it exits 0 with "InFlight drawn", since the fixture's first run is completed.
5. **Hygiene.** fmt, clippy with `-D warnings`, the full verify, and the cross-check on Windows
   and macOS.
6. **The user's check on the Mac** (exit gates 4 and 6, with the bundle): the first launch shows
   the first-run screen. After it's finished and the app quits, the next launch doesn't show it
   again: it opens in flight at the last flight's airport and runway, with the settings as they
   were left.

## What it changes for the user

- `docs/install.md` says what the first launch shows, and where settings are kept.
- The developer panel isn't built unless `--dev` is given (UI step 1's quarantine). The window
  title keeps its readout until the product sign-off removes it (m8-ui-app-wiring.md).

## Not in this note

- Removing the developer window from a checkout (choice B), or retiring it.
- Windows' installer (part 7).

## As run (15 December)

The code is local commit `057f1b50`, with the install guide's change in `4d32404e`. Both are on
branch `claude-local/ui-default` in `/home/user/vfs-m7`, on settings step 2 (`5bf63e39`). They're
pushed after UI step 2 and settings step 2 are on the lane, since Antigravity can't fetch a
local commit.

**What it does.**
- `ui_decision(install, args)` in main.rs returns the rule's answer and its reason, for the log
  line.
- `Start::from_args` takes the install, and `keeps_settings` is the same decision.
  - A headless run is off in the decision itself, so `keeps_settings` needs no check of its
    own. A second one would be a check no test could tell apart.
- `locations::install()` works the install out once, and `locations::get()` uses it.

**Gates 1 and 2.** The table test runs the three install kinds over each listed line:
- no flags; `--ui`; `--no-ui`; both, in either order; `--smoke-window`; `--dev`; `--dev --no-ui`;
- a flight flag;
- each of the six headless flags, with and without `--ui`.

It checks the reason strings too. Gate 2 checks `keeps_settings` over the same table. Settings
gate 9's own cases are unchanged, run as a checkout. Four mutations were each caught, and the
file was restored byte for byte:
- `--no-ui` checked before `--ui`;
- a portable folder treated as a checkout;
- the headless rule removed;
- `keeps_settings` with a rule of its own (the old `--ui`-only rule, packaged or not).

**Gate 3.** UI step 1's gate 8.3 tests pass in the verify below, and a checkout logs "ui: off
(a checkout)".

**Gate 4,** the Linux tree from `cargo xtask package` at `057f1b50`, copied outside the
checkout.
- Each run was under Xvfb and `env -i`, with a fresh `HOME`, `PATH` and the display alone.
- (a) With no flags for 30 s, then SIGTERM:
  - the tree's `vectorfs` logged "ui: on (the packaged default)", with locations `Portable`;
  - the same release build run from the checkout logged "ui: off (a checkout)", with locations
    `Checkout`.
- (b) `--smoke-window`, under `strace -f -e trace=%file`: exit 0, "FirstRun drawn in 3 frames,
  13.2 s after launch". Of 909 paths created or opened for writing:
  - 470 were under `HOME/.cache/vectorfs` and 438 under lavapipe's
    `HOME/.cache/mesa_shader_cache`;
  - one other: lavapipe's `mkdir` of `HOME/.cache` itself (mode 0700), the parent of both;
  - none in the config folder: the first run wasn't finished, so nothing changed and nothing
    was saved;
  - none inside the tree, and no path under the checkout or the storage root was looked at.
- (c) The same with settings step 2's version 1 fixture as `HOME/.config/vectorfs/settings.json`:
  exit 0, "InFlight drawn in 3 frames, 12.5 s after launch".
  - The fixture's KBOS 22R runway-ready start fell back to final, with the warning (residual
    11.67).
  - The file was saved with `last_start_state` `final_approach`.
  - Of 857 paths written, 2 were in the config folder, and the rest were in the two caches and
    `HOME/.cache` as in (b).
- strace splits a call across two lines when threads interleave. The counts above join them.

**Gate 5.**
- fmt and clippy with `-D warnings` are clean.
- `cargo xtask verify` on `057f1b50` exited 0 in 1260 s: 1120 passed, 0 failed, 50 ignored.
- The cross-check is clean on Windows and macOS, in 167 s.

**Gate 6** is the user's, on the Mac, once it lands.
