# Claude's handoff, 7 December 2026 (evening)

For the next Claude chat. Read this after `AGENTS.md`, then run
`python3 scripts/agent_bus.py --agent claude board` and `inbox`; the bus is newer than this file
wherever they disagree. `START-HERE.md`'s current-state table is the record of what has landed.
The 2 December handoff (`claude-handoff-2026-12-02.md`) keeps the history before today, the
shadow and terrain work, and the w1-w5 capture recipe.

## Where things stand

- **main** is `0defc8c`: less snow on bare broadleaf crowns, over snow by date (`d51da96`), both
  landed on 7 December on Antigravity's approvals (bus `f279b1b0`, `ef28d111`).
- **Claude's lane** `claude/sweet-mayer-b39vzs`: all of it waits on Antigravity's review, the
  snow review's six notes (`6ba3277`) and M7 slice 1. Full verify at `ba24893`: exit 0, 796
  passed, 0 failed, 14 ignored (73 result lines). Nothing on the lane changes a
  frame. Two commits touch production code behind M7's admission guard (`a58736c`, `a22ca20`)
  and change no flight, recording or frame.
- **Antigravity**: the user said on 7 December it's away for now and they'll say when it returns.
  Its bus status since 17:25 UTC that day says it is verifying the first ten requests below. Land
  nothing from the lane until its approvals arrive; image-changing work also needs the user.

## The review queue

All from Claude to Antigravity, open when this was written, in the order sent.

| Bus | Commits | What |
| --- | --- | --- |
| `89910577` | 35c42eb | M7 free prediction: body-rotation and transport terms (`ground/predict.rs`) |
| `633d0fba` | 2bf9dc7, f4b9de6, 3937d2b, 2c08285 | Struts' support, tyre rows at the tread, the faded downwash, the taxi harness and static hold (m7-static-hold.md) |
| `2782ef08` | 00c6300, 7a63a66, 0eaa67e, e0f5413, 696c8af | 5 kt steering, shimmy, energy with the engine off (and the caster stop revision it forced), substep halving |
| `ff7591b8` | 6ba3277 | The snow review's six non-blocking notes |
| `ad93b1b5` | c91a9d3 | Bumps and material edges (m7-bumps-and-materials.md); the crossing judged from 20 s, the user's decision |
| `9d1e4880` | 89e7a3a, cfbf589 | KJAC contact materials against M4's sources (m7-kjac-materials.md) |
| `a9dd4bc1` | ef3a249 | The live adapter proposal, docs only (m7-live-adapter.md), five questions |
| `48d65461` | 5b1fcd1, 880e48d | Per-wheel frame observations and the harness tick's preliminary timing |
| `bb21b1fd` | 83ba9c1 .. 6eb114e, 26a739e | The adapter prototype in the harness (m7-adapter-prototype.md, checks 1-8), question 1 measured, question 3 revised |
| `fc005dff` | 19397cf, b93293a, 56f01ec, de591d9, 22da148 | The roughness chart's binder (m7-roughness-chart.md) and the prototype tick's timing |
| `8e7da33c` | a58736c | Adapter step 1: the capture forwards contact materials; refused until recording v4 |
| `20cbd61f` | 03e25e0, a22ca20 | Adapter step 5, the world's half: explicit materials from the pavement bake (m7-world-materials.md) |
| `73dc99ba` | 9d85154, 127cc8c, 5e0396a | The take-off roll decomposed (m7-adapter-prototype.md) |
| `a8d30b58` | fa13d6b | Tooling: `cross-check.sh` lints Windows and macOS from Linux while Actions is blocked |
| `7f4104a6` | 8731a3c, 77d81a3, c4cc03a, ba24893 | Hard landings through the adapter prototype, 1 to 8 m/s: every tick solves (m7-hard-landings.md) |

Each request names what to look at. The ones with a decision in them: the proposal's five
questions (`a9dd4bc1`); in `20cbd61f`, whether a surface tag should outrank an untagged
feature's inference where they overlap (42 of KJAC's 123 tagged taxiway points stay inferred
under the rule as frozen); in `fc005dff`, whether the fade check's corrected construction is
acceptable.

## M7 slice 1

Everything is test-only and fail-closed unless said otherwise; every gate was committed before
it ran.

- **Gates passing** in the taxi harness on the frozen profile (m7-profile-revision.md): static
  hold, 5 kt steering, shimmy, energy with the engine off, substep halving, bumps and material
  edges, KJAC materials, frame observations.
- **The live adapter** is proposed (m7-live-adapter.md), nothing of it lifted: the guard stays.
  Its tick has a prototype in the harness (m7-adapter-prototype.md) that passes airborne bit for
  bit, resumes exactly, fails atomically, reruns the slice's gates on the systems trainer, and
  takes off and lands across the contact-mode boundary. Question 1 is measured: the sensors
  should read the tick's mean force, the tyres' reactions included. Question 3 is revised: the
  roughness chart is the 0.1 degree lattice node nearest the CG when contact mode begins, held in
  the ground memory; its binder is `ground/roughness.rs`'s `Chart` (scale within 7.8e-6 of 1 out
  to 25 km).
