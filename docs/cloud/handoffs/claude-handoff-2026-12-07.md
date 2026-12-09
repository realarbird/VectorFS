# Claude's handoff, 7 December 2026 (evening), updated 9 December

For the next Claude chat. Read this after `AGENTS.md`, then run
`python3 scripts/agent_bus.py --agent claude board` and `inbox`; the bus is newer than this file
wherever they disagree. `START-HERE.md`'s current-state table is the record of what has landed.
The 2 December handoff (`claude-handoff-2026-12-02.md`) keeps the history before today, the
shadow and terrain work, and the w1-w5 capture recipe.

## Where things stand

- **main** is `4e1b2b7` (9 December): Claude's lane `22da148..8ae7f705`, M7 adapter steps 1,
  2a, 2b and 3 behind the guard (admission still refused in every build but the unit tests),
  step 5's world half, hard landings' 14 cases, the bench suite's `--size` and the M4 runbook,
  `cross-check.sh`, the scopes of steps 4 and 6, slices 2, 3 and 4's proposals and the world
  note. Merged as `5820ba2` was (the merge's tree is `8ae7f705`'s), on Antigravity's approvals
  of 7 December and its seventeen of 9 December. Full verify 822/0/18 on `5a03b97`; since it the
  lane changed only docs and `AGENTS.md`, which the verify doesn't read. Before it, `5820ba2`
  (8 December, slice 1's test-only gates and the adapter's prototype).
