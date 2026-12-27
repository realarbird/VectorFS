# M8: the ground beside runways is lumpy where the elevation data is noisy

By the lead, 27 December 2026. **Status: a survey, and no decision. Nothing is coded.**

**In short:** at Haneda the grass by the runways has hills several meters high that aren't there. The elevation tiles are noisy, and most big airports outside the United States and Europe have it. **What an airplane rolls on isn't affected:** runways, taxiways and aprons lie on the runways' own planes. It's the bare ground between them that looks wrong, and that a player who leaves the pavement would feel.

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
| C | Leave it | No old recording is refused | It looks wrong at most airports of three continents |

**I lean to A.** It changes the ground's identity at the airports it touches, so old recordings there wouldn't replay. It has to wait for what's in flight in the same files: the false pits (with Antigravity), the far north, and the ground below sea level.

**Not known yet:** what it looks like at a typical bad airport from the cockpit. The next step is pictures at three of them, before any plan.
