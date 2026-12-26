# M8: a windsock you can read at night

Status: coded, 26 December 2026, by the lead (`d0e3c72d` on the session branch). It's the shared kit's model and graphics, so a Claude chat may review it, and the user looks at the pictures.

**In short:** at a lighted airport the shared windsock shows only the red lamp on its top at night. The sock is black, so it tells a pilot nothing. Real ones have lamps that shine on the fabric. The fabric gets a faint glow of its own colors, as bright as those lamps would make it.

## The rule

- **FAA AC 150/5345-27E, 3.6.1** (26 September 2013): an externally lighted wind cone gets at least 2 foot-candles, 21.5 lux, on its upper surface all the way round. Our model has the four lamp arms of that style over the sock, and no lamps.
- **So a white cloth gives off 21.5 / π = 6.8 cd/m²,** and each band that times its own color. The kit's town windows are at about 45. I take the FAA's least, since the real value isn't given.
- **In the recipe** (`assets-src/airports/common/build_common_kit.py`) the five bands get two materials of their own, the same orange and white as now, whose emission is their own color at strength 1. The mast keeps `safety_orange`.
- **In the app** the windsock's profile sets `common_windsock_band_` to 6.8, scaled by dusk as every lamp is. By day it's 0. An unlit airport's profile has no lamps, so its sock stays dark.
- **What it isn't:** no light falls on the pad or the mast, and the glow is even over the sock where real lamps light its top more.
- **Not done here:** Jackson Hole's own windsock (`kjac_windsock`), which has the same fault. Its kit is signed off by the user, so it goes in when that kit is next built.

## Gates (written before the code)

| Gate | What | Limit |
| --- | --- | --- |
| **L1** | Boston's windsock by day, two views, before and after | The same pictures to the byte |
| **L2** | A test: the bands' level by day, at full dusk, and at an unlit airport | 0, 6.8, and none |
| **L3** | The kit built again: triangles, nodes and the validator; the other five models | The windsock has the same triangles and nodes. The other five are the same to the byte |
| **L4** | Boston's windsock at night, from 55 m and from 300 m | From 55 m the bands' two colors tell apart. From 300 m one sees which way it points |
| **L5** | The user looks | The user decides |

**Predictions:** L1 to L3 pass. L4 passes at 55 m, and at 300 m it may not: the sock is 2.6 m long, about 4 pixels there.

## As run

| Gate | Result |
| --- | --- |
| **L1** | Passes. Four views by day, 27 to 300 m off, are the same to the byte |
| **L2** | Passes: 0, 6.84 cd/m², and none |
| **L3** | Passes. 324 triangles and the same 13 nodes, 376 bytes more. The other five models and the trim sheet are the same to the byte |
| **L4** | **From 55 m it passes:** orange and white bands, and which way the sock streams. **From 300 m it fails,** as I'd feared. The sock is about ten pixels long at the picture's own size and stands in front of a lit terminal, so its direction shows only when the picture is enlarged |
| **L5** | To come |

**I leave L4's second half as it is.** A brighter sock wouldn't help in front of a building that's brighter still, and the FAA's least light is the only number I have a source for.
