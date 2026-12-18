# Taxiway asphalt: one midpoint per edge, so the coverage test passes on every platform

**Status: proposed (18 December), a note before code, for Antigravity's review. The user chose
a note over a diagnostic run on macOS and Windows (18 December, 04:16 UTC), so everything below
was measured on Linux. The gates were frozen in `c318c06b`, before any code. The code followed
the same day, ahead of the note's review, as the route work's step 2 did: `d3296b6b`, on the lane.
Gates 1-4 and 6 pass. Gate 5's captures aren't byte-identical, by a few pixels at one level, so
they go to Antigravity for a look, as the gate says ("As run", at the end). Gate 7 waits on the
user.**

## The problem

On 16 December's CI run (main `58bbb559`, run 49723086197), macOS and Windows failed verify at one
vfs-airport test, `geometry::taxiways::tests::asphalt_covers_the_taxiways_and_fills_the_aprons`
(taxiways.rs:989, "a centreline point off the asphalt"). It passes on Linux. Verify stops there,
so neither smoke test (offscreen or windowed) ran on either platform.

The test takes KJAC's taxiway plan, brings the pavement's triangles back from latitude and
longitude (radians) to local metres, and checks every centreline segment at t = 0, 0.25, 0.5
and 0.75. Each point must be inside some triangle, to 1e-9 m² on the edges' cross products:
about 1e-10 m off a 10 m edge.

## What causes it (measured on Linux, 18 December)

The three platforms' maths libraries differ in the last bits of `hypot`, `sin`, `cos` and `pow`,
which vfs-airport calls through std. Those bits decide where a flaw in the strips shows:

1. **A strip's centre is computed twice.** A taxiway segment's asphalt is a rectangle, cut into
   two triangles along its diagonal. `subdivide` then splits each triangle along its longest edge
   until no edge is over 12 m. Each triangle's first split is at the diagonal's midpoint, the
   strip's centre, computed as `along(a, b − a, 0.5)` from that triangle's own corner. The two
   triangles list the diagonal from opposite ends, `[pl, pr, qr]` as qr to pl and `[pl, qr, ql]`
   as pl to qr. So the centre comes out as qr + (pl − qr)/2 in one and pl + (qr − pl)/2 in the
   other. These can differ by one ulp, and where they do, the strip's two halves meet at two
   slightly different centres.
2. **The trip through radians moves every corner by about a nanometre.** The plan stores the
   pavement in radians. One ulp of KJAC's latitude (0.76 rad) is 0.7 nm, and of its longitude
   about 1 nm. A corner that the triangles share moves with them, so a mesh whose triangles share
   bit-identical corners stays closed. The earlier probe moved every corner by up to 1 µm, each by
   an amount fixed by its own bits, and no centreline point fell off. Two copies of one centre,
   though, can round apart. They leave a sliver or an overlap about a nanometre wide around the
   centre, which is wider than the test's tolerance.
3. **The centreline's t = 0.5 point is exactly the strip's centre.** Where a strip has two
   centres, whether that point lands in the sliver depends on the last bits.
4. **Which strips have two centres depends on `hypot`.** The corners come from the segment's
   normal, d / |d|, so another library's `hypot` doubles the centre in other strips.

The probes were throwaway, not committed. They replaced `length()` (std `hypot`) with others:
- a naive √(x² + y²);
- vfs-core's `math::hypot`, V8's algorithm;
- glibc's result moved one ulp up, or down, at inputs picked by a hash, under three hash seeds
  each way.

Each variant counted two things across KJAC's 299 strips:
- strips with a seam not shared bit for bit, meaning an edge that two triangles don't share with
  identical corners and that isn't on the strip's rim;
- centreline points off the asphalt, by the test's own check.

