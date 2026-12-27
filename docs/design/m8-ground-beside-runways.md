# M8: the ground beside runways is lumpy where the elevation data is noisy

By the lead, 27 December 2026. **Status: surveyed and looked at. Left as it is for now. Nothing is coded.**

**In short:** at Haneda the grass by the runways has hills several meters high that aren't there. The elevation tiles are noisy, and most big airports outside the United States and Europe have it. **What an airplane rolls on isn't affected:** runways, taxiways and aprons lie on the runways' own planes. It's the bare ground between them, which a player who leaves the pavement would feel. **By eye it's mild:** at three of the worst airports by these numbers it looks like gently rolling grass.

## What's there today

- **Runways** are planes, blended into the elevation data over 120 m from their edges (`surface.rs`).
- **Taxiways and aprons,** once the map's tiles are in, lie on a blend of the runways' planes (m8-pavement.md, item 4), and fade into the ground at their edges.
- **Everything else is the elevation data as it comes,** at zoom 14, with only broken pixels mended.

## The survey

150 airports with a runway of at least 1,800 by 30 m, picked by the SHA-256 of their codes, the longest runway of each. The measure is the elevation data alone, **before** the app's blending. ICAO's Annex 14 has the strip graded for 75 m each side of a long runway's centerline, at no more than 2.5% across. So more than 5% over 30 m isn't real there, but for a few runways on a mountainside.

| | Airports | Over 5% of the strip too steep | Over 20% of it | Median share |
| --- | --- | --- | --- | --- |
| United States | 37 | 7 | 1 | 0% |
| Europe | 30 | 5 | 2 | 0.1% |
| North of 60° | 5 | 1 | 0 | 1.4% |
| Rest of the Americas | 19 | 15 | 15 | 41% |
| Africa and the Middle East | 24 | 24 | 24 | 49% |
| Asia and the Pacific | 35 | 32 | 31 | 55% |

- **It's one or the other.** Where the source is a good national survey the strip is flat. Where it's the satellite radar, about half of it is too steep.
- **Within the 75 m the app hides most of it already,** since the plane of a runway 45 m wide still has 70% of the say there. From about 150 m out it's the raw data, and that's where the lumps show.
- **Smoothing cures it:** averaged with a bell of 100 m, 30 of the bad airports go from a median of 45% too steep to 0, and the worst from 87 to 2%. The ground moves by 3.5 m at the median airport's 95th percentile, and 9.5 m at the worst. 15 good airports stay flat, and move by 1.2 m.

## What could be done

| | How | For | Against |
| --- | --- | --- | --- |
| A | Smooth the bare ground within about 600 m of a runway, fading out beyond, only where the data is noisy | Keeps real slopes and lies at the data's own level | Needs the neighboring tiles, and a measure of "noisy" that never touches a good airport |
| B | Carry the runways' planes farther out, as the taxiways have them | Simple, and it's in the code already | Wrong where the ground really falls away: an apron below its runway, a runway on a bank |
| C | Leave it | No old recording is refused | The lumps stay, mild as they look |

## The pictures, 27 December

Guadalajara (62.6% of the strip too steep), Huambo (46.1%) and Kathmandu (79.0%, the worst of these), by day and by night: from the air beside the runway, on final at 42 m, on the runway and standing in the grass 170 m from it. The build is `vectorfs-socks`, the scenery's candidate.

- **From the air and on final** the lumps can hardly be told from real ground. Before Guadalajara's threshold there's a low rise that isn't there.
- **On the runway** the grass on either side rises and falls by a few meters at Kathmandu and Huambo. It looks like a runway in rolling country.
- **In the grass** the ground is uneven and nothing more.

**So C, for now.** I'd leaned to A from the numbers alone, and wrote that it looks wrong at most airports of three continents. The pictures don't bear that out. A would refuse old recordings at every airport it touches, and it's work in files where three other changes are waiting. **Come back to it** if a player complains, or for Haneda, whose hills beside 34L (−24 to +23 m in the raw data, by Claude3's reading) started this and are worse than any of the three.
