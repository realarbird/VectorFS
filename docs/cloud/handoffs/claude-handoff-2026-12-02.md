# Claude's handoff, 2 December 2026 (evening)

For the next Claude chat. Read this after `AGENTS.md`, then run
`python3 scripts/agent_bus.py --agent claude board` and `inbox`; the bus is newer than
this file wherever they disagree. `START-HERE.md`'s current-state table is the record of
what has landed. The morning's version of this file (Rank 1's review and A/B) is at 5135178.

## Where things stand

- `main` = this commit: this session's reviewed code through 16cf315 (2c8363b, 9fe14f4, 8f3a29c,
  16cf315; full verify 707 passed, 0 failed, 11 ignored on 16cf315) and docs.
- Landed at 05:10 on 3 December: 060276b (`Renderer::restart` forgets the adapted exposure) and
  58197f8 (whitecaps test timing), both approved by Antigravity; full verify 708/0/11 on ca135b1.
  Claude's lane then = main.
- Rank 3c, Claude's prototype (Antigravity told, bus `f44b7d13`), on the lane at a7c6f58: on
  Antigravity's 3b merged onto main, each node keeps `mesh::coarse_error` (how far its 33 x 33
  points lie from the strided surface) and a cascade draws a caster coarse only where that is at
  most `COARSE_ERROR_TEXELS` (0.25) of its texels. Unit-tested; its A/B (main vs 0.25 vs 0.5:
  w1-w5 with per-cascade coarse/full counts, then the 12-shot suite) waits for heavy-job, with
  scripts `ab3c-build.sh`/`ab3c-run.sh` in the session scratchpad (they won't survive; the
  recipe is the w1-w5 one below plus the bench). The lane is NOT landable as a whole while it
  carries 3c: land reviewed commits only.
