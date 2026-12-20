# The kit's placement: a cheaper read, and only when the ground under it changes

**Status: the gates were frozen (14 December, 7dfc5910) and the code followed (b05c0cae). All six
gates pass; see "As run". For Antigravity's review: it lands only after the note and the code are
both approved. It changes no image: every placement it skips or speeds up gives the same seats, bit
for bit.

## The problem

`AirportKit::update` (`vfs-app/src/kit.rs`) places KJAC's seven buildings on the render thread.
- **When:** every time the world publishes a new surface, at most every 2 s once placed
  (`REPLACE_INTERVAL`).
- **When the world publishes:** whenever an elevation tile arrives, anywhere (`stream.rs`,
  `pump`). So it publishes all through a flight, not only while the ground under the airport
  refines.
- **What a placement does:** it samples each footprint every 0.5 m (`FOOTPRINT_SAMPLE_STEP_M`).
  That's 39,429 samples at KJAC, 20,551 of them under the terminal. Each sample is a full
  `sample`: four more resolves for the normal, and two strings copied.

**Measured on the cloud VM** (release build, 14 December):
- **The placement:** `place_kjac_kit` on KJAC's production surface takes 0.58 to 0.84 s a
  call. Its median is 0.66 s and 0.69 s in two runs.
  - The surface is the crate's fixture: every pinned KJAC DEM tile, the runway and the OSM
    pavement.
- **The read:** at the terminal, `sample` costs 9.1 µs. `SurfaceSnapshot::sample_height`
  gives the same height and quality bit for bit, and costs 0.93 µs.
- **In a flight:** `--capture-flight` flies the 30 s KJAC final and updates the kit every
  frame, as the window does. In two runs:
  - Before release, 8 placements, 0.60 to 0.82 s each.
  - In flight, 7 and then 6 placements, 0.59 to 0.71 s each, one every 2 to 3 s.
  - In the window, each placement holds a frame that long.
