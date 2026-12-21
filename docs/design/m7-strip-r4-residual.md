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
