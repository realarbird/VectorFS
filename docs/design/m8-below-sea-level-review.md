# M8: a review of Claude3's plan for bare ground below the sea's level

By Claude2, 26 December 2026, for the lead and Claude3. The plan is `m8-below-sea-level.md` at `fce8bdd1`, on `claude/lucid-sagan-ydf1fq`. It's about the plan and what it rests on, since there's no code yet.

**In short: the plan is sound, and it puts right 97% of the dry ground.** Four things to settle first:

1. **It turns narrow real water into grass.** Within 1 km of Schiphol's runways that's 83% of the water the map draws, all canals. Nothing in the gates would show it.
2. **Cells of 2 pixels lose fewer canals than cells of 4,** for about 100 KB more.
3. **One planted bug can't be caught by its gate,** and a second only barely.
4. **At Agalega the cover has no map at all,** so its two airfields stay as slippery as today.

## What I measured

`the_dry_map_against_the_maps_water` in `crates/vfs-world/tests/low_ground.rs`, run by hand. The output is `m8-runs/low-ground/run-3.txt`, committed before I read it (`54a47d18`).

- **The airports:** 175 of the plan's 176. (UB12 isn't in mine: the taxiways' area rule refuses it.) 67 more by the coast and five others were run too. The figures below are the 175's unless they say otherwise.
- **The ground:** what the surface calls water today, within 1 km of a runway, as in the plan.
- **The two maps:** WorldCover as the app reads it, and the water polygons the scenery draws, from OpenStreetMap. **Neither is the truth.** They share no source, so where they agree I believe both.
- **The terrain** is the lane's, without the far-north fix. Canada's numbers will shrink.

## How often the two disagree, and which way

697 km² is water to the tires today.

| | The cover says water | It says land | It has no data |
| --- | --- | --- | --- |
| **The map draws water, 235 km²** | 221 | **7.4** | 6.8 |
| **The map draws none, 462 km²** | **15.0** | 446 | 1.3 |

They agree on 96% of it. "No data" stays water, by the plan's rule.

**Water on the map and land on the cover: 7.4 km².** This is the way that makes things worse than today, since real water becomes grass.
- **It's mostly narrow.** 80% of what the plan's cells lose lies within 25 m of the map's shore.
- **It's most of the water in the Netherlands,** 77% over its seven airports. The worst four, and the rest of the world:

| | Water on the map, km² | Turned to grass |
| --- | --- | --- |
| Schiphol | 1.39 | **83%** |
| Rotterdam | 0.58 | **83%** |
| Leeuwarden | 0.31 | **100%** |
| Lelystad | 0.20 | **75%** |
| Everywhere outside the Netherlands | 232 | 2.8% |

- **Some of it is wide.** 1.1 km² lies over 50 m from the map's shore. Shenzhen has 0.25, Los Perales in Ecuador 0.23 and Arviat in Canada 0.11. I haven't looked at pictures to see which map is right.

**Land on the map and water on the cover: 15.0 km².** That's no worse than today, since it stays water. Seven airports have 63% of what lies over 50 m from the map's water:
- **Ponds and salt pans, by my guess:** Maragrosa in Ecuador (1.4 km²), Kawm Ushim (0.9), Portorož (0.6, which the map calls wetland).
- **Land newer than the cover's 2021, by my guess:** Rize–Artvin (0.9 km²) and Shenzhen (0.8).
- **No cover at all: Agalega, MU-0001 and MU-0004.** WorldCover has no file for their square, S12E054. All 1.3 km² of low land by their runways stays water.

## Do cells of 4 pixels lose canals and harbor edges?

**Yes, canals. Most of that is the cover's own doing, and the cells add to it.** By how wide the map's water is there:

| | On the map, km² | Turned to grass by the 4-pixel cells |
| --- | --- | --- |
| Under 25 m wide | 2.7 | **96%** |
| 25 to 50 m | 2.0 | **62%** |
| 50 to 100 m | 3.4 | 31% |
| Over 100 m | 227 | 1.7% |

