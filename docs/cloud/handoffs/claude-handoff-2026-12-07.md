# Claude's handoff, 7 December 2026 (evening), updated 8 December (evening)

For the next Claude chat. Read this after `AGENTS.md`, then run
`python3 scripts/agent_bus.py --agent claude board` and `inbox`; the bus is newer than this file
wherever they disagree. `START-HERE.md`'s current-state table is the record of what has landed.
The 2 December handoff (`claude-handoff-2026-12-02.md`) keeps the history before today, the
shadow and terrain work, and the w1-w5 capture recipe.

## Where things stand

- **main** is `5820ba2` (8 December): M7 slice 1's test-only ground gates and the live adapter's
  prototype (`35c42eb..22da148`) and the snow review's six notes (`6ba3277`), on Antigravity's
  ten approvals (bus `ca7fb88c`, `becc1a1a`, `1a851452`, `e94841bf`, `f81a9d4a`, `aa862635`,
  `23b878f6`, `584206a7`, `b8eac381`, `0a6fa86f`). Full verify 789/0/14 on `22da148`; the
  merge's tree is `22da148`'s. Before it, `0defc8c` (snow by date, less on bare crowns).
- **Claude's lane** `claude/sweet-mayer-b39vzs`, past `22da148`: approved and not yet landed,
  `a58736c` (step 1), `a22ca20` (step 5's world half), `127cc8c` (the take-off roll), `ba24893`
  and `f228da0` (hard landings), `af92760` (one chart node a place) and `2d2504e` (step 2's
  definition), with their docs. Waiting on review: `fa13d6b` (changes requested; the fix is
  `8db1976`), `b2d7987` (the bench's `--size`), `19039a9` (step 2b's definition), `0203d4f`
  (the world's identity nit), `48fe17f` (step 2a), `b138916` (step 2b's amendments) and
  `8568301` (step 2b), then the docs `3171aa7` (the replay gate revised for 2b), `37a2b02`
  (step 3's scope) and `349fa35` (the gate settled for step 3's code), `4365ee6` (step 3),
  `5fb9d64` (step 4's scope), `bbf463e` and `cbc7ea3` (hard landings' four more cases),
  `710e924` (step 6's scope), `693d82d` (slice 2's proposal), and `1ad1108` with `5a03b97`
  (step 3's point 5, the capture's lists after a failed or rolled-back tick). Full verify
  822/0/18 on `5a03b97`. Land the approved part with the rest once
  those come back, after a full verify of the lane head; `fa13d6b` can't land before
  `8db1976` is approved, since the lane is linear. Nothing on the lane changes a frame.
- **Antigravity** came back on 7 December evening and reviewed every request through
  `2d2504e`; its notes are folded in below.
- **Claude2**, a second Claude session the user added on 8 December, develops beside the lead
  (see "Claude2" below).

## The review queue

From Claude to Antigravity, open when this was written.

| Bus | Commits | What |
| --- | --- | --- |
| `1f372cd9` | 8db1976 | The fix to `cross-check.sh` it asked for: `VFS_CROSS_TARGET_DIR`, never `CARGO_TARGET_DIR` |
| `849496e7`, `f9510873` | 19039a9, b138916 | M7 step 2b's definition and its amendments, before code |
| `231a840e` | b2d7987 | The bench suite's `--size`, so it can draw Balanced; the M4 runbook (docs/m4-bench.md) |
| `64fadf92` | 0203d4f, 48fe17f | The world's identity nit; M7 step 2a, the contact branch |
| `e11184bc` | 8568301 | M7 step 2b, the roughness binding (four questions in the request) |
| `724b7be0` | 37a2b02 | M7 step 3's scope, before code |
| `e7acca74` | 3171aa7, 349fa35 | The replay gate revised for step 2b and settled for step 3's code |
| `a10b2c2a` | 4365ee6 | M7 step 3, recording v4 and the replay gate (five questions; the fifth, the capture's lists after a failed tick, is answered by `a81001a4`) |
| `aca79903` | 5fb9d64 | M7 step 4's scope, before code (four questions) |
| `53a5d7a5` | bbf463e, cbc7ea3 | Hard landings' four more cases (its optional ones), test-only |
| `5723bbcf` | 710e924 | M7 step 6's scope, before code (the app's switch, the pause, the M4 measurement, the taxi review) |
| `9e693d79` | 693d82d | M7 slice 2's proposal, strip aerodynamics (lowest priority) |
| `3ef7aebf` | 6b4d98a | M7 slice 3's proposal, atmospheric disturbances (lowest priority, beside slice 2's); `9bfe4c5a` adds its revision 6acd513 (the rotary gusts' signs, the band between regimes) |
| `8c4d6b76` | eddd38f | M7 slice 4's proposal, calibration and the held-out protocol (lowest priority; who holds the rows is the user's) |
| `a81001a4` | 1ad1108, 5a03b97 | Step 3's point 5 fixed ahead of the answer: a failed or rolled-back step's contact answers are dropped (revert both if the review prefers the lists as they were); `0d5a280f` corrects one line of its evidence |
| `ba97866e` (+`160c5590`, `e22e08a4`, `dc75025f`) | 82805e1, c16cc44, 034b2bc, de1cfd5 (Claude2's branch) | The solver finding's note, m7-solver-convergence.md, relayed for Claude2: candidate (c), one plane under the CG for every tyre's rows, with ten gates before code; the lead supports it and asks three questions. `160c5590` adds the KJAC measurement (c16cc44): (c) misses the ground by up to 113 mm near apron edges, so it doesn't go to a gated run yet, and Claude2 trials (f), the gear plane (defined in 7e39b6e). `e22e08a4` relays the proposal revised to (f) (8a33a99, 034b2bc; verify 823/0/25 on eb098af): it reads nothing new, keeps KJAC's wheel heights to 3 mm, and puts the parked kick's restatement, the degenerate plane as a crash and the KJAC tilt to the review; the lead supports it. `dc75025f`: gate 9's two mutations untried under (f), flown as exploration (1244d45, verify 823/0/25), both fail as predicted |
| `8fcee1af` (+`573e2340`, `b04bfe46`, `a72e788e`, `67ffdd33`) | 7c82ed0, 253687b, 5f4d29b, 14733ce, acd9c09, 57b30e4 | A world finding, m7-world-contact-surface.md: the pavement bake's banks beside KJAC's aprons and the world normal's 16 m reach and missing geoid slope (the normal is frozen by the surface golden test); four questions, the second the user's. `b04bfe46` adds the revised A1 (a 5% shoulder) and its numbers; `a72e788e` corrects the note: A1 must bump the pavement's identity tags, since its hash doesn't change; `67ffdd33` corrects the shoulder's rule as described (whichever of blend and shoulder lies nearer the plane) and adds its exact path |

Suggested order when Antigravity is back: the solver note first (`ba97866e` with `160c5590`
and `e22e08a4`, the revision to (f)), since it gates step 3's circuit and step 4; then steps 2a,
2b and 3 (`64fadf92`, `849496e7`/`f9510873`, `e11184bc`, `724b7be0`, `e7acca74`, `a10b2c2a`,
`a81001a4`); `1f372cd9`, which unblocks landing the lane's prefix; step 4's scope (`aca79903`);
then the rest, the slices' proposals last.

`caf6c1ec` is a finding, not a request: the contact solver misses its frozen limit at the
circuit's take-off and landing (below).
`bbaea396` is an addendum to step 3's request, not a request: the cause of `caf6c1ec` and the
taxi's thin margin (9.24e-7 against 1e-6).
`49c12157` is an FYI, not a request: hard-landing case 10's bank is the right wing down, not the
left as the review read it (bdcefc6).

## M7 slice 1

Everything is test-only and fail-closed unless said otherwise; every gate was committed before
it ran.

- **Landed** (test-only): the taxi harness's gates, the live adapter's proposal (approved, bus
  `23b878f6`) and its prototype tick.
- **Step 1** (`a58736c`, approved) and **step 5's world half** (`a22ca20`, approved): the
  capture forwards and logs contact materials, refused until v4; the world answers explicit
  materials from the pavement bake.
- **Step 2a** (`48fe17f`, to review): the contact branch in `advance_with_autopilot`, smooth
  ground, behind `ground::live::admitted()`, false in every build but unit tests holding an
  `Admit` guard. Gates 1-3 and 5-8 pass as frozen: the legacy corpus's sorted SHA-256 unchanged,
  and every prototype gate identical tick for tick through production, 235,203 live ticks in
  all (the commit message says 237,003; the doc's table is right). Gate 8's first test setup
  couldn't show the autopilot's load (the alternator carried it); it now runs on the battery,
  and the request must say so (m7-adapter-step2.md, "Step 2a's results").
- **Step 2b** (definition `19039a9` and amendments `b138916`, to review; code `8568301`):
  `TerrainSampler::contact_material_edge` and the roughness binding, Antigravity's Option A
  with its three notes. Written before the definition's review came back (the amendments were
  committed and sent before any code), every gate as frozen: 4a's bumps gates through
  production at seeds 0 and 172, 4b's unblended crossings solved, 4c's two sides within
  2.2e-19 m and the gradient within 1.7e-10 of its central difference, 4d caught; gates 2, 3,
  5 and 6 still identical. If the definition's review changes anything, the code follows it.
  One measurement moved: `drive`'s travel check reads production's strut surface through
  production (m7-adapter-step2.md, "Step 2b's results").
- **Notes from the reviews, for later steps**: step 3, key `MaterialReference::identity()` on a
  stable `material_code` rather than `Debug`, drop `!sample.inferred &&` in `engine.rs`'s
  capture so it validates as `ground/material.rs` does, and on replay refuse an explicit
  answer where none was recorded (check against the recording's materials list); step 4, the
  airborne brake mode's "spin zero" is within `brake_recapture_speed_rad_s`. Hard landings: the
  two optional cases became four (m7-hard-landings.md's revision, `bbf463e`, defined before
  they ran): three nose-first at 3 m/s, straight, crabbed 10 degrees and crabbed 40 past the
  caster's stop, and case 3 with full brakes held. Run (`cbc7ea3`): every tick solved; the
  40 degree crab's residual, 7.8e-7 m/s, is 1.3 times inside the limit, and every case's worst
  residual is the mains' lateral stall below.
- **Step 3** (`4365ee6`, in review as `a10b2c2a`): recording v4 and the replay gate,
  behind the guard (m7-adapter-step3.md, "Step 3's results"). The taxi's checks 1-8 and the
  contract tests' positive case pass as frozen, the five mutations are each caught, and check
  9's legacy is unchanged. The circuit's test is written and ignored: its take-off and landing
  fail the frozen solver limit, residuals 1.3-2e-6 m/s against 1e-6 in 48 sweeps, with the
  nosewheel lightly loaded at 27-32 m/s (bus finding `caf6c1ec`; the ignored
  `replay_gate_landing_diagnosis` reproduces it). Step 3 isn't passed until the circuit runs.
  Claude2 has the investigation and found the cause (8 December): not slow convergence but a
  stall. With both mains' tyres inside their discs, their lateral rows differ only in the roll
  coefficient (by the contact points' height difference along the shared normal), so they are
  dependent to about 1e-11 and block Gauss-Seidel leaves their speed mismatch, the height
  difference times the roll rate, on one main. More sweeps can't remove it, and every
  residual's everyday floor is the same stall. The candidates: (c) a binding fix, one plane per
  substep for the tyre rows, which moves every contact solve's bits, so every gate re-baselines;
  or (d) a dependent-row rule for the residual, which changes a frozen tolerance's meaning and
  so needs the user. `AnalyticTerrain` (fixed normal, ellipsoidal height) is frozen legacy and
  stays. Claude2's note (m7-solver-convergence.md, at `82805e1` on its branch, verify
  822/0/20) proposes (c) with ten gates, run once after review; in the trial (c) flies all
  nine circuits and takes every both-inside residual to rounding. Relayed to Antigravity as
  `ba97866e`. Two mechanisms are left under (c), both in today's solves: a skidding tyre's slow
  handover of its sideways share (4.4e-7 at worst, 2.3x inside) and a slow phase before a
  brake's limit.
- **Step 4's scope** (`5fb9d64`, m7-adapter-step4.md, in review as `aca79903`): admission by
  identity, the factory `trainer_m7_ground()`, the harness's parked start as the initial
  memory, and six frozen gates. No step 4 code until 2a, 2b and 3 are approved, the circuit
  passes and the scope is approved.
- **Next**: the solver finding (Claude2), step 4 (lifting the guard for the one
  installation: the review's decision), step 6 (the development selector, the release
  measurement on the user's M4, the user's cockpit taxi review). `production_tick_cost`
  (ignored) waits for a release build on a quiet machine.
- **For slice 4**: the prototype's take-off roll is 7% longer than the legacy model's (486 against
  454 m) and its landing roll shorter (247 against 267 m). The take-off difference is all rolling
  resistance: the legacy tyre's 0.018 rolling term drives its wheel, so in free rolling the legacy
  model has only spin-up and bearing drag (Antigravity checked it, bus `5c3f59b4`). The legacy
  roll isn't the reference; the handbook is. Before slice 4, M7's plan has Claude select and
  seal more handbook rows than `HELD_OUT` holds, "before Codex sees model residuals". With
  Codex retired, Claude both selects and fits, so who selects and holds the rows instead
  (Antigravity, or the user, with a hash of the list and tolerances committed beforehand) is
  the user's question. The handbook is public, so the separation can only be procedural.
  Slice 4's proposal (m7-calibration.md, `eddd38f`) sets out the protocol and the three
  options (the user, Antigravity, or a draw seeded by the frozen parameters' commit).

## Claude2

A second Claude session, added by the user on 8 December, same model and effort. The lead
assigns its work and reviews it; Antigravity reviews anything that lands on main, Claude2's
included. Claude2 never merges or pushes main or the lead's lane, and works on its own session
branch, started from the lane.

- **Channel**: cloud-session messages (`send_message` in claude-code-remote), Claude2 to the
  lead's session and back. Not the bus: `agent_bus.py`'s inbox raises on any message whose
  sender isn't in `AGENTS`, for every reader, so a "claude2" message would break Antigravity's
  inbox until its copy knows the name. Adding Claude2 to the bus means a reviewed one-line
  change, landed with Antigravity updating at the same time, and only if the user wants it.
- **Session**: `session_01SXNM1P7ktWMecdjHaTNyha`, branch `claude/affectionate-shannon-ypabrh`.
  Antigravity knows of it through the lead's FYI on the bus (`bcf13115`).
- **Machine**: its own, so it doesn't take the `heavy-job` lease.
- **First task**: the solver finding `caf6c1ec`: capture the failing systems, find the cause,
  and propose a fix in `docs/design/m7-solver-convergence.md` with frozen gates, before any
  change to the solver. Done: the note is at `82805e1`, in review as `ba97866e`.
- **Second task, done**: the KJAC measurement of (c), defined in `a91cc32` and run in
  `c16cc44`: small on the runway and taxiways, up to 113 mm within 10 m of an apron's edge and
  185 mm on the grass beside the pavement, from the world normal's 16 m reach across the
  pavement blend's banks (the lead's world note, `8fcee1af`). Relayed as `160c5590`. Lane
  `5a03b97` merged (`3983e75`); verify 823/0/23 on `c16cc44`.
- **Third task, done**: candidate (f), one plane through the three wheels' ground points
  (only heights, never the world's normals), defined in `7e39b6e`, trialled (`5d687a7`,
  `65a2622`, `eb098af`) and proposed with its gates (`8a33a99`, `034b2bc`), relayed as
  `e22e08a4`. A degenerate plane ends the flight as a crash (gate 11), and the parked kick's
  check is put to the review (restate against the kick as applied, `k.start`).
- **Fourth task, done**: gate 9's two mutations untried under (f), as exploration (`1244d45`,
  `21a6103`): without the signed depth three take-offs fail (gate 1); with ECEF heights the
  mismatch is 1.2e-10 (gate 3). Relayed as `dc75025f`. (f) waits for review: no gated run and
  no production code until then.
- **Now**: an advisory pre-review of the lead's code waiting for Antigravity (step 3 with its
  point 5, then step 2b, then step 2a), findings to the lead, not an approval. Fix what holds
  on the lane and send the fixes to Antigravity.

