# M7: R4's failed solve at rest, diagnosed (21 December)

The ground-roll harness's gate R4 (`m7-calibration-ground-harness.md`) fails as written: at the
handbook take-off's start, at rest with the propeller turning, "the wing's solve fails: Residual". The
lead's cases are in `m7-calibration-runs/01-r2-r4-diagnosis.txt`, on
`claude/wizardly-heisenberg-lvugku`. This note is the diagnosis. It's docs and an ignored exploration
(`strips/explore_r4.rs`): the evaluator isn't changed, and any fix goes to review first.

## The suspect, from the code

- B as proposed fails a solve when ρ = max |Γ − G(Γ)| / (½ U c) is over 10⁻⁶ (`solve.rs`,
  `B_RESIDUAL`).
- U is the datum's air speed. Only when that is **exactly** 0 is it the fastest strip's onset, the
  propwash included (`evaluate.rs`, `wing_stage`).
- At rest with the propeller turning, Γ is set by the propwash, and its rounding error is about 10⁻¹⁶
  of it. If U is itself of rounding size, ρ is a ratio of two rounding errors, and can be anything.
- Where a rounding-size U could come from: the harness normalizes the attitude, then takes the
  Earth's rotation out of the body rates with it. The state's rates were set with the attitude before
  that. If the normalization moves a last bit, the rates left are about 10⁻²⁰ rad/s, not 0.

## Predictions, written before the run

1. **By U alone:** with the propeller turning, the solve converges at U = 0, fails for U above 0 up to
   about 10⁻⁹ m/s, and converges above that. ρ falls as 1/U. The forces are the same to about 10⁻⁹ N
   throughout the failing range.
2. **At 0 rpm** nothing fails: Γ falls with U.
3. **On states as made,** every failure has a datum speed that isn't 0 and is under about 10⁻⁹ m/s.
   No state with exactly 0 fails, and each failing one converges with its motion set to exactly 0.
4. **Over the fastest onset in place of U,** the same residuals are under 10⁻¹² everywhere.

If 1 or 3 is wrong, the suspect is wrong or not the whole cause.

## As run (run 49, 21 December)

Run in release at `262d3ff8`, output committed in `b1db805f` before it was read
(`m7-strip-runs/49-explore-r4-residual-release.txt`).

**The suspect is the cause.** The solve itself is right. The check on it divides by a U of rounding
size.

1. **By U alone, level at 700 rpm** (150 N of thrust, the fastest strip at 9.10 m/s):
   - it converges at U = 0, fails at every U tried from 10⁻²¹ to 10⁻⁹ m/s, and converges from 10⁻⁸ up;
   - ρ falls about as 1/U, from 1.5 × 10⁶ to 1.9 × 10⁻⁶ over the failing range;
   - the forces are the same to the 10⁻⁶ N printed over that whole range.
2. **At 0 rpm** nothing fails.
3. **Over 56 parked states as made** (8 pitches by 7 headings, 700 rpm):

| Datum speed | Converge | Fail |
|---|---|---|
| exactly 0 | 16 | 0 |
| not 0 (5 × 10⁻²³ to 1.4 × 10⁻²¹ m/s) | 0 | 40 |

   In all 40 the attitude's normalization moved a last bit, leaving rates of 3 to 14 × 10⁻²⁰ rad/s. All 40
   converge with the motion set to exactly 0.
4. **Over the fastest onset,** the same residuals are 0.8 to 3.2 × 10⁻¹⁶, except at 6° of pitch.

**The predictions:** 1 to 3 held, except that the forces are printed to 10⁻⁶ N, so 1's "about 10⁻⁹ N"
wasn't shown. **4 was wrong at 6° of pitch,** where the figure is 4.9 × 10⁻³. That's this exploration's
own mode, which leaves out B's fallback so that it can report ρ: the tail's set cycles there. A probe
showed that B as admitted runs the fallback once and settles at about 10⁻¹⁶.

**The lead's own cases.** A throwaway probe in the lead's `r2_r4_diagnosis`, on `461f1e47` (not
committed), printed U and the wing's ρ:
- **R4's start:** the normalization moves the attitude, and U is 1.11 × 10⁻²¹ m/s. It fails at every rpm
  above 0. With the rates made again from the normalized attitude, it converges at every rpm.
- **Check 7's start:** U is exactly 0.
- **The two mixed cases** (R4's pose with check 7's aircraft, and the reverse) converge because their
  rates belong to the other attitude: U is 1.65 × 10⁻⁶ m/s.
- **Raised 0.4 m, it converges by luck:** U is still 1.11 × 10⁻²¹, but every Γ equals its G to the last bit,
  so ρ is exactly 0. At 0.35 and 0.45 m it fails.

So the pose, the CG height and the aircraft don't matter in themselves. They only choose the last bits.

## Who else it can reach

Any strip evaluation with the propeller turning and the datum moving at more than 0 and less than about
10⁻⁸ m/s. That's a parked airplane with its engine running, not only R4's start: a contact model that
settles toward rest can pass through that band. Gate 7 can't reach it, since its flights stay near 50 kt
or faster. Step 2's item 5 meant the fallback to keep ρ finite at rest, and it does so only at exactly 0.

## The fix, proposed for review (not made)

**(a) Recommended: U is the greater of the datum's air speed and the fastest strip's onset, always.**
- It needs no new constant, and has no step at 0.
- U is used only in ρ (`Context::speed`, read only by `residual`), so no circulation, force or moment
  changes in an evaluation that passes.
- U can only grow, so ρ can only fall: nothing that passes now would fail. The check gets looser by the
  ratio of the two speeds (1.35 at 10 m/s and 700 rpm here). Settled solves sit near 10⁻¹⁶ against the
  10⁻⁶ limit, so I don't expect it to admit a solve that fails for a real reason, but the gates should
  show that.
