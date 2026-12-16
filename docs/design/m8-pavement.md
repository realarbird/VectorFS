# M8 part 5: streamed pavement

Part 5 of the M8 plan (`docs/design/m8-plan.md`). It covers taxiways and aprons at every airport
in the table, generated from the OpenStreetMap aeroways in the vector tiles the app already
streams. Today only KJAC has them, from a hand bake. Elsewhere, off the runways, the physics
sees grass.

**Status:** steps 1 to 3 landed on main (16 December, in the fast-forward to `58bbb559`).
Antigravity approved the note and its gates (bus `4c2fc561`, with the lead as owner), step 1
(`f57c3124`, bus `a7f5e590`), the Q1 and Q2 follow-up (`90a30c9f`, bus `3d21f812`), step 2
(`15342969`, bus `a520ed5c`) and step 3 (`efd5a9ec` and `25513d2f`, bus `e8162fe4`). The user saw
KBOS's captures and chose A, lines and lights (gate 11, below). The retry for a tile that got no
answer (m8-pavement-retry.md) landed too; its follow-up `c5c24946` is in review. The note as
drafted on 13 December follows.

## What exists (surveyed 13 December, the lane at `c95963ee`)

**KJAC's bake.** `crates/vfs-world/data/pavement/KJAC` holds `pavement.json`, made by
`vfs-bake pavement` from an OSM API extract.
- It has 31 taxiway ways and 2 apron relations.
- Its width is 20 m and its material asphalt, both inferred from `config.json`.
- Its height is runway 19's plane, flat across the runway and clamped at its ends.
- `Pavement::for_airport` and `PavementLayout::for_airport` include it for KJAC only.

Three consumers read the same validated bake:
- **The surface** (`surface.rs`) flattens the pavement, with the runway's blend taking priority
  near the runway. It adds the A1 shoulder and the paved friction class.
- **The contact materials.** Two ways carry an OSM `surface=asphalt` tag (B, way 1358895164,
  and B2, way 1432171921), and only they give an explicit material. The rest are inferred.
- **The drawing** (`vfs-airport`'s `TaxiwayPlan`) draws the pavement's asphalt triangles,
  yellow centerlines and blue edge lights.

The bake's hash goes into the surface's patch hash (`vectorfs-pavement-surface-v2`), its replay
identity (`vectorfs-pavement-v2`) and both contact material identities
(`vectorfs-contact-material-v1`).

**The tiles hold the same features.** The z14 OpenFreeMap tiles have an `aeroway` layer, which
`vfs-world` already decodes as `Aeroway { class, reference }`.
- At KJAC, the tiles' taxiway and apron features match the bake's 33 one for one, by OSM id
  and `ref`. A feature's id is the OSM id × 10, plus 2 for a way or 3 for a relation.
- The geometry agrees:
  - Every baked centerline lies within 0.51 m of the tiles' lines (the worst is A2; the median
    over the 31 is 0.30 m), and the tiles' lines lie within 0.51 m of the bake.
  - The apron boundaries lie within 0.45 m (relation 2793995) and 0.25 m (relation 19637409)
    of the bake's.
  - The apron areas agree:

    | Ring | Bake | Tiles |
    | --- | --- | --- |
    | 2793995's outer ring | 88,543 m² | 88,574 m² |
    | 2793995's hole | 3,335 m² | 3,362 m² |
    | 19637409 | 7,510 m² | 7,537 m² |

- **The z14 grid.** Every vertex lies on the z14 grid of 4096 units a tile: 0.43 m at KJAC,
  0.44 m at KBOS, 0.37 m at EGLL and 0.49 m at KLAX and RJTT.
- **No width or material.** The tiles carry `class` and `ref` only: no `width`, no `surface`.
  KJAC's bake has no width tags either, and the two `surface` tags above are the only ones it
  has.
- **Features cut at tile edges.** A feature that crosses a tile edge comes as one piece a tile,
  each running into the next tile's buffer.
  - At KBOS, 4 of the 9 apron ids cross an edge.
  - Inside the buffers the pieces share some vertices but not all, since each is cut at its own
    buffered edge.
  - Every tile's aeroway layer has extent 4096 (60 of 60 layers at the six airports), so every
    tile's grid is part of one global z14 grid. A vertex two pieces share has the same integer
    coordinates in both. That is what makes an exact union possible.
