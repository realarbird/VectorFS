# M8: more than one layer of cloud

Status: a plan, 25 December 2026, part C of the lead's brief of 24 December. **The first step of its order of work is
built,** at the lead's word: the layers as data, which nothing draws yet. The lead approved it on
condition that its full verify and cross-check came back clean, and they have (gate 11). The look is the
user's to approve, and its cost has to be measured on the user's Mac. The wind the airplane feels belongs to
M7, and nothing here changes it.

## The problem

- **The renderer draws one layer of cumulus, and cirrus.** A report with three layers shows one
  (`shown_cloud` in `vfs-app/src/dev.rs`): the ceiling, or the most covered.
- **That layer is always 1,500 m deep** (`CLOUD_DEPTH_M`), whatever is over it.
- **Away from a station there's nothing.** The weather is the airport's, the whole way.

How much it matters, from 4,979 stations' latest reports on 25 December, 02:13Z (NOAA's
`metars.cache.csv.gz`):

| Layers below 6,000 m | Stations | Share |
| --- | --- | --- |
| None | 2,238 | 45% |
| 1 | 1,513 | 30% |
| 2 | 712 | 14% |
| 3 | 500 | 10% |
| 4 | 16 | 0.3% |

- **One station in four, and 45% of those with any such cloud, shows less than it reports.**
- At half of the stations with several, the closest two are within 1,000 ft. The most common sky of them is
  broken under overcast. Drawn 1,500 m deep, they'd overlap.
- **Hardly anyone reports high cloud.** 71% of the reports are automated, and an automated "clear" means clear
  below 12,000 ft (AIM 7-1). Only 161 stations (3%) report any layer above that. So today's cirrus is
  missing nearly everywhere, without the player knowing.

## The sources

| Source | Gives | Terms |
| --- | --- | --- |
| METAR, as fetched today | Bases and cover, up to 12,000 ft from an automated station | US government work |
| NOAA's GFS, `noaa-gfs-bdp-pds` on Amazon's S3, no key | Low, middle and high cloud everywhere: cover, and the pressure at base and top | US government work |

**What one fetch of the GFS costs.** Each field is a byte range of the file, listed in its `.idx`. The nine
cloud fields (three covers, three bases, three tops):

| Grid | Nine cloud fields | Correlation with stations' low cloud | Reported ceilings it has | Ceilings it makes up at clear stations |
| --- | --- | --- | --- | --- |
| 0.25° | 9.6 MB | 0.71 | 77% | 8% |
| 0.5° | 2.7 MB | – | – | – |
| **1°** | **0.7 MB** | **0.72** | **78%** | **7%** |

(4,464 stations with a report from 01:30Z on, against the 18Z run's eighth hour. The 1° row is every fourth
point of the 0.25° grid.) **So 1° is enough.** The finer grids only repeat what the coarse one knows.

- Against the stations, the model's low cover is 0.03 too small on average and off by 0.18 in size. Good enough
  between stations, not good enough to overrule one.
- **It has what stations can't see.** Where a station reports nothing below 6,500 ft, the model has high cloud
  over a quarter of the sky or more at 28%, and middle cloud at 24%.
- Its layers, by area, where they cover a quarter or more:

| | Of the globe | Thickness, 10% / half / 90% | Base, half |
| --- | --- | --- | --- |
| Low | 40% | 330 / 1,270 / 2,970 m | 450 m |
| Middle | 26% | 590 / 2,170 / 3,500 m | 3,900 m |
| High | 42% | 1,040 / 2,460 / 4,710 m | 9,450 m |

- Two or three of them at once over 31% of the globe.
- **Reading it needs a GRIB2 decoder of our own,** small, since no dependency may be added: the grid is template
  3.0, the packing 5.3 (complex, with spatial differences), and the pressures carry a bitmap.

## The rules

### Which layers there are

1. **A report's cover adds up with height,** so a layer's own cover is worked out from the one under it:
   `1 − (1 − this) / (1 − the one below)`. Broken under overcast is a broken layer and a full one. Scattered at
   3,000 ft and scattered again at 5,000 is one layer, not two.
2. **Layers less than 150 m apart are one,** at the lower base.
3. **Thickness** is the model's for that class where it has one there, else 1,500 m as today. Never into the
   next layer: it stops 100 m short, and is at least 150 m.