- The reported ρ changes in its digits, so any test that compares ρ bit for bit needs a look first
  (`fade.rs` does).

**(b)** Take the fastest onset only when the datum's speed is under a floor. Every ρ above the floor stays
bit-identical, but it adds a constant.

**(c)** Make the harness's rates from the normalized attitude. That fixes R4's start, but not an airplane
settling through the band. It isn't enough alone.

The 10⁻⁶ limit stays as it is in all three.

**If (a) is approved,** its own gates, written before the code: the forces and moments bit-identical over
gates 2 to 7's cases; part 1's scan and part 3's 56 states all converging; the solve still failing on a NaN
and on a planted residual over the limit; and R4 run again as written.

## Fix (a)'s gates, frozen before its code (21 December)

The review of the diagnosis and the choice of fix is out (bus `7baae530`). The user has asked that work
not stop for reviews, so (a) is coded ahead of the answer, on Claude2's branch, in its own commit. If the
review picks (b) or (c), that commit is reverted. The lead asked for the cost before and after (U5).

- **U1, it converges at rest.** With B as admitted: part 1's scan (U = 0 and 10⁻²¹ to 10 m/s, 700 rpm)
  and part 3's 56 parked states all converge, each with ρ ≤ 10⁻¹² on all three solves.
- **U2, nothing else moves.** Over gate 4's 93 cases at 40, 20, 5 and 1 m/s, each with 0, 500 and 1,500 N
  of thrust (1,116 evaluations), every force, moment, warning and strip record is bit-identical before and
  after, and the same evaluations fail, for the same reason. It's one digest, run on each side.
- **U3, it still fails closed.** A solve that hasn't settled still shows ρ over 10⁻⁶ at a rounding-size U: the
  tail's cycle at 6° of pitch, heading 45°, with B's updates and no fallback. And ρ is still NaN with a
  NaN in Γ (`the_residual_carries_a_nan`, as it is).
- **U4, the flights don't move.** Run 48's test, flown again on the fix, prints the same as run 48 from the
  first flight to the last history line. This is a comparison, not a second run of the gate: run 48's
  result stands.
- **U5, the cost, reported.** The median and p99 of an evaluation before and after, on `cost.rs`'s two sets,
  same container, release. A median more than 5% higher goes to the review as a finding.

R4 itself is the lead's to run again: it lives in `ground/`.

## Fix (a), as run (21 December)

The fix is `20d6fb80`, alone in its commit. It changes one condition in `evaluate.rs`: the loop over the strips'
onsets now always runs. Every gate holds:

- **U1:** the scan and all 56 parked states converge, with ρ ≤ 10⁻¹² on every solve. With the fix taken
  out, U1 and U3's test both fail (then restored to the same sha256).
- **U2:** runs 50 (before) and 51 (after) print the same digest, `b17c574438663318`, over 1,116
  evaluations, and none fails on either side.
- **U3:** the tail's cycle at 6° of pitch still shows ρ over the limit, now as a residual under 1
  rather than 10²⁰. The NaN test passes unchanged.
- **U4:** run 52 flies run 48's test on the fix. All 3,525 lines, from the first flight to the last history
  line, are identical. Run 48 stays the gate's one run.
- **U5, the cost:** runs 50 and 51 can't be compared, because passes on one build differ by 20% and more.
  Run 53 alternates the two builds over five rounds, 15 passes each:

| Set, µs | Before: lowest, median pass | After: lowest, median pass | Lowest |
|---|---|---|---|
| Free air, median evaluation | 22.90, 35.91 | 23.57, 24.00 | +2.9% |
| Ground effect, median evaluation | 108.54, 128.02 | 108.99, 124.73 | +0.4% |
| Free air, p99 | 39.57, 67.67 | 41.95, 59.65 | +6.0% |
| Ground effect, p99 | 164.88, 202.34 | 148.33, 189.01 | −10.0% |

  The middle passes came out lower after the fix, which is the machine's noise and not a gain. The lowest
  passes are the best estimate: up to about 0.7 µs an evaluation, under the 5% line. A quieter machine
  would be needed to say it more closely.

**Next:** the full verify on this commit, the review (bus `7baae530`), and R4 run again by the lead.

## The review's NaN form and two more gates (21 December)

Antigravity approved (a) (bus `56be61d0`, on `1032ae87`), with a requirement `20d6fb80` didn't meet, since
it was coded before the answer: U must keep a NaN. `f64::max` returns the finite one of its two arguments,
so a NaN at one strip was dropped from U. `4a70f51d` takes the maximum as `Context::residual` does, in a function
of its own, `residual_speed`. The review adds two gates:

- **U6, a NaN fails closed.** With a NaN in the datum's velocity (each axis), or with a finite datum and a
  NaN in one strip's onset or propwash (each system's first, middle and last strip), U is NaN. The
  evaluation fails closed for the datum, the onset and a NaN thrust. (One strip's propwash is checked on U
  alone: no input can set it.) With `f64::max` put back, this test fails.
- **U7, exact rest.** At 0 rpm and exactly at rest, U is 0 and all three ρ are exactly 0.

**The earlier gates, again on `4a70f51d`:** U1 and U3 pass. U2's digest is the same, `b17c574438663318`
(run 54), and U4's flights print the same 3,525 lines as run 48 (run 55). U5 isn't timed again in turn: the
loop is the same but for its comparison.

**Next:** the full verify, then the review of the code, before the ground harness's strips rows run on it.
Gate 7, revision 1 is approved too (bus `7144e1a4`), so step 4b is complete.