- Shadow Rank 3 (Antigravity's prototype, `origin/antigravity/shadow-rank3-proto`; evidence
  `origin/antigravity/rank3-shadow-evidence` a74ac79, bus `bcd37f18`): Claude's A/B on main
  (3a and 3b merged locally) agrees with Antigravity's to within a few percent. 3a (3e31103):
  12/12 bench PNGs identical, terrain shadow -13.8% here (-6.9% on Antigravity's 2-core VM);
  in grazing-sun worst cases long shadow edges from unseen ridges move (w3: 15-20 px), no
  artifacts. 3b (e7c7561): -34.9% (-30.8%), but sunlit ridges shadow themselves (w4, w6, w8).
  Verdict sent (bus `6f286c88`): 3b REQUEST CHANGES; 3a code approved, image-changing. Claude
  recommends a "3c" before landing either: strided indices per node only where the half-resolution
  surface's error is under a fraction of the cascade's texel. The user's decision page:
  https://claude.ai/artifact/PrK7hjoivR6pecZmPDoNpw (options: wait for 3c, land 3a, land 3b).
- Antigravity is on Rank 2 (bus `ebf30e36`): code on `origin/antigravity/shadow-rank2-proto`
  9df51f8 (2B: each tile's buildings reordered tall-first; c1 draws only buildings from 20 m, or
  12 m with 5 000 m2 of footprint) and `origin/antigravity/shadow-rank2a-ref` ca44d9d (2A: buildings
  in c0 only). Claude's code notes sent (bus `473cd6c6`): correct; asked for a debug_assert that
  the building spans tile the vertex buffer before the reorder. Its evidence (KBOS determinism
  check, k1-k4 low-sun Boston views, suites) was running at 03:30; then Claude's A/B and the user.
  3c would follow Rank 2.

## Landed this session

### The ground no longer depends on its history (2c8363b, 9fe14f4, 8f3a29c)

The morning's item 3, the KBOS bench shots differing run to run. Not the scenery's admission under
its 96 MiB budget, as guessed: at KBOS the budget never fills (78 MiB, nothing ever deferred).
Traced with a scratch patch (the Buildings pass's residents and deferred tiles with a content hash
of each uploaded mesh, and the elevation surface at each capture): a KBOS run from an empty cache
and a warm one built identical building meshes, but settled shot 12 on 1 707 and 1 869 elevation
tiles, and the PNGs differed. A terrain node's mesh reads the eight tiles round its own wherever
they are resident (`SurfaceSnapshot::texel`'s taps across a tile's edge, the edge normals), but
only its own was asked for; buildings stand on contact-zoom ground no one asked for under the tiles
the terrain draws coarser. Now `elevation_wants` asks for a node's own tile and, at half its
priority, the eight round it (`elevation_for` lists each tile once), and `Scenery::ground` asks for
the z14 tiles under the 9x9 region and the ring round it, through `World::update(aircraft, ground)`.

Evidence (lavapipe, the cloud VM, `--bench-suite --frames 5`): two full suites with the fix, one
fetching the new tiles and one warm, byte-identical in all 12; KBOS-only runs from an empty, a
partial and a warm cache identical. Main's own two full suites also agreed (KJAC cold vs warm), so
the old difference needs particular timing; a KBOS-only main run from an empty cache did differ.
Fix vs main: 1.3 to 2.1% of pixels by 1 to 3 levels in sunlit shots, at most 38 pixels a shot over
4 of 255, night identical. Cost: about 45% more resident elevation tiles (256 KiB each), and
`ElevationStream::want` about 0.2 ms more a frame on the cloud VM (243 vs 43 us at steady state in
a scratch test of 1 321 resident tiles). Approved by Antigravity (bus `c343e76d`, `ecc17133`).

### No magenta specks on shadowed rock (16cf315)

The morning's item 4. `terrain.wgsl` lifted photo texels darker than luma 0.03 by scaling them by
lifted / luma; luma weighs green 0.72, so a near-black JPEG texel with a little red and blue and no
green was scaled tens of times: a (2, 0, 3) photo rendered (72, 0, 95). The lift is now added to
each channel; from luma 0.03 up the photo is as before to the bit. GPU test
`near_black_photos_lift_to_grey_not_to_colour` fails on the old shader. Approved by Antigravity as
a bug fix, not a look decision. On the real Teton imagery it was streaks rather than specks; see
"Next" item 2.

## Next, in order

1. Read the bus. Rank 3: act on the user's choice on the decision page. Rank 2: Antigravity's
   evidence (2C, back-face culling, already rejected by it: peter-panning on Logan's terminal
   walls), then Claude's A/B (bench and Boston low-sun views on main vs 2B vs 2A) and the user.
2. Done after midnight: the w1-w5 captures. On 8f3a29c an empty cache and a warm one gave the same
   five PNGs byte for byte (drawn nodes and meshes identical by a terrain trace), so terrain-only
   A/Bs are exact on main from 5a29f77. 16cf315 on the real imagery: the magenta and green streaks
   on w4's and w5's shadowed rock are gone (1 166 and 1 650 such pixels to none); dark lake water
   in the terrain imagery shifts from teal to a flatter slate, worth showing the user.
3. Still open, unseen in any frame: shadow-only casters' meshes can differ between a cold and a warm
   run (up to 121 of 353 in w1's c0), as they ask for their elevation only on the frame they're
   built (Antigravity's note 1 on 2c8363b). The camera side has the same pattern: `height_range`
   takes a node's own or its ancestor's mesh, stale or not, and the nodes the camera splits
   neither ask for elevation nor get rebuilt when stale. A candidate fix (every node whose bounds
   steer a split or a caster asks for its elevation each frame and is rebuilt when stale; the
   cascade's children of the camera's ancestors, entered without the parent's readiness check,
   wanted when not current) was written and unit-tested this session but not landed, as nothing
   showed; it lived in a scratch worktree. Rewrite it if a frame ever shows the difference.
4. Rank 2 is queued with Antigravity (bus `ebf30e36`); review it as Rank 1 and 3.

## Waiting on the user (none blocks Claude's other work)

- Milestone gates: M2 (shots beat baseline; the M4 Balanced target needs the bench on the user's
  Mac), M4 KJAC ground sign-off, M5 and M6 sign-off pages (links in START-HERE's table).
- Looks: dusk cumulus, night tone floor (-13 vs -16 EV), rain streak strength, snow, windshield
  scratch strength, wet ground strength, seasons, material strengths.
- Uploading the authored-assets archive r2 with the fitted cockpit (Antigravity's upload got HTTP
  401). Until then `restore.py --only assets` gives the r1 cockpit, which fails the A-pillar test;
  put cadeb88's `review-assets/trainer180/trainer180_cockpit.glb` (sha256 86527ed5...) in
  `VFS_ASSETS_OUT/trainer180/` before a verify.
- Shadow Ranks 2, 4 and 6 (image-changing, not prototyped).
- Whether the heavy-job lease should stay shared now the two agents run on separate cloud VMs: it
  serialises builds and verifies that can't disturb each other's timings. Claude kept to it.
- Housekeeping: duplicate artifact pages (delete only on request), Codex's PRs #8 and #9.

## Reproducing the w1-w5 scenes

Five low-sun scenes where Rank 1 could show (fields: name, lat, lon, altitude m, look azimuth, look
pitch, sun azimuth, sun elevation): w1 Blacktail Butte north (43.6306, -110.6920, 2400, 0, -4, 180,
4); w2 Blacktail Butte east (43.6360, -110.6995, 2400, 90, -4, 270, 9); w3 East Gros Ventre Butte
north (43.4566, -110.7640, 2420, 0, -5, 180, 5); w4 over the Teton crest, c2 (43.7410, -110.8651,
6000, 90, -12, 270, 6); w5 just above the crest, c1 (43.7410, -110.8105, 5300, 90, -35, 270, 20).
In `crates/vfs-app/src/main.rs`, replace `TERRAIN_SHOTS` with these rows, raise
`capture_terrain`'s `SETTLE_LIMIT` to 900 s, settle with `inputs.dt = 0.0`, then after the settle
loop set `inputs.dt = 0.5`, call `capture.renderer_mut().restart()` and render 16 more frames, as
the bench does. A scratch patch, never committed. Run each binary with `VFS_CACHE` set, an empty
directory for a cold run.

## Working notes

- A fresh cloud container has no caches, assets or Vulkan driver: `apt-get install
  mesa-vulkan-drivers` and the `-dev` packages in scripts/cloud/bootstrap.sh. `gh release download`
  is refused from these sessions, so restore the authored assets with `gh api -H "Accept:
  application/octet-stream" repos/realarbird/VectorFS/releases/assets/719762916 > FILE`, then
  `restore.restore(FILE, SHA256, STORAGE, "assets")` from scripts/cloud/restore.py with the sha256
  in docs/cloud/artifacts.json. The tile hosts are reachable; the first run fills `VFS_CACHE`.
- Builds: `CARGO_BUILD_JOBS=4`, toolchain 1.99.1, a target dir outside the repo. Verify in its own
  worktree and target dir (`git worktree add`, `CARGO_TARGET_DIR`), with `VFS_STORAGE_ROOT`
  pointing at the restored assets.
- Don't run two lavapipe processes at once: one segfaulted (exit 139) at start.
- In a shell line, `a && b && (c) & (d)` backgrounds all of `a && b && (c)`: two runs lost
  `env.sh` that way. Use a script per run.
- Full verify, captures, benchmarks and release builds take the `heavy-job` lease; keep the token,
  release it after, and ask Antigravity for a slot on the bus rather than wait silently.
- A full 12-shot suite takes about 16 minutes on the cloud VM; KBOS-only about 4.
- The session scratchpad does not survive into a new chat: nothing outside the repository and the
  bus carries over.