4. **Above what the station can see** (12,000 ft if it's automated, else its highest layer), the middle and high
   cloud are the model's. The report wins below.
5. **Away from the station:** its report within 50 km, the model beyond 150 km, and a blend between.
6. **Up to three layers are drawn, and the cirrus.** Of more, the ones with the least cover of their own go.
7. **When:** the latest run, between its two nearest 3-hour steps, only with live weather, fetched again each hour.
   The last fetch is kept on disk. With none, today's behavior.
8. **The simulation's weather stays as it is.** `Weather.cloud_base` and `cloud_coverage` stay `shown_cloud`'s, so
   recordings, replays and M7's thermals don't change. The layers are only drawn, and a replay shows the
   recorded one unless the report is kept beside it.

### How they're drawn

**What a layer costs today.** The cloud pass and its shadow map, 1600 × 900, release build, in this container with
nothing else running (lavapipe, which draws on the processor), medians of five frames, ms:

| View | Few | Scattered | Broken | Overcast | Scattered at 24 steps | At 96 | Shadow map, in each |
| --- | --- | --- | --- | --- | --- | --- | --- |
| On a final, 300 m up, 3° down | 67 | 78 | 52 | 50 | 50 | 131 | 17.5 |
| Climbing, 1,000 m, 10° up | 87 | 112 | 107 | 114 | 69 | 188 | 17.5 |
| Above it, 5,000 m, 5° down | 80 | 126 | 113 | 110 | 76 | 224 | 17.5 |

- The march goes with its steps, 1.1 to 2.1 ms each for scattered cloud, over a fixed 24 to 32 ms. Cirrus adds 3 to 19 ms.
- **On the user's Mac** one layer cost about 1.5 ms of an 8.2 ms frame (`docs/validation.md`, 6 November, few cloud, on
  a final). The Mac column below is this container's figure times that ratio. **It's a guide, not a measurement:** a real
  graphics processor shares its time out differently. By it, today's worst view is about 2.6 ms already.

| For a second layer | Adds here | Perhaps on the Mac | What it looks like |
| --- | --- | --- | --- |
| A. Its own march and shadow | 72 to 116 ms | 1.3 to 2.1 ms | As good as today's, each |
| B. One march of 48 steps shared by both, and its shadow | 18 ms | 0.3 ms | Coarser: each layer gets half the steps |
| **C. One march of 64 steps shared by both, and its shadow** | 35 to 50 ms | 0.6 to 0.9 ms | Steps 25% to 30% longer than today's for two 1,500 m layers, and shorter for real, thinner ones |
| D. A flat sheet, as the cirrus is | 3 to 19 ms | 0.1 to 0.3 ms | Right from far off. Nothing to climb through, and no shadow |

**I'd take C for the two lowest layers and D for the third.** By the ratio that's about 0.7 to 1.2 ms over today.
- **One loop through both,** nearest first, each with steps by its thickness and by how much of it the ray crosses. It stops where nothing
  more shows through, as today, so an overcast layer hides the next one at no cost.
- **Each layer keeps its own output,** since a mountain can stand between them: the composite cuts each by the surface in front of
  it, as it does the one now.
- **The shadow map gets a second channel.** The ground takes the product. The lower layer is lit through the upper one's
  channel, one lookup, in place of a longer march.
- **The sheet** is the cirrus's, with a middle cloud's own depth and grain, and dims the ground by its cover.
- **The eye inside a sheet** would show an edge. A layer the aircraft is within 600 m of, up or down, is always one of the two that are
  marched, and they change over by a fade.

