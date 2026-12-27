# M7 strips: does a guide rock at low speed, as the heading hold did?

Status: **answered, 27 December 2026 (runs 309 and 310). A guide doesn't rock at 55 to 65 kt. The straight line would calm it further at 55, and changes nothing in the four approaches that fail gate 5.** Asked by the lead, for step 7b. It's a finding and no fix: NAV and APR stay off on the strips, no gain is tuned for gate 5, and gate 5 stays failed whatever comes out here.

## Why ask

NAV and APR follow a line through `guide.rs` (`m8-autopilot-nav-approach.md`, at `900253f4`). It has its own gain: 1.4° of bank for each degree the ground track is off, at every speed. The heading hold had the same 1.4, and on the strips it rocked at 55 kt with full tanks and the flaps up. It now falls to 0.85 there (`m7-strip-heading-hold.md`).

1. Does a guide rock at 55 to 65 kt too?
2. Would the same straight line in the guide's gain cure that, and does it change the four approaches that fail gate 5?

## How: on paper first

HH6's linear model, from the matrices already committed (runs 219 and 256): full tanks, flaps up, 55 to 90 kt, at sea level and 8,000 ft, 20 cases. The bank's gain is the strips' 1.25. Two things differ from the heading hold.

- **The track in place of the heading.** In still air and level flight, the track is off by `heading + sideslip − sin α × bank`, each in radians. So its row comes from what's printed already, and no new matrices are needed.
- **The way back to the line.** The guide turns onto it as if to reach it in 20 s. That's one more state: how far off the line it is, over the ground speed.

**A check on the track's row,** before anything is read from it: rolling or yawing by itself doesn't turn the path at once, and a bank turns it at g / V. So by the matrices the track has to move by less than 0.05 for each unit of roll rate and of yaw rate, and by g / V for each unit of bank to within 10%. If not, the row is wrong and the rest is void.

**A second check:** with the heading's row the same program has to give run 256's numbers.

**Four laws are closed:** the heading hold with 1.4, the heading hold as it is now, the guide with 1.4, and the guide with the straight line.

**What counts as rocking:** HH6's own limit. Every swing of 0.3 to 60 s has to die away by at least 0.1 per second. *If the guide's slowest does at every speed from 55 to 65 kt, nothing of question 1 is flown,* as the lead asked. If it doesn't, the worst case is flown for a minute after HH2's kick, with 1.4 and with the line.

## The four approaches

The line only changes the gain under 65 kt of indicated airspeed, and the approaches are at 90 and 120 kt. So they're flown twice in one build, with 1.4 and with the line, and compared bit by bit, with the least airspeed of the whole flight printed.

- **The build** is this branch with `900253f4` merged, in a worktree of its own that isn't pushed. The change to it is kept here as a patch.
- **The four** are KCVN 04, KROW 21 and KSLC 16R at 90 kt and KROW 21 at 120 kt, 20 kt across gusting 28, with the note's seed. The note's numbers are from before the profile's second revision and version 2 of the wheels, so mine needn't be the same.

## What I expect (before any of it)

1. **The guide rocks less than the heading hold did with 1.4, and I think not at all.** In a swing the nose lags the path, since the airplane weathercocks after it, so steering by the track acts sooner. *I'm not sure of it, two to one:* the lag may be small next to the bank's own.
2. At 55 kt and sea level, where the heading hold grew by 0.05 per second, the guide with 1.4 dies away by 0.05 to 0.25.
3. The way back to the line costs little: under 0.03 per second at any speed.
4. **The straight line makes the guide's slowest swing die away faster at 55 kt,** and changes nothing from 65 kt up.
5. **The four approaches are the same to the last bit with the line and without.** None goes under 75 kt.
6. At least one of the four still fails by its airspeed, by no more than 1.5 kt over the 5.

## Run 308 is void

**The check on the track's row failed in 4 of 20 cases,** at 55 and 57.5 kt: 0.056 to 0.074 for a unit of yaw rate, where I'd set 0.05. So nothing in run 308 counts.

**It was my program and not the airplane.** The note's formula has the bank in it. The matrices count roll and yaw about the airplane's own axes, and I'd subtracted sin α times that roll. With the nose 14° up a yaw about the airplane's own axis banks it too, by tan α, and that part was missing. It's worth sin α × tan α = 0.062 at 55 kt.

**Run 309** is the same program with the bank as the sensor gives it. The check, the limit and my expectations stay as they are. I've seen 308's table, so 309's result isn't a surprise any more, but the change comes from the formula written before it.