| `hypot` | Strips with an unshared seam | Points off (of 1,196) |
| --- | --- | --- |
| std (glibc, today's Linux) | 9 | 0 |
| naive √(x² + y²) | 10 | 1: taxiway 3, segment 16, t = 0.5 |
| vfs-core `math::hypot` | 9 | 1: the same point |
| glibc + 1 ulp, three seeds | 7, 7, 9 | 0, 0, 0 |
| glibc − 1 ulp, three seeds | 9, 13, 12 | 0, 0, 1 (the same point) |

All of them give 18,302 triangles. In the five variants checked for it (std, naive, vfs-core's
and one seed each way), no corner lies inside another triangle's edge. So the only flaw is the
doubled corners. At the failing point, the triangles around the centre had edge products of
1.1e-9 to 6.2e-9 m² in size after the round trip. That is the nanometre sliver measured against
the 1e-9 tolerance.

So Linux passes by luck: 9 of its strips have unshared seams too, and none happens to swallow a
centreline point. Apple's libm and Microsoft's are different libraries again. That they fail the
same way is an inference, not an observation, because the CI log doesn't say which point fails.

## Why not switch the maths to vfs-core's

That was the second option as first written in the handoff (18 December): use vfs-core's
portable functions in the airport geometry, so all three platforms compute the same bits. The
probes rule it out as the fix. With vfs-core's `hypot`, the test fails on Linux too, at the same
point. Portable maths would make the platforms agree, but on the failure. The bug is the doubled
seam; the maths library only decides where it shows.

## The proposal

One line in `subdivide`: an edge's midpoint is computed symmetrically,
`[(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5]`. Floating-point addition is commutative, so both
triangles that split an edge get the same bits, whichever end they start from.

- **Tried on Linux (probe, not committed):** 0 unshared seams and 0 points off in all nine
  variants. Still 18,302 triangles, and vfs-airport's other tests pass unchanged (51 in the
  library, plus its integration tests).
- **It reaches every caller of `subdivide`:** the strips, the round joints, the aprons, and the
  layouts generated from vector tiles at airports without a bake (m8-pavement.md). A corner moves
  by about an ulp at most, around 1e-14 m at 2 km from the reference point, far below the f32 the
  GPU draws in. So the captures are expected to be unchanged.
- **Unchanged:** the test, its tolerance and the maths library. With shared seams, the trip
  through radians moves each shared corner once for all its triangles, so the tolerance no
  longer decides anything.

Not in this change:
- **Porting vfs-airport's geometry to vfs-core's portable maths.** With shared seams, the test
  doesn't need it. It would make the airport geometry, and so the captures, bit-identical across
  the three platforms. If that's wanted, it gets its own note.
- **The test's tolerance**, which is finer than the round trip's nanometre. The gates rule keeps
  a test as it is unless review agrees otherwise, and once the fix is in, the tolerance doesn't
  matter.

## Gates (frozen before code)

1. **The failing test passes unchanged on Linux**, with all of vfs-airport's tests.
2. **A new test, `taxiway_strips_share_their_seams`.** For every KJAC taxiway segment, each edge
   of its strip's triangles is either shared by exactly two triangles with bit-identical corners,
   or lies on the strip's rim (within 1e-9 m). Measured by the probe, it fails on today's code on
   Linux (9 of 299 strips), and it must pass after the change. Its result doesn't depend on the
   maths library: the midpoint is the same bits from either end on any platform.
3. **Mutation:** put back `along(a, sub(b, a), 0.5)` and the new test must fail on Linux, then
   restore the line.
4. **The probe, rerun on the change:** all nine `hypot` variants give 0 points off and 0 unshared
   seams. It stays uncommitted, since it needs a hook in `length()`, and its log goes in the
   as-run.
5. **Captures:** KJAC `--capture-airport` (its six views), and KBOS `--capture-airport
   --generated-pavement painted`, before and after. They should be byte-identical. If any pixel
   differs, the differences are listed and go to Antigravity for a look before landing. That is
   not a gate to loosen.
6. **The usual checks:** fmt and clippy (-D warnings, all targets), `cargo xtask verify` on
   Linux, and the cross-check builds for Windows and macOS.
7. **macOS and Windows themselves:** only a run there shows the test passing. Such a run is by
   hand, on the user's word, and isn't part of landing unless they ask. Until then, the fix is
   shown on Linux, against emulated libraries.

## Cost and risk

- One line of code and one test. Corners move by an ulp at most, and only where the two old
  computations disagreed.
- The probes emulate other libraries; they don't run Apple's or Microsoft's. If the fix doesn't
  cure macOS and Windows, the next run there shows it, and the diagnostic run (the test prints the
  failing point and the triangles around it) remains the way on.

## As run (18 December)

