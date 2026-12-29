# M8: runways that lie beside the real ones

**Status, 28 December 2026: a plan, approved by the lead with changes, which are worked in below. Nothing is coded.** The lead asked for it on 27 December. It comes after SPD at slow speed. The license choice at the end is the user's.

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

**For all 13,348 that comes to some 1,800 airports, about 1,000 of them by over 30 m.** *(Counted since: 1,429 and 906, see "The count".)* It's a projection: low-lying airports may not stand for the others. The count itself needs every runway in OpenStreetMap, and gate 1 has it. I had begun to fetch those by region from a free server that's overloaded. That's stopped, see "The sources and their terms".

The US ones are told apart by the form of their codes here, and not by the FAA's own list. **Those of the public ones are good because the FAA surveys them,** and the table's come from there.

## Where the right place may come from

| | For | Against |
| --- | --- | --- |
| **A. A file of moves, made from OpenStreetMap, shipped beside the table** | right to 2 or 3 m; the same for everyone; offline | the file is under OpenStreetMap's license (ODbL) |
| B. The map tiles loaded at the start of a flight | nothing to ship | two players can have two different runways; none offline; recordings wouldn't replay |
| C. Measured from Sentinel-2 | an open license with credit only | right to 5 m or worse; the ends can't be seen; turf hardly at all |

**I'd take A.** There's a precedent: the windsocks (`data/windsocks/`) and Jackson Hole's pavement are such files, licensed by themselves and credited. **The table of airports stays public domain and byte for byte as it is.** The moves are laid over it when it's read, in one place (`catalogue.rs`).

## The sources and their terms

Read on 28 December 2026, after the first requests and not before them, as the rule is now.