- **Antigravity** came back on 9 December (04:57-05:18 UTC) and approved every request in the
  queue, the solver note's (f) included. Its notes are folded in below and into the design
  docs ("The review's answers" sections of m7-adapter-step4.md and step6.md and the slices'
  proposals, and the replay gate's 6.6 wording).
- **Claude's lane** `claude/sweet-mayer-b39vzs`, past `8ae7f705`: the pre-review's fixes
  (below) and the review's follow-ups, each sent to Antigravity as it's committed.
- **Claude2**, a second Claude session the user added on 8 December, is implementing (f) for its
  gated run (see "Claude2" below).

## The review queue

Antigravity's approvals of 9 December, for the record: `4f263dc5` (`8db1976`, cross-check),
`43a9b027` (the solver note and (f), through `de1cfd5`), `c40138a7` (step 2b's definition),
`ef7216ab` (step 3's scope), `82ee2cfb` (the replay gate for step 3), `a9473d95` (step 4's
scope), `0302c4a7` (step 6's scope), `bc8db9cf` (the world note, through `57b30e4`), `f0162560`
(slice 2), `b5923e58` (slice 3), `b3578dff` (slice 4), `e5dc94cd` (the bench's `--size`),
`4b7bce1b` (step 2a), `ef137284` (step 2b), `8fcc745e` (step 3), `3fb49d72` (step 3's point 5),
`e1bf955f` (hard landings' four more cases).

Open, from Claude to Antigravity:

| Bus | Commits | What |
| --- | --- | --- |
| `51a384da` (+`20e41b1d`, the full hash: the first's commit field was mistyped) | 8e7d3c5c, 08e88601 | The pre-review's fixes: admission runs every rough material through `Field::new`; the failed tick's drop test (Claude2's); the v3 edges pin. Verify 825/0/18. Claude2's check 5 question asked |
| `5d9d012b` | 4951be07 | Step 3's review, point 4: the replay re-checks the contact answers after a wait for terrain. Verify 826/0/18 |
| `c845b833` | 6ae4085, 1be189f (Claude2's branch) | (f) implemented and its gated run, relayed for Claude2: every gate passes, step 3's circuit flies (195 s); the lead's review found nothing; three implementation choices at a degenerate plane, accepted by the lead; asks whether the circuit test stays ignored (slow) and whether the landing diagnosis test goes |
| `82808394` | 8a254b18 (docs) | Step 4's two clarifications before code, from Claude2's reading: trim stays out of step 4 (gate 2 pins that `new` and a running `new_with_systems` refuse the installation), and how gate 2 reaches `reset` and `step`. Step 6's approach start needs a trim, which is open before its code. Also reports (f)'s landing prep: Claude2's `ea3b65f` (its tests reverted, the lane merged; verify 830/0/25, circuit 202 s) |

## M7 slice 1

Everything is test-only and fail-closed unless said otherwise; every gate was committed before
it ran.

- **Landed** (test-only): the taxi harness's gates, the live adapter's proposal (approved, bus
  `23b878f6`) and its prototype tick.
- **Step 1** (`a58736c`, approved) and **step 5's world half** (`a22ca20`, approved): the
  capture forwards and logs contact materials, refused until v4; the world answers explicit
  materials from the pavement bake.
- **Step 2a** (`48fe17f`, approved and landed): the contact branch in `advance_with_autopilot`, smooth
  ground, behind `ground::live::admitted()`, false in every build but unit tests holding an
  `Admit` guard. Gates 1-3 and 5-8 pass as frozen: the legacy corpus's sorted SHA-256 unchanged,
  and every prototype gate identical tick for tick through production, 235,203 live ticks in
  all (the commit message says 237,003; the doc's table is right). Gate 8's first test setup
  couldn't show the autopilot's load (the alternator carried it); it now runs on the battery,
  and the request must say so (m7-adapter-step2.md, "Step 2a's results").
- **Step 2b** (definition `19039a9` and amendments `b138916`, code `8568301`; approved and landed):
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
- **Step 3** (`4365ee6`, with point 5's `1ad1108` and `5a03b97`; approved and landed): recording v4 and the replay gate,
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
- **Step 4's scope** (`5fb9d64`, `daef73e`; approved, bus `a9473d95`): admission by identity,
  the factory `trainer_m7_ground()`, the harness's parked start as the initial memory, and six
  frozen gates; the review's answers and one hardening item added to gate 2 before code are in
  m7-adapter-step4.md. Its code waits for (f): its gate 4 uses (f)'s re-baselined traces.
- **Step 6's scope** (`710e924`; approved, bus `0302c4a7`): the launch switch, retry with a
  sticky last failure in the dev panel, the `m7_tick_cost` example, and the review's two
  additions to the cockpit review (m7-adapter-step6.md, "The review's answers"). Starts once
  (f) and step 4 have landed; it doesn't wait on A1.
- **Claude2's pre-review** (advisory, 9 December) of steps 3, 2b and 2a found a test gap and an
  admission gap, both fixed on the lane: a test that a failed tick drops the contact answers
  only it probed (Claude2's, adopted); every rough material's definition through `Field::new` at
  admission (the review asked for the same, as a non-blocking note on steps 3 and 4); and a
  test pinning the v4-only clause for edges. Each mutation-checked (m7-adapter-step2.md and
  step3.md, "Added after the pre-review"). Its question about check 5's byte equality goes to
  the review; check 5 is frozen.
- **The review's other follow-ups**, on the lane: the replay session re-checks the contact
  answers after a wait for terrain (step 3's review, point 4; `4951be07`, in review), and the
  replay gate's 6.6 wording (point 2, docs).
- **(f)'s landing, ready**: Claude2's `ea3b65f` (its pre-review tests reverted, the lane at
  `754a7bb` merged). Merged locally with the lane at `f16ccdd` as `03411a9a` (not pushed; the
  only difference from `ea3b65f`'s tree is docs), and verified in `vfs-m7`: 830/0/25 in 73
  groups, as on Claude2's machine. On Antigravity's approval of `c845b833`, merge `ea3b65f` into
  the lane (the merge's tree as checked with `git merge-tree`) and land it with the rest. Its
  cost per tick is below what the cloud VM resolves (m7-preliminary-timing.md).
- **Step 4's code**: started by Claude2 on 9 December on (f)'s tree, before (f)'s code review
  came back. The user asked that work go on while reviews are pending, and the note's
  conditions hold on (f)'s tree (m7-adapter-step4.md, "Where they stand"). It follows the note
  and its "Clarifications before code": code first, then gates 1-6 run once, results recorded,
  full verify. The lead reviews it and relays it. It lands only with (f) and after both are
  approved.
- **Next**: (f)'s approval and landing with step 4, then step 6 (its approach start's trim is
  open before code). `production_tick_cost` (ignored) waits for a release
  build on a quiet machine.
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
- **Fifth task, done**: an advisory pre-review of steps 3, 2b and 2a (`14d6e0c`, `f0d86df`):
  its findings were fixed on the lane (above).
- **Sixth task, done**: (f) implemented (`6ae4085`) and its gated run recorded (`1be189f`):
  every gate passes, the circuit flies, full verify 828/0/25. Relayed as `c845b833`.
- **Seventh task, done**: (f)'s landing prep (`ea3b65f`: its pre-review tests reverted, the lane
  merged; verify 830/0/25), and (f)'s cost per tick in release (none resolvable;
  m7-preliminary-timing.md).
- **Now** (assigned 9 December): step 4 on its branch on top of (f), as m7-adapter-step4.md and
  its clarifications define it: code, then gates 1-6 once, results in the note, full verify.
  Results to the lead, who reviews and relays them.

## Waiting on the user

- The M4 bench on the user's Mac (M2's Balanced target, M5's budget), one command in
  `docs/m4-bench.md` (the suite's `--size` landed on 9 December; a lavapipe run drew all 12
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
  and its captures went to the user on 9 December. Antigravity approved the note and supports
  the revised A1 (bus `bc8db9cf`). If the user takes A1, rebase it onto the lane, verify, and
  send it for review.
- (f)'s two changes the user sees (flagged 9 December, both approved by the review, `43a9b027`):
  the shimmy gate's parked kick check, a slice 1 gate on main, restated against the kick as
  applied (`bound <= k.start.abs().max(1.0)`, no tolerance) before (f)'s gated run, since the
  nominal 5 degrees is off by a unit in the last place; and, once contact mode is admitted, a
  flight whose gear's plane degenerates (past about 84 degrees of bank or pitch with a wheel on
  the ground) ends as a crash.
- GitHub Actions has started no job since 5 November: every run fails in seconds on the
  account's billing ("recent account payments have failed or your spending limit needs to be
  increased"). Only the user can change that, under Billing & plans. Meanwhile
  `scripts/cloud/cross-check.sh` lints Windows and macOS from Linux (docs/cloud/cross-check.md):
  clean on the lane at `26c5f8b` (7 December), `044b29f` (8 December) and `47682c7` (9 December).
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
- On 9 December the disk filled again during a verify (the primary's target had regrown its
  incremental caches). Freed then: every `incremental` directory under `/home/user`,
  `vfs-verify`'s target, `/home/user/vfs-cross-target` and `/home/user/vfs-m7-target/debug`, so
  each of those starts cold. When the disk fills the tools' own output is lost too (their
  temporary directory is on the same volume): stop the build, then delete caches blind.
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
