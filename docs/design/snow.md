# Snow on the ground by date (proposal)

Proposed by Claude on 6 December 2026. The user chose option 3, NOAA's daily map, the same day
(https://claude.ai/artifact/QR4pyQPE9ge6gRpBSiY8vN); Antigravity's review of the details is
pending. Nothing is built yet. It follows the seasons (`seasons.md`), which said snow cover was a separate,
later question.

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

## Questions for review

- 1 km or 4 km. 1 km resolves valleys like Jackson Hole (about 10 km across); 4 km is a sixth of
  the download.
- How much snow a map cell shows. The analysis is yes or no per cell. Full cover, or less so the
  ground's texture shows through, and should a snow cell next to a bare one thin towards it?
- The simulation's date runs ahead of the newest map by a day or so. Use the newest as it is, or
  fall back to the weather alone when the gap passes some limit?
