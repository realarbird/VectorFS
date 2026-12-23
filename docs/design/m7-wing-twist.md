# M7: the 172's wing twist, from Cessna's manual

Status, 23 December 2026: the source is found and the predictions below are frozen before any code or run. Test-only. The profile doesn't change until the review of m7-strip-profile-changes.md rules on it.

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

## The stabilizer

Not changed here, and not in the run. The manual's −3°30' against our −1.5° is 2° on a surface that the pilot's trim and elevator work around, so it moves the elevator needed at every trim and how much is left for the stall. Our −1.5° is the legacy model's and has no source. It becomes a question for the review: whether it joins the same revision, with slice 2's gates rerun once for both.
