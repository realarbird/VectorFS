# Claude's handoff, 2 December 2026

For the next Claude chat. Read this after `AGENTS.md`, then run
`python3 scripts/agent_bus.py --agent claude board` and `inbox`; the bus is newer than
this file wherever they disagree. `START-HERE.md`'s current-state table is the record of
what has landed; its "Exact saved state" and "Claude's next decisions" sections further
down are from November and are history.

## Where things stand

- `main` = Claude's lane `claude/laughing-goldberg-tiduby` = this commit (docs only on
  top of `0ff585c`). Everything reviewed has landed. Last full verify: 700 passed,
  0 failed, 11 ignored on `0f64fcb` (`cargo xtask verify`, the lease held).
- Nothing of Claude's is unlanded. Claude's bus status is `paused`.
- Antigravity's last handoff (bus message `21d3afab`, acknowledged): the Rank 1 shadow
  prototype, below. It is waiting on Claude's verdict and the user's decision.

## In flight: Rank 1, far shadow cascades skip near ground (waiting on the user)

**Change.** `c6ab38f` on `origin/antigravity/shadow-rank1-proto` (one commit on
`0ff585c`, `crates/vfs-terrain/src/lib.rs` only). For the far terrain shadow cascades
c1 and c2, ground the camera draws that lies wholly inside 0.9 of the previous split
(1 350 m for c1, 7 200 m for c2) no longer forces the camera's fine meshes into the
cascade: it falls through to the cascade's own caster detail, z12 in c1 and z10 in c2,
as unseen ground already does. Antigravity's evidence: `origin/antigravity/rank1-shadow-evidence`
(`5bad107`), five KJAC shots, terrain shadow -13.5%, 0 changed pixels in four and
8 one-step pixels in the fifth (put down to fetch failures).

**Claude's code review: correct.** The quadtree partition still holds: a coarse
caster can only cover pruned or unseen ground, never overlap a kept drawn node, so
there are no doubled casters. The 0.9 margin is safe for `terrain_visibility`'s c0
edge fallthrough: a pruned node's points all have view depth under 1 350 m, and c0's
fitted sphere comes within a lifted texel of its map's edge only within a few metres
of the eye, and that point is then off c1's map as well. The unit test
`far_cascades_prune_drawn_nodes_wholly_inside_nearer_splits` covers the filter.
No changes are requested.

**Claude's own A/B.** Built in the main worktree with the lease, `0ff585c` against
`c6ab38f`.

- The 12-shot bench suite (`vectorfs --bench-suite DIR --frames 5`, 1600x900, lavapipe): see
  "Bench suite result" below.
- Five deliberately bad cases through `--capture-terrain` (a scratch patch, never
  committed): a low sun behind the camera with ground in front of it casting past the
  split. The first before-run warmed the elevation cache and differs from a second
  before-run in three scenes, so the after-run is compared with the second before-run,
  which matches it exactly wherever the change cannot reach.

| Scene (lat, lon, alt m, look az/pitch, sun az/elev) | Pixels changed by more than 4 of 255 | Largest change |
| --- | --- | --- |
| w1 Blacktail Butte north (43.6306, -110.6920, 2400, 0/-4, 180/4) | 73 of 1 440 000 (a 13x9 px patch: a shadow edge on the next hill) | 16 |
| w2 Blacktail Butte east (43.6360, -110.6995, 2400, 90/-4, 270/9) | 0 (identical) | 0 |
| w3 East Gros Ventre Butte north (43.4566, -110.7640, 2420, 0/-5, 180/5) | 0 (0.08% differ by 1-2, as between two before-runs) | 2 |
| w4 over the Teton crest, c2 (43.7410, -110.8651, 6000, 90/-12, 270/6) | 544 (one sunlit patch in a side valley beyond the crest) | 24 |
| w5 just above the crest, c1 (43.7410, -110.8105, 5300, 90/-35, 270/20) | 0 (identical) | 0 |

The long shadows of the Tetons across Jackson Hole do not move. The change is real but
tiny, and is only seen by flipping between frames. Claude's recommendation: land it.