- **The home aerodrome holds the pavement.** At KJAC and KBOS, the `aerodrome` polygon that
  contains the airport's reference point holds every taxiway and apron feature: 33 of 33 at
  KJAC, and 156 of 156 at KBOS in the survey's box.
  - Found in step 1: at KLAX and RJTT no aerodrome polygon holds the table's reference point.
    It lies 7 m and 20 m outside, in a notch of the polygon.
  - At all six, the tiles hold one aerodrome feature, and it holds every runway end: KJAC 2
    of 2, KBOS 12, KJFK 8, KLAX 8, EGLL 4 and RJTT 8. So step 2 chooses the home aerodrome by
    the runway ends.

**Counts at the table's six airports.** These are the z14 tiles over the runways' bounding box
plus 1.5 km, fetched on 13 December from the generation `20261122_124456_pt`. The last column
is the spread of the airport's runway end elevations.

| Airport | Tiles | Taxiway ids (pieces) | Apron ids (pieces) | Vertices | Runway spread |
| --- | --- | --- | --- | --- | --- |
| KJAC | 12 | 31 (33) | 2 (2) | 301 | 11.58 m (one runway, along it) |
| KBOS | 25 | 147 (195) | 9 (13) | 2,349 | 1.83 m |
| KJFK | 30 | 166 (214) | 19 (28) | 2,209 | 0.30 m |
| KLAX | 20 | 367 (409) | 24 (46) | 3,977 | 7.62 m |
| EGLL | 24 | 417 (521) | 39 (46) | 4,372 | 1.22 m |
| RJTT | 30 | 751 (820) | 14 (26) | 5,757 | 10.97 m |

Two things in today's code don't scale to these airports:
- **The limits.** The bake's validation allows at most 512 features, and RJTT has 765.
- **The sampling cost.** Every sample tests every shape's bounds. At KJAC that's 33 shapes. At
  RJTT it would be about 765, for every terrain vertex near the airport.

## The source

The source is the z14 `aeroway` layer of the tiles the app already streams.
- It needs no new host and no new license: OpenFreeMap, OpenMapTiles and OSM are already
  credited.
- It's already cached per user, with its generation and each tile's content hash.

The alternative is the OSM API or Overpass, which carry `width` and `surface`. Neither is meant
for an app's per-user traffic, and either would be a new host with its own usage policy. The
plan's X-Plane Gateway layouts wait until their terms are checked (not in part 5).

What the tiles lack is filled in by configuration, inferred, as at KJAC:
- **Width.** 20 m for every taxiway, inferred, as KJAC's `config.json` has it.
- **Material.** Asphalt for every feature, inferred. No feature gets an explicit material,
  since no feature has a `surface` tag. The paved friction class and the contact material
  (asphalt) are KJAC's.

## Generating a layout

`vfs-world` gains a pure generator. Given an airport from the table and the decoded z14 tiles
over its area, it returns a validated layout, or nothing with a reason. It performs no IO.