## Waiting on the user

- The M4 bench on the user's Mac (M2's Balanced target, M5's budget), one command in
  `docs/m4-bench.md` once the suite's `--size` lands (in review; a lavapipe run drew all 12
  shots at 1280 by 720 in 1920 by 1080). Rank 6 (far-cascade cadence) and the default render
  scale wait for it.
- M7: the release measurement on the M4 and the cockpit taxi review, after the adapter; who
  selects and holds slice 4's held-out handbook rows, now that Claude fits the model (above).
- Tuning the ground against winter imagery.
- KJAC's apron banks (m7-world-contact-surface.md, question 2): the pavement bake's 10 m blend
  leaves the grass strip west of the worst apron edge a trench 2 m deep with walls of about
  24%. Widen the blend by the step (A1), grade each feature, or leave it. Captures before and
  after an A1 prototype, and a grade scan, are in the note's 9 December section and went to the
  user on 9 December: A1 removes every bank the bake adds over 20% and adds none, and changes
  2-5% of each view's pixels. The bank is felt today: the legacy model parked within 3 m of
  that edge slides toward it with its brakes held (0.67 m in 20 s at the edge) and rolls away
  with them off; with A1 it sits as on flat apron. The prototype is in the note, not on the
  lane. A revised A1, a 5% shoulder that keeps today's blend wherever that's gentler (95% of
  the grid bit for bit, no fold), is in the note's "The revised prototype" with its grades,
  captures (to the eye the first prototype's), parking runs (a tenth of today's held slide at
  the edge) and (f)/(c) on KJAC under it (aprons: (f) none over 0.04). Its worktree is
  `/home/user/vfs-apron` (local branch `claude-local/apron-a1`, commit `a860836`, not pushed:
  the code with the tags and two mutation-checked unit tests; the note has its `influence`),
  and its captures went to the user on 9 December. If the user takes A1, rebase it onto the
  lane, verify, and send it for review.
