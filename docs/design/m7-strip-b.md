# M7 slice 2: B's proposal

**Status: a proposal, docs only.** Nothing here is admitted, and there's no code for it yet. The
gates below are frozen with this note's approved revision, before any code (the lead's ruling of
13 December, 19:22 UTC, m7-strip-step2.md). Every number below comes from exploration: test-only
runs in a throwaway worktree, never committed, and listed at the end ("The exploration,
disclosed"). No gate ran, and no gate's input changed.

## Where this starts

The profile's diagnostic chose nothing (m7-strip-step2.md, "The profile's run"):
- **D is set aside** (the lead's ruling 1).
- **B is the only candidate, but its results stop it from going to admission:**
  - In free air, 2,050 of the grid's 24,696 evaluations didn't converge (8,232 points, three
    starts each, and each evaluation a wing, a tail and a fin solve).
  - In the ground slice, the fin's set cycles at h/b 0.19 (110 of 765) and at h/b 0.1 (332).

The lead asked for four things (ruling 2), each answered in a section below:
1. Why the wing's set cycles at α 10° with flaps, Ω̂ ±0.4, from the decoupled start: the start,
   the relaxation or a real bifurcation. Answered before any fix is proposed.
2. The fin's root-image floor in ground effect, with the physics argument.
3. What admission does with a solve that doesn't converge. It must fail closed.
4. Flaps 30: CL_max 1.52, below flaps-up's 1.59, and the warning at α 1.17°.

The comparison's larger gaps (Cl_β, Cm_α, CD and the aileron) are recorded and not acted on
(ruling 3).

## 1. Why B cycles: the update, not the model

**Which starts fail.** On the frozen grid, by start, over the grid's 8,232 points:

| Start | Evaluations that fail | By the first system to fail |
|---|---|---|
| Linear | 12 | fin 12 |
| Zero | 166 | wing 6, tail 104, fin 56 |
| Decoupled | 1,872 | wing 1,050, tail 780, fin 42 |

- 1,770 points fail only from the decoupled start, 64 only from the zero start, and 90 from
  both.
- 12 points fail from every start. All 12 are the fin at α 90° with β 20° and Ω̂ 0.4, or
  β −20° and Ω̂ −0.4, at each control setting and flap setting.

**The traced case:** α 10°, flaps 30°, Ω̂ +0.4, at each of the three control settings.
- From the decoupled start, two neighbors at the flap's outer edge swap between opposite caps
  on every update:
  - the strips at y −2.58 m (flapped) and −2.92 m (not flapped);
  - one is at cl_min and the other at cl_max;
  - the cycle has length 2.
- The linear and zero starts settle in four updates, on the same set: the 14 strips from
  y +0.52 to +4.98 m at cl_max, and the rest free.
- With every other strip held as the cycle leaves it, the two strips can take 9 sets. Exactly
  one is consistent (its solve reproduces it), and it's the set the other starts reach.
- Ω̂ −0.4 mirrors this exactly.

**The matrix.** B's matrix is M_ij = δ_ij + k_i (A_ij · n̂_i) (m7-strip-step2.md, item 5).
- In free air, M has no positive off-diagonal entry. Each row's diagonal exceeds the sum of
  its off-diagonal magnitudes.
- That holds for every system at every grid point, from the linear start. It also holds in the
  ground slice at h/b 0.25 and 0.3, and in free air.
- Such a matrix is a nonsingular M-matrix, and so a P-matrix. That covers even the fin at
  α 90°: the ε bound puts its diagonal at 46 to 91, and its rows stay dominant.

**So the equation has exactly one solution.**
- Let u be the strips' cl and D the circulation per unit cl (positive). B's equation is
  u = clamp(L − C u), with I + C = D⁻¹ M D.
- That's a linear variational inequality on a box, and D⁻¹ M D is a P-matrix whenever M is.
  Such an inequality has exactly one solution for every right-hand side.
- So in free air B's equation always has exactly one solution. There's no fold, and no second
  branch. The diagnostic's 0 second solutions agree.
- The traced cases confirm it locally. Two of the 12 fin points, traced, each have one
  consistent set: one of 27 from the linear start, and one of 2,187 from the zero and decoupled
  starts. It's the same set each time.

**So the cycles are the update's.**
- B changes every inconsistent strip's set at once: a block active-set step. Where strongly
  coupled neighbors sit at opposite caps, the step overshoots both ways.
- With bounds on both sides, a step like this can cycle even when M is an M-matrix.
- The decoupled start puts neighbors at opposite caps from its first update, so it cycles most
  often.
- At the fin at α 90° every start cycles: the ε bound makes the coupling strong (off-diagonal
  entries to 34, against diagonals of 46 to 91).

**The answer to the lead's question.** The relaxation, B's undamped block update, is the cause.
The decoupled start makes it frequent. There's no bifurcation in free air.

### Proposal 1: B's update, with a fallback on a cycle

- **The start: linear.** It's what production and the diagnostic's sweeps already use. The gates
  still run all three starts.
- **The update, as now.** One change: when an update returns a set seen before, other than the
  last (a cycle, as the diagnostic already detects it), run the fallback and then continue B's
  updates.
- **The fallback: projected Gauss–Seidel.**
  - It runs N_PGS = 50 sweeps on M Γ = rhs, in strip order, from the current Γ.
  - Each Γᵢ is clamped between its caps' circulations, per_clᵢ · cap_min and per_clᵢ · cap_max.
  - On an M-matrix it converges to the one solution from any start. B's exact solve then
    finishes the job and certifies it.
- **Success is only "settled":** a set that reproduces itself, with ρ ≤ 10⁻⁶ as measure 1 has
  it.
- **The limits:** K_B stays 16 updates, and the fallback runs at most 4 times in a solve. Past
  either limit, the solve fails (section 3).
  - The exploration allowed 64 updates. The most any evaluation used was 9 refactorizations
    over its three systems.
  - The 4 is a choice, not a measurement: the exploration counted only the fallback's total
    runs, 3,598 over the plan.
- **The check.** Each solve checks M's structure before updating: no positive off-diagonal
  entry, and every row strictly dominant. That's n² comparisons against the factorization's n³.
  Where the check fails, the guarantee is gone, so the solve fails (section 3). On the plan it
  never fails in free air. In the ground slice as things stand it fails for the fin, which
  section 2 fixes.

**What the exploration found with it** (release, the diagnostic's plan, B at 16, 8 and 8):

| | B as frozen | With the fallback, 50 sweeps |
|---|---|---|
| Grid evaluations that fail (linear, zero, decoupled) | 12, 166, 1,872 | 0, 0, 0 |
| α and Ω̂ sweeps, evaluations that fail | 364 and 404 | 0 and 0 |
| Slice with section 2's floor, evaluations that fail | 0 | 0 |
| Second solutions | 0 | 0 |
| Refactorizations in an evaluation, at most (its three systems' summed) | 45 | 9 |
| The grid's 24,696 evaluations, one thread | 0.79 s | 0.75 s |

- With 10 sweeps, 5 grid evaluations still failed. With 200, nothing changed from 50.
- Where frozen B converged, the coefficients are the same to the bit. The fallback acts only on
  a cycle.
- **Jumps** (reported, as now):
  - The α sweeps have 53 against 33. The 21 new ones are all at α 77.5° to 88.5°, where frozen
    B didn't converge.
  - The Ω̂ sweeps have 84 against 145. The 7 new ones are at α 90° as Ω̂ reaches 0. Item 5
    predicted that jump from the fin's ε bound.
- **Tried first and rejected:** Murty's least-index rule, one strip at a time once the block
  step stops reducing the count of inconsistent strips. Still 2,028 grid evaluations failed
  within 64 updates.
- The 50 was chosen on the plan the gates use, so gate B1 adds held-out points.

## 2. The fin's floor in ground effect

**The floor as it stands.**
- d is the least height above the plane of any end of the aircraft's own bound segments.
- The fin's root image is left out (reading 3). That reading estimated its tip at about 0.12 m
  above the ground when parked, so counting it would make the floor act whenever the aircraft
  is parked.
- **That estimate was wrong.** The root image's lowest end is at body z +1.44 m. The main wheels'
  contact is at +1.38 m with the struts extended and +1.13 m compressed (item 6). So on its
  wheels at a level attitude, the root image already reaches 0.06 to 0.31 m below the ground.
  Counting it would make the floor act when parked, as reading 3 said, and by more.

**What the exploration found.**
- **The root image's lowest end is below the plane** at every α at h/b 0.19: from −0.10 m at
  α 0 to −1.10 m at 15.06°. At h/b 0.25 it's below from α 9°.
- So its ground image lies above the plane, among the fin's control points. Its nearest end to
  one:
  - from 0.28 to 1.46 m at h/b 0.19, and 0.28 to 0.31 m from α 10° up (the fin's strips are
    about 0.2 m wide);
  - from 0.035 to 0.30 m at h/b 0.1.
- **The fin's M then loses its structure.** Over the slice's 255 evaluations at h/b 0.19, it has
  a positive off-diagonal entry in 90, loses dominance in 120, and isn't a P-matrix in 45
  (every principal minor checked). At h/b 0.1 it has a positive off-diagonal entry in all 255,
  and isn't a P-matrix in 180.
- **Without the P property the capped equation can have no solution, or several.** There, B
  cycles for a reason in the model, not just the update.
- **Where B converges, the forces are wrong.** At β 10°, rudder 0, h/b 0.19, against free air
  at the same α:

  | α | CY, the floor as it stands | CY, free air | Cn, the floor as it stands | Cn, free air |
  |---|---|---|---|---|
  | 8° | −0.0674 | −0.0548 | +0.0224 | +0.0180 |
  | 10° | −0.2016 | −0.0537 | +0.0708 | +0.0174 |
  | 12° | −0.0491 | −0.0524 | +0.0160 | +0.0169 |
  | 14° | +0.0339 | −0.0510 | −0.0137 | +0.0165 |

  At α 14° the ground reverses the directional stability. That's the image's artifact.

**The physics argument.**
- The method of images replaces the ground with a mirror. It holds only while every
  singularity it mirrors lies on the air's side of the plane. A vortex below the plane mirrors
  into the air: the image is then a vortex the flow doesn't have.
- The root image isn't in the air either. It's the fin's reflection in the plane of its root,
  which stands for the end-plate effect of the fuselage and tailplane.
- But it's part of the fin's vortex system, and the ground mirrors it with the rest (item 6:
  "Every horseshoe a surface's solve uses (the fin's root image included) is reflected").
- Once it crosses the plane, its ground image lands beside the fin, within two strips' widths.
- The floor exists to prevent exactly that for the aircraft's own segments: no vortex within
  d_min of the plane, so no image within 2 d_min of its source.
- So the d that sets the fin's images must count every vortex those images mirror, the root
  image included.

**Why the fin's own images only.**
- **The fin's alone.** The fin is solved last, and its images enter only its own influence. The
  wing's images at the fin are the wing's. So a separate plane for the fin's own images keeps
  the one-way order.
- **Counting the root image for every surface lowers the wing's and tail's plane too.** That
  was the diagnostic's exploration. It acts whenever the aircraft is parked, and it moves the
  wing's and tail's ground effect, which nothing is wrong with: at h/b 0.19 and α up to 4°, by
  up to 1.9 × 10⁻² in Cm and 8.8 × 10⁻³ in CZ.

**Proposal 2.** The fin's own ground images are built in the plane lowered by
max(0, d_min − d_fin). d_fin is the least height above the plane of any end of the fin's bound
segments and of its root image's. Everything else is as it stands: the wing's and tail's
images, and the wing's images at the fin.

**What the exploration found with it:**
- **The structure holds.** M passes the check for every system at every slice point, at all
  five heights, h/b 0.1 included.
- **Nothing fails.** No evaluation fails from any start at any height.
- **The fin's values are smooth.** At β 10°, h/b 0.19, its CY runs from −0.0592 to −0.0531 over
  α 0 to 14°, against free air's −0.0573 to −0.0510. Cn keeps free air's sign.
- **The change is small when parked.** At h/b 0.19 and α up to 4°, the coefficients move by at
  most 3.2 × 10⁻³ in CY, 1.5 × 10⁻³ in Cm, 1.1 × 10⁻³ in Cn, 8 × 10⁻⁴ in CX,
  4.5 × 10⁻⁴ in CZ and 2 × 10⁻⁴ in Cl.
- **Higher up it changes little or nothing.** At h/b 0.25 and 0.3 with α up to 4°, nothing
  changes, to the bit. Above 4°, where the root image dips below d_min, the change is at most
  5.8 × 10⁻³ (CY at h/b 0.25).
- **At h/b 0.19 above 4°, the changes are the corrections.** They reach 8.7 in CY, at points
  where the current floor's values are the artifact the table above shows.
- **It stays continuous in height**, in the same max(0, ·) form. It isn't C¹ where it starts, as
  before.

## 3. A solve that doesn't converge: fail closed

**Proposal 3.** A solve fails when any of these holds:
1. its matrix fails the check (proposal 1);
2. B ends without settling: still cycling after the fallback's 4 runs, or still changing at the
   16th update;
3. ρ > 10⁻⁶ at the end;
4. Γ, a coefficient or a force isn't finite.

**What a failure does:**
- **The evaluator** returns an error naming the system and the reason. It returns no force and
  no moment, and nothing partial.
- **The engine, once admitted.** Admission is a later step, not this note's. There, the engine
  treats a failure as it treats a failed contact solve (m7-adapter-step6.md):
  - the step fails atomically, and nothing is committed;
  - the engine pauses with `AeroSolveFailed { tick, substep, system, reason }`;
  - the loop retries every tick, and the failure stays on the record, as the review's answer
    2 for step 6 has it.

**Not proposed, and why:**
- **Holding the last good result.** It's a force from another state, and recording and replay
  would have to carry it.
- **Falling back to the legacy model.** That flies a different model mid-flight, which no gate
  measures.
- **A cycle's last set, or the Γ with the least ρ.** Either is an unconverged force.

**The cost of failing closed.** A retry in the same state fails again. So a failure in flight
stops the flight until an input changes. That's why admission needs gate B1's zero failures over
the envelope, and why the record is sticky. It's question 3.

## 4. Flaps 30

**What the exploration found.** B at 16, 8 and 8, on the comparison's harness. The flaps'
factor table runs linearly from (0°, 1) to (30°, f):

| f at 30° | ΔCL at α 0, flaps 30 | CL_max, flaps 10 | CL_max, flaps 30 (its α) | warning onset, flaps 30 | its 1 g speed |
|---|---|---|---|---|---|
| legacy | 0.692 | 1.705 | 1.878 (10.2°) | 3.91° | 27.7 m/s |
| 1, option (d) | 0.573 | 1.602 | 1.519 (11.8°) | 1.17° | 31.5 m/s |
| 0.875 | 0.496 | 1.604 | 1.570 (10.1°) | 2.99° | 30.3 m/s |
| 0.75 | 0.418 | 1.606 | 1.619 (11.9°) | 4.79° | 29.1 m/s |
| 2/3 | 0.367 | 1.607 | 1.636 (12.9°) | 5.98° | 28.5 m/s |
| 0.6 | 0.329 | 1.608 | 1.637 (13.1°) | 6.93° | 28.0 m/s |
| 0.5 | 0.275 | 1.610 | 1.651 (16.1°) | 8.36° | 27.4 m/s |

For reference, flaps 0 under B: CL_max 1.589 at 16.6°, and the warning at α 9.64°, 29.1 m/s.

**What it says.**
- **The lead's guess holds for the order and the warning.**
  - Under (d), the flapped strips' angle moves by τ(0.26) × 30° = 18.6°. Their cl_max rises by
    only 0.457, which is 5.0° of angle at the 2412's lift slope of 5.25 per radian.
  - So they stall about 13.6° early. The warning sounds at α 1.17°, and CL levels off from α 8°,
    where the flapped strips are capped.
  - At f of 0.75 or less, CL_max with flaps 30 exceeds flaps-up's. At f of 2/3 or less, the
    warning's speed with flaps 30 falls below flaps-up's.
- **But no factor brings CL_max with flaps 30 within 0.2 of the legacy's 1.878.**
  - The cl_max increment bounds it. That's Figure 53's +0.405, for a 0.20c plain flap on the
    65₃-618, scaled to +0.457.
  - Reducing the factor also lowers ΔCL at α 0, away from the legacy's 0.692.
- **So flaps 30 is a question of data, not of B.** Two inputs are open:
  - the factor table, which is page 202's and unread under ruling 2(c);
  - the source of the cl_max increment, which is a plain flap's section data.

**Proposal 4.** B goes to admission only once the flaps' data are sourced and pass F1 to F3
below. That sourcing is a profile decision, for the lead and the user; it's question 4. The
gates are orderings any flap must show, not matches to the legacy:
- **F1:** CL_max(flaps 0) < CL_max(flaps 10) < CL_max(flaps 30).
- **F2:** the warning's 1 g speed with flaps 30 is below flaps 0's.
- **F3:** 0 < ΔCL at α 0 for flaps 10 < ΔCL at α 0 for flaps 30.

## 5. The gates, frozen before any code

All of them run on B as proposed (proposals 1 to 3), at the profile's counts (16, 8 and 8), in
release, once.
- **B1, convergence.**
  - **The diagnostic's plan:** the grid (8,232 points × 3 starts), the α and Ω̂ sweeps, and the
    ground slice (1,275 points × 3 starts, at its five heights).
  - **Passes when:** no evaluation fails; there are no second solutions (agreement within
    10⁻⁶, as now); and every sweep is memoryless.
  - **Held-out points,** because N_PGS was chosen on that plan. 20,000 points from SplitMix64,
    as `tick_identity.rs` implements it, with seed 0x5EED_B001. Each is drawn uniformly:
    - α in [−30°, 90°], β in [−20°, 20°] and Ω̂ in [−0.4, 0.4];
    - the elevator, aileron, rudder and trim in [−1, 1], and the flaps in [0, 1];
    - the even-numbered draws in free air, and the odd ones at h/b in [0.1, 0.3] over the
      slice's plane;
    - from the linear start;
    - **passes when** no evaluation fails.
- **B2, the check.** It passes in every solve of B1.
- **B3, unchanged where frozen B settled.**
  - B as frozen stays as a test-only variant, as the reference.
  - Over B1's grid and sweeps in free air, wherever frozen B settled without a cycle, every
    coefficient and every strip's record matches, to the bit.
- **B4, the fin's floor.** Over the slice:
  - **(a)** the fin's M passes the check at every point;
  - **(b)** at every point where d_fin ≥ d_min, the coefficients equal the current floor's, to
    the bit;
  - **(c)** at h/b 0.19, 0.25 and 0.3, at β ±10° and ±20°, Cn has free air's sign at the same α,
    β and rudder;
  - **(d)** across the fin floor's start, the coefficients change by at most 10⁻⁹ over
    ±10⁻⁹ b in h. That's gate E item 6's measure, at α 0, 5°, 10° and 15.06°, β 10° and
    rudder 0.
- **B5, step 2's gates again,** on the profile, as frozen: slice gates 3 and 4, and gate E's
  items 1 to 7.
- **B6, failing closed.** Unit tests, each mutation-checked: each of proposal 3's four
  conditions, forced, returns the error and no force:
  - K_B 1 at a point that needs more updates;
  - the fallback at 0 runs, at a traced cycle;
  - a hand-built system whose M has a positive off-diagonal entry;
  - a NaN in an onset.
- **B7, the cost.** The cost harness, in free air and in ground effect, against frozen B on the
  same machine in the same run:
  - the median within 5% of frozen B's;
  - the p99 at most 1.5 times frozen B's.

**The order:** this note, then the lead, then Antigravity. Then the gates are committed as
tests, then the code, then one run.

## The exploration, disclosed

- **Where it ran:** a throwaway worktree, detached at `4a7e572`. Nothing from it is committed. Its
  outputs stay in scratch.
- **What was added there, test-only:**
  - in `solve.rs`, a trace of B's set history per solve. On a cycle it enumerates the sets of
    the strips that flip: all three states when 8 or fewer flip, otherwise the states the cycle
    shows. It checks which sets are consistent.
  - in `solve.rs`, the least-index fallback and the projected Gauss–Seidel fallback, each
    behind a thread-local switch. For both, the update limit was raised to 64.
  - in `evaluate.rs`, a thread-local switch that builds the fin's own images in the plane of
    proposal 2.
  - in a new `strips/explore.rs`, the runs below.
- **The runs,** all `cargo test --release -p vfs-sim --lib -- --exact --ignored
  strips::explore::<name> --nocapture`:
  - `explore_b_starts_and_cycles`: the census by start, the traced wing cases, and the wing's M;
  - `explore_b_matrices`: M's structure over the grid and the slice, and the fin at the 12
    points;
  - `explore_fin_root_image_heights` and `explore_root_image_parked`: the root image's heights,
    its ground image's distance from the fin, and its lowest end against the wheels' contact;
  - `explore_fin_floor_variants` and `explore_fin_floor_values`: the slice under the three
    floors, and the fin's values at β 10°;
  - `explore_b_least_index`, `explore_b_pgs` and `explore_b_pgs_jumps`: the two fallbacks, and
    the new jumps;
  - `explore_flaps_factor` and `explore_flap_numbers`: the flaps' factor at 30°, and the
    2412's lift slope and the flaps' increment.
- **What was used:** the frozen profile and evaluator as they stand at `4a7e572`, apart from the
  switches. No gate ran, and no gated file changed.

## Questions for review

1. **The fallback:** projected Gauss–Seidel, 50 sweeps, run on a detected cycle (proposed), or
   another globalization?
2. **The floor:** the fin's own images counting its root image (proposed), or every surface's?
3. **Failing closed:** pause and retry every tick, as step 6 does (proposed), or hold?
4. **Flaps:** hold B's admission until the flaps' data are sourced and pass F1 to F3 (proposed),
   or admit B with any flap command refused?
5. **B3's reference:** keep frozen B as a test-only variant (proposed)?