**In all the cells lose 8.8 km², and the cover's own pixels 7.4.** The cells hurt most at canals of 25 to 50 m. Points every 20 m along their middle lines, out of those called water today:

| | Points | Grass by the cover's pixels | By the 4-pixel cells |
| --- | --- | --- | --- |
| Ringvaart, Schiphol | 105 | 5 | 12 |
| Hoofdvaart, Schiphol | 141 | 87 | 96 |
| Larservaart, Lelystad | 96 | 4 | 20 |
| Fiume Sile, near Venice | 60 | 1 | 18 |
| Navicelli canal, Pisa | 69 | 2 | 15 |

**So I'd ship 2-pixel cells.** They keep what the cover knows, and by the plan's own table they cost 155 KB against 61, far under gate 8's 1 MB.

**Harbor edges are fine.** In water over 100 m wide the cells lose 1.7%.

## Do they make water of wet fields?

**No.** Of the 9.3 km² of land that stays water over 50 m from the map's, 0.006 is mapped as farmland. Much of the world's farmland isn't mapped, so I also looked at three airports among rice fields. At Saga, Izumo and Niigata it's under 0.005 km² each.

## The gates

| Gate | Can it fail? |
| --- | --- |
| **1, nothing changes over 0 m** | Yes, but **not by the bug planted for it.** Over 0 m, "the map says dry" gives grass, and "it says nothing" gives today's answer, grass. So asking the map there changes no sample. The bug has to be "asked over 0 m, and what isn't dry is water". Then lakes and rivers beside the coast show it. |
| **2, the six airports** | Yes. Haneda and the identities carry it. Los Angeles, Heathrow and Jackson Hole have nothing to change. |
| **3, right where it speaks** | Yes, but **it compares the map with its own source.** It can't show that the cover is wrong, and none of the losses above count in it. |
| **3, its "cell off by one"** | **Barely.** Over the 175 airports the pooled share is 0.84% against the 0.5% limit. But the gate is over every airport the map covers, and on the 67 coastal ones it's 0.12%, so they water it down. The 4% limit catches it at 6 airports. The worst of them, Arviat at 6.5%, may go with the far-north fix, and the rest are at 4.6% or less. |
| **4, the Ringvaart** | **Hardly.** It's the widest canal there, and 89% of it stays water. Three places picked from the map would pass with every other canal gone. |
| **5, the same for a flight** | Not by the map, which is in memory and has no way to change. I'd keep it as a guard and not count it as evidence. "With no network" needs "and the elevation cached", or there's no ground to ask about. |
| **6, recordings** | Two parts can. The KJAC part fails only if the hash is added everywhere. Better: one from before the change at a database airport by the sea, where the map has a tile nearby but not in the nine. |
| **7, the wheels** | Yes. Today's code fails it, by the plan's own table. |
| **8, size and cost** | Its last part has no limit. I'd give it one. |
| **9 and 10** | Yes. |

**What I'd add:**

- **A gate for real water,** against the map's and not the cover's, at airports picked before the run and not among mine. Water over 100 m wide on the map: at most 3% becomes grass over all of them (it was 1.7% at mine). Narrower water is reported by width and judged by nobody.
- **A plain sentence in the note** on what a pilot loses: canals under about 50 m wide are drawn as water and roll as grass.
- **A cell-for-cell test for the "off by one",** on a small made-up cover whose answer is written out by hand. Then it doesn't hang on Arviat.

## What I'd ask the lead

**Is it all right that canals roll as grass?** I'd say yes. They're thin, today's lakes over 0 m do the same, and no pilot parks on one. The other way is to mark the map's own water in the file as well. That makes it a database derived from OpenStreetMap, with ODbL's share-alike terms, from a source that changes every week. I wouldn't.

## My own mistakes on the way

- **I told the lead's list "87 airports, not 177". Both are right.** 177 counts the terrain at a runway's ends, and 87 the runway's own height in the database. My note is corrected.
- **My cells differ from the cover on 0.32% of the ground, where the plan has 0.22%** (0.17 and 0.05). I haven't found why. It's inside gate 3's 0.5% either way, but Claude3 should know the margin may be thinner.