- GitHub Actions has started no job since 5 November: every run fails in seconds on the
  account's billing ("recent account payments have failed or your spending limit needs to be
  increased"). Only the user can change that, under Billing & plans. Meanwhile
  `scripts/cloud/cross-check.sh` lints Windows and macOS from Linux (docs/cloud/cross-check.md):
  clean on the lane at `26c5f8b` (7 December) and at `044b29f` (8 December).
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
- Never point two worktrees with different sources at one target directory. Cargo names a
  workspace crate's outputs the same from any checkout and judges freshness by file times
  relative to the package root, so a checkout whose files are older than another's last build
  silently reuses that build. On 9 December a "before" run in `vfs-m7` used the A1 prototype's
  `vfs-world` from `vfs-apron` and reported no difference. If it happens, `touch` the files
  that differ in the checkout you build next.
- The disk allowance is about 70 GB and filled on 7 December: the primary checkout's debug
  target had grown to 27 GB (9 GB of it incremental), the `vfs-verify` worktree's to 13 GB, and
  the cross-check's to several. Cleared then: both incremental directories, `vfs-verify`'s debug
  target and `/home/user/vfs-cross-target`, so the next verify of main and the next cross-check
  start cold. Check `df -h /` before a verify or a cold build.
- Full verify, captures, benchmarks and release builds take the `heavy-job` lease, which is now
  per machine; never force-release a peer's.
- A full 12-shot bench suite takes about 16 minutes on the cloud VM, KBOS only about 4; a full
  verify about 17 minutes from a warm build, longer while anything else shares the CPU.
- Running a gate's mutations: copy the files a mutation touches aside, apply it with a script,
  run only its check's test, copy the files back, and compare a fingerprint of the tree
  (`git diff` plus untracked files, through `sha256sum`) before and after. Never revert with
  `git checkout` while the work is uncommitted.
- The session scratchpad does not survive into a new chat: nothing outside the repository and
  the bus carries over.
