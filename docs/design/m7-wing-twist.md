# M7: the 172's wing twist, from Cessna's manual

Status, 23 December 2026: the source is found and the run is read. **With the manual's twist and stabilizer, the new drag and the pull, all 20 test spins stop, by the rule as frozen.** They still start too easily. The predictions were frozen at `9f12393b` and `ba3b35c4`, before the code. Test-only. The profile doesn't change until the review of m7-strip-profile-changes.md rules on it.

## The source

Cessna, *Model 172 Skyhawk Series Service Manual, 1969 thru 1976*, D972-4-13, Revision 4 (1 March 2004), section 18. The lead read both pages as images, from a maintenance school's copy. The manual isn't in this repository.

- **Paragraph 18-8, page 18-2:** the wing's twist (washout) is **3°**. "Wings have no twist from the root to the lift strut station. All twist in the wing panel occurs between this station and the tip rib."
- **Figure 18-2, page 18-7:** the twist lies between wing stations **100.50 and 207.00** (2.553 m and 5.258 m from the centerline).
- **The figure's own tool agrees.** Its two bolts give the lower surface's angle at each station: 1.00 in over 29.50 (1.94°) at the strut, and 0.50 in over 24.00 the other way (1.19°) at the tip, so 3.13° between them. From the 1973 models the tip bolt is 0.45, which makes it 3.25°. The check allows 0.10 in, about a quarter of a degree.
- **The same paragraph gives the stabilizer's incidence as −3°30'.** Ours is −1.5°.

**What it doesn't settle:**
- **The root's own incidence isn't in it.** 1°30' at the root and −1°30' at the tip are second hand: a performance study (temporal.com.au, c172.pdf) quotes them from Jane's 1977-78 for the Skyhawk II/100. They agree with the 3°, and with NASA CR-3097's model B. Nobody here has read that Jane's.
- **It's the 1969 to 1976 airplane, not the 172S.** A search result quotes Cessna's later structural repair manual as 3°37' for the 172. That page is still worth having, but it's no longer what the work waits for.

## The shape

The twist flown so far (`with_the_tunnels_twist`) runs evenly from the root to the tip, as model B's does. The 172's inner wing is level and its outer wing takes it all.

Our wing's panels meet at 2.75 m, 0.20 m outboard of the strut station, and a break has to fall on a strip's edge. So:

| | Root | Panel break, 2.75 m | Tip, 5.5 m |
| --- | --- | --- | --- |
| Our profile now | 2.0° | 2.0° | 2.0° |
| Flown so far | 1.5° | 0° | −1.5° |
| **The manual's shape** | **1.5°** | **1.5°** | **−1.5°** |
| The same, with our root | 2.0° | 2.0° | −1.0° |

Both panels keep their own straight run, so the profile's format holds it without a change. The last row separates the twist from the wing's overall level, which m7-wing-in-the-turn.md left mixed.

## The run

The 20 spin entries, out of the stall and by the stop rule, as `74-without-each.txt`. Three versions:
1. **The manual's twist alone,** 1.5° at the root.
2. **The same with our root,** 2.0°.
3. **The drag, the pull and the manual's twist** (1.5°).

**Predictions, before the code:**
1. Alone, 0 to 2 of the 20 never leave the stall (0 with the even twist, 6 with none), and 0 to 3 don't stop.
2. Alone, 10 to 14 end as the F 172N's did (12 and 8).
3. The root's half degree matters little: versions 1 and 2 differ by at most 2 in each count.
4. With the three, 0 to 2 never leave the stall, 7 to 11 don't stop, and 7 to 10 end as the F 172N's did (0, 9 and 8 with the even twist).

| Result for version 1 | What follows |
| --- | --- |
| 0 to 2 never leave the stall | The finding holds with the real shape: the twist is what the spins needed most |
| 3 to 5 | It helps, and the even twist flattered it. The note and the review request say so |
| 6 or more | The finding was the even shape's, not the 172's. It's withdrawn |

**The shape proposed for the profile is the manual's in every case,** because it's the one with a source. The spins don't choose it.

## The result

`76-manuals-twist.txt`, committed unread at `52d37789`; the code is `75-manuals-twist.patch`, on no branch. The first two rows are from `72-out-of-the-stall.txt` and `74-without-each.txt`. The idle entries are 40 to 43, eight flights, and the F 172N spun from none of them.

| The wing | Never leave the stall | Don't stop, by the rule | End as the F 172N's did | Idle entries that spin |
| --- | --- | --- | --- | --- |
| As it is | 6 of 20 | 6 | 8 | 8 of 8 |
| The even twist alone | 0 | 1 | 12 | 5 |
| **1. The manual's twist alone** | **0** | **1** | **8** | **8** |
| 2. The same with our root | 2 | 2 | 10 | 7 |
| **3. The drag, the pull and the manual's twist** | **0** | **6** | **8** | **8** |

| Prediction | Held? |
| --- | --- |
| 1. Alone, 0 to 2 never leave the stall and 0 to 3 don't stop | **Yes:** 0 and 1 |
| 2. Alone, 10 to 14 end as the F 172N's did | **No: 8,** the same as with no twist |
| 3. Versions 1 and 2 differ by at most 2 in each count | **Yes:** 2, 1 and 2 |
| 4. With the three, 0 to 2, 7 to 11 and 7 to 10 | **In part:** 0 and 8 hold. 6 don't stop, better than predicted |