*(The drawing has since been planned in detail, and some of this changed: [m8-cloud-drawing.md](m8-cloud-drawing.md). Option C's steps
come out 50% longer than today's where two 1,500 m layers share them evenly, not 25% to 30%.)*

## Choices for the user, with the default taken

1. **How it looks.** Pictures of five skies before and after, for approval before it lands: broken under
   overcast, scattered with a middle layer, three layers from between them, high cloud at sunset, and overcast from
   above.
2. **How much frame time it may take.** Default: at most 2 ms more at the median on the Mac at Balanced, and
   the plan's 28 ms at the 99th percentile still held. Past that, the third layer goes first.
3. **Cloud from the model where no station reports.** Default: on with live weather. It's a forecast, so it can be
   wrong, and the weather panel says where each layer came from.
4. **The download.** Default: 1.0 MB an hour, only with live weather on (0.7 for the clouds and 0.3 for their heights).

## Gates (frozen before code)

1. **One layer is drawn as it is today,** bit for bit, on every picture the tests compare, with no cost
   beyond the noise.
2. **The decoder** gives the same values as ecCodes for all thirteen fields of three runs, to half the packing's
   step, and the same missing points. A cut or oversized message is refused. A changed one is refused, or gives only values
   that its field can have, since the format has no checksum. None panics or has more than 64 MB allocated.
3. **The layers** for 40 real reports, listed in the test with what each should give, and for each: in order,
   none overlapping, 150 m thick at least, and their covers adding up to the report's within 0.02.
4. **Order:** two overcast layers seen from under, between and above show only the nearer one.
   Two at half cover let the far one through where the near one is open.
5. **Shadows:** the ground under two half covers gets the product of their sunlight, within 3%, and the lower layer is darker
   under the upper one.
6. **Nothing jumps:** climbing through three layers at 1 m a frame, no pixel's change between frames is over
   what one layer gives today by more than a tenth.
7. **From station to model:** along a straight 300 km flight, cover and base change by no more than 0.02 and 20 m a
   kilometre, but where a layer starts or ends.
8. **Offline, a refused range, a half file, a run not there yet:** today's behavior, and one line in the log.
9. **The simulation:** recordings with and without the layers are the same bytes.
10. **Cost:** on the user's Mac, choice 2's limits, by the bench suite with a three-layer report beside today's. This
    container's times are a check that it runs.
11. **The full verify and the cross-check.**

**Planted bugs, each caught by the gate named:** cover taken as reported, not each layer's own (3); layers drawn in the wrong order
(4); the upper layer's shadow left out (5); the top not cut short of the next base (3); the bitmap ignored (2); the model
let over a station's report (7).

## Order of work

1. The layers from a report, and the model's, as data: no change to the picture.
2. **The drawing, behind a developer flag, and one bench on the Mac.** It decides choice 2 before anything else is
   polished.
3. The pictures for the user.
4. The model away from stations.

## The first step, in detail (written before its code)

**Three things are changed from the plan above, before any code or result:**
- **Thirteen fields, not nine.** The model gives a cloud's base and top as pressures, and the plan didn't say how they become
  heights. I tried it against the model's own heights, at 1°, for two runs (area-weighted root mean square, m):

  | Heights from | 925 mb | 700 mb | 400 to 300 mb | 200 mb | More to fetch |
  | --- | --- | --- | --- | --- | --- |
  | The standard atmosphere | 113 | 189 | 493 at 300 | 583 | none |
  | The same, from the model's sea-level pressure | 38 | 148 | 473 at 300 | 568 | 84 KB |
  | **That, and the model's heights of 850, 500 and 250 mb** | **4** | **12** | **14 to 17** | **53** | **0.3 MB** |

  Between those levels, what's added to the standard atmosphere's height goes with the pressure's logarithm. The worst point is
  78 m off up to 300 mb and 122 m at 200. So the fetch is 1.0 MB an hour, not 0.7 (choice 4).
- **Gate 2 can't ask that every changed message is refused.** GRIB2 has no checksum, so a changed value is still a value. The lead
  agreed, and asked in its place for what the gate now says: refused, or values that can exist (cover 0 to 100%).
- **Rule 1 over a full layer.** The covers can't say what's above one, so a layer reported there has its cover as reported.

**The parts,** in `vfs-world`, with no new dependency and nothing wired to the app:
1. `clouds.rs`: a layer is its base and top in metres over the sea, its own cover, and whether a report or the model gave it.
   From a report's layers and the station's height, by rules 1 to 3, at most three. Then rule 4's from the model.
2. `clouds/grib.rs`: the decoder. It takes only what these fields are: the 1° global grid from 90° N and 0° E, template 3.0,
   packing 5.3 of the first or second order with no missing-value groups, a bitmap or none. Anything else is refused by
   name. The grid's size is fixed, so a message can't ask for more memory than that.
3. `clouds/gfs.rs`: the `.idx` lines to byte ranges, the thirteen fields to one table by place, and the clouds over a place at a
   time. Between points, cover is linear in both directions, and a base or top is taken over the points that have one. The same
   goes for time.
4. The fetch and its cache come with the step that first shows them, so this one downloads nothing in the app.

**What decides a layer, where the plan left it open:**
- A layer whose own cover is under 0.02 is no layer.
- Low, middle and high are the model's own: under 642 mb's height, up to 350 mb's, and over that. A report's layer takes the
  thickness of the class its base is in.
- An automated report is one with `AUTO` in it, or one that says `CLR`, which is an automated station's word and covers up to
  12,000 ft (FMH-1, chapter 9). Many American stations send `CLR` without `AUTO`: 183 of the 4,979 reports, 150 of them with the
  automated station's `AO1` or `AO2` in their remarks. An observer's word is `SKC`, and that sees everything. Without any cloud,
  `CAVOK` and `NSC` see to 5,000 ft, since those only say no cloud matters. *(At first `CLR` without `AUTO` was taken as clear
  all the way up. The lead found it in review, and none of the 40 reports had one.)*
- **Only what's before `TEMPO`, `BECMG`, `NOSIG` or `RMK` is the report.** The rest is a forecast or remarks. The layers are of the
  report as the app's own parser reads it, which now stops there too ([m8-weather-reports.md](m8-weather-reports.md)).
- Cloud based 6,000 m or more over the station is drawn as the cirrus, as today. Of several, it's at the one with the most
  cover and covers what they all do together. Where the report has any, the model's isn't used. *(The cover was the one layer's own
  at first, and gate 3 failed: see "As run". The change follows from rule 1, that cover adds up with height, and the lead accepted it.)*

**Fixtures.** Three messages, a cover, a base with a bitmap, and a height, and the `.idx` they were found by. All are from NOAA's
`https://noaa-gfs-bdp-pds.s3.amazonaws.com/gfs.20261225/00/atmos/gfs.t00z.pgrb2.1p00.f003`, the run of 25 December, 00Z, three
hours on (US government work):

| Field | Bytes of the file |
| --- | --- |
| `LCDC`, low cloud layer, 3 hour forecast | 36,438,385 to 36,507,056 |
| `PRES`, middle cloud bottom level, 0 to 3 hour average | 37,189,057 to 37,263,365 |
| `HGT`, 250 mb, 3 hour forecast | 16,902,867 to 16,968,813 |

The thirteen fields of three
runs are 3 MB, so that check runs from files outside the repository, as the far north's real tiles do. `scripts/clouds/reference.py`
fetches them and writes ecCodes' values beside them, and works out the model's clouds over 500 places of each run apart
from the Rust.

### As run, the first step (25 December)

| Gate | Result |
| --- | --- |
| 2 | Pass. All thirteen fields of three runs are ecCodes' values, to 0.003 Pa and 0.0005 m, which is single precision's rounding, with the same missing points. The model's clouds over 1,500 places, 3,011 layers, agree with the Python to 0.05 m and 1e-5 of cover. Of 1,200 messages with one octet changed, 1,001 are refused and 199 are read, each with only values its field can have (cover 0 to 100%, a pressure of 100 to 110,000 Pa, a height near its level's). None panics. Never more than 8 MB is held. One field takes 5 ms at most. |
| 3, first run | **Failed** (09:55Z), on CYTE's `FEW180 SCT210 BKN240`: the layers drawn covered 0.64 of the sky, and the report says 0.75. Two of its layers are high, and only one was drawn. It was the only one of the 40 whose cover didn't add up. The cirrus rule above was then changed. |
| 3, second run | **Failed** (09:56Z), on SBNM's `FEW040CB`, which the parser didn't read. The first run stopped before it. The code was then mended to read `CB` and `TCU`. |
| 3 | Pass, on the third run. 40 real reports, alone and under a made-up sky, give the layers the Python lists. In the Python, the covers add up for all 4,979 reports of that hour, and none has more than three layers under its cirrus. |
| 3, after the review | Pass, with two reports more, KCPR's and KVAF's, which say `CLR` without `AUTO`. They aren't among the frozen 40. The old rule fails on the first. |
| 11 | Pass, on `f7b602f4`. The full verify: 1,580 passed, 0 failed, 162 ignored, exit 0. The cross-check for Windows and macOS is clean. |

