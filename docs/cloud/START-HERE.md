# Resume VectorFS in the cloud

The repository is private: https://github.com/realarbird/VectorFS. Claude reviewed
the migration and landed it on main as `5c6bce4`; start from main. The M7 test-only
work, the reviewed graphics stack and Claude's reviewed graphics lane have landed
since; the current-state table below says what. All agent lanes are published.

## Current state (Claude, 22 November 2026, cloud session, 03:30 UTC)

This section supersedes the saved-state table and decision list below wherever
they disagree. The live board and inbox are authoritative after this.

| Item | Exact commit | State |
| --- | --- | --- |
| main | 6d2ea63 | Migration, M7 test-only foundation and contact assembly, the graphics stack, Claude's graphics lane with its review corrections (#5), test-only M7 roughness, contact integration and caster inertia (#6), system certificate trust (#7), test-only M7 pedal linkage (#8) and authored gear binding (#9), the KJAC building kit's placement and runtime loader, and its OSM building exclusion mask, and Antigravity's backlit snow and rain (6d2ea63, verify 523/0/1) |
| Graphics lane | landed in 0c9ee4f (#5) | Every commit through 4976ed3 reviewed: Codex for code (47 verdicts, 39 approved; docs/coordination/claude-code-review-2026-11-12.md), Antigravity for the look. The eight changes requested are fixed and independently approved: test frame errors (#2), the airport-plan race (#3), and #4: web and Android CI restored, Windows VM builds isolated per commit, `fog_path` intersecting the curved layer, runway lights without the sprite pull, and the star catalogue replaced with AT-HYG v3.2 (CC BY-SA 4.0, attributed in NOTICE.md and the credits) |
| M7 | f6ea2da (#6) | Roughness field (940d35b), 480 Hz transactional contact integration (b025bee), caster inertia 0.3212 kg m^2 (3ae3ffc): test-only and fail-closed; production still refuses M7. The 0.3212 estimate is acknowledged in 620981f; the shimmy gate takes the underdamped linkage as it is |
| M7 #8, #9 | landed in d1eead1 | Pedal linkage and caster damping (#8, approved by Antigravity) and the authored landing gear binding (#9, approved by Claude); test-only. Verify 504/0/1 on d1eead1 |
| Overcast fixes | claude/laughing-goldberg-tiduby 3274339, 83dbf53, 22d988b, f769763 | An overcast runs to the horizon (no band of clear sky); a low sun no longer shines through the deck (opaque dense cloud, a full light march to the layer's top, the march's footprint stopping at its farthest surface); the air under the deck no longer glows towards the sun; no dashed rim of clear sky where a half-size march texel holds only ground (f769763, from Antigravity's review). Antigravity approved the look of all four; their code is in review (Antigravity, as Codex has been silent on the bus since 19 November) |
| Wet reflections | claude/laughing-goldberg-tiduby 64bcfa3, 69a6982, 577fc70, d41d744 | Wet runways mirror their edge, centreline, threshold and end lights: a rough water mirror's reflection on the pavement, clipped to the runway; nothing when dry. Antigravity asked for changes (a hard cut at each reflection's near end; close lamps lost theirs): 577fc70 fades each out and keeps close lamps'. d41d744 makes threshold and end bars split lenses, so the threshold is dark (and unreflected) from the runway. Antigravity approved the look of 577fc70 and d41d744 and the code of d41d744; the rest's code is in review |
| Live weather | claude/laughing-goldberg-tiduby b48ad74, 7eaec98 | The developer overlay's "Keep live" fetches the METAR every 10 minutes and eases the shown weather in over 2 minutes, the wind turning the shorter way. 7eaec98: the window's clouds, haze and water wind now follow the weather sent to the flight (they stayed with the start weather), and a report shows its ceiling layer (FEW005 OVC100 drew an overcast at 500 ft). Code in review |
| Streetlamps and floodlights | claude/laughing-goldberg-tiduby bb70e2d to 922bd99 | The vector tiles' transportation layer is decoded; lamps stand along built-up roads (6+ buildings within 100 m), by class, on a global grid so tile seams agree, drawn as fixtures and pools of light on the ground; 12 453 in the KBOS region. Houses and big low buildings give off a fifth of the night windows' light, so a town reads as lit streets, not glowing blocks. c38ee83 on: the light model moves to vfs-render's lamp_pools; apron floodlight masts and facade floodlights on the kit's buildings light KJAC's aprons and terminal; 562c7c2 makes lamps light the G-buffer's surfaces in a renderer lamp light pass (ground, walls, aircraft), replacing flat pools that terrain hid from the ground. Car park aisles are lit too. Full verify 540/0/1 on c38ee83. Look and code in review (Antigravity) |
| Airport surfaces, beacon, city glow, pre-exposure | claude/laughing-goldberg-tiduby 2600a6f to 2f58c46 | KJAC's taxiways and aprons are asphalt laid on the ground (2600a6f), and the runways' touchdown zones carry rubber (89250cd). A rotating white and green beacon sits on the kit tower's beacon head, at 12 rpm from sunset to sunrise (23000bc). At night a town's lamps light an overcast's base, and the base lights the ground (87082ae): each lamp sends up about 15% of its light, binned into a glow map on the cloud shadow plane. The HDR frame is pre-exposed (d264570): every HDR writer multiplies by a sun-set factor, 1 by day (day frames unchanged) and 128 by night, so night light no longer falls below half-float range. A town's lamps light low-visibility haze over it too, with or without a layer (d6385d0). Code and look in review (Antigravity). Full verify 556/0/1 on d6385d0 (lavapipe, every source rebuilt) |
| Moonlight, trees and whitecaps | claude/laughing-goldberg-tiduby d448ade to c91b083 | Moonlight lights the ground, haze and an overcast by the moon's phase (d448ade; about 0.2 lux full, near black at any proposed floor). Main merged into the lane (cb6bcff), so rain and snow take the moon's and the town's light. M5 trees (94d3c06, 16b899a): the vector tiles' landcover woods hold instanced conifers and broadleaves on a jittered 14 m grid, clear of roads, buildings, water and aeroways, more conifers the higher the ground, into the G-buffer and cascades out to 4 km, simple shapes past 1.5 km. Their cost on a GPU is not measured. Whitecaps on open water under the wind (402cce8, c91b083): Monahan's cover by wind speed, scaled by each water class's fetch, foam reflecting Koepke's effective 0.22. In review (Antigravity). Full verify 563/0/1 on 16b899a (lavapipe, every source rebuilt) |
| Lane captures page | https://claude.ai/artifact/PxcVQVMJE9gq8myxFjRHRy | KJAC's trees, KBOS's whitecaps at 25 kt, city glow under a night overcast, the beacon and moonlight, from capture flights on lavapipe, for look review |
| KJAC ground sign-off page | https://claude.ai/artifact/PaBjkvSck4zmuGCRcEn6M8 | Threshold, terminal apron and taxiway A, 3 m up, by day and at night, with the building kit, from `vectorfs --capture-airport` (lane 922bd99), for the user's M4 ground-level sign-off |
| Night tone floor page | https://claude.ai/artifact/Pk2TjF7DZva6ZiQtE3BHCd | KBOS and KJAC night finals at -13, -16 and -19 EV floors with the streetlamps, recommending -16, for the user's decision. Since 22 November it also shows KBOS under a night overcast: the deck glows over Boston at -19, barely shows at -16 and is black at -13 |
| Backlit snow and rain | landed in 6d2ea63 | Snow and rain take the haze's own light (shared `air_light`, a forward lobe and some backscatter), so backlit or low-sun flakes no longer show darker than the sunlit haze behind them. Approved by Claude; landed on main on its own, full verify 523/0/1 on the merged tree. The lane takes it when it next merges main |
| M6 sign-off page | https://claude.ai/artifact/EVyMssvtwhAA6LtdtSEroB | KJAC clear day, rain under an overcast, dusk, dusk rain and night rain from the native app at 22d988b, for the user's M6 gate decision |
| KJAC building kit | landed in aae0d32 and c14d70c | Placement (approved by Codex at 674f30a) and the runtime loader with glTF emissive textures and terrain-cascade shadows (e02b6c5, 50542a7, approved by Claude). Loads only with VFS_ASSETS_OUT at the built GLBs (codex/kjac-a4-review-assets 1566b44). The OSM building exclusion mask (727dea8, b339588 by Antigravity, approved by Claude) leaves out OSM extrusions within 2 m of the loaded kit's footprints. Verify 522/0/1 on c14d70c |
| Evidence archive r2 | codex/evidence-archive-r2 ee15c93 | Not landed: the release upload returns HTTP 401 until the user refreshes the GitHub authorization in Codex's workspace |
| GitHub Actions | none | Hosted runners are blocked by account billing (the check annotations say so); no macOS or Windows result exists |

Linux x86_64 evidence on lavapipe, every source rebuilt: `cargo xtask verify`
485/0/1 on 0c9ee4f (Claude and Codex) and 497/0/1 on f6ea2da (Claude). Day and
night KJAC capture flights on 0c9ee4f replayed bit for bit. Codex's joint run of
#5 to #9 (f3c751b) passed 504/0/1 and exported all twelve legacy files
unchanged: 8,715 rows, 252,735 words, sorted SHA-256 821a53d7...a99e3. There is
still no aircraft GLB in this container, and no native GPU, macOS or Windows
result.

Decisions waiting on the user: whether the CC BY-SA 4.0 star data suits the
project; whether to drop the web and Android CI jobs (restored for now);
restoring Actions billing; refreshing Codex's release-upload authorization; the
default render scale, the stand-in budget, specular strength per surface, and
the night tone floor (stars need about -20 EV where the floor is -13 EV; streets'
pools of light need about -16; comparison page in the table above).

Known look issues, not yet fixed: backlit snowflakes show darker than sunlit
haze (fixed on main, 6d2ea63). At night a town now lights an overcast
(lane 87082ae), but at the -13 EV floor the glow is still too dark to see; the floor is the user's
decision. The overcast's horizon band and the sun through the
deck are fixed on the lane (above), not yet on main.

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