| | What it allows | How I keep to it |
| --- | --- | --- |
| **OpenStreetMap by the Overpass server overpass.private.coffee** ([its page and terms](https://overpass.private.coffee/)) | Any use, "without any rate limits. We trust our users to share resources fairly". Before large operations it wants word, and **a User-Agent with the project's name and a way to reach it.** The data is under ODbL | **I hadn't:** my requests had a general client name and no contact, some 80 regions one at a time, many refused as the server was overloaded. No more until there's a contact the user agrees to, and then **one query for the runways alone, once, off its busy hours** |
| **Overture Maps, the layer "base", type "infrastructure"** ([guide](https://docs.overturemaps.org/guides/base/), [attribution](https://docs.overturemaps.org/attribution/), [schema](https://docs.overturemaps.org/schema/reference/base/infrastructure/), read on 28 December) | "Because it includes OpenStreetMap data, the base theme is published under the ODbL license." It's "freely available" in open buckets on AWS and Azure. No account, key, contact or limit is named on the pages I read | **First request on 28 December, 17:45 UTC, after this was read and the lead had said yes.** Only the runways' columns and only the parts of the files that have airports, once. Credit: "© OpenStreetMap contributors, Overture Maps Foundation". The release named there is 2026-12-16.0 |
| **Satellite pictures: Element 84's Earth Search** ([its page](https://element84.com/earth-search/)), which finds them, and the open bucket on AWS that has them ([registry](https://registry.opendata.aws/sentinel-2-l2a-cogs/)) | "A free-to-use STAC API". No limit is stated on the pages I read, and no terms of its own are linked. The Sentinel data is "free, full and open" | One search for an airport, one at a time, and only the airport's part of each picture. Credit: "Contains modified Copernicus Sentinel data", with the years |

**An extract made for downloading is better than either way of asking Overpass.** The planet is 89.5 GB and has the runways' points apart from the runways, so it's too large to read here. Overture Maps offers a layer made from OpenStreetMap that should have the runways, in a
form where only their part has to be read. Its terms are in the table. **What its pages don't say, and ten airports of the sample have to show first:** that a runway is one line with OpenStreetMap's own ends, and that its tags with the runway's number and width are kept. The schema has a class "runway" and a field with the source's raw tags, but allows lines and areas both.

### Does Overture Maps have what's needed? Ten airports first

**Written on 28 December 2026, before the first request.** The lead has said yes to the source and to this check (17:22 UTC).

- **The ten** are those of the 68 in the sample whose SHA-256 of "overture, CODE" comes first: OIBS, HEBR, WASS, LFMD, LIRE, HE32, RPMS, VEAT, VOAT and 83FL. I hold OpenStreetMap's own runways for them from 21 to 28 December, 21 in all.
- **It counts as yes if all four are so, for all 21:**
  1. Exactly one record of class "runway" has that way of OpenStreetMap's among its sources.
  2. It's a line, and its two ends are within 0.2 m of the way's own.
  3. Where the way has a number, a width or a surface, the record's raw tags have the same.
  4. At those airports there's no record of class "runway" that OpenStreetMap doesn't have.
- **A way changed between the release and my copy is named and shown as such,** by the version or the date that the record gives. It doesn't count either way. If that leaves fewer than 15 it's not enough, and I say so.
- **If it's no, I stop there and the lead has it.**
- **What's read:** release 2026-12-16.0 only, of its infrastructure files only the parts that have those airports, and of those only the columns for the place, the class, the sources and the tags. One reader at a time. Each part is kept, with the file's name and its hash, so nothing is read twice.

**As read, 28 December, 17:46 UTC: yes.** `m8-runs/runways-beside/ten.txt`, with the programs and the files' names and hashes beside it. In the programs `SIDE` stands for the working folder.

- **All 21 ways are there once, each as a line, with the same ends to the millimeter and the same number of points.** The numbers, widths and surfaces are the same wherever a way has them.
- **One record more** lies within the box I read around 83FL: a grass runway 4.4 km from it, OpenStreetMap's way 307151960. My own copy reaches 3.5 km from the airport. So it's OpenStreetMap's too, and condition 4 holds.
- **None had to be left out as changed since.** The release says that its OpenStreetMap is that of 29 November 2026.
- It took 126 requests and 132 MB, of which 28 MB are the lists of contents of the 16 files.

### The count, 28 December

**Every runway of OpenStreetMap's is read, once:** 66,934 records from 4,314 parts of the 16 files, 9.6 GB, in an hour and a quarter at the lowest priority. Only the runways are kept, not what lay around them. 64,174 are lines and 2,760 are areas, which I leave out.

**What's kept isn't in this repository, which is public.** Putting it there would publish it, and that's the user's to say. So that a second reading can be held against this one: the extract that `extract.py` makes, with the ends, numbers, widths and surfaces of the 64,174, is 4,176,873 bytes, 1.7 MB packed, and its SHA-256 is `6c33a895e013ae88132c11370dfa97a6d894527803baf588882630aa5e967b8c`.

**Rules 2 and 3 on all 16,934 of ours, with no picture looked at yet** (`count.py`, `count.txt`):

| | Runways |
| --- | --- |
| Near enough | 13,045 |
| **Off to the side or turned** | **1,689** |
| None of theirs fits | 1,856 |
| Several fit, and the number doesn't say which | 242 |
| Another of ours fits the same one as well | 102 |

- **1,429 airports have a runway that's more than half its width and 15 m to the side, 906 of them over 30 m.** The projection from the sample was 1,800 and 1,000. Counted by the runway: 550 are 15 to 30 m off, 376 up to 50, 298 up to 100, 206 up to 300, and 73 further. 186 more are only turned, by 2° or more.
- **1,227 of the 1,689 are hard and 700 m or longer,** which is what the first step may move. Rules 1 and 4 to 6 will take some of them out again.
- **Rule 1 takes 74 of those out,** by the FAA's own list of airports for public use (`first.py`). So of the 1,689, 148 are at public US airports, 356 more aren't hard, 32 more are under 700 m, and **1,153 at 1,114 airports are left for the pictures.** `pictures.py` fetches up to seven clear days for each, one airport at a time, and `judge.py` holds the middle value of them against rules 3 to 5.
- **Nobody looks at those pictures with both lines on them before gate 2,** or it wouldn't be blind.
- **Of the 1,856 where none fits,** 1,313 have no runway of theirs within 3 km at all, 307 have none in our direction, 116 only longer ones and 90 only shorter ones. 25 have one that fits 1.5 to 3 km off. Those stay, and go on the list.
- **Some of theirs are drawn in two or three pieces,** as at LIRE and VOAT. The rule as frozen doesn't join them, so such a runway stays or counts as "several fit". I don't change that now that I've seen it.

## Who would move, 29 December

**By all six rules 745 runways move, at 718 airports.** Nothing is moved in the app: this is a table on my machine (`decide.py`, `ground6.py`, `decided.txt`). Every one of the 16,934 is in one of the two lists, so gate 1's sums add up.

| Of the 1,689 to the side | |
| --- | --- |
| **Move** | **745** |
| Not hard | 356 |
| **A strip on our line too** | **241** |
| At an airport the FAA lists for the public | 148 |
| No strip on theirs | 99 |
| Not on every third of theirs | 45 |
| Under 700 m | 32 |
| Rule 6: the number 8, a displaced threshold past the middle 2, the ground at the new place isn't a runway's 2 | 12 |
| It would lie across one that stays | 6 |
| Under three clear days in three years of pictures | 4 |
| Looked at, and not certain (72TA 18/36) | 1 |

- **How far the 745 go:** 181 by 15 to 30 m, 211 by 30 to 50, 171 by 50 to 100, 108 by 100 to 300, and 30 by more. 44 are only turned.
- **The 241 stay for now, by the lead's word** (29 December, 02:29 UTC). 155 of them are 15 to 30 m to the side, where the two bands overlap. Rule 5 lets one move if OpenStreetMap has a taxiway along our line, and my reading has no taxiways. A second reading of Overture waits for the user's answer on the license.
- **Of the 1,429 airports, 674 have a runway that moves and 755 don't.** Of the 899 of them that are off by over 30 m, 504 do. *(The 906 above counts seven more, whose runways are so wide that 30 m is less than half of them.)*
- **Old recordings** made at the 718 airports would be refused.
- **The file** would be some 12 KB packed, of the 100 that gate 8 allows.
- **The ground is read at all the new places,** with the table maker's own code and tiles. 339 of the 745 take their heights from it there, as they do now. At one, AYGA, the stated heights are 30 to 100 m off the ground at the new place, so the ground's are used. At nine in ten no end changes by more than 2.6 m, and the most is 37.

**Gate 3 fails so far.** 38 of the sample's runways over 30 m apart move, where at least 42 have to. The other half of its words is in doubt too.

- **Why 22 stay:** on seven there's a strip on our line too, five aren't on every third of theirs, four show none on theirs, three have another of ours that fits as well, and three have one reason each. Six of the seven could move if OpenStreetMap has a taxiway there. LIRE does. That would make 44 at most.
- **"72TA isn't moved" is met, but only since I looked.** The runway of the sample, 11/29, stays by the rule. The field's other one, 18/36, the rule would have moved by 187 m. Ours runs along the edge of a wide apron there, where the measure sees no strip. OpenStreetMap's lies on a separate old strip.
- **The FAA's own record speaks for ours:** the ends are the owner's, of May 2017, the runway is concrete, 2,913 by 30 ft, and the field is open. OpenStreetMap's is asphalt. So it stays, by the lead's word that a move which was looked at and can't be confirmed isn't made (29 December, 03:47 UTC).
- **It shows a way the rule can be wrong: our line on the edge of an apron.** The blind check has to say how often.
- **The rule and the gate stand as they are,** by the same ruling: "Moving too few does no harm and moving one wrongly does." If there's a second reading, gate 3 is judged again by the same words.

## The rule, one runway at a time

A runway is moved only if **all** of these are so. Else it stays, and its name goes on a list with the reason.

1. It isn't one of the six typed-in airports, and the FAA doesn't list its airport for public use.
2. **OpenStreetMap has exactly one runway that can be it:** within 10° of our direction, 0.55 to 1.6 of our length, its middle within 1,500 m of ours. If several fit, the one with our runway's number counts, and without one it stays. **And it's one to one:** one of theirs that another runway in the table fits as well or better, at this airport or any other, can't be taken. "Better" is the smaller distance between the middles, and within 15 m of each other they fit as well. *(The lead's change a.)* *A wrong place often comes with a wrong length, so the length is wide here and the picture judges it.*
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
| Displaced thresholds | The same metres from the new ends. Where the new length differs by over 10% from the table's, what's left between them is held against the table's own rules, and the runway stays where it was if it fails one. *(The lead's change e.)* |
| ILS | **None moves.** Ours come only from the FAA's list, and rule 1 leaves those airports alone |
| Windsocks | The real ones are at their own places and stay. The guessed ones and the light towers follow the runway, by the rules for water that they have |
| Lights, signs, taxiways, apron, cleared buildings | They're made from the runway and the map, so they follow by themselves. They fit better, as the taxiways are at the right place already |
| The map of dry ground | Reaches 3 km from a runway. A runway moved near its edge needs the maker run again. The count says whether any is |
| Clear finals | Worked out again for a moved runway |
| **Replays** | **A recording from an airport with a moved runway is refused by name,** as one always is whose ground has changed. All others replay to the bit |

## Gates

**Frozen on 28 December 2026, before any code of the rule and before the whole of OpenStreetMap's runways is here.** Gate 2 is as the lead changed it the same day, also before any code.

| | Passes if |
| --- | --- |
| **1.** The count | Every one of the 16,934 runways is moved, or left with one of the reasons above, and the sums add up. The moved ones are listed with how far |
| **2.** Nothing right is moved | 100 of the moved ones, picked by a hash after the rule is frozen and none from the 90 above, at least 30 of them under 30 m apart. OpenStreetMap's is the right place at **every one that can be told.** One wrong and the rule is wrong. At least 80 have to be told. How it's done blindly is below |
| **3.** It mends most | Of the 57 above that are off by over 30 m, at least 42 are moved, and 72TA isn't |
| **4.** The runways out of the water | Of the eight of Claude2's nine airports where the runway's place is off (1AA1, PHHF, RPMG, 65LA, CYPC, NTGY, 12NC, NTKK), each is moved onto dry ground, or its reason is in the list. RPMG is among the moved |
| **5.** What's left alone | The six typed-in airports, every airport the FAA lists for the public, and every runway not moved have the same bits in the app's table as before, and the same surface identity. `airports.bin` is the same file |
| **6.** Old recordings | Every frozen trace and recording replays as it did. One made on a runway that's then moved is refused with the reason, not played wrong |
| **7.** Flown | At 20 moved airports, picked by a hash: the start on both ends is on pavement and still, the airplane rolls straight to 55 kt on the runway, and the heights along it have no step over 0.3 m |
| **8.** Cost | Reading the table takes at most 5 ms more, and the file is at most 100 KB |
| **9.** Pictures | Before and after at four airports, for the user before it lands |
| **10.** | The full verify and both cross-checks |

**Gate 2, step by step** *(the lead's changes b, c and d)*:

1. **120 pictures:** the 100, and 20 airports where the two agree or ours is right, 72TA among them. So "theirs" isn't always the answer.
2. **Both lines are drawn alike,** in one color. A hash of the airport's code says which is A and which is B, and the order of the pictures. The key goes in a file I don't open.
3. **The answers are A, B, neither, or can't tell,** and they're committed before the key is read.
4. **Under 30 m apart an eye can't tell.** There it's the profile across the line, the middle value of several days' pictures: its peak has to lie nearer to theirs than to ours at **every one** of them. If that can't be shown, the first step moves only the runways 30 m off or more, and rule 3 says so.
5. **What it proves:** none wrong in 100 still allows about 3 in 100, which would be some 50 of 1,800 airports.

**Planted bugs:** one of OpenStreetMap's runways taken by two of ours, on fields that lie side by side (1 or 2: rule 2 without one to one); the nearest runway taken without the picture (2 or 3: 72TA moves); direction not checked; OpenStreetMap's strip not looked for by thirds; rule 5 without its taxiway (72TA again); a move on a public US airport (5); an airport's second runway left where a move lays the first across it; heights not read again (7); a move laid over the table twice.

## Questions

**For the user, asked through the lead:** may a file of runway places from OpenStreetMap be shipped under OpenStreetMap's own license, as the windsocks' is? The safest default until then: it's made and measured, and not shipped.

**For the lead, answered on 28 December:**
1. **Is A right, with the table itself untouched?** **Yes.**
2. **Refusing old recordings at moved airports,** some 1,800 by the projection: is that all right? **Right as a design, and not settled.** I had written that it was approved for the ground below sea level. That was wrong: the lead approved that code, and the user hasn't answered on its recordings yet. If both land they should land together, so that old recordings break once and not twice.
3. **Turf and gravel, and runways under 700 m, too?** The sample had none, and on a picture they're hard to tell from a field. **Not in the first step.** They go on the list.
4. **Rule 1 leaves 11 public US airports off by over 15 m.** Should they wait? **Yes,** since the FAA's own places need a reason to be wrong.

Map data © OpenStreetMap contributors, ODbL. Pictures: contains modified Copernicus Sentinel data 2024 to 2026.
