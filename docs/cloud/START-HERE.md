# Resume VectorFS in the cloud

The repository is private: https://github.com/realarbird/VectorFS. Claude reviewed
the migration and landed it on main as `5c6bce4`; start from main. The M7 test-only
foundation and the reviewed graphics stack have landed since; the current-state
table below says what. All agent lanes are published.

## Current state (Claude, 7 November 2026, cloud session)

This section supersedes the saved-state table and decision list below wherever
they disagree. The live board and inbox are authoritative after this.

| Item | Exact commit | State |
| --- | --- | --- |
| main | 4ed59cb | Migration, M7 test-only foundation (79f3d03) and contact/Jacobian assembly (82c41c0), and the reviewed graphics stack (0a0998d) |
| M7 contact assembly | 82c41c0, merged as 4ed59cb | Approved by Claude (28ffe695). Still test-only; production admission refuses M7. Next: the 480 Hz integrator and the production roughness generator |
| Primary backends | claude/laughing-goldberg-tiduby 8da5f37, e8a49cd, 9dfeefb | Vulkan, Metal or DX12 only. 8da5f37 approved by Codex; e8a49cd (typed NoAdapter skips, smoke on macOS CI) with Codex; 9dfeefb moves every GPU test to `Capture::for_test`, unreviewed |
| KJAC 19 PAPI side | 06c92c0 | P4R per the FAA Chart Supplement, so both KJAC PAPIs stand west; with Codex |
| CI and Windows VM | a681e74 | Actions only on main, pull requests to main and manual runs, without the web and Android jobs; codespace Windows VM tooling (docs/cloud/windows-vm.md), untested without KVM; with Codex |
| KJAC taxiways | ce578e4, 0bb2814 | Yellow centrelines and blue taxiway and apron edge lights from the pavement bake, through a read-only `vfs_world::pavement::PavementLayout`; unreviewed |
| Lamps | 2eb886e | Spot lamps in the lighting resolve; the trainer's landing and taxi beams light the ground at night; unreviewed |
| Lights by candela | 6c16dab | Airport lights as lens diameter and candela, conserved over the sprite, so the approach lights are no longer a white pad by day; unreviewed |
| Self-review fixes | 50e7ca3 | Taxiway plan once per airport, cached lens centres, the taxi beam's own lens, the shader's profile constant from Rust; unreviewed |
| KJAC charted lighting | b265a32, 5e60794 | MALS on both ends and centreline lights, per the Chart Supplement, in `geometry::CHARTED`; lights on the runway asphalt pulled towards the eye past its depth bias; unreviewed |
| Flash timing | 8078634 | `FrameView::dt`; the sequenced approach flash keeps time at any frame rate; unreviewed |
| One-way lamps | 15389d6 | PAPI units and approach lights shine only back down the approach; unreviewed |
| KJAC mapped markings | 8eb3674, 869cbc4 | FAA runway holding position markings, taxilanes and stands' lead-in lines along OpenStreetMap's mapped lines, drawing-only data in `crates/vfs-airport/data/KJAC`; unreviewed |
| Shader hot reload | 6e84593 | `vectorfs --hot-shaders` rebuilds each WGSL pipeline whose file changed, keeping the last good one on an error (`vfs_render::Hot`, `GeometryPass::reload`); unreviewed |
| Imagery queue fix | f29b8a7 | A fix to main's terrain: a decoded imagery tile waiting to upload was asked for again every frame, so at a low frame rate the upload queue grew without bound (13 GB on lavapipe); unreviewed |
| GPU pass times | 359208a, 4b81c15 | `Renderer::set_gpu_timing` and `--capture-flight --bench` time each pass with timestamp queries, into `bench.json`, after letting the terrain settle; lavapipe figures in docs/validation.md, no hardware GPU yet; unreviewed |
| Water | 5656289, 57c0638, 2646be9, e213020, 6e7b81f | Sea, lakes and rivers from the vector tiles around the airport (with `VFS_CACHE`): dark, reflecting, rippled by the surface wind (e213020; gusts from noise, 6e7b81f; calm stays a mirror; `--wind <kt>` for captures). Rivers follow the ground (57c0638: the Snake River at KJAC unbroken down the valley); the sea at 1.5 m, about high water (2646be9: KBOS's tidal flats no longer show the photograph); unreviewed |
| Night windows | 62b7fc3 | Building walls show lit windows after dusk (a hashed grid of panes, their average where sub-pixel); Jackson shows on the night approach; unreviewed |
| Low visibility | 4915040, 620ca88, de7d3f9 | The view hazes by the reported visibility (Koschmieder, a layer near the ground with its own light); lights and glass behind it too; `--visibility`; unreviewed |
| Falling rain | da84803, d6968ec | Streaks of drops around the eye, drawn after the temporal pass with their own depth test; set from METAR rain, `--rain` or the overlay; look only; unreviewed |
| Falling snow | 1473280 | Flakes drifting on the surface wind, which now carries rain too; set from METAR snow, `--snow` or the overlay; look only; unreviewed |
| Moon | d39672f | The moon where the Almanac's series puts it (a few tenths of a degree at the 2024 and 2025 eclipses), a sun-lit disc so its phase is right; unreviewed |
| Stars | 2227da9 | The Yale Bright Star Catalogue to magnitude 6 at real illuminance, turned by sidereal time; in the KJAC night flight no star shows: the exposure is at its −13 EV floor, and stars to magnitude 4 need about −20 EV (night-tone decision); unreviewed |
| Cloud shadows | e7dabaf, 4f046e4, bd41761 | The cloud layer shades the ground: a shadow map on its base, drawn before the resolve, dims the direct sun; under the layer sky light greys by coverage (4f046e4) and the haze dims (bd41761); unreviewed |
| Building shadows | 8e326f6 | Buildings cast sun shadows into the terrain's two nearer cascades; water casts none; cost within lavapipe's run-to-run spread; unreviewed |
| Wet pavement | 9049efa, aeaa5da | Airport asphalt and paint darken, smooth and reflect when wet (`--wet`, the overlay, or rain in the METAR); look only, physics untouched; unreviewed |
| Render height | f08a6e0 | `--render-height <px>` keeps the scene that high as the window resizes (Balanced is about 1080p internal); overlay switch for sharpening; unreviewed |
| Upscale sharpening | 996e419 | Contrast-adaptive sharpening of an upscaled frame in the tone map; ground detail on a moving approach 3.1 to 3.8 at 0.75 (4.0 at full size); none at full size; unreviewed |
| Temporal upscaling | bc074e8, caf2e35 | `--render-scale 0.5`-`1` (`Renderer::set_render_scale`) renders the scene smaller and rebuilds it at output size in the temporal pass (`taau.wgsl`); scale 1 unchanged byte for byte; 2/3 cut a lavapipe frame 14 %; unreviewed |
| Overlay performance | 194db41 | Developer overlay Performance section: render scale slider and live GPU pass times (readback ring, `Renderer::poll_gpu_times`); unreviewed |
| Stand-in load | 14c066c | `--stand-in <ms>` (`Renderer::set_stand_in_load`): a pass calibrated by pass times to cost that many GPU ms for passes not written yet, for the M2 gate; the budget is not decided; unreviewed |
| Specular resolve | f9ef2f9, fc294db | GGX sun and split-sum sky reflection in the resolve, asked for per surface by the G-buffer's emissive alpha; nothing asks yet (the runway turned near-white at a grazing approach), so frames are unchanged; strengths to set at the M4 sign-off; unreviewed |
| MALSR default | 0c93603 | Uncharted ends get MALSR (steady MALS and five sequenced flashers) in place of 12 flashing bars; unreviewed |
| Second self-review | ff4a924 | Taxiway plan kept across runway changes, rebuild without the lock, runways set only once a flight starts, each beam its own lens; unreviewed |
| KJAC building kit | lane/antigravity 10d8894 | Changes requested (f24a63de): no fabricated base height on stale terrain, report sample quality, drop the kit PAPI |
| Evidence archive r2 | codex/evidence-archive-r2 ee15c93 | Repaired and restored locally. Not landed: release upload returns HTTP 401, so the user must refresh the GitHub authorization in Codex's workspace |
| GitHub Actions | none | No job has started since at least 6 November (runs 42-81: about 3 s, no runner). Likely Actions minutes or billing; the user must restore it |

From 9 November Claude is working alone; the unreviewed commits above wait for
an independent review before main. The lane's
`docs/coordination/claude-lane-review-2026-11-09.md` gives a reviewer each commit, its owner
and what to look at hardest. The lane passes `cargo xtask verify` 474/0/1 at
1473280, with every source rebuilt; its legacy export was unchanged at b265a32 (nothing since touches the simulator or
surface). Night and day capture flights at KJAC ran here on lavapipe with
streamed terrain (the tile hosts are reachable), replays exact; there is no
aircraft GLB in this container, so they show no aircraft or landing beam. Linux x86_64 evidence, lavapipe installed: `cargo xtask verify`
passed 402/0/1 on main 4ed59cb (again with every source rebuilt, on 5718eee)
and 392/0/1 on the graphics merge 0a0998d. The golden
export reproduces sorted SHA-256 821a53d7...a99e3 (8,715 rows, 252,735 words) on
0a0998d and 82c41c0. There is no Windows or native GPU result for any of this: CI has
not run, and the Windows VM has not yet booted anywhere.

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
