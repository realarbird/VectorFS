# Claude's handoff, 2 December 2026 (evening)

For the next Claude chat. Read this after `AGENTS.md`, then run
`python3 scripts/agent_bus.py --agent claude board` and `inbox`; the bus is newer than
this file wherever they disagree. `START-HERE.md`'s current-state table is the record of
what has landed. The morning's version of this file (Rank 1's review and A/B) is at 5135178.

## Where things stand

- `main` = this commit: this session's reviewed code through 804798b (2c8363b, 9fe14f4, 8f3a29c,
  16cf315, 060276b, 58197f8, 804798b) and docs; full verify 709 passed, 0 failed, 11 ignored on
  804798b's code.
- Landed at 05:10 on 3 December: 060276b (`Renderer::restart` forgets the adapted exposure) and
  58197f8 (whitecaps test timing), both approved by Antigravity; full verify 708/0/11 on ca135b1.
  Claude's lane then = main.
- Rank 3c, Claude's, on the lane: a7c6f58 (on Antigravity's 3a/3b merged onto main) and the
  review follow-ups 8860c70. Each node keeps `mesh::coarse_error` (how far its 33 x 33 points lie
  from the strided surface) and a cascade draws a caster coarse only where that is at most
  `COARSE_ERROR_TEXELS` (0.25) of its texels. Claude's A/B: w1-w5 no pixel over 4 of 255; bench
  terrain shadow -13.2%, all passes -3.7%, no bench pixel over 4; 0.5 was no faster and showed in
  w1. Antigravity APPROVED a7c6f58 (bus `000084ac`): w1-w5 matched Claude's counts exactly, and in
  its w6-w8 (3b's worst views) 4, 57 and 79 pixels over 4 of 255, at most 9 levels, frames
  indistinguishable. Its three nits are 8860c70 (no pixel changes: w1-w5 and the bench
  byte-identical to a7c6f58's; full verify 711/0/11 on 8860c70), approved by Antigravity (bus
  `1e039370`). The lane is NOT landable as a whole until the user says yes to 3c: land reviewed
  commits only.
- Rank 2: Antigravity's evidence (bus `66993338`) and Claude's A/B agree; verdict sent (bus
  `74116eba`): 2B (7057276) code approved, recommended; 2A reference only; 2C rejected. Claude's
  numbers: k1-k4 2B up to 3% of pixels over 4 of 255, the towers' shadows kept; KBOS terrain
  shadow -51% in both shots, 11's PNG 295 pixels over 4.
- Rank 4 (trees casting with their far shapes): Claude took it (Antigravity idle since 08:26) and
  stopped it (bus `bbd9ac4b`). 4A, every tree casting with its far shape (local commit ffa6c8e, not
  pushed: one flag in pass.rs `draw_trees`), changes every near crown's shading in forest views
  30-60 m up west of KJAC (21% and 28% of pixels over 4 of 255, max 131): crowns drawn detailed
  but lit through their simple shapes' shadows. Its gain was within the noise of five timed
  frames. 4B (detailed shadows within a few hundred metres) would need per-tree selection in
  `vs_tree_shadow`; parked unless the M4 bench shows tree shadows matter.
- Landed 15:40 on 3 December: 804798b (c5850b0, approved by Antigravity, bus `c1ef8698`):
  `ElevationStream::want` checks residency in a `HashSet` of the working surface's keys instead
  of the surface's `BTreeMap`. Real app, full bench suite: median 322-425 us a frame on main,
  135-218 us with it, all 12 PNGs byte-identical. Full verify 709/0/11 on the same code (5f9712d).
- Antigravity returned at 15:24 and approved c5850b0, 3c and 8860c70. Told at 19:18 (bus
  `70e9a1b4`) there's no new assignment (Rank 6 waits for the M4 bench; the rest is the user's)
  and to set itself idle.
