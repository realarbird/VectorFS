# M8: runways that lie beside the real ones

**Status, 28 December 2026: a plan, with its gates frozen. Nothing is coded.** The lead asked for it on 27 December. It needs the lead's answers to the four questions at the end, and a license choice that's the user's.

## What's wrong

**At some airports our runway isn't where the pavement is.** The aerial picture shows the real runway, and ours is drawn beside it. Claude2 found it while moving windsocks out of the water: of 1,815 low-lying airports, OpenStreetMap's runway is over 30 m to the side of ours at 158, over 50 m at 89 and over 100 m at 42 ([m8-fixtures-and-water-review.md](m8-fixtures-and-water-review.md)).

**Which of the two is right?** Neither may be its own judge, so I took Sentinel-2 satellite pictures (10 m to a pixel). I picked 90 airports out of Claude2's list by a hash of their code, by how far apart the two are. All are paved and 700 m or longer.

| Apart | Judged by eye | OpenStreetMap's is on the pavement | Ours is |
| --- | --- | --- | --- |
| over 100 m | 24 | 23 | 1 |
| 50 to 100 m | 19 | 19 | 0 |
| 30 to 50 m | 14 | 14 | 0 |
| 10 to 30 m | 9 | too near to tell by eye | |

- **So OpenStreetMap's is right nearly every time, and it can't be taken blindly.** At 72TA in Texas ours is right, and the nearest one in OpenStreetMap is another runway of the same field.
- **Ours lies on the taxiway at LIRE and HEBR,** and across it at LTFA. At VV02 and LIRM ours runs from one runway's start to the other's far end.
- Five of the 57 are hard to see: 48X and UT1J (a faint strip), OIBS (bright on bright), WASS and AGGM (clouds).
- I chose the airports by a rule, and looked with both lines drawn on. So it isn't a blind test. Gate 2 has one.

**A measure instead of an eye.** `measure.py` looks along a line at how the ground there differs from the ground 35 to 60 m either side, and how alike that is all along it. A strip of pavement scores high, whatever its color.

- **On OpenStreetMap's line** it's 0.8 or more at 47 of the 57 airports over 30 m apart.
- **On ours** it's under 0.7 at 51. The others are LIBP (0.8), OPSF (1.5), VOAT (1.8), and the strips ours does lie on: the taxiways at LIRE and HEBR, and 72TA's own runway.
- **The control:** at 15 airports where the two agree within 5 m, our own line scores 0.5 or more at 14.

## How many

**Counted: 270 of the 1,815 are off by more than half the runway's own width and by 15 m or more.** That's where the real centerline isn't on our runway at all. By kind:

| | In the table | Compared | Off |
| --- | --- | --- | --- |
| US, the others | 4,898 | 458 | 11 (2%) |
| US, small and private | 2,031 | 108 | 20 (19%) |
| Elsewhere, large | 968 | 299 | 26 (9%) |
| Elsewhere, medium | 2,458 | 591 | 133 (23%) |
| Elsewhere, small | 2,993 | 359 | 80 (22%) |

**For all 13,348 that comes to some 1,800 airports, about 1,000 of them by over 30 m.** It's a projection: low-lying airports may not stand for the others. The count itself needs every runway in OpenStreetMap. I'm fetching those by region from a free service that's overloaded, and gate 1 has the count.

The US ones are told apart by the form of their codes here, and not by the FAA's own list. **Those of the public ones are good because the FAA surveys them,** and the table's come from there.

## Where the right place may come from

| | For | Against |
| --- | --- | --- |
| **A. A file of moves, made from OpenStreetMap, shipped beside the table** | right to 2 or 3 m; the same for everyone; offline | the file is under OpenStreetMap's license (ODbL) |
| B. The map tiles loaded at the start of a flight | nothing to ship | two players can have two different runways; none offline; recordings wouldn't replay |
| C. Measured from Sentinel-2 | an open license with credit only | right to 5 m or worse; the ends can't be seen; turf hardly at all |

**I'd take A.** There's a precedent: the windsocks (`data/windsocks/`) and Jackson Hole's pavement are such files, licensed by themselves and credited. **The table of airports stays public domain and byte for byte as it is.** The moves are laid over it when it's read, in one place (`catalogue.rs`).

## The rule, one runway at a time

A runway is moved only if **all** of these are so. Else it stays, and its name goes on a list with the reason.