1. **Area.** The tiles over the runways' bounding box plus 1.5 km, as in the table above.
2. **Selection.** Find the home aerodrome: the `aerodrome` feature holding the most of the
   airport's runway ends, at least one.
   - A feature is all its pieces, in every tile. A piece without an id is a feature of its own.
   - Each end counts once, so a runway listed from both ends gives two.
   - A tie for the most, or no feature holding an end, means there is none.
   - This replaced "the polygon holding the airport's reference point" after step 1 found that
     rule failing at KLAX and RJTT (Antigravity's review a7f5e590, question 1).
   - With one, keep each taxiway line and apron polygon with a vertex inside it.
   - With none, keep those with a vertex inside the area.
   - Runways, helipads and gates are dropped. The runways come from OurAirports, as now.
3. **Reuniting cut features, exactly.** The tiler cut each feature at the tile edges, so its
   pieces must be put back together before use.
   - Take each piece to the global z14 grid in integers: the tile's x × 4096 plus the local x,
     and the same for y. All six airports' tiles have extent 4096. A tile with another extent
     is refused.
   - Clip each piece to its own tile's square, in exact rational arithmetic. Pieces then meet
     on the tile lines.
   - **Polygons.** Where two pieces of one feature meet along a line, the stretches of the line
     they share cancel. What's left there (where the pieces disagree) stays as boundary. Rings
     are rebuilt from the remaining edges.
   - **Lines.** A line's pieces join where their clipped ends meet at the same point.
   - The result is one feature per OSM id. A relation with several outer rings becomes one
     feature per outer ring, keyed by (type, id, part).
   - Without this step, the drawing would put apron edge lights along every tile line. The
     physics wouldn't be affected (see the gates).
4. **Height: the runways' planes.** With one physical runway, the pavement's height is that
   runway's plane, as KJAC's bake has it. With several, it's a blend of their planes:
   - h(p) = Σ wᵢ hᵢ(p) / Σ wᵢ, with wᵢ = 1 / (max(dᵢ − rᵢ, 0) + 100 m)².
   - hᵢ is runway i's clamped plane, dᵢ the distance from p to its centerline segment, and rᵢ
     its half-width plus 10 m (the patch's own shoulder).
   - A reciprocal pair counts once.
   - Near a runway, the runway's own patch still takes priority, as at KJAC (`surface.rs`
     resolve). The blend matters only as the patch fades out.
5. **Output.** The generator writes schema 2 of the bake's JSON, in canonical form (features
   sorted by type, id and part):
   - Each feature's source has its type, id and tags (`aeroway`, `ref`), and no version or
     timestamp, which the tiles don't carry.
   - A provenance block records the generation's template, each tile's key and content hash,
     the generator's tag (`vectorfs-pavement-generated-v1`) and its configuration: width,
     material and the height rule.
   - The layout's hash is the SHA-256 of those bytes, as the bake's hash is of its own. It
     therefore covers everything the layout came from.
   - Schema 1 (KJAC) parses exactly as now.
6. **Limits for a generated layout:**
   - 4,096 features;
   - 8,192 vertices in a feature and 262,144 in all;
   - 256 rings in a polygon;
   - nothing more than 20 km from the origin.

   KJAC's schema 1 keeps today's limits.
7. **Rings that touch (schema 2 only).** A generated polygon's rings may touch at a vertex, as
   simple features allow. An OSM apron with a hole touching its corner is valid, and refusing it
   would leave the whole airport runway-only. Added after step 1 (review a7f5e590, question 2):
   - Two rings' edges may meet only at a vertex both rings have. That refuses a crossing, a
     vertex on another ring's edge, and an edge running along another's.
   - The touches may not close a loop of rings, since a loop cuts off the interior inside it.
     Two rings sharing two vertices are the smallest loop; three holes touching in a ring are
     another.
   - A hole must lie inside the outer ring. This is judged at one of the hole's vertices that
     the outer ring hasn't, since the shared one lies on the boundary.
   - Schema 1 keeps its checks exactly: there a touch is refused, as now.

**Sampling.** The surface's pavement gains a spatial index: a 128 m grid over the pavement's
bounds, each cell listing, in order, the shapes whose bounds overlap it.
- A shape left out of a cell returns nothing there anyway, and the minimum of the rest is the
  same in any order. So every result is the same, bit for bit (gate 7).
- KJAC uses the index too, so there is one code path.

**Why the pieces needn't be unioned for the physics.** The surface takes the smallest signed
distance over the shapes. A cut edge lies inside the union, so a point outside the union is
never nearer a cut edge than the union's own boundary. A point inside the union is paved
whichever piece it's in.

The union is still made, for the drawing and for one feature per id. Gate 2 checks the physics
against the bake.

## The height rule, measured before freezing it