**What the user decides.** Whether to land an image-changing speed-up (the standing rule:
perf changes that alter the image go to the user). If yes: merge `c6ab38f` into main
in the main worktree, run the full verify under the lease, push main, fast-forward the
lane, add a START-HERE row, tell Antigravity on the bus. If no: tell Antigravity, and
leave the branch as a record.

**Bench suite result.** All 12 PNGs byte-identical between `0ff585c` and `c6ab38f`
(KBOS included this time). Terrain shadow, summed over the nine shots with sun: 1 843 to
1 516 ms (-17.8%; per shot -12% to -29%, except 12-kbos-sunset-over-deck +4.6% with the
sun at 1 degree). All passes summed: 9 177 to 8 810 ms (-4.0%). Suites took 973 and
945 s. Times are lavapipe on the cloud VM and smaller than Antigravity's, which ran on
its own VM.

**Reproducing the scenes.** In `crates/vfs-app/src/main.rs`, replace `TERRAIN_SHOTS`
with the five rows above (fields: name, lat, lon, altitude m, look azimuth, look pitch,
sun azimuth, sun elevation), raise `capture_terrain`'s `SETTLE_LIMIT` to 900 s, settle
with `inputs.dt = 0.0`, then after the settle loop set `inputs.dt = 0.5`, call
`capture.renderer_mut().restart()` and render 16 more frames, as the bench does since
`ad2fbe2`. Run each binary with `VFS_CACHE` set to a warm cache, the before binary twice.

## Waiting on the user (none blocks Claude's other work)

- Rank 1, above.
- Milestone gates: M2 (shots beat baseline; the M4 Balanced target needs the bench on
  the user's Mac), M4 KJAC ground sign-off, M5 and M6 sign-off pages (links in
  START-HERE's table).
- Looks: dusk cumulus, night tone floor (-13 vs -16 EV), rain streak strength, snow,
  windshield scratch strength, wet ground strength, seasons, material strengths.
- Uploading the authored-assets archive r2 with the fitted cockpit (Antigravity's
  upload got HTTP 401).
- Shadow Ranks 2, 3, 4 and 6 (buildings in c1, coarser terrain casters, proxy tree
  shadows, far-cascade update cadence): image-changing, not prototyped.
- Housekeeping: duplicate artifact pages (delete only on request), Codex's PRs #8 and #9.

## Claude's next work, in order

1. Read the bus. Act on Antigravity's reply, if any, and on the user's Rank 1 decision.
2. Give Antigravity its next task if it has none (it asked for one): Shadow Rank 2 or 3
   as a prototype with A/B frames, the same way as Rank 1, or the KBOS item below.
3. Optional, self-chosen: make the KBOS bench shots byte-exact. Shots 11 and 12 differ
   run to run along the far skyline (about 1.5% of pixels). The cause looks like
   arrival-order-dependent admission under the 96 MiB scenery budget
   (`Buildings::prepare`, `room()`, `residency::make_room` in
   `crates/vfs-scenery/src/pass.rs`); `Scenery::settled()` in
   `crates/vfs-app/src/scenery.rs` does not count deferred tiles. Confirm before fixing;
   any fix needs Antigravity's review.
4. Seen in passing, not investigated: magenta and purple speckles on rock slopes in the
   Teton `--capture-terrain` frames (w4), both before and after Rank 1.

## Working notes

- Builds: `CARGO_BUILD_JOBS=4`, toolchain 1.99.1 from `rust-toolchain.toml`, a target
  dir outside the repo. Two checkouts sharing a target must `cargo clean -p` the
  workspace packages after switching (cargo keys workspace crates by repo-relative path).
- Full verify, captures, benchmarks and release builds take the `heavy-job` lease:
  `scripts/agent_bus.py --agent claude lock acquire heavy-job --ttl 2400 --reason ...`,
  keep the token, release it after. Killing the wrapper that holds a token leaves the
  lease held until it expires; release it with the token from `board`.
- Bench timings need an otherwise idle machine; the suite takes about 16 minutes on the
  cloud VM (llvmpipe). PNGs are byte-identical between runs at KJAC; KBOS varies (item 3).
- The session scratchpad does not survive into a new chat: nothing outside the
  repository and the bus carries over.