## Run 309, read

Both checks hold. The track moves by 0.0114 at the most for a unit of yaw rate and 0.0044 for one of roll rate, and by 0.968 to 0.998 of g / V for a bank. The heading's two columns are run 256's to the digit.

The slowest swing, growth per second and period:

| | Heading, 1.4 | Heading, the line | Guide, 1.4 | Guide, the line |
| --- | --- | --- | --- | --- |
| 55 kt, sea level | **+0.053,** 7.0 s | −0.177, 7.9 s | **−0.096,** 10.7 s | −0.162, 13.3 s |
| 57.5 kt | −0.038, 6.5 s | −0.265, 6.9 s | −0.150, 11.2 s | −0.188, 13.5 s |
| 60 kt | −0.133, 5.9 s | −0.296, 5.9 s | −0.195, 11.7 s | −0.215, 13.3 s |
| 65 kt | −0.257, 4.8 s | the same | −0.278, 12.3 s | the same |
| 55 kt, 8,000 ft | +0.046, 6.5 s | −0.181, 6.9 s | −0.160, 10.4 s | −0.251, 13.4 s |

**On paper a guide doesn't rock,** but at 55 kt near the sea its swing dies away by 0.096 per second, just under the 0.1 I'd set. So that one is flown (run 310), with the heading hold's two laws beside it in the same build.

**What I expect of run 310,** written before it: from one ten seconds to the next the guide's bank falls to about 0.38 of what it was with 1.4, and to about 0.20 with the line, once the first ten are over. After a minute both are under HH2's 0.1°. The heading hold with 1.4 rocks by about 3.3°, as in run 215.

## Run 310, read

**The guide after HH2's kick,** 55 kt, near the sea, full tanks, flaps up, still air. Half the bank's range in each ten seconds, °:

| | 0 to 10 s | 10 to 20 | 20 to 30 | 30 to 40 | 40 to 50 | 50 to 60 |
| --- | --- | --- | --- | --- | --- | --- |
| The heading hold, 1.4 | 0.72 | 1.22 | 2.10 | 3.02 | 3.26 | **3.29** |
| The heading hold, the line | 0.42 | 0.11 | 0.016 | 0.003 | 0.0004 | 0.0002 |
| A guide, 1.4 | 0.36 | 0.14 | 0.048 | 0.017 | 0.007 | **0.003** |
| A guide, the line | 0.34 | 0.056 | 0.017 | 0.002 | 0.0003 | 0.0006 |

With 1.4 the guide's bank falls to 0.35 to 0.45 of itself every ten seconds, where the paper said 0.38. So the paper can be trusted here. The autopilot stayed on in all four.

**The four approaches,** on today's profile and wheels. Each is the same with 1.4 and with the line: the place, height, airspeed, attitude, sideslip and RPM, bit for bit at every tick.

| | Least airspeed of the flight | Most off the airspeed on the slope, of 5 kt |
| --- | --- | --- |
| KCVN 04 at 90 kt | 80.4 kt | 5.21 |
| KROW 21 at 90 kt | 80.4 kt | 5.05 |
| KROW 21 at 120 kt | 110.4 kt | 5.81 |
| KSLC 16R at 90 kt | 80.4 kt | 5.22 |

The comparison does notice a change: with the line moved up to 150 kt all four differ. I left that arm's misses unprinted, so nobody has looked at a gain for gate 5. All four still fail, by what the older profile gave to within 0.02 kt.

## The two answers

1. **A guide doesn't rock at 55 to 65 kt.** Its slowest swing dies away at every speed there. At 55 kt near the sea it's slow about it, 0.096 per second, which would just miss HH6's 0.1.
2. **The straight line would calm it at 55 kt,** to 0.162 per second, and does nothing from 65 kt up. It has nothing to do with gate 5's four: none goes under 80 kt.

**So whoever turns NAV and APR on for the strips doesn't need the line against rocking.** If HH6's limit is asked of the guide too, they do, at 55 kt only. Gate 5's miss has to be looked for in the airspeed hold and in what the guide asks of it.

**My six expectations hold.** The reason I gave for the first, that the nose lags the path, fits what came out, but I haven't tested it.

**What this doesn't cover:** gusts under 80 kt, the flaps down, light tanks, and the turn onto the line, where the bank is at its 25° limit. The guide was flown at one speed only. The rest from 55 to 65 kt is on paper.