The code is `d3296b6b`: the one line in `subdivide`, with a comment, and the new test. The gates'
logs are in the cloud session's gate folder (`/home/user/vfs-gates/taxiway-seams`). The probe's
script and the pixel comparison are there too, since neither is committed.

| Gate | Result |
| --- | --- |
| 1. The failing test, unchanged | Passes, with all of vfs-airport's tests: 52 passed and 1 ignored in the library, the integration tests all passing |
| 2. `taxiway_strips_share_their_seams` | Fails on the parent: 9 of 299 strips, (taxiway, segment) (3, 10), (3, 11), (3, 12), (3, 13), (3, 15), (3, 18), (6, 5), (7, 3) and (7, 6). Passes with the change |
| 3. Mutation | `along(a, sub(b, a), 0.5)` put back: the new test fails, the same 9 strips. The line restored |
| 4. The probe | On the change, all nine `hypot` variants: 0 unshared seams and 0 points off, 18,302 triangles each. On the parent, for the record, it gives this note's table exactly |
| 5. Captures | Not byte-identical, below. Sent to Antigravity for a look |
| 6. The usual checks | fmt and clippy (in verify) clean. `cargo xtask verify` on Linux: 80 results, 1,166 passed, 0 failed, 51 ignored (one more passed than route step 2's run: the new test). Cross-check: Windows (MSVC) and macOS (aarch64) clean |
| 7. macOS and Windows | Not run. By hand, on the user's word |

**Also measured, not a gate: the aprons.** Each apron's earcut triangles, split by `subdivide`,
were checked the same way. An interior edge (not along the apron's rings) has to be shared by two
triangles bit for bit.
- KJAC's large apron, 7,944 triangles: on the parent, 802 interior edges weren't shared. With the
  change there are none, and no corner lies inside another triangle's edge.
- Its small apron, 372 triangles: none on either.

So the change closes the aprons' hairline seams too. The test only checks their area, which
seams don't change.

**Gate 5, the captures.** For each airport there were three runs, each on a copy of one warm
cache: before, after, and before again to measure run-to-run variation.
- **The before build** is route step 2's, built from `082085a9`. Its code is the same as
  `d3296b6b`'s parent: everything committed since is docs.
- **KBOS's views:** the frozen text names none, and the KBOS capture refuses to run without
  one. The first attempt stopped at once, with no image. So these are m8-pavement-retry.md's two
  views, chosen there before any image was taken: `apron:42.3620,-71.0150,315,60,-25` and
  `field:42.3656,-71.0096,0,400,-45`.
- **The generated layout** was the same in all KBOS runs (`506ae1cf…`, 156 features).

| View | Before against before again | After against before |
| --- | --- | --- |
| KJAC 01-threshold-19-day | identical | identical |
| KJAC 01-threshold-19-night | identical | 1 pixel, by 1 level |
| KJAC 02-apron-day, -night | identical | identical |
| KJAC 03-taxiway-a-day | identical | 2 pixels, by 1 level |
| KJAC 03-taxiway-a-night | identical | 3 pixels, by 1 level |
| KBOS apron-day, -night | identical | identical |
| KBOS field-day | identical | 3,629 pixels (0.25%): 3,625 by 1 level, 3 by 2, 1 by 4 |
| KBOS field-night | identical | 3 pixels: 2 by 1 level, 1 by 5 |

Levels are out of 255 in any channel, of 1,440,000 pixels a view.

**The difference comes from the change, not the build.** The parent's code, built fresh from the
same target folder, reproduces the before images exactly (all four KBOS views). The change,
rebuilt, reproduces its own binary byte for byte.

**KBOS field-day's differences aren't on the pavement alone.** They are scattered across the whole
frame, densest over the water. As many pixels are brighter as darker, and the mean is
unchanged: 102.63198 before, 102.63202 after.
- The frame has passes that couple the whole image: the exposure histogram, bloom's downsample
  chain, ambient occlusion and screen-space reflections through the depth buffer, and 16
  accumulated frames.
- So a change anywhere in the pavement's pixels can tip pixels everywhere that sit on a rounding
  edge. That is the likely way here, but it isn't proven.
- The few pixels over one level (4 in field-day, 1 in field-night) are single pixels.

Antigravity's ruling is asked on whether these differences are acceptable as they are. The gate
isn't loosened.