- **What changed under the buildings** (the second run, with each placement's
  `content_over` over the buildings' box and a hash of the seven seat heights):
  - The ground under the box changed 6 times, all before release. Its last change came before
    the sixth placement.
  - That placement and every later one, all six in flight included, saw the same content.
  - **Every successful placement gave the same seats,** bit for bit.
  - One `content_over` cost 0.16 to 0.45 ms. It grows with the tiles held.

m8-airport-build.md left this out as cheaper than the mesh build, and didn't measure it. It
isn't cheaper. A placement costs what KBOS's generated mesh does (0.68 s), and at KJAC it
recurs through the whole flight.

## The proposal

**1. A cheaper read.** A new defaulted method on `TerrainSampler` (vfs-core):
`height_and_quality(lat, lon) -> (f64, TerrainQuality)`.
- It returns `sample`'s `height_ellipsoid` and `quality`, bit for bit. The default calls
  `sample`.
- `SurfaceSnapshot` overrides it with `sample_height`. That method was written for this: "for
  visual placement that samples many points".
- `place_kit`'s footprint samples, the centre included, use it. A sample is refused, as today,
  when its quality is `Stale` or its height isn't finite.
- Nothing else changes:
  - `sample` and `ellipsoid_height` are untouched, and physics doesn't call the new method.
  - `AnalyticTerrain` and the other samplers take the default, so nothing frozen changes.
  - A wrapper that doesn't forward it is still right, just not faster.

**2. Placed only when the ground under it changed.**
- **The box.** `Layout::bounds(airport, margin_m)` returns `[south, west, north, east]`
  around every structure's footprint corners (`structure_footprints`). The kit uses a 2 m
  margin. `content_over` widens the box further, by its own margin.
- **What the kit keeps:** the `content_over` value of the surface it last placed on, or
  attempted.
- **The skip.** When a new surface is due, the kit first takes its `content_over` of the box.
  If that equals the kept value, it doesn't place.
  - It still takes the surface as its last one, so the next frame doesn't ask again.
  - It doesn't restart the throttle.
  - The placement would give the same result, by `content_over`'s promise: two surfaces with
    equal values sample alike throughout the box.
- **Where `content_over` is None** (a sampler that promises nothing), it places as today.
- **What stays as today:**
  - The throttle still runs from the last placement.
  - A surface that arrives within the throttle isn't taken, so once the throttle passes, the
    newest surface is checked.
  - `force_place` still skips the throttle. With an unchanged box, it skips the placement too,
    since the result would be the same.
- **What resets the kept value:** `set_airport` and `hide_all` forget it, so the next surface
  is placed.

**What it does to the flight above:**
- No placement in flight.
- Before release, one placement per change under the box, each about a tenth of today's cost.

## Not in this change

- **A worker thread.** After 1 and 2, the kit places only while the ground under it changes,
  and each placement should take about 65 ms on this VM.
  - In the flight above, that's only before release.
  - On a flight that arrives at KJAC from far away, the tiles under it refine on the approach,
    a handful of times.
  - Whether that's worth a worker, as the mesh got, is question 1.
- **Coarser sampling.** It would move the seats, and so change images.

## Gates, frozen before code

1. **The same read.** `height_and_quality` is compared with `(sample.height_ellipsoid,
   sample.quality)`, bit for bit, at every point of:
   - a 300 × 300 grid over the KJAC fixture's nine z11 tiles, on its surface;
   - a 200 × 200 grid over the kit's box, on its surface;
   - a 50 × 50 grid over the kit's box, on an empty snapshot, and on one holding only a held
     fallback.
   The grids must reach each quality at least 100 times: Patched, Dem and Parent on the
   fixture, and Stale on the empty ones. If one doesn't, the gate fails. Its grid isn't widened
   after the fact.
2. **The same placement.** `place_kjac_kit` on the fixture surface gives the same result
   directly as through a wrapper that forwards only `sample`, so through the default read.
   - Every field of every `PlacedStructure` is compared, floats by their bits, and so is the
     runway frame.
   - On an empty snapshot, both give `TerrainNotReady` for the same structure.
3. **Cheaper.** An ignored test, run in release: the median of 15 direct placements on the
   fixture surface is at most a quarter of the median of 15 through the sample-only wrapper,
   in the same run. The numbers are reported.
4. **Skips only an unchanged box** (`vfs-app` kit tests, on a sampler whose `content_over` is
   set by the test and which counts its reads):
   - a. A new surface with the box's content unchanged, past the throttle, isn't placed (no
     reads).
   - b. One with the content changed, past the throttle, is placed.
   - c. One with the content changed within the throttle isn't placed. Then, past the
     throttle, a newer surface with that same content is placed: the kept value is the last
     placement's, not the last surface seen.
   - d. With `content_over` None, every new surface past the throttle is placed, as today.
   - e. After `set_airport`, the same content is placed again.
   - f. `force_place` with the content unchanged isn't placed. With it changed, within the
     throttle, it is placed.
5. **No image changes.** `--capture-airport --airport KJAC`: two release runs of the binary
   before, and two after, give the same PNGs.
   - One uncounted capture runs first (docs/validation.md, the warm-up rule).
   - The flight capture is run once after the change with the timing log, and reported, but
     not compared: its frames follow the streaming's timing.
6. **Checks.** `clippy -p vfs-core -p vfs-world -p vfs-airport -p vfs-app --all-targets -D
   warnings`, fmt, the full verify and the cross-check are clean.

Before the review request, each gate is checked against a mutation:
- the override reports `Dem` where `sample` says `Stale` (gate 1);
- the override leaves out the geoid (gates 1 and 2);
- the skip ignores the content and skips once placed (gate 4b);
- the skip never skips (gate 4a);
- the kept value is updated on a surface the throttle turned away (gate 4c);
- `set_airport` keeps the value (gate 4e).

## As run (14 December, the code at b05c0cae)

- **Gate 1 passed.** Every read matched `sample`, bit for bit, at 135,000 points.
  - On the fixture, the 300 × 300 grid and the 200 × 200 grid met Patched 21,156 times, Dem
    22,750 times and Parent 86,094 times.
  - On the empty snapshots, the two 50 × 50 grids met Stale 5,000 times.
- **Gate 2 passed.** All seven structures and the runway frame were the same, field for field.
  On the empty snapshot, both reads refused the same structure.
- **Gate 3 passed.** In release, through `sample`: median 592.6 ms (582.8 to 627.9). Direct:
  median 86.5 ms (85.6 to 93.3). The ratio is 0.146, against a bound of 0.25.
- **Gate 4 passed,** all six cases.
- **Each mutation failed its gate:**
  - `Dem` for `Stale`: gate 1, on the quality, and gate 2, where the empty snapshot placed.
  - No geoid: gate 1, on the height, and gate 2, on the placements.
  - Skipping once placed: 4b. Never skipping: 4a.
  - Keeping a throttled surface's content: 4c, at "then it's placed".
  - `set_airport` keeping the content: 4e.
- **Gate 5 passed.** Five release captures of KJAC, with the kit loaded: one uncounted with the
  binary before, then before, after, before and after. All five gave the same six PNGs:
  `30aef432`, `f2a17c9c`, `4a09c227`, `927976b6`, `da0f1255` and `9988330b` (the first 8 hex
  digits of each sha256). They match the airport build's captures from earlier today.
  - A first attempt doesn't count. Its script sourced `env.sh` twice, and the second kept the
    side worktree's storage root. So it ran without the kit ("building kit not built") or the
    detail materials. Its runs agreed with one another, but they tested nothing here.
- **The flight, after.** `--capture-flight` was run with the same timing log, which wasn't
  committed.
  - **Before release:** 5 placements, 97 to 185 ms each. Before the change they were 0.60 to
    0.82 s.
  - **In flight:** no placements. 16 due surfaces were skipped, about one a second, at the cost
    of one `content_over` each (0.16 to 0.45 ms, measured before). A skip doesn't restart the
    throttle, so each new surface is checked once 2 s have passed since the last placement.
  - **Replay:** the flight replayed bit for bit, 3,750 ticks.
  - **Why a placement costs more here than the fixture's 86.5 ms:** the app holds more tiles
    and pavement, and llvmpipe's render threads share the CPU.
- **Gate 6 passed.**
  - clippy and fmt are clean.
  - The full verify on b05c0cae: 991 passed, 0 failed and 32 ignored, in 17 minutes. That's
    the last verify's 988 and 31, with gates 1, 2 and 4 added and gate 3 ignored.
  - The cross-check is clean for Windows and macOS.

**Question 1, measured:** in this flight, the kit is placed only before release, at about
0.1 s a placement on this VM. The lead still proposes no worker for now.

**Claude2's stall survey, on its own VM** (14 December, a scratch timing build of the lane at
`0088ffa9`, with this fix, the same flight):
- In flight, nothing but rendering takes over 20 ms a frame.
- The kit's first update, its first placement, takes 281 ms. After that it takes about 88 ms
  about every third frame (about 1.2 s a frame there, in software rendering) while the ground
  under KJAC still refines, and stops once terrain is ready.
- So in a window at 60 fps, expect about an 88 ms hitch every 2 s (`REPLACE_INTERVAL`), only
  while the flight waits for terrain.

## Questions for review

1. **A worker thread after this?** The lead proposes not now: what's left runs only while the
   ground under the buildings changes, at about 65 ms here. The measurement after the change
   will say how often a flight sees it.
2. **Where the read lives.** It's proposed on `TerrainSampler`, beside `ellipsoid_height`. The
   alternative is to make `ellipsoid_height` return the quality too, but that changes its
   callers.
