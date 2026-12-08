# Snow on the ground by date

Proposed by Claude on 6 December 2026. The user chose option 3, NOAA's daily map, the same day
(https://claude.ai/artifact/QR4pyQPE9ge6gRpBSiY8vN). Built the same day by Claude on its lane
(see "As built" below), approved by Antigravity and the user, and on main since 7 December
(d51da96; the bare crowns' share in 0defc8c). It follows the seasons
(`seasons.md`), which said snow cover was a separate, later question.

## The problem

Snow lying on the ground comes only from the weather: a METAR's falling snow or its snow-depth
remark (`4/sss`), `--snow-cover`, or the developer overlay (vfs-app `snow_cover_from_metar`). A
report says nothing of snow that fell days before, so on most winter days none shows. With the
seasons on main, the app on its default date (the simulation's UTC, now early December) shows
Jackson Hole's valley dormant and brown under bare cottonwoods, where NOAA's snow map for 4
December has the valley, the Tetons and the Gros Ventre all under snow. On the same map Boston has
none, which the app gets right only by accident.

Snow is also one number for the whole view (`View::detail.w`), so there is no snowline: the
mountains and the valley below them can't differ.

## Options

1. **Leave it.** Snow from the weather only, as now.
2. **A climatology by date, latitude and height**, like the trees' calendar. Offline, any date,
   cheap. But how much snow lies depends on more than latitude and height. Denver (1 600 m, 40 N)
   and Salt Lake City are cold enough in winter, yet their ground is bare on most winter days (both
   bare on 4 December's map); a model from temperature by height and latitude would whiten them all
   winter. It would
   need tuning region by region and would still be wrong on any given day.
3. **The day's real snow map.** NOAA's daily Northern Hemisphere snow and ice analysis (IMS, from
   the US National Ice Center, distributed by NSIDC as G02156), fetched for the simulation's date
   much as the METAR is. **Recommended.**

## The map (checked on 6 December 2026)

- A 1 km polar stereographic grid of the Northern Hemisphere, 24 576 cells square, one byte a
  cell: 0 off the hemisphere, 1 sea, 2 land without snow, 3 sea ice, 4 land under snow. The
  projection is stereographic from the north pole on WGS 84, true at 60 N, with -80 degrees down
  the middle (NSIDC's `Ims1km.gpd`).
- One gzipped GeoTIFF a day: 2.8 MB (the 4 km grid's is 0.44 MB). Uncompressed it is 604 MB,
  uncompressed rows in order, so the app streams it and keeps only a window.
- Daily since December 2014 at 1 km (since 2006 at 4 km). The map for 4 December was posted on 5
  December at 14:10 UTC, so the newest is a day to a day and a half old. Public domain, cited as
  the US National Ice Center's.
- On 4 December's map: KJAC, the town of Jackson and the Teton crest under snow; KBOS, Denver and
  Minneapolis bare. Round Salt Lake City the Wasatch is white (Alta, Park City) and the valley
  clear (the airport, Provo), as is the Snake River Plain (Idaho Falls), with the snowlines drawn
  to the kilometer.
- Northern Hemisphere only.

## Proposal, if 3 is chosen

- **Fetch.** In the background at start and when the date changes: the map for the simulation's
  UTC date, or, for today and yesterday, the newest posted. Cached on disk by date. With no network,
  for a date before the archive or after the newest map by more than two days, south of the
  equator, or with `--season` (a day without a year), snow comes from the weather alone, as now.
- **Decode.** Stream the gzip once and keep a window 1 024 km square round the aircraft,
  resampled to a local grid, re-centred once the aircraft has flown 300 km from its centre.
- **On the GPU.** The window as a 1 024 by 1 024 single-byte texture (1 MiB) in the view bind
  group, beside the view uniform, so every pass that holds snow (terrain, roofs and piers, tree
  crowns, the model's ground objects) samples it at its world position. Snow there is the larger
  of the map's and the weather's. The existing patch noise softens a cell's edges so they never
  show as squares, and `snow_holds` keeps it off steep ground as now. Snow still falls only from
  the weather.
- **With the seasons.** The ground's dormancy tint stays on snow-free ground.
- **Credits.** "Snow cover: US National Ice Center (IMS), via NSIDC" joins the credits.
- **Tests.** The projection at known cells (KJAC is column 9 677, row 16 677 at 1 km); decoding a
  small synthetic map; the window re-centring; a GPU test that a snow cell whitens open ground and
  a bare cell leaves it alone.
- **Cost.** One 2.8 MB download a day flown, a few seconds of decoding off the main thread, 1 MiB
  of texture, and one texture read a fragment in the passes that now skip their snow work when
  there is none.
- **Work split.** Claude: fetch, cache, decode, window. Antigravity: the texture's binding and the
  passes' sampling, which touch the shaders it knows (scenery, model).

## As built (6 December 2026)

- **vfs-world `snow`.** `SnowSource::map_for(date)` fetches the day's map, or the newest of the
  three days before it, and caches it under `VFS_CACHE/snow/ims1km/<year>/`, keeping only a file
  in the map's layout (a page served in its place is neither kept nor used). Once a fetch fails,
  the earlier days are looked for in the cache alone, so an offline machine doesn't wait out a
  timeout for each. `SnowMap::window`
  streams the gzip to the window's last row and resamples a square grid, north up on the tangent
  plane at the place, each cell the share of the map's land cells round it under snow (bilinear
  over four), so the sea neither holds snow nor thins it on a shore. It refuses any layout but
  NSIDC's. A live test (ignored by default) finds KJAC white and KBOS bare on 4 December's map
  and cuts a 1 024 km window in 0.66 s.
- **vfs-render.** `Renderer::set_snow_map(Option<SnowGrid>)` uploads the window at the next frame
  as a single-byte texture at group 0, bindings 1 and 2 (`vfs_render::view_layout`), with the
  view uniform's `snow_map`, `snow_east` and `snow_north` placing it. `SNOW_MAP_WGSL` (kept out
  of view.wgsl, whose other users bind group 0's later slots for themselves) gives
  `snow_cover_at(world)`, the larger of the weather's cover and the map's, which the terrain,
  roofs and piers, tree crowns and the kit's structures now read in place of `detail.w`. Each
  point looks the map up a little to one side, by up to about 1.1 cells in two octaves of value
  noise fixed to the ground (`SNOW_MAP_WARP`), so a snowline along the map's square cells shows
  as irregular lobes rather than kilometre steps; only with snow in the window. The shadow maps
  bind a blank map.
- **vfs-app.** The season's date (`Season::snow_date`): the simulation's UTC date for `auto`, the
  window's default, and a `--season YYYY-MM-DD`'s own date (`Season::Date`, which now keeps its
  year). Seasons and days without a year show none, so the captures (summer by default) and the
  bench stay offline and as they were. The window fetches and cuts on a thread of its own
  (`SnowMaps`), 1 024 cells of 1 km, again when the date changes or the aircraft has flown 200 km
  from the window's centre (leaving 312 km of map ahead, past the horizon up to about 7.6 km), and
  10 minutes after a failed fetch. With the eye more than a window's side and 100 km (higher than
  anything flies) from its centre, the renderer shows none until the next arrives: a window placed
  by east and north alone would also show on the far side of the Earth. (The 100 km came after the
  first cut, which measured a window's side alone: an eye 2 km over the GPU test's 256 m window
  saw no map.) The overlay's snow slider sets the weather's snow only; a
  season without a year (summer, winter, a day number) turns the map off. A capture with a dated season
  fetches it before its first frame. The credit shows whenever the season may use a map.
- **The questions below, as built.** 1 km. A cell shows the share of its land under snow, at full
  cover where all of it is; the bilinear resampling and the texture's filtering thin it over about
  a kilometre at a snowline, the lookup's wander bends the line off the cells' edges, and the
  ground's patch noise breaks the edge; sea ice holds none, as
  water doesn't. The newest map within three days of the date is used as it is (Antigravity: two
  days is already reached early in each UTC day); past that, the weather alone.
- **Review.** Antigravity approved the design (13da1f91) and the code (ef28d111, d3beda2; the
  bare crowns f279b1b0, 2bae1a4), and the user the look as shown. The design's notes are in: three days back,
  re-centring at 200 km, the far-side guard, only maps cached, no stacked timeouts offline, the
  blank map in the shadow maps' groups, a zero-cost path with no snow in the window. Not taken
  yet: the map's coordinates from the vertex shader rather than the fragment's position (an
  optimisation). Scaling the crowns' snow by foliage for bare broadleaves was a look question for
  the captures: the user chose it, and it follows as its own change (`TREE_SNOW_BARE`,
  docs/rendering.md).
- **Tests.** The above in vfs-world, and a cache test; in vfs-render, that the window reaches the
  passes placed as it lies, from an eye 12 km up and 300 km off its centre, and not from beyond
  its reach or the far side of the Earth; in vfs-terrain, a GPU test that a map all under snow is the
  weather's full cover to the bit, a map with none or one 110 km away changes nothing to the bit,
  and a map under snow east of the eye whitens the right of a north view only; in vfs-app,
  `Season::Date` and `snow_date`, and the credit.

## Questions for review (answered as built above)

- 1 km or 4 km. 1 km resolves valleys like Jackson Hole (about 10 km across); 4 km is a sixth of
  the download.
- How much snow a map cell shows. The analysis is yes or no per cell. Full cover, or less so the
  ground's texture shows through, and should a snow cell next to a bare one thin towards it?
- The simulation's date runs ahead of the newest map by a day or so. Use the newest as it is, or
  fall back to the weather alone when the gap passes some limit?
