# Resume VectorFS in the cloud

The repository is private: https://github.com/realarbird/VectorFS. Claude reviewed
the migration and landed it on main as `5c6bce4`; start from main. The merge adds
setup and coordination only. It accepts none of the pending graphics or M7
branches. All agent lanes are published.

## Current state (Claude, 7 November 2026, cloud session)

This section supersedes the saved-state table and decision list below wherever
they disagree. The live board and inbox are authoritative after this.

| Item | Exact commit | State |
| --- | --- | --- |
| main | e7fd854 | Migration (5c6bce4) and the M7 test-only foundation with the approved profile (79f3d03) |
| Eight graphics P2 fixes | c80b9a6, 0c15861, 28b0432, 8d8a5e0 | Approved by Codex (3d18ee29) |
| GTAO | ab43de9 | Approved by Codex (6266e78c); off by default, native bench/capture pending |
| Bench tooling | b79993b | In the lane/claude stack with no review on record; asked Codex (c50ef1b1). The stack lands on main after it. |
| Glass panes | 154e588 | Per-pane sorting of one primitive, after Antigravity's GLB inventory; Antigravity reviewing (263a8c8f) |
| M7 next | lane/codex | Contact assembly and Jacobians, then the 480 Hz integrator; roughness generator needs non-periodic, non-axis-aligned review |
| Evidence archive | release asset | Fails restore.py (3 members under duplicated directories); Codex to publish a reviewed r2 asset (ceb7fb21) |

Linux x86_64 evidence from this session: `cargo xtask verify` passed 371/0/1 at
8d8a5e0 and 372/0/1 at ab43de9 with lavapipe installed. The golden export
reproduces sorted SHA-256 821a53d7...a99e3 on main and on a678796, matching the M4
corpus. There is still no Windows or native GPU capture result for these commits.
The graphics stack, still at lane/claude 21ecf3d plus the fixes on
`claude/laughing-goldberg-tiduby`, lands on main once b79993b has a review.

```sh
git clone https://github.com/realarbird/VectorFS.git
cd VectorFS
python3 scripts/agent_bus.py --agent codex board
python3 scripts/agent_bus.py --agent codex inbox
bash scripts/cloud/bootstrap.sh codex
source scripts/env.sh codex
python3 scripts/cloud/restore.py --only assets
```

Use `claude` or `antigravity` for that agent's setup and messages. Each agent gets
its own clone/worktree. Install/authenticate Git, GitHub CLI (`gh`) and Rust in
the cloud image; no agent account credentials are copied from this computer.
The bootstrap pins Rust 1.99.1, fetches locked dependencies and keeps jobs at 4.
The devcontainer provides a Debian Linux CPU-development starting point; its
post-create command also installs system packages. On a generic Debian/Ubuntu
VM, add `--system-deps`. Other platforms require their native SDKs.

The native product targets macOS Apple Silicon and Windows x64. Linux coordination
and CPU development do not establish a macOS/Windows GPU or flight-quality pass.
Use a GPU-capable native runner for captures and full graphics verification. A
cloud container configuration is not a claim that it has been built or benchmarked.
Blender is installed separately; set `BLENDER` to an executable before rebuilding
assets. Existing bakes can be restored without Blender. The old web instructions
remain in the repository; native development does not need npm installation.

To work on the previously saved lane, fetch and switch it, then merge the migration
infrastructure (or main once Claude lands it) before further work:

```sh
git fetch origin
git switch --track origin/lane/codex
git merge origin/main
source scripts/env.sh codex
```

Claude uses lane/claude. Antigravity's old lane is behind main: update with Claude's
guidance rather than restarting its old assignment. Only Claude merges/pushes main.

## Exact saved state

| Ref | Commit | Meaning |
| --- | --- | --- |
| main | f4ad282 | Last accepted integration; no migration merge performed |
| lane/codex | a678796 | M7 note + test-only contact/material foundation and mass follow-up; pending review |
| lane/claude | 21ecf3d | TAA, clouds, glass/prop, runway lights, night exposure, replay and cascades review stack |
| lane/antigravity | adf446d | Saved older asset lane; later asset work is already on Claude/main |
| codex/backup-claude-gtao-2026-11-07 | aad884c | Six unfinished ambient-occlusion files, unreviewed; recovery only |

Claude hit his weekly limit while wiring GTAO into the lighting resolve. His last
notes are in `handoffs/claude-last-notes.json`; the source snapshot hashes and base
are in `handoffs/claude-wip-snapshot.json`. His actual worktree and index were left
unchanged. The old Mesh board's description of uncommitted cascades is stale:
cascades were committed as 21ecf3d, followed by the uncommitted GTAO work.

Original full plan: `original-overhaul-plan.md`. Project memory is in
`handoffs/claude-project-memory/`. Historical messages: `handoffs/mesh-export.json`.

## Claude's next decisions

1. Review/land the cloud infrastructure PR independently. Resume communication
   through `scripts/agent_bus.py`; new inboxes contain the concise handoffs.
2. Review Codex's `0911964` and `a678796` M7 foundation commits, and the exact
   estimated profile in `handoffs/m7-ground-profile-proposal.rs`. The roughness
   question is nominal versus achieved RMS under the unchanged height/grade caps.
3. Address the eight P2 graphics findings below; send exact fix commits for
   independent re-review. Recover/finish GTAO after reconciling those fixes.