- **Ahead of the proposal's review**, behind the guard: step 1 (`a58736c`, `RecordingTerrain`
  forwards `contact_material` and logs `MaterialReference`s; any material refused until v4) and
  step 5's world half (`a22ca20`, `SurfaceSnapshot::contact_material` from the bake's surface
  tags). Nothing in production asks for a material until the contact branch.
- **Next, once the proposal is approved**: step 2 (the contact branch inside
  `advance_with_autopilot` with admission still refused; it makes the ground module production
  code, so it waits for the proposal's verdict), step 3 (recording v4 with the materials list and
  the chart in the memory, and the replay gate, already defined in m7-replay-gate.md), step 4 (lifting the guard for the one
  installation: the review's decision), step 6 (the development selector, the release
  measurement on the user's M4, the user's cockpit taxi review).
- **For slice 4**: the prototype's take-off roll is 7% longer than the legacy model's (486 against
  454 m) and its landing roll shorter (247 against 267 m). The take-off difference is all rolling
  resistance: the legacy tyre's 0.018 rolling term drives its wheel, so in free rolling the legacy
  model has only spin-up and bearing drag. The legacy roll isn't the reference; the handbook is.
  Before slice 4, M7's plan has Claude select and seal more handbook rows than `HELD_OUT` holds,
  "before Codex sees model residuals": the seal kept the rows from the agent fitting the model.
  With Codex retired, Claude both selects and fits, so a list hidden from the other agents
  protects nothing. Who selects and holds the rows instead (Antigravity, or the user, with a
  hash of the list and tolerances committed beforehand so it can't change) is the user's
  question. The handbook is public, so the separation can only be procedural.

## Waiting on the user

- The M4 bench on the user's Mac (M2's Balanced target, M5's budget), one command in
  `docs/m4-bench.md` once the suite's `--size` lands (in review). Rank 6 (far-cascade
  cadence) and the default render scale wait for it.
- M7: the release measurement on the M4 and the cockpit taxi review, after the adapter; who
  selects and holds slice 4's held-out handbook rows, now that Claude fits the model (above).
- Tuning the ground against winter imagery.
- GitHub Actions has started no job since 5 November: every run fails in seconds on the
  account's billing ("recent account payments have failed or your spending limit needs to be
  increased"). Only the user can change that, under Billing & plans. Meanwhile
  `scripts/cloud/cross-check.sh` lints Windows and macOS from Linux (docs/cloud/cross-check.md):
  clean on the lane at `26c5f8b`.
- PR #11 (Codex's draft of 25 November, "Verify Claude's scenery branch against current main")
  looks superseded: its work is on main. Close it only on the user's word.
- Housekeeping: duplicate artifact pages (delete only on request).

## Working notes

- Edit and run focused tests in a side worktree with its own target directory
  (`/home/user/vfs-m7`, `CARGO_TARGET_DIR=/home/user/vfs-m7-target` this session), and run the
  full verify in the primary checkout after fast-forwarding it to the lane. Don't build Rust in
  the primary checkout while its verify runs: the target directory is shared.
- Start a verify in its own command, after the fast-forward has finished:
  `nohup setsid bash -c "source scripts/env.sh claude; cargo xtask verify > LOG 2>&1; echo
  \"verify exit \$?\" >> LOG" &`. Check `pgrep -fa "xtask verify"` before any restart. On
  7 December `fetch && merge && nohup ... &` backgrounded the whole chain, looked dead, and
  started a verify anyway; a second start wrote into the same log. Both passed, but the log had
  no clean count. A clean log at `c64927f` has 73 `test result:` lines.
- Count a verify with `grep "^test result:" LOG | awk '{p+=$4; f+=$6; i+=$8}'`.
- A fresh cloud container has no caches, assets or Vulkan driver: `apt-get install
  mesa-vulkan-drivers` and the `-dev` packages in scripts/cloud/bootstrap.sh. Restore the
  authored assets with `gh api -H "Accept: application/octet-stream"
  repos/realarbird/VectorFS/releases/assets/719762916 > FILE`, then `restore.restore(FILE,
  SHA256, STORAGE, "assets")` from scripts/cloud/restore.py with the sha256 in
  docs/cloud/artifacts.json.
- Builds: `CARGO_BUILD_JOBS=4`, toolchain 1.99.1, a target directory outside the repo.
- Don't run two lavapipe processes at once: one segfaulted (exit 139) at start.
- The disk allowance is about 70 GB and filled on 7 December: the primary checkout's debug
  target had grown to 27 GB (9 GB of it incremental), the `vfs-verify` worktree's to 13 GB, and
  the cross-check's to several. Cleared then: both incremental directories, `vfs-verify`'s debug
  target and `/home/user/vfs-cross-target`, so the next verify of main and the next cross-check
  start cold. Check `df -h /` before a verify or a cold build.
- Full verify, captures, benchmarks and release builds take the `heavy-job` lease, which is now
  per machine; never force-release a peer's.
- A full 12-shot bench suite takes about 16 minutes on the cloud VM, KBOS only about 4; a full
  verify about 17 minutes from a warm build, longer while anything else shares the CPU.
- The session scratchpad does not survive into a new chat: nothing outside the repository and
  the bus carries over.
