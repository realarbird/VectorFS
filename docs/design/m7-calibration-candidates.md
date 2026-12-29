# M7 slice 4, step 2: the candidates for the held-out rows (25 December)

**Status: approved by Antigravity on 25 December (bus `ce3aedb8`), who picked 20 cells and holds them: 5 take-off, 5 climb,
6 cruise and 4 landing. The hash is in `SELECTION`.** It's the lead's, and step 2 of
m7-calibration.md's order. The list is `m7-calibration-candidates/candidates.csv`: 560 cells of the 172S
handbook's tables, by place and not by value.

## The handbook

- [This copy](https://edwardsfss.com/wp-content/uploads/2024/01/Cessna-172-Pilot-Operating-Handbook.pdf), which the
  user found: 490 pages, SHA-256 `ec0738a5…1ab721fa` (in full in `handbook.py`). It isn't in this repo and shouldn't be.
- **It isn't the edition our rows came from.** It's the 172S NAV III with the KAP 140, part number 172SPHAUS-05. Ours
  is the 172S Information Manual, revision 5, 19 July 2004. The figures' pages differ by one or two.
- **The two agree.** `handbook.py check` compares the 48 table cells we already use: 47 are the same. The other is
  Figure 5-7's climb rate at 8,000 ft, 410 fpm here and 405 in ours. Ours stays as it's frozen. The three
  stall speeds, compared by eye, are the same too.

## What I've seen, as the one who runs the fit

- **None of the 560 values.** Every script I ran on Section 5 hid each number before printing, except for the cells
  we already used and the conditions printed over the tables.
- **Two pages differ.** I looked at Figure 5-3, the stall speeds, as a picture, so I've seen all of it. No stall
  speed is a candidate for that reason. I also know each table's rounding, below, and which five cells it rules out.
- **What this can't prove.** I could read the values at any time. The protection is that I say I haven't, and that
  nobody but the holder knows which cells were picked until the fit is frozen.

## What's in the list

| Indices | Figure and page | Cells |
| --- | --- | --- |
| 1 to 82 | 5-5, page 5-15: take-off at 2,550 lb | ground roll and over 50 ft, less the 8 used |
| 83 to 172 | 5-5, page 5-16: take-off at 2,400 lb | the same, all 90 |
| 173 to 262 | 5-5, page 5-17: take-off at 2,200 lb | the same, all 90 |
| 263 to 282 | 5-6, page 5-18: climb rate at four temperatures | 20 |
| 283 to 324 | 5-7, page 5-19: climb rate, time, fuel and distance from sea level | 42 |
| 325 to 520 | 5-8, pages 5-20 and 5-21: cruise speed and fuel flow | 196 |
| 521 to 560 | 5-11, page 5-24: landing ground roll | 40 |

**Left out, by the policy (section 2):** percent power, landing over 50 ft, the KIAS columns, the airspeed
calibration, the temperature and crosswind charts, and the range and endurance profiles.

**Left out by one new rule, for review:** a cell whose rounding alone is wider than its tolerance. Half of a 1 minute
step is more than 10% of a short climb, so the row could miss with a perfect model. It takes out five
cells of Figure 5-7: the time at 1,000, 2,000 and 3,000 ft and the distance at 1,000 and 2,000 ft. Its sea level row
goes the same way, being zero.

**Reading uncertainty:** half the table's step. That's 2.5 ft for distances, 2.5 fpm, 0.5 minutes, 0.05 gal, 0.5 NM,
0.5 kt and 0.05 gph.

**How each is measured** is the policy's, unchanged. Three things it leaves to the figures:
- A 2,700 RPM cruise row is a full-throttle speed (±1 kt), and any other is the RPM at the published speed (±75).
  That's m7-calibration-fit.md's rule.
- The take-off speeds go with the weight: 51 KIAS to lift off and 56 at 50 ft at 2,550 lb, 48 and 54 at 2,400, 44
  and 50 at 2,200.
- Figure 5-7's time, fuel and distance are from sea level, and leave out the allowance for start, taxi and take-off.

## What the holder does

1. **Check the list** against your own copy: the places, and that no used cell is in it.
2. **Pick** at least 12 indices, 16 to 20 if you can, with two or more each of climb, cruise, take-off and landing,
   spread over altitude and temperature. A ground roll and the over-50 ft distance beside it are one
   flight, and so are Figure 5-7's columns on a row, so picking from different rows tests more.
3. **Seal it:** `python3 -I docs/design/m7-calibration-candidates/handbook.py seal 12 34 …`. It checks the counts,
   then prints a random salt and the hash. It needs no handbook.
4. **Keep the indices and the salt off the repo and the bus.** Send only the hash. It goes into `SELECTION`
   (`crates/vfs-sim/src/strips/fit/real.rs`) by its own commit, for your review.
5. **After the fit is frozen,** publish the indices and the salt. `handbook.py unseal <salt> 12 34 …` prints the hash
   again, and `handbook.py read <handbook.pdf> 12 34 …` prints the values with the climb speeds they need.
   *29 December:* on `ce9116a8`, `handbook.py reveal <handbook.pdf> <salt> 12 34 …` writes the one evaluation's file, and
   refuses any selection but the sealed one (m7-held-out-evaluation.md).

The hash is SHA-256 over the indices in ascending order joined by commas, a colon, and the salt, with no line end.

## Checks

- `handbook.py` refuses any other copy of the PDF, and `read` refuses a list that isn't the committed one.
- The seal was tried on 12 made-up indices: the same hash from `unseal` with the order reversed, and from `sha256sum`.
  It refuses fewer than 12 cells or fewer than two of a kind.
- `candidates.csv` is SHA-256 `299411f73997ac7eece26e3afb8489f0e2341c2bbd31b4ecebd29e01106628f4`.

## For the review

1. The list and its rounding rule: agreed?
2. This edition for the held-out rows, and the 2004 one for the training rows: agreed? They differ in one cell of 48, by 1.2%.