**By the table, the first row applies.** The twist is what the spins needed most, with the real shape too.

What it shows:
1. **The better match with the F 172N was the even shape's.** The 12 in m7-wing-in-the-turn.md doesn't carry over to the 172's own twist, and isn't evidence for it.
2. **The spins start as easily as they ever did.** All eight idle entries spin with version 1 and with version 3. The even twist lowers the inner half of the wing too, which may be why it helped, but that isn't tested. This is the largest disagreement left, and nothing proposed so far touches it.
3. **The drag is still needed.** With our root, 44a and 47a lock into a flat spin at 72 to 74°, turning at 215 to 222°/s. That's the spin the new drag ends. No flight of version 3 does it.
4. **The six of version 3 that don't stop** (44, 48 and 49, both ways) are out of the stall within 4.4 s and diving at 228 to 242 kt with the turn still over 15°/s at times. These look like the dives that centering the rudder stopped in m7-wing-in-the-turn.md. I didn't fly that for them.

## The stabilizer

The manual's −3°30' against our −1.5°, the legacy model's, which has no source. It's 2° on a surface that the pilot's trim and elevator work around, so it moves the elevator needed at every trim and how much is left for the stall. m7-strip-profile-changes.md's question 6 asks whether it joins the same revision. This measures it first. The half-tail's two incidences go to −3.5° and nothing else changes.

**The runs:** the 20 spin entries, and the 40 rows of the air fit in units of each row's own u, as m7-strip-profile-changes.md's measurement does it. Three versions of each:
1. **The stabilizer alone.**
2. **The manual's wing and stabilizer,** 1.5° at the wing's root.
3. **All of it:** the drag, the pull, the manual's wing and its stabilizer.

**Predictions, before the code (`ba3b35c4`):**
1. **The rows, the stabilizer alone:** the largest move is under 0.15 u, and no stall row moves by 0.05 u. The tail's load is set by the balance of moments, so the elevator takes up the difference.
2. **The rows, version 2:** the wing does nearly all of it. The largest move is 0.2 to 0.5 u, on a stall row.
3. **The spins, the stabilizer alone:** 5 to 9 of the 20 never leave the stall (6 today). More up-tail holds the airplane deeper.
4. **The spins, all of it:** 0 to 2 never leave the stall, 5 to 10 don't stop, 7 to 9 end as the F 172N's did, and all eight idle entries still spin.

| Result | What follows |
| --- | --- |
| Any row moves by 0.05 u or more | The stabilizer has to go in before the air fit, by the rule already proposed, with the twist |
| No row does | It can wait, but slice 2's gates would then rerun twice |
| Version 3 leaves 3 or more in the stall | A finding for the review to weigh. The stabilizer isn't proposed for this revision until its cause is known |

### The stabilizer's result

`78-stabilizer-rows.txt` and `79-stabilizer-spins.txt`, committed unread at `dbaf25fe`; the code is `77-manuals-stabilizer.patch`, on no branch.

| The spins | Never leave the stall | Don't stop, by the rule | End as the F 172N's did | Idle entries that spin |
| --- | --- | --- | --- | --- |
| As it is | 6 of 20 | 6 | 8 | 8 of 8 |
| 1. The stabilizer alone | 11 | 11 | 7 | 8 |
| 2. The manual's wing and stabilizer | 4 | 4 | 8 | 8 |
| The drag, the pull and the manual's wing (above) | 0 | 6 | 8 | 8 |
| **3. All of it** | **0** | **0** | **10** | **7** |

| The rows | Largest move | The three stalls |
| --- | --- | --- |
| 1. The stabilizer alone | 0.054 u, a level speed | 0.008 to 0.009 u |
| 2. The manual's wing and stabilizer | 0.32 u, a level speed | 0.17 to 0.21 u |
| 3. All of it | 0.32 u, a level speed | 0.18 to 0.23 u |

| Prediction | Held? |
| --- | --- |
| 1. The rows, the stabilizer alone: under 0.15 u, and no stall by 0.05 u | **Yes** |
| 2. The rows, version 2: 0.2 to 0.5 u, on a stall row | **In part:** the size holds, but the largest is a level speed at 8,000 ft |
| 3. The stabilizer alone: 5 to 9 never leave the stall | **No: 11.** The direction was right and the size wasn't |
| 4. All of it: 0 to 2 never leave, 5 to 10 don't stop, 7 to 9 end as the F 172N's, all idle entries spin | **In part:** 0 never leave. The other three are each better than predicted: 0, 10 and 7 |

**By the table, the first row applies:** four of the 40 rows move by 0.051 to 0.054 u, so the stabilizer goes in before the air fit, with the twist. The third row doesn't apply.

What it shows:
1. **With all four changes every one of the 20 stops, by the rule as frozen.** The harness's rudder isn't touched. m7-wing-in-the-turn.md's question about centering the rudder is no longer needed for these flights.
2. **The stabilizer needs the drag.** Alone, or with the wing alone, it makes the flat spin at 70 to 75° more common. With the new drag and the pull, no flight ends there.
3. **Why it removes the six dives isn't tested.** The stop came from a change made on its source, and nothing was tuned to get it. But some of these entries are close to a coin flip, so 0 against 6 is worth more than 10 against 8.
4. **The spins still start too easily:** seven of the eight idle entries spin, and the F 172N's never did. That's the largest disagreement left.