These are measured from the airport table alone, before any code (a script in the lead's
scratch, which emulates `surface.rs`'s runway patches).
- **The field measured.** Each table airport's runways are patched as the surface patches
  them. The field a paved point would take is h = R·W + P·(1 − W):
  - R is the patches' weighted average;
  - W is their largest weight;
  - P is the pavement rule.
- **The grid.** A 5 m grid over the runways' bounding box plus 1.5 km. The steepest grade is
  reported where W = 1, which no rule changes, and where W < 1.

| Airport | W = 1 | Blend above (chosen) | 1/(d + 100) | Least-squares plane |
| --- | --- | --- | --- | --- |
| KJAC | 0.60% | 0.60% | 0.60% | 0.60% |
| KBOS | 0.60% | 1.28% | 1.24% | 1.46% |
| KJFK | 0.16% | 0.20% | 0.20% | 0.20% |
| KLAX | 0.21% | 2.49% | 2.61% | 4.66% |
| EGLL | 0.02% | 0.16% | 0.23% | 0.39% |
| RJTT | 2.00% | 3.02% | 3.03% | 7.10% |

- **Rejected first: a sharper rule.** wᵢ = 1 / max(dᵢ − rᵢ − 60 m, 1 m)² gave 7.5% at KLAX and
  22% at RJTT's crossings.
- **Where the grades over 1.5% come from.** They come from the runways' published elevations,
  not from the rule. The three rules differ little there.
  - KLAX's close parallels lie 1.2 to 1.8 m apart in height: 6L at 34.14 to 35.66 m, against
    6R at 32.92 to 33.83 m.
  - RJTT's runway 05/23 lies about 8 m above its others: 14.02 to 16.76 m, against 5.79 to
    10.67 m.
  - Fixing the runway data is not part 5. The question is in the last section.

## In the app

- **Fetching.** The pavement asks the scenery's vector stream for its tiles, ahead of the
  buildings' tiles, through the same cache and generation. The stream's region widens to cover
  them. Without a cache (a checkout without `VFS_CACHE`), there is no vector stream, so the
  layout is runway-only, with a notice.
- **Settled before the flight starts.** A held flight starts today when terrain under the
  aircraft is resident and the view has settled, or after 15 s (`may_start`, `LOADING_LIMIT`).
  The pavement joins that rule:
  - It counts as settled once its layout is installed, or once it has given up.
  - It gives up when a needed tile fails, the app is offline without the tile, or a tile
    doesn't decode.
  - At 15 s, a flight starts runway-only.
  - A layout is never installed during a flight. A taxiway appearing under a rolling aircraft
    would be a step in the ground, and a recording's identity would change partway through.
    The next flight at the airport takes it.
- **The notice.** If no layout was installed, the flight's notice says so: "Taxiways and
  aprons aren't loaded here: off the runways the ground is grass." It says why: offline, the
  tiles didn't arrive in time, or a tile didn't decode.
- **All or nothing.** A partial layout would put false edges at a missing tile, so none is
  made. There's no layout cache: the generator is deterministic, so it runs again from the
  cached tiles.
- **KJAC is unchanged.** KJAC keeps its bake, its tests, its traces and its images. The
  generator runs only for an airport without a bake.
- **Credit.** While a generated layout is active, the credits carry the pavement's line,
  "© OpenStreetMap contributors (ODbL)", even with buildings off. `NOTICE.md` gains one
  sentence: generated layouts come from the streamed tiles, on the user's machine, and aren't
  redistributed.
- **Replay.** The replay identity already covers the pavement's hash. A recording made on a
  generated layout replays wherever the same tiles give the same layout, and is refused
  elsewhere, as elevation tiles already are.
- **Drawing.** `TaxiwayPlan` takes the installed layout instead of reading the bake itself.
  At a generated airport it draws what it draws at KJAC: the pavement's asphalt, the
  centerlines and the blue edge lights. KJAC's hold lines, guides, masts and facades come from
  its own extract and kit, and stay KJAC's. Whether to draw the paint and lights is the user's
  choice.

## Steps

1. **`vfs-world`.** The generator, schema 2, the plane set, the index, and the KJAC tile
   fixtures.
   - The fixtures are KJAC's whole area, 12 z14 tiles (x 3151-3153, y 5980-5983, 74.4 KB),
     since the generator takes all of an area or nothing. Two of them hold the pavement. They're
     committed under `crates/vfs-world/tests/fixtures/vector/kjac/` with a README, as
     `kbos-14-4960-6059.pbf` is. (Corrected before any code ran: the note's first commit,
     `55a32f12`, named only the two tiles that hold the pavement.)
   - Gates 1 to 5, 7, 9's hash part and 10. Nothing in the app changes yet.
2. **`vfs-app`.** Fetching, settling before the flight, the notice, the credit, and replay.
   Gates 6 and 9's replay part.
3. **`vfs-airport` and the app.** Drawing at generated airports, then KBOS captures for the
   user (gate 11).

Gate 8 (KJAC unchanged) holds at every step.

### Step 3, as built (13 December)

- **Drawing.** `PavementLayout::generated` reads the drawn layout from the same validated JSON
  the surface installs. `TaxiwayPlan::generated(airport, layout, paint_and_lights)` lays its
  asphalt and, with paint and lights, its centerlines and blue edge lights as at KJAC. KJAC's
  masts, facades, beacon, hold lines and guides stay KJAC's. The app's install builds the plan,
  installs the layout in the surface, then hands the plan to the pass
  (`AirportController::set_taxiways`, kept until the airport changes).
  `pavement::PAINT_AND_LIGHTS` is the lead's recommendation (true) until the user chooses.
- **Captures.** `--capture-airport --generated-pavement painted|asphalt` settles and installs
  the layout before the views, as the window does before a flight.
- **Tests.** The drawn layout's taxiways match the bake's at KJAC, and it paves every bake
  centerline point. The bake's plan, the painted plan and the asphalt plan each draw what they
  should. A generated plan stays drawn at its airport until the airport changes.
- **The first KBOS captures didn't settle.** The apron view still had 233 elevation tiles
  pending after 183 s, where the runway-only run settled in a minute.
  - Stack samples put the main thread in the pavement's distance query, under
    `AirportPass::prepare`'s rebuild.
  - KBOS's generated plan has 136,572 triangles; KJAC's bake has 25,550. The pass laid every
    corner of every triangle with a full `sample`: five resolves, each running the pavement
    query over the large aprons' outlines. It did this on the render thread, for every new
    surface. The window hands it one every 2 s while tiles stream, and any tile arriving
    anywhere makes a new one.
  - One rebuild took 13.3 s on this machine (llvmpipe, 4 vCPUs). That run's level tiles were
    misplaced, so its samples were stale, but the pavement query runs either way.
- **Three changes, none of which moves a bit:**
  1. `TerrainSampler::ellipsoid_height`. The default is `sample`'s height. `SurfaceSnapshot`
     answers it by `sample_height`, with one resolve. The golden test asserts it equals `sample`
     at every point of `sample_height`'s sweep, in every mode.
  2. The asphalt's shared corners are laid once each. A test sees the same vertices and one
     height per corner.
  3. `TerrainSampler::content_over(box)`. It covers the patches and pavement, the held
     fallback, the geoid, and every tile over the box, 64 m round it, a texel read across the
     antimeridian included. The controller keeps its
     reach: the runways' ends and the plan's points, 1.5 km round them. A new surface rebuilds
     the mesh only when what it holds there changes. Tests cover both sides.
- **Results.** A KBOS rebuild takes 0.68 s, and KJAC's 0.06 s. While the ground under the
  airport stays the same, tiles streaming elsewhere rebuild nothing. Every KBOS view settles:
  each set takes about 1.5 minutes, where the painted set had taken over 6.
- **What's left.** A rebuild still runs on the render thread, so the first ones at a large
  generated airport, while its own tiles arrive, can still hitch. Building off that thread is a
  later change if the M4 bench shows it.
- **Captures weren't an identity check; now they are.** `--capture-airport` wasn't byte-exact from
  run to run: two runs of the same binary differed in 9.5% of the apron view's pixels, so step 3's
  bit-identity rests on the tests above. It lacked what made the bench's shots exact in 0f64fcb:
  its settle frames advanced the clock (the airport's lamps, the clouds), its shots didn't restart
  the jitter, history and exposure, and the kit's beacon turned with the wall clock. (Which of
  these made the 9.5% wasn't isolated.) The capture now settles with no time step, restarts before
  each shot, takes the bench's 16 frames, holds the kit's clock at 0 and places the kit on the
  ground the shot shows. Two runs then save identical PNGs: KJAC's six and KBOS's four (generated,
  painted), KJAC's first run with clippy building beside it (13 December). Captures from before
  differ from those after (the beacon's angle, the frame count); the app's look doesn't change.
  - **One exception since (14 December).** Of four KJAC runs that day, from two binaries,
    three saved the 13 December PNGs exactly. The first didn't. Two day shots differed across
    the frame, the threshold's in 0.7% of its pixels by up to 19 levels, and a night shot in 2
    pixels. Its log matched its rerun's line for line, and the rerun matched exactly. The
    cause isn't isolated. So a capture shows identity when two runs agree, not from one run.
  - **It happened again (14 December, 13:15 UTC),** for the airport mesh change
    (m8-airport-build.md, gate 7): five more KJAC runs, from two other binaries. Again only
    the first run differed, and it was again the first capture of the session, after the machine
    had been idle for hours. Four of its six shots differed: the threshold by day in 0.71% of
    its pixels by up to 19 levels, the apron and taxiway A by day in 0.66% and 0.48% by up to
    3, and the threshold at night in 2 pixels by 1 level. That's the same signature as the
    first time. Its log again matched the next run's. A third run of the same binary matched
    13 December's PNGs exactly. All four KBOS runs matched. So it looks tied to the first run
    on a cold machine, perhaps through load timing, rather than to any binary.
  - **What it isn't (14 December, 13:45 to 14:30 UTC).** The two first runs, twelve hours apart,
    gave the same PNGs in five of their six shots; taxiway A by day differed between them. Both
    settled slowly: the kit's terrain at 8 s and 15 s, against 2 to 3 s otherwise. Every run
    below used the 14 December binary, and each matched 13 December's PNGs in all six shots:
    - the cache and asset files (9,229 files, 0.96 GB) evicted from the page cache first;
      it settled in 2 s;
    - all four CPUs kept busy throughout;
    - a release build in the other worktree right before it;
    - every file open delayed by 30 ms, with strace: the GPU started at 8 s and the terrain
      settled at 15 s, as slow as the first runs;
    - satellite imagery failing, with strace. The imagery isn't cached on disk, so it's the
      one input a capture fetches each time. The first six connections refused made 36
      tiles fail at the start. A reset on every 50th socket read from the 300th made 80 tiles
      fail while the views settled, down to zoom 13 and finer. Each was retried and arrived
      before its view went quiet.
    - No file was created in the cache, the worktree or `~/.cache` during the first run.
  - **What's left.** The change is 1 level in scattered pixels over the whole frame, sky
    included, plus about 100 pixels by more at the far hills' outline. That looks like a small
    change near the horizon moving the auto exposure. What the first process after a restart
    or a long idle does differently isn't found. The candidates are the virtual disk's
    host-side cache and the network's first connections, and neither was reproduced.
  - **A hole found on the way, not shown to matter.** A tile whose fetch failed doesn't count
    as pending while it waits for its retry (4 s after the first failure), and a view goes
    quiet after 0.8 s. So a fetch that fails just before a view goes quiet would leave a coarser
    tile in the shot. The injected failures never landed there. Counting tiles awaiting a
    retry in the captures' settling would close it. That isn't proposed until it's shown to
    matter.
  - **Until it's found,** a gate that compares captures byte for byte runs one capture first
    to warm the machine, and doesn't count it.
- **Gate 11.** The KBOS captures (apron and taxiway B, by day and night: runway only, painted,
  asphalt) went to the user on 13 December, with the paint-and-lights choice. The user chose A,
  "Lines and lights" (13 December, 20:37 UTC): generated taxiways draw their yellow centerlines
  and blue edge lights, as the code already does. Step 3 lands once Antigravity approves it.

## Gates (frozen before code)

The KBOS tests and the other airports' tests need their tiles in the cache. They're ignored by
default, and the lead runs them before each review request, reporting the run. Everything else
runs in `cargo xtask verify`.

1. **KJAC: generated against the bake, geometry.** Generated from the fixture tiles:
   - **The same features.** Exactly the bake's 33 (type, id) pairs, each with the bake's `ref`.
   - **Close boundaries.** For every feature, each boundary (or centerline) lies within 0.75 m
     of the other's, both ways.
   - **Close areas.** For every apron ring, |ΔA| ≤ 0.5 m × the ring's perimeter.
2. **KJAC: generated against the bake, physics.** On a 2 m grid over the pavement's bounds
   (with the 80 m reach), the surface is sampled with each layout:
   - **Paved agreement.** Away from the edges, the paved class agrees: at every point farther
     than 0.75 m from both layouts' edges.
   - **Heights.** Where both are paved, the heights agree within 1e-6 m.
   - **Materials.** Where both are paved, the contact material is asphalt in both. The
     generated layout's is inferred everywhere. The bake's is explicit exactly where its
     `explicit_material` answers (ways B and B2), and inferred elsewhere.
   - **Reported, not gated:** the height difference off the pavement (p50, p99, max).
3. **Determinism.** Each of these orders of the fixture tiles gives byte-identical JSON and the
   same hash: the 24 rotations and reversals of their sorted order, and 64 seeded shuffles. So
   do those 24 orders with every tile's features reversed.
   - Corrected before any code ran: this gate first said "every order". The 12 tiles have
     12! (about 4.8 × 10⁸) orders, which can't all be run.
4. **Seams.**
   - **Synthetic.** A square apron and an L-shaped apron with a hole, each cut into 2 and 4
     tile pieces with buffers as the tiler cuts them, come back to the original rings exactly.
     A line cut across 3 tiles comes back to the original polyline.
   - **KBOS.** No generated ring keeps more than 1.0 m of edge on a tile line in all, and every
     line id that crosses tiles comes back as one polyline. Any that doesn't is listed.
5. **Selection.**
   - KJAC's selection is exactly the bake's 33 features.
   - At each airport whose tiles are cached, every selected feature has a vertex inside the
     home aerodrome, and no unselected taxiway or apron in the area does.
   - The home aerodrome is step 2's, by the runway ends since review a7f5e590. With none,
     every taxiway and apron in the area is selected, as before.
6. **Fallback, and no change during a flight.** In `vfs-app`'s tests:
   - a needed tile missing offline, and a tile that doesn't decode, each leave the surface
     runway-only, with the notice, and the flight starts by its normal rule;
   - a layout ready after the flight started isn't installed, and the surface's patch hash
     stays the same through the flight;
   - the next flight installs it.
7. **The index.**
   - **Same bits.** Every result (`influence`, `distance`, `explicit_material`) is bit-identical
     with and without the index, on KJAC's grid from gate 2, and on KBOS's.
   - **Cost.** In release, the mean time of a sample at the table's largest layout (RJTT if
     cached, else the largest cached) is at most twice KJAC's mean in the same run.
8. **KJAC unchanged.**
   - Every existing test passes without changes to it, including the golden traces, the
     replay gates and the capture hashes.
   - `cargo xtask verify` passes.
   - `cross-check.sh` is clean on Windows and macOS.
9. **Identity.**
   - The generated hash changes when any one of these changes: a tile's content hash, the
     generation, the generator's tag, or the configuration.
   - At KBOS, a 60 s scripted taxi on a generated layout replays bit-identically from the same
     tiles, and is refused with one tile's content changed.
10. **The height rule as measured.** From the airport table alone, on the 5 m grid, the
    surface's field with the rule:
    - where W = 1, equals the surface without pavement, bit for bit, since the runway takes
      priority there;
    - where W < 1, has a steepest grade no more than this note's "chosen" value plus 0.05
      points: KJAC 0.65%, KBOS 1.33%, KJFK 0.25%, KLAX 2.54%, EGLL 0.21%, RJTT 3.07%.

    The emulation used one projection for each airport, where the surface projects each runway
    on its own. The 0.05 points cover that difference.
11. **KBOS's look.** Captures at KBOS (an apron view, a taxi view, a night view) go to the user.
    There's no number: the user's yes.

**Measured, not gated:** each airport's feature and vertex counts, the generator's time, the
seam leftovers at KBOS, and KJAC's off-pavement height difference (gate 2).

## Not in part 5

- The X-Plane Gateway's layouts: their terms, checked on 13 December, don't allow it without
  Laminar's written permission, and the data is GPL (`m8-plan.md`, part 5).
- Surveyed widths and per-airport overrides.
- Concrete, which the tiles can't say.
- Taxilanes, which the tiles' `aeroway` layer doesn't carry.
- Holding position markings, guides, masts and facades away from KJAC.
- Buildings (part 6).
- Airports outside the table's six: a layout for every OurAirports airport needs a larger
  table first (part 6's scope).
- Runway elevations that disagree with each other.

## Questions for review

1. The source: the tiles' `aeroway` layer, rather than Overpass with its tags.
2. The height rule, and the 100 m in its weights.
3. The exact union, and whether a leftover of 1.0 m on a tile line (gate 4) is the right bound.
4. One width (20 m) everywhere, and asphalt everywhere, both inferred.
5. Whether the lead should own part 5.
6. **The runway data.** Some published runway elevations make the field steep where it changes
   between runways: KLAX's parallels and RJTT's 05/23. Should part 6 correct them (a sourced
   override table), or leave them as OurAirports has them?

## The user's choice

**Paint and lights at generated airports.** Should the generated airports draw centerlines and
blue edge lights, as KJAC does, or only the pavement itself and its physics until part 6's look
pass?
- The lead recommends drawing them: at night a taxiway without lights is hard to follow.
- Either way, the user sees KBOS's captures before step 3 lands.