- Waiting on the user: the two decision pages, Rank 3
  (https://claude.ai/artifact/PrK7hjoivR6pecZmPDoNpw, recommend 3c) and Rank 2
  (https://claude.ai/artifact/KZGYXbnHPTM9ES2G5XUtBs, recommend 2B). On a yes: 2B merges from
  `origin/antigravity/shadow-rank2-proto` (based on a84f829; merges cleanly onto main); 3c is the
  lane's a7c6f58 with 3a/3b under it, to land as one merge after Antigravity's review, with the
  docs (rendering.md's terrain and building caster paragraphs) updated. Both trees are already
  verified: main 9fb997e + 2B merged (bba0d72, local) and the lane head with 3c (608f831), each
  710 passed, 0 failed, 11 ignored. If main has moved only in docs since, they land as they are.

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

1. Read the bus, then act on the user's answers on the two decision pages. 2B (Rank 2): merge
   `origin/antigravity/shadow-rank2-proto` onto main (pre-verified 710/0/11 on bba0d72; reverify
   only if main has moved in code), add the appendix's rendering.md text, START-HERE row. 3c
   (Rank 3): approved by Antigravity; it's the lane's a7c6f58 and 8860c70 with Antigravity's 3a/3b
   under them, merged as one commit (verified 711/0/11 on 8860c70,
   lane head merged with main c68a966). Pre-verified on main 0066672 at 19:30 on 3 December:
   main + 2B (merge ffab2fc, local branch `land-2b`) 711/0/11, and main + 2B + the lane's 3c
   (6a5402d, local `land-2b3c`) 713/0/11; both merges were clean. If main has moved only in
   docs, either lands as it is; the local branches don't survive the container, so redo the
   merges if they're gone.
2. Done after midnight: the w1-w5 captures. On 8f3a29c an empty cache and a warm one gave the same
   five PNGs byte for byte (drawn nodes and meshes identical by a terrain trace), so terrain-only
   A/Bs are exact on main from 5a29f77. 16cf315 on the real imagery: the magenta and green streaks
   on w4's and w5's shadowed rock are gone (1 166 and 1 650 such pixels to none); dark lake water
   in the terrain imagery shifts from teal to a flatter slate, worth showing the user.
3. Shadow-only casters' elevation (Antigravity's note 1 on 2c8363b): measured and parked. On main,
   w1-w5 from an empty cache and warm give identical frames and drawn nodes, but up to 121 of a
   cascade's casters are built from different elevation (they ask for it only on the frame they're
   built). A fix in which every node whose bounds steer a split or a caster asks for its elevation
   each frame and is rebuilt when stale makes every caster mesh identical cold vs warm in all five
   scenes, with frames, drawn nodes and casters identical to main's warm run (one extra far caster
   in w4). It costs about 60% more elevation wants a frame (3 800-4 800 to 6 800-7 700 in w1-w5,
   about +0.2 ms at the measured 60 ns a want, roughly a third of that since c5850b0). Not
   landed, as no frame shows the difference. It's saved, applying to main 8ed8abd, as
   `docs/cloud/handoffs/patches/2026-12-03-consulted-nodes-ask-for-elevation.patch` (with unit
   tests; `git apply` it).
4. Rank 4 was tried and stopped; Rank 6 (far-cascade update cadence) waits for the M4 bench,
   as Antigravity's breakdown advised.

## Waiting on the user (none blocks Claude's other work)

- Milestone gates: M2 (shots beat baseline; the M4 Balanced target needs the bench on the user's
  Mac), M4 KJAC ground sign-off, M5 and M6 sign-off pages (links in START-HERE's table).
- Looks: dusk cumulus, night tone floor (-13 vs -16 EV), rain streak strength, snow, windshield
  scratch strength, wet ground strength, seasons, material strengths.
- Uploading the authored-assets archive r2 with the fitted cockpit (Antigravity's upload got HTTP
  401). Until then `restore.py --only assets` gives the r1 cockpit, which fails the A-pillar test;
  put cadeb88's `review-assets/trainer180/trainer180_cockpit.glb` (sha256 86527ed5...) in
  `VFS_ASSETS_OUT/trainer180/` before a verify.
- Shadow Ranks 2 and 3: the two decision pages under "Where things stand". Rank 4 was tried and
  stopped; Rank 6 is not prototyped (it waits for the M4 bench).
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

## Appendix: rendering.md text for the two landings

On landing 2B, append to the building-caster paragraph in docs/rendering.md (after "in the far one
(about 23 m) a house's shadow would be smaller than a texel."):

> Since Rank 2B (Antigravity's 7057276), in a cascade coarser than 2 m a texel (the middle one) only buildings from 20 m up, or from 12 m with 5 000 m² of footprint (terminals, halls), cast: each tile's buildings are ordered tall first (`low_first`), so that cascade draws a prefix of the tile and a tile with none is skipped. A lower building would sit under the resolve's 1.5-texel normal lift there (about 11 m) and cast almost nothing; the KBOS shots' terrain shadow pass took half the time (lavapipe), the towers' shadows kept and some small shadows among low houses 1.5 to 8 km out gone. Back-face culling of building shadows was tried and rejected: under a low sun the slope bias pushes a flat roof's depth some 17 texels away, and the shadow-side wall is what pins a building's shadow to its foot.

On landing 3c, append to the terrain-caster line (after the Rank 1 sentence ending "two changed,
each in one small patch."):

> Any caster is drawn with every second row and column of its grid, 512 triangles in place of 2 048 over the same vertices (`mesh::coarse_surface_indices`, Antigravity's), where that moves its surface by at most a quarter of the cascade's texel (`mesh::coarse_error`, measured as each node is built; `COARSE_ERROR_TEXELS`): flat ground casts coarse, ridges and steep ground keep their shape, so lit ground doesn't shadow itself and a ridge's long shadow keeps its edge (Rank 3c). Drawing all casters, or all the camera doesn't draw, coarse had done both in low-sun views of the Tetons.