1. It isn't one of the six typed-in airports, and the FAA doesn't list its airport for public use.
2. **OpenStreetMap has exactly one runway that can be it:** within 10° of our direction, 0.55 to 1.6 of our length, its middle within 1,500 m of ours. If several fit, the one with our runway's number counts, and without one it stays. *A wrong place often comes with a wrong length, so the length is wide here and the picture judges it.*
3. It's to the side by more than half our runway's width and by at least 15 m, or turned by 2° or more.
4. **The picture shows a strip on OpenStreetMap's line:** the measure is 0.8 or more within 15 m of it, and 0.4 or more on each third of it. So the whole length is there.
5. **And on ours it's at most half of that.** Or OpenStreetMap has a taxiway along at least half of our line, within 15 m: then ours lies on the taxiway, as at LIRE and HEBR. Without such a taxiway it stays, as 72TA does (6.5 on ours, 1.1 on theirs).
6. After the move it still passes every rule that the table's maker has: its number, its slope, another runway's strip.

**All of an airport's runways are judged before any is moved.** If moving one would lay it across another that stays, both stay.

**Tried on the sample it was made from** (`rule.py`): of the 57 over 30 m apart it moves 39 and leaves 72TA. Of the 17 others that stay, four have a cloud or its shadow on them in the one picture I took, seven are too faint for it, five have something like a strip on our line too, and at one nothing fits. The real thing takes the middle value of several days' pictures, which has no clouds and less noise.

## What moves with it

| | |
| --- | --- |
| Direction and length | From the new ends. The number stays |
| Heights of the ends | Stated ones stay. Where the ground's were used, they're read again at the new place |
| Displaced thresholds | The same metres from the new ends |
| ILS | **None moves.** Ours come only from the FAA's list, and rule 1 leaves those airports alone |
| Windsocks | The real ones are at their own places and stay. The guessed ones and the light towers follow the runway, by the rules for water that they have |
| Lights, signs, taxiways, apron, cleared buildings | They're made from the runway and the map, so they follow by themselves. They fit better, as the taxiways are at the right place already |
| The map of dry ground | Reaches 3 km from a runway. A runway moved near its edge needs the maker run again. The count says whether any is |
| Clear finals | Worked out again for a moved runway |
| **Replays** | **A recording from an airport with a moved runway is refused by name,** as one always is whose ground has changed. All others replay to the bit |

## Gates

**Frozen on 28 December 2026, before any code of the rule and before the whole of OpenStreetMap's runways is here.**

| | Passes if |
| --- | --- |
| **1.** The count | Every one of the 16,934 runways is moved, or left with one of the reasons above, and the sums add up. The moved ones are listed with how far |
| **2.** Nothing right is moved | 100 of the moved ones, picked by a hash after the rule is frozen and none from the 90 above: by eye on the picture OpenStreetMap's is the right place at **every one that can be seen.** One wrong and the rule is wrong. At least 80 have to be seen |
| **3.** It mends most | Of the 57 above that are off by over 30 m, at least 42 are moved, and 72TA isn't |
| **4.** The runways out of the water | Of the eight of Claude2's nine airports where the runway's place is off (1AA1, PHHF, RPMG, 65LA, CYPC, NTGY, 12NC, NTKK), each is moved onto dry ground, or its reason is in the list. RPMG is among the moved |
| **5.** What's left alone | The six typed-in airports, every airport the FAA lists for the public, and every runway not moved have the same bits in the app's table as before, and the same surface identity. `airports.bin` is the same file |
| **6.** Old recordings | Every frozen trace and recording replays as it did. One made on a runway that's then moved is refused with the reason, not played wrong |
| **7.** Flown | At 20 moved airports, picked by a hash: the start on both ends is on pavement and still, the airplane rolls straight to 55 kt on the runway, and the heights along it have no step over 0.3 m |
| **8.** Cost | Reading the table takes at most 5 ms more, and the file is at most 100 KB |
| **9.** Pictures | Before and after at four airports, for the user before it lands |
| **10.** | The full verify and both cross-checks |

**Planted bugs:** the nearest runway taken without the picture (2 or 3: 72TA moves); direction not checked; OpenStreetMap's strip not looked for by thirds; rule 5 without its taxiway (72TA again); a move on a public US airport (5); an airport's second runway left where a move lays the first across it; heights not read again (7); a move laid over the table twice.

## Questions

**For the user, asked through the lead:** may a file of runway places from OpenStreetMap be shipped under OpenStreetMap's own license, as the windsocks' is? The safest default until then: it's made and measured, and not shipped.

**For the lead:**
1. **Is A right, with the table itself untouched?** *My default: yes.*
2. **Refusing old recordings at moved airports,** some 1,800 by the projection: is that all right? At the ground below sea level it was 1,200 and was approved. *My default: yes.*
3. **Turf and gravel, and runways under 700 m, too?** The sample had none, and on a picture they're hard to tell from a field. *My default: not in the first step. They go on the list.*
4. **Rule 1 leaves 11 public US airports off by over 15 m.** Should they wait? *My default: yes, by themselves, since the FAA's own places need a reason to be wrong.*

Map data © OpenStreetMap contributors, ODbL. Pictures: contains modified Copernicus Sentinel data 2024 to 2026.