**The expected answers of gate 3** were made again after the first run, by the Python with the changed rule. One of the 40 differs: CYTE's
cirrus covers 0.688 of the sky, from 0.545, alone and under the made-up sky. That's the rule's change, as 0.2 and 0.688 make up
0.75 together. The gate's words are as they were frozen.

**Planted bugs,** fourteen of fourteen caught:

| Bug | Caught by |
| --- | --- |
| Cover taken as reported; tops not cut short; close layers not joined; the model let over a report; the forecast after a report read; a thunderstorm's layer missed; `CLR` without `AUTO` clear all the way up | 3 |
| The bitmap ignored; first differences for second | 2 |
| The globe's seam; north for south; the sea-level pressure left out | `gfs.rs`'s own tests, and 2 with the outside files |
| The groups' lengths unchecked | 2: a changed message then asks for all the memory there is |
| A field's values not held to what they can be | 2 |

**Found on the way, and mended first:** the app's parser read a forecast's and the remarks' clouds as the report's, and missed layers
marked `CB` or `TCU`. That has its own note and commit, [m8-weather-reports.md](m8-weather-reports.md), which these layers stand on.

## Questions for the lead

1. The layers don't reach the simulation (rule 8), so its thermals see one layer and the pilot sees three. Is that
   right for M7?
2. A replay shows the recorded weather's one layer. Keeping the report beside a recording would show them all, and
   that's recordings' form. Leave it?