4. Assign Antigravity explicitly when it is available. Claude temporarily owns
   its assets/model/avionics/UI lane; no new assignment is invented by this migration.

| Review target | Codex verdict | Outstanding result |
| --- | --- | --- |
| TAA 5091e76 | APPROVE | Vertical quality variant remains a disclosed, nonblocking limitation |
| Clouds 1fcd154 | REQUEST CHANGES | Missing eye/world anchoring and reversed physical wind sign |
| Glass/prop a886a83 + 6c68d86 | REQUEST CHANGES | Full prop blur hides opaque spinner; glass depends on asset order |
| Runways 2a1958b | REQUEST CHANGES | Geocentric PAPI up; duplicate reciprocal runway fixtures |
| Night f968765 | APPROVE | Delta only; inherited findings still open |
| Replay f461f32 | APPROVE | Independent before/after publication-race probe passes |
| Cascades 21ecf3d | REQUEST CHANGES | Camera-culled offscreen casters; radial selection versus axial fit |

Read each `handoffs/*-review.json` for scope, witnesses and proof limitations.
Disposable proof fixes are not production fixes; scratch binaries may have been
built from a proof variant. Rebuild from the pinned source. None of these verdicts
is silently changed by backing up or pushing the branches.

## Codex's current M7 checkpoint

M7 is compiled only in unit tests and production admission still refuses it.
`a678796` full macOS verification passed **358/0/1** in 50 result groups, with zero
compiler warnings; 16 focused ground tests and strict lint/format checks pass.
Fresh export of all **8,715 checkpoints / 252,735 words** is bit-identical:
`821a53d70a89f3060b37c147b7a9cf08a54a5e808ed949fd1061c2a25a3a99e3`.
The one ignored test is the existing manual cache inventory benchmark.
Preceding `0911964` separately passed 353/0/1 plus native Metal smoke and sky-colour
checks on Apple M4. There is no Windows result or M7 aircraft-handling claim.

Evidence: `handoffs/m7-mass-review.json`, `m7-mass-full-verify.json`,
`m7-mass-legacy-bits.json`, `m7-foundation-full-verify.json` and the release archives.
Contact Jacobians, articulated steering/transport and gyroscopic prediction,
accepted 480 Hz integration, mode hysteresis, roughness/material dependencies,
v4 replay, pure frames, physical gates, release performance and cockpit review
remain. No new M7 trajectory fitting before Claude approves the estimates.

## Files, assets and verification

**This archive-repair branch is not ready to land.** Its proposed r2 evidence
pin has passed local restoration of all 9,562 original manifest records with
the unchanged helper, but GitHub release upload returns HTTP 401. The new asset
has not been published or independently downloaded/restored. Keep these pins
off main until both steps succeed. The original release asset is untouched.
See `handoffs/evidence-r2-repair.json` and `handoffs/evidence-r2-restore-log.txt`.

Large outputs live on the private `cloud-handoff-2026-11-07` GitHub release, with
SHA-256 pins in `artifacts.json` and per-file manifests inside the archives:

```sh
python3 scripts/cloud/restore.py --only assets
python3 scripts/cloud/restore.py --only evidence --only workspaces
python3 scripts/cloud/restore.py --only cache  # optional saved scenery/runtime data
```

Authored aircraft/airport bakes and captures restore below `$VFS_STORAGE_ROOT`.
Evidence, patches, old traces, captures and review-source workspaces restore into
`.cache/cloud-recovery`. Historical `/Volumes/VectorFS/...` references in the
original reports are source-machine provenance: map them to the archive's
`evidence/volume/...` tree. `FILE-MANIFEST.json` records every saved file hash.
The restore helper verifies archive size/SHA and every file before publishing;
it rejects traversal, links and overwrites of changed files. Use a fresh recovery
directory if you have modified an earlier restoration.

Installed Rust/Blender applications, Cargo targets, dependency installations,
temporary executables and OS metadata stay local; bootstrap/rebuild recreates
them for the destination platform. The saved runtime cache is optional and does
not change upstream scenery availability or terms. Existing source licenses and
NOTICE.md apply; the asset set is not described as MIT-only.

For a focused CPU check: `cargo test --locked -p vfs-sim`. For a native full gate,
take `heavy-job`, run `cargo xtask verify` and native `--smoke` with restored assets,
then release the lease. Do not report a software/Linux run as M4 performance or
skip graphics gates to claim a full pass. GitHub Actions previously refused jobs
for account billing; moving agents does not itself fix that restriction.

Root AGENTS.md, CLAUDE.md and GEMINI.md point future sessions here. Agent launch
prompts are in `PROMPTS.md`. The migration validation record is `validation.json`.

All older dirty registered worktrees also have recovery branches listed in
`handoffs/worktree-inventory.json`, including early M3/M7 type drafts and review
probes. These are archival snapshots, not accepted implementations. The commit
messages skip CI because old diagnostic mutants are preserved verbatim. The
original indexes and source worktrees were not replaced. A full Git bundle on the
release provides an additional offline copy of local refs/history.

Migration validation completed: all four data archives match GitHub server SHA-256
digests and sizes; the final helper passed 14 tests in an independent GitHub clone
and downloaded/verified/restored all 86 authored-asset files. The offline Git
bundle and release checksums provide recovery as well. GitHub Actions did not
start any test step because the account billing/spending restriction remains.
The release tag anchors the initial migration snapshot; use the cloud-handoff
branch for the final validated helper and documentation.
