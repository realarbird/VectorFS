# M7 slice 2: B's proposal

**Status: a proposal, docs only, revised and approved.** Nothing here is admitted, and there's
no code for it yet.
- The lead approved the note in substance (13 December, 20:00 UTC), with one revision before
  the gates freeze. This is that revision. Its changes are marked "(revision)", and "The lead's
  review" records the answers.
- The lead approved the revision (13 December, 20:53 UTC) and answered questions 6 to 8. The
  answers are folded in, marked "(the lead's answer 6)" and so on, and "The lead's review of
  the revision" records them.
- Under answer 6 the ground's images were fixed first, in their own short note with its own
  gates (m7-strip-fade.md, approved with its step 2 run, 14 December).
- **B's gates are frozen (14 December):** section 5, with the fade's F2 and F3(b) among them.
  The freeze's changes are listed at the end of that section. No gate of B's has run.
- **B's gates are committed as tests,** before B's code (section 6). No gate of B's has run.
- **The lead approved the freeze** (14 December, 12:59 UTC) and ruled on its two risks, B7 and
  B4(c). The rulings are folded into section 5, marked "(the lead's ruling)". They reached
  this session after the tests and B's code were pushed, so the two tests are revised in the
  next commit, still before any run.
- **B's gates ran once** (14 December, 13:21 to 13:36 UTC). Section 7 has the results:
  B4(d) fails, and so does F3(a)'s mutation test. Every other gate passes.
- **The lead ruled** (14 December, 14:07 UTC): B4(d) is restated, and F3(a)'s mutation test
  counts failing closed as detection. The rulings go to Antigravity with the run (section 7).
- **The rerun passed** (14 December, 14:14 UTC): B4 with (d) restated, and F3(a)'s mutation
  test. A jump at the fin floor's start, put in by hand, fails the restated (d).
- Every number in sections 1 to 6 comes from exploration: test-only runs in a throwaway
  worktree, never committed, and listed at the end ("The exploration, disclosed"). No gate
  had run, and no gate's input changed. Section 7's are the run's, except where it says they
  come from exploration.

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
- Strict dominance with a positive diagonal is enough for the P property by itself (proposal
  1's check, revised). The sign pattern isn't needed, and away from free air it doesn't always
  hold.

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
  - Under the check it converges to the one solution from any start: it's a max-norm
    contraction with factor at most 1 − m. B's exact solve then finishes the job and certifies
    it.
- **Success is only "settled":** a set that reproduces itself, with ρ ≤ 10⁻⁶ as measure 1 has
  it.
- **The limits (the lead's answer 8):** K_B is 24 updates, and the fallback runs at most 4 times
  in a solve. Past either limit, the solve fails (section 3).
  - 24, not item 5's 16, because the envelope's exploration (section 3) used 14 over the
    reachable draws and 16 in one draw with the aircraft through the plane: 16 leaves too
    little room. It's set before B1, so B1 measures it.
  - A cap matters only in a solve that reaches it. Wherever frozen B settles without a cycle,
    it does so within its 16, and B takes the same updates, so B3's comparison and the common
    case don't change, and B7's p99 still measures the cost.
  - Its one cost is the set history, 25 × n entries instead of 17 × n, allocated once when the
    evaluator is prepared. Nothing is allocated per evaluation, so there's no reason to keep 16.
  - The exploration allowed 64 updates. The most any evaluation used was 9 refactorizations
    over its three systems.
  - The 4 is a choice, not a measurement: the exploration counted only the fallback's total
    runs, 3,598 over the plan.
- **The check (revision: strict dominance only).** Each solve checks M before updating: every
  diagonal entry positive, and every row strictly dominant, (Mᵢᵢ − Σⱼ≠ᵢ |Mᵢⱼ|) / Mᵢᵢ > 0. That's
  n² operations against the factorization's n³. Where the check fails, the guarantee is gone, so
  the solve fails (section 3).
  - **Why no sign condition (the lead's answer 7).** The first draft also required no positive
    off-diagonal entry, making M an M-matrix. Uniqueness doesn't need it. Strict row dominance
    with a positive diagonal carries over to every principal submatrix, and Levy–Desplanques
    makes each such matrix nonsingular, so det(diag + t·off) can't change sign for t in [0, 1].
    Every principal minor is then positive: M is a P-matrix (a positive diagonal similarity
    keeps that), and the box-constrained problem, B's equation, has exactly one solution.
    Projected Gauss–Seidel contracts in the max norm by at most maxᵢ Σⱼ≠ᵢ |Mᵢⱼ| / Mᵢᵢ = 1 − m.
  - **Why it matters.** The sign condition fails in states a landing reaches: over the
    envelope's exploration (section 3), the wing's or tail's M has a positive off-diagonal
    entry in 867 of 20,000 ground draws. Every one of them is pitched 10° to 20° and banked 10°
    or more over the plane: a flare with a wing low. B settles in all 867, and dominance holds
    in all of them. The first draft's check would have paused every one.
  - On the plan, the check never fails in free air. In the ground slice as things stand it
    fails for the fin, which section 2 fixes.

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
   24th update;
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
the envelope a flight can reach, and why the record is sticky.

### The envelope (revision (a))

The check is stronger than convergence, and failing closed pauses the flight. So what matters is
every state a flight can reach, not the frozen grid's ranges.

**What the evaluator does outside the grid's ranges: nothing different.** It doesn't clamp, blend
or extrapolate, and nothing marks a state as out of range.
- It takes the air's velocity and the body's rates as vectors. There's no α, β or Ω̂ in it.
- Each strip's angle is the atan2 of its own onset, so it runs round the whole circle. The
  polars are tables from −π to π, read by interpolation: the flat plate past 90°
  (m7-strip-profile.md, "From 90° to 180°").
- The fin's onset scales the lateral velocity by the sideslip factor at any β.
- Only the commands are clamped, to their ranges.
- With no airspeed, U is the fastest strip's speed. A strip with no flow across it has k = 0,
  so its row is the identity's.
- **It's homogeneous.** Scaling the velocity and the rates together scales every Γ and leaves
  every cl, every set and M as they were. So a free-air state is fixed by the direction of the
  six numbers (V, ω b/2), and a ground state by that and the plane.
- Ground effect fades from 1.5 to 2 spans (`fade_spans`), so the ground's images are present at
  any attitude while the wing is within 22 m of the ground.

**The states a flight reaches.**
- **Every flow direction.** α round the circle with β to ±90° covers them. A tailwind on the
  ground puts α near 180°, and a tailslide or a tumble goes everywhere.
- **Every ratio of rotation to speed.** Ω̂ = |ω| b / 2V has no upper bound. It grows without
  limit as the airspeed goes to 0 with any rotation: a taxi turn at walking pace, a pivot on a
  braked wheel, a tumble.
- **The legacy model's spins** (exploration: from 60 kt at 3,000 m, the stick full aft and the
  rudder full, for 40 s, at flaps 0 and 30°, idle and full power, and the aileron neutral, with
  the spin or against it):
  - at full power, and at idle with the aileron neutral or against: Ω̂ 0.02 to 0.36, α −7° to
    44°, |β| to 80°, and the least airspeed 36 to 55 m/s;
  - at idle with the aileron with the spin, it tumbles. At flaps 30°: the airspeed down to
    5 m/s, α to 151°, |β| to 84° and Ω̂ to 21. At flaps 0, one direction ends with the state
    crashed, Ω̂ having reached 206;
  - in the other direction the legacy model itself diverges: its state grows without bound,
    and after 37.6 s its forces aren't finite. That's a finding about the legacy model,
    reported to the lead separately. Nothing here depends on it;
  - inverted, rolled through 180° with the stick full forward: Ω̂ to 0.37, and with full power α
    round the circle.

  So "as far as the legacy model's spins reach" isn't a bound. Once it tumbles, Ω̂ is as large as
  the airspeed is small.
- **The ground at any attitude** within the fade, as long as the aircraft is clear of it.

**What B as proposed does there** (exploration: B at 16, 8 and 8 with proposals 1 and 2, the
linear start, and seeds other than B1's):
- **Free air, every direction and ratio.** 20,000 draws of (V, ω b/2) uniform on the unit
  sphere in six dimensions, with the controls and flaps drawn as B1 has them. No solve fails.
  Dominance holds in every solve.
- **Landing and ground handling.** 20,000 draws as above, over a plane at h/b 0.1 to 0.3,
  pitched −10° to 20° and banked ±30° against the body. No solve fails, and dominance holds
  in every solve. The least margin is 0.039: the tail, α −95°, β 77°, Ω̂ 1.17, h/b 0.13. The
  sign condition fails in 867, which is why proposal 1's check drops it.
- **The edges:** the flow along each body axis without rotation, rotation about each body axis
  without flow, and both zero, at flaps 0 and 30°. Every solve settles.
- **Over those 40,000 draws and the edges, the most fallback runs in a solve was 1, and the
  most updates 14 of 16** (the fin, α 90°, Ω̂ 1.9, over the ground at h/b 0.17).
- **The ground at any attitude: one region fails.** 40,000 draws with the plane's normal
  uniform over the sphere and h/b from 0.1 to 2, then a scan by the plane's pitch, bank and
  height:
  - With the aircraft clear of the plane, the check fails in 321 draws and B fails in 4. In
    one, the fin cycles with every bound segment 8.6 m above the plane.
  - The scan (300 draws in each cell) puts every failure in one region: **the body's x axis 50°
    or more above the plane, nose up, with the wing 5 to 17 m above it** (h/b 0.5 to 1.5),
    upright or inverted.
    - At h/b 0.5 the check fails in 1 draw of 300 at 50°, and in all 300 from 60° to 80°. The
      solve fails in 5% to 32% of them.
    - With the nose straight up the check passes, but about a tenth of the solves fail, at h/b
      0.5, 1 and 1.5. None fail at 1.9, where the fade has nearly removed the images.
    - Lower than h/b 0.5, those attitudes put the aircraft through the plane.
  - Everywhere else on the scan nothing fails: any bank, the nose up to 45° above the plane or
    down to straight down, upright or inverted.
  - **The cause is the images' trailing legs, not B.** A strip's trailing legs run straight
    aft along body −x. When the plane faces the body's +x, each leg runs into the plane, and its
    image comes back out of the plane at the mirrored angle, into the air the aircraft is in.
    With the nose straight up, each image leg lies along the leg it mirrors, beside the strips.
    At the slice's pitches, the image legs leave at twice the pitch, well clear. That's the
    geometry: the exploration didn't trace the influences one by one.

**What happens past the envelope.**
- In free air nothing is past it: the six-dimensional sphere is every state.
- Over the ground, everything a flight reaches passes except the steep nose-up region above. A
  user can reach it, for example by pulling to the vertical with the wing within about 17 m of
  the runway, or by a tailslide close to the ground. Failing closed would pause the flight there.
- That needed a decision, question 6. The lead chose (i) (the lead's answer 6, taken as lead;
  Antigravity can overrule it). The choices were:
  - **(i) Fix the images first** (my recommendation). For example, fade the ground's images
    out as the trailing legs turn toward the plane, continuous like the height fade. That's a
    profile change with its own short note and gates, before B's admission. B1's ground draws
    then cover every attitude.
  - **(ii) Admit with that region outside the envelope, and pause there.** It's then a known
    stop, written down, and B1's ground draws leave the region out.
  - **(iii) Admit with the ground's images dropped in that region.** That's a jump in the
    forces at its edge unless it's faded, which makes it (i).

**The answer, (i): the image fade.** It's its own short note, with its gates written down and
frozen before any code. The lead's four:
- the fade is continuous in the trailing leg's angle to the plane, like the height fade;
- the forces are continuous at its edges;
- the scan's failing cells pass;
- the slice's landing attitudes are bit-identical, or within a bound the note states (it says
  which).

B1's ground draws and the freeze of B's gates wait on that note. B1 then runs over the faded
images, so no region is left out.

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

**The finding (revision: a finding, not a gate).** Flaps 30 needs sourced data, not a change
to B. No solver setting fixes it, and none of B's gates test it.

**What B's admission waits for** (the lead's answer 4). B goes to admission only once the flaps'
data are sourced and pass F1 to F3 below.
- The sourcing is its own short note, after this one: page 202's factor table, read in two
  passes like the other charts, and a plain flap's cl_max increment for a 2412-class section,
  with its source named.
- It's a profile decision. The lead takes it to the user.
- F1 to F3 belong to that note. They're orderings any flap must show, not matches to the legacy:
  - **F1:** CL_max(flaps 0) < CL_max(flaps 10) < CL_max(flaps 30).
  - **F2:** the warning's 1 g speed with flaps 30 is below flaps 0's.
  - **F3:** 0 < ΔCL at α 0 for flaps 10 < ΔCL at α 0 for flaps 30.

## 5. The gates, frozen before any code

**Frozen (14 December),** after the fade's note (m7-strip-fade.md), which the lead approved
with its step 2 run. B's tests and code follow this text. What the freeze changed from the
approved revision is marked "(freeze)" and listed with its reasons at the end of the section.

**What the gates run on.**
- **B as proposed:** proposals 1 to 3. That's the linear start, K_B 24, and the fallback
  (projected Gauss–Seidel, 50 sweeps, at most 4 runs in a solve). It adds the check, the
  fin's own floor and failing closed. It becomes `Settings::bounded()`, with the fade's band
  as that carries it now (freeze).
- **Frozen B,** the reference: B as step 2 froze it. That's 16 updates, no fallback, no check
  and the floor as it stands, with a solve that doesn't settle reported, not failed. It stays,
  test-only, as a named variant of the settings (freeze).
- Each gate runs at the profile's counts (16, 8 and 8), in release, once, unless it says
  otherwise.
- **An evaluation fails** when the evaluator returns proposal 3's error. **It settles** when it
  doesn't: then every solve has settled, with ρ ≤ 10⁻⁶ and everything finite.
- **Clear of the plane** means every end of every bound segment strictly above it, as the
  fade's gates have it.
- **A normal** is Box and Muller's, from two uniforms, with fdlibm's `log` and `cos`, as the
  fade's gates draw it (freeze).

**B1, convergence.**
- **The diagnostic's plan,** `Plan::full()`: the grid (8,232 points × 3 starts), the α and Ω̂
  sweeps, and the ground slice (1,275 points × 3 starts, at its five heights). It leaves out the
  slice's root-image variant, which was the diagnostic's exploration (freeze).
- **Passes when:**
  - no evaluation fails;
  - there are no second solutions: the three starts agree in CL, Cl and Cn within 10⁻⁶, as
    measure 2 has it;
  - every sweep is memoryless: upward and downward give bitwise-identical values (measure 4).
- **Held-out points,** because N_PGS was chosen on that plan.
  - One SplitMix64 stream, as `tick_identity.rs` implements it, seeded 0x5EED_B001, runs
    through the two sets below in order.
  - Every draw ends with the controls, in this order: the elevator, aileron, rudder and trim,
    uniform in [−1, 1], then the flaps, uniform in [0, 1].
  - Each evaluation starts from the linear start.
  - **Near the grid, 20,000 draws.**
    - Each draws α in [−30°, 90°], β in [−20°, 20°] and Ω̂ in [−0.4, 0.4], uniform and in that
      order, then the controls. An odd-numbered draw then draws h/b, uniform in [0.1, 0.3].
    - The flow is the diagnostic's: 40 m/s at the datum along (cos α cos β, sin β,
      sin α cos β), rotating about that velocity at Ω̂.
    - The even-numbered draws are in free air.
    - The odd ones are over the slice's plane: its normal is (sin α, 0, −cos α), with the
      legacy wing point h above it.
    - No draw is drawn again. The slice's own points include planes through the tail, where
      the floor acts, and so do these (freeze).
  - **The whole envelope, 40,000 draws (revision (a)).**
    - Each draws its flow: six normals, normalized and scaled to 40 m/s. The first three give V
      and the last three ω b/2. The controls come after them.
    - The even-numbered draws are in free air.
    - An odd one then draws its plane: h/b uniform in [0.1, 2], then a normal from three
      normals, normalized, with the legacy wing point h above the plane.
    - Until the aircraft is clear of the plane, the plane is drawn again, both h/b and the
      normal, so all 20,000 count.
    - They run over the faded images, so no region is left out.
  - **The edges,** in free air, with no draws (freeze):
    - the flow at 40 m/s along each body axis, both ways, without rotation;
    - rotation about each body axis, both ways, at ω b/2 = 40 m/s, without flow;
    - and both zero.
    - That's 13 states, each at flaps 0 and 30° with the other controls neutral, and again
      with the elevator and rudder at +1: 52 evaluations.
  - **Passes when** no evaluation fails.
- **Reported, not gated (revision (b)):**
  - the least dominance margin over all of B1's solves, min over rows of
    (Mᵢᵢ − Σⱼ≠ᵢ |Mᵢⱼ|) / Mᵢᵢ, with the system and the point where it occurs. That shows how
    near rounding could come to flipping the check;
  - the most fallback runs and the most updates any solve used, against the limits of 4 and
    24, with their points;
  - how many solves have a positive off-diagonal entry, by system.

**B2, the check.** It passes in every solve of B1: every diagonal entry positive and every row
strictly dominant. A check that fails also fails B1. B2 counts it by system, so it shows on
its own.

**B3, unchanged where frozen B settled.**
- **Where:** over B1's grid, from each of the three starts, and its sweeps, both ways, all in
  free air.
- **Passes when,** at every evaluation where frozen B settles in all three systems, B as
  proposed returns every coefficient and every strip's record, to the bit, as frozen B does.
  An evaluation of B as proposed that fails there fails B3.

**B4, the fin's floor,** over the slice's 1,275 points, from each of the three starts.
- **(a)** The fin's M passes the check at every point.
- **(b)** Wherever neither floor acts on the fin's own images, the coefficients equal those
  with the fin's floor as it stands, to the bit. "Neither acts" means d ≥ d_min and
  d_fin ≥ d_min. How many points that covers is reported.
  - The freeze changed this condition. The approved text had d_fin ≥ d_min alone. But where the
    wing or the tail is within d_min of the plane, the floor as it stands lowers the fin's own
    images as well, and proposal 2 doesn't, so the gate would fail there by construction.
- **(c)** At h/b 0.19, 0.25 and 0.3, at β ±10° and ±20°, every α and rudder of the slice, and
  from each start, Cn has the sign of free air's. Free air's is the slice's free-air point with
  the same α, β, rudder and start.
  - **The sign test applies wherever |Cn_free| ≥ 10⁻³** (the lead's ruling). Testing the sign
    of a Cn near zero is ill-conditioned.
  - Below that, each point is reported, not tested: its α, β, rudder, start, Cn_free and
    Cn_ground. So is how many points that exempts, by β and rudder.
- **(d)** Across the fin floor's start, the coefficients change by at most 10⁻⁹ over ±10⁻⁹ b
  in h. That's gate E item 6's measure.
  - It's checked at α 0, 5°, 10° and the tail strike (15.06°), at β 10° and rudder 0, from the
    linear start.
  - h is the legacy wing point's height over the slice's plane. Its value at the floor's start
    is the h at which d_fin = d_min. It's computed from the geometry, since every height above
    the plane moves with h (freeze: how the start is found).

**B5, step 2's gates again,** as committed, with B as proposed in B's place: slice gates 3
and 4 and gate E's items 1 to 7 on the profile, and gate 2 on its own wings.
- Gate 2 is added at the freeze. Its test pins B's settings as
  `Formulation::Bounded { updates: 16 }`, so the pin moves to B as proposed, and frozen B's
  settings are pinned beside it.
- D's runs in these gates don't change.

**B6, failing closed.** Unit tests: each of proposal 3's four conditions, forced, returns the
error and no force.
- K_B 1, at a point that needs more updates;
- the fallback at 0 runs, at a traced cycle;
- a hand-built system with a row that isn't strictly dominant;
- a NaN in an onset;
- **and one more (revision (c)):** a hand-built system that fails the check, on which frozen B
  settles from the linear start (the test shows that it does). The solve fails anyway, with the
  check's reason. So the check isn't skipped on a solve that would have converged.
- **Mutation-checked by hand (freeze):** each test runs once, in a scratch copy, with the code
  that detects its condition removed, and must fail. The results are recorded with the run, as
  step 4's gate 2 was.

**B7, the cost.** The cost harness, in free air and in ground effect, against frozen B on the
same machine in the same run:
- the median at most 1.10 times frozen B's in free air (the lead's ruling), and 1.05 times in
  ground effect;
- the p99 at most 1.5 times frozen B's in both.
- **Interleaved (the lead's ruling).** Frozen B and B as proposed run over the same inputs in
  alternating blocks (ABAB…), so drift hits both.
- **The check's own time** per solve, measured alone, is reported too (the lead's ruling). So
  the cost shows apart from timing noise.
- If a bound still fails, it fails closed: stop and report. There's no rerun without a
  disclosed reason.

**The fade's gates, under B as admitted** (m7-strip-fade.md, section 3, and its order's step
3). Each has its own SplitMix64 stream from 0x5EED_FADE, as the fade's gates do.
- **F2, the forces are continuous at the fade's edges.**
  - **The draws:** 400, each a flow (as B1's envelope draws it) and then a bank uniform in
    [−30°, 30°]. h/b is 0.5 for the even-numbered draws and 1 for the odd.
  - **The planes:** at ψ₀ and ψ₁, each point is evaluated at the edge ± 10⁻⁷ rad. The plane is
    the scan's, (sin θ cos φ, −sin φ, −cos θ cos φ) with sin θ = sin ψ / cos φ, and the legacy
    wing point at h/b.
  - A draw is drawn again, whole, unless the aircraft is clear of all four of its planes. So
    all 400 count (freeze).
  - **Passes when** every evaluation settles, and the largest change in any of the six
    coefficients across an edge is at most 10⁻⁶.
  - **Mutation,** which must fail F2: v as a step at ψ₀.
- **F3(b), the scan.** Every evaluation settles, in each of the fade's 15 cells and over the
  whole scan grid, with 300 flows in each cell clear of the plane.
  - The grid: banks 0°, 30°, 60°, 90°, 135° and 180°; h/b 0.1, 0.2, 0.3, 0.5, 1, 1.5 and 1.9;
    the 21 pitches of the fade's note.
  - The stream runs through the 15 cells in the note's order, so the first 14 get F3(a)'s
    flows. Then it runs through the grid, bank by bank, height by height and pitch by pitch. A
    cell that isn't clear draws nothing (freeze: the order).
- **F1, F3(a) and F4 again,** with all their inputs and mutations. `Settings::bounded()`,
  which F3(a) uses and F4 takes through `formulations()`, is then B as proposed. That includes
  F4's landing draws "once more under B as admitted".

**What the freeze changed, and why.** None of it uses a result: no gate of B's has run.
1. **B as proposed becomes `Settings::bounded()`,** with frozen B a named reference. So step
   2's gates run on B as proposed as written (B5), and gate 2's pin moves with it.
2. **B1's plan** leaves out the slice's root-image variant, which isn't B as proposed.
3. **B1's draws:** the order inside each draw, how the normals are drawn, and the edges'
   magnitudes, written down so the tests can't read them two ways. Near-grid draws aren't
   drawn again: the slice's own points don't avoid the plane.
4. **B4(b)'s condition** is now that neither floor acts, which (b)'s claim needs.
5. **B4(c) and (d)** name their starts, and (d) says how the floor's start is found.
6. **B6's mutations** are checked by hand, as step 4's gate 2's were.
7. **F2** draws again unless the aircraft is clear of all four planes, and **F3(b)** has its
   stream's order. That's the fade's "A draw counts only with every bound segment clear of the
   plane", applied.
8. **F1, F3(a) and F4 run again** under B as proposed.
9. **The lead's rulings on the two risks** (14 December, 12:59 UTC), made before anything ran
   and using no result:
   - B7's free-air median bound is 1.10, with interleaved timing and the check's own time
     reported. The check's cost, 2% to 4% by estimate, plus timing noise would make 1.05 fail
     on noise. 0.9 µs against an 8.3 ms tick doesn't matter.
   - B4(c)'s sign test applies where |Cn_free| ≥ 10⁻³, and the points below it are reported.
     The lead asked whether the exploration showed |Cn_free| at β 10° much below 0.01. It
     doesn't: section 2's table has +0.0165 to +0.0180 at rudder 0 over α 8° to 14°, so the
     floor stays absolute.

**Two risks, as the freeze first had them.** The lead ruled on both (item 9 above).
- **B7's 1.05 in free air.** The check reads M once per solve, n² entries over the three
  systems: 32², 16² and 8², about 1,300 in all. Against frozen B's free-air median of 18.2 µs,
  that may cost 2% to 4%, which leaves little room for timing noise. In ground effect, at
  103.6 µs, it's about 1%.
- **B4(c) with the rudder at ±1 and β ±20°.** There the rudder's and the sideslip's yawing
  moments can nearly cancel, so free air's Cn may be small. A ground change smaller than the
  ones in section 2 could then flip its sign.

**The order** (the lead, 13 December, 20:00 UTC; the user's direction is to keep working while
Antigravity is away):
1. This revision.
2. The lead approves the revision and answers question 6 (done, 20:53 UTC: (i)). Then the image
   fade's note, its gates frozen before its code, and the fade (done, 14 December: the note
   and its step 2 run approved). Then B's gates freeze: this section.
3. The gates are committed as tests, then the code, then one run, each output committed before
   it's read.
4. None of it lands until Antigravity approves the note, the gates and the code. The lead relays
   them with gate 4's fix and its rerun.
5. If Antigravity changes a gate after the run, the change is disclosed and that gate runs again.

## 6. B's gates as tests (the order's step 3)

**What the tests commit holds.** The gates of section 5 as tests, and the code they call, with
none of B's behavior in it yet. Nothing in it has run as a gate.
- **The tests:** `strips/gate_b.rs` (B1 to B4, B6 and B7) and, in `strips/fade.rs`, F2 with its
  mutation and F3(b). B5 is step 2's gates as committed. Its one change is gate 2's pin
  (`gate2.rs`), which now pins B as proposed, `Formulation::Checked { updates: 24, sweeps: 50,
  runs: 4 }` with the fin's own floor, and frozen B's settings beside it.
- **The seam they call:**
  - `Formulation::Checked`, B as proposed's settings. Until B's code it runs frozen B's solve.
  - `Settings::frozen_bounded()`, frozen B. `Settings::bounded()` is still frozen B too, until
    B's code makes it B as proposed.
  - `Settings::fin_own_floor`, which nothing reads yet.
  - `try_evaluate`, which returns a `Failure` (the system and `Why`, proposal 3's reason) and
    no output. It doesn't fail yet. `evaluate`, which the gates written before failing closed
    call, panics with the failure, so a failure fails them.
  - The solve report's dominance margin, positive off-diagonal entry and fallback runs. They
    read NaN, false and 0 until B's code.
- **The lead's rulings came after this commit.** They reached this session after it and B's code
were pushed. The next commit revises B7 and B4(c) to them, before any run (below).

**So in this commit, six tests fail by design:** gate 2's pin of B and B6's five tests. They
  test code that isn't here yet. They weren't run, and neither was any gate: the library's
  other tests ran, and pass.
- **Harness changes that come with it:**
  - The diagnostic reports a failure as a reason, "failed closed", instead of stopping.
  - The fade's SplitMix64, its draw of the controls, the clear-of-the-plane test and its record
    bits are shared with B's gates. The draws are unchanged, so F1, F3(a) and F4 draw what they
    drew.
  - F4's report bits now include the three new report fields, since it compares every solve's
    report.

**How the tests read section 5,** stated before any run:
- Draws are numbered from 0, so the first is even: in free air in B1, at h/b 0.5 in F2.
- An evaluation stops at its first failing solve, so a later system's check isn't reached. B2
  counts the check's failures among the solves that run.
- **B1:**
  - The near-grid draws take α and β in degrees, as the diagnostic's points do. Their flow is
    the diagnostic's.
  - Memorylessness compares the six coefficients' bits, as the diagnostic's measure 4 does. An
    evaluation that fails one way and not the other differs too.
  - "Updates" are the solve's update count, the one K_B limits.
- **B3:** "frozen B settles in all three systems" means each of its solves' status is settled.
  "Every coefficient and every strip's record" are the force, the moment, the warning and every
  record, to the bit, as F3(a) and F4 compare them.
- **B4(b)** covers the slice's free-air points too, where no floor acts. The count is reported
  by height.
- **B6:**
  - "A point that needs more updates": α 30°, from the linear start, where B as proposed's wing
    takes more than one update (the test shows it).
  - "A traced cycle": section 1's, α 10°, flaps 30°, Ω̂ +0.4, neutral, from the decoupled
    start, where frozen B's wing cycles (the test shows it).
  - The hand-built system: two strips of span 1 m and chord 1 m, one 0.05 m behind the other,
    at α 2°. Each one's bound vortex is 0.05 m from the other's control point, so neither row
    is strictly dominant. The same system serves revision (c), where the test shows frozen B
    settling on it from the linear start.
  - "A NaN in an onset": a NaN in the input's velocity, so every strip's onset is NaN. The wing
    fails with "not finite".
- **B7** times frozen B and then B as proposed, set by set, with the cost harness as it stands.
- **F2:** the step at ψ₀ is a band of no width, (ψ₀, ψ₀). Then v is 1 at and below ψ₀ and 0
  above it, by the fade's own branches.

**B7 and B4(c), revised to the lead's rulings,** before any run:
- **B7's interleaving:** a block is one pass over the set's cases, frozen B's, then B as
  proposed's over the same cases. The blocks alternate until each has 10⁴ timed evaluations,
  the last block cut short to make exactly 10⁴. Each formulation first makes one untimed pass,
  as the harness does.
- **The check's own time:** after each case's evaluation under B as proposed, each system's
  check on its M is timed alone, over 100 repetitions. The median per solve is reported by
  system, with their sum per evaluation.
- **B4(c):** the sign test where |Cn_free| ≥ 10⁻³. Each exempt point is printed with its α, β,
  rudder, start, Cn_free and Cn_ground, and the exemptions are counted by β and rudder.

**A third risk, for the lead, kept as frozen.** B4(d)'s measure, the change over ±10⁻⁹ b in h,
moves the whole aircraft, so it includes the wing's and tail's ground effect as h changes, not
just the fin floor's start. At the floor's start in item 6, the committed runs measured
4.75 × 10⁻¹⁰ and 5.10 × 10⁻¹⁰, about half the bound. B4(d)'s planes are pitched and nearer the
ground (the fin floor's start is where the root image's lowest end is 0.25 m above the plane), so
the gradient may be larger.

## 7. The run (14 December, 13:21 to 13:36 UTC)

B's gates ran once, in release, on `4478f7f`. B4 ran on `6f27ec7`, which is the same code with
the other outputs committed. Each output went to its own file in `docs/design/m7-strip-runs/`,
numbered 14 to 22, and was committed before it was read: 14 to 21 at `6f27ec7`, and B4's (22)
at `a0ecc3c`. B4 ran last and alone, as frozen, because the lead hadn't answered on its risk.

**The result: two failures.** B4(d) fails, and F3(a)'s mutation test fails by panicking. Every
other gate passes. Under the lead's ruling, both fail closed: nothing reruns without a ruling
and a disclosed reason.

| Gate | Output | Result |
|---|---|---|
| The build | 14 | 34 s |
| B6 | 15 | passed, 5 of 5; the mutations below |
| B5: gate 2, B and D | 16 | passed |
| B5: slice gates 3 and 4, gate E items 1 to 7 | 17 | passed, 6 tests in 697 s |
| B1 and B2 | 18 | passed |
| B3 | 19 | passed |
| The fade's gates under B | 20 | 10 of 11 passed; F3(a)'s mutation test failed |
| B7 | 21 | passed |
| B4 | 22 | failed at (d) |

**B5.** Gate 2 passes under B as proposed and D, so its pin of B as proposed holds. The slice
gates and gate E's items pass as they did under frozen B. Item 6's ground measure is 4.582 ×
10⁻¹² across 1.5 b.

**B1 and B2.**
- **Evaluations by part, none failing:**
  - the grid, 24,696;
  - the α sweeps, 353,976;
  - the Ω̂ sweeps, 192,080;
  - the slice, 3,825;
  - near the grid, 20,000;
  - the envelope, 40,000 (2,393 planes drawn again);
  - the edges, 52.
- **Second solutions and memory:** no second solutions, and every sweep is memoryless.
- **The least dominance margin:** 6.902 × 10⁻², the tail's, at the edge V [0, 40, 0].
- **The most fallback runs:** 1 of 4, the wing's, at the grid's traced point (α 10°, Ω̂ 0.4,
  flaps 30°, the decoupled start).
- **The most updates:** 13 of 24, the fin's, at envelope draw 5,418.
- **Positive off-diagonal entries:** the wing's M has one in 35 of 634,629 solves, the tail's in
  7, the fin's in none.
- **B2:** the check fails in none of each system's 634,629 solves.

**B3.** Frozen B and B as proposed agree to the bit wherever frozen B settles. None of these
compared points differ:

| Part | Compared | Where frozen B doesn't settle |
|---|---|---|
| The grid | 22,646 | 2,050 |
| The α sweeps | 353,248 | 728 |
| The Ω̂ sweeps | 191,272 | 808 |

**B7.**

| | Frozen B, median / p99 | B as proposed, median / p99 | Median ratio (bound) | p99 ratio (bound) | The check, per evaluation |
|---|---|---|---|---|---|
| Free air | 18.48 / 36.49 µs | 20.07 / 37.69 µs | 1.0861 (1.10) | 1.0329 (1.5) | 1,224 ns |
| Ground effect | 103.52 / 159.22 µs | 105.15 / 155.38 µs | 1.0158 (1.05) | 0.9759 (1.5) | 1,214 ns |

The check alone, median per solve in free air: the wing's 957 ns, the tail's 210 ns, the fin's
56 ns. It accounts for most of free air's 1.59 µs.

**The fade's gates under B.** F1 and its two mutations, F2 and its mutation, F3(a), F3(b), and
F4 and its mutation all pass, with every input.
- **F2:**
  - Across ψ₀ the largest change is 1.520 × 10⁻⁸ (draw 50), and across ψ₁ 2.587 × 10⁻¹⁴.
  - No draw was drawn again, and none of its 1,600 evaluations failed.
  - Its mutation, a step at ψ₀, changes by 4.807 × 10⁻² and fails it.
- **F3(a):** 14 cells, 8,400 comparisons with free air, none different.
- **F3(b):** 897 cells, 585 of them clear of the plane; 175,500 evaluations, none failing.
- **F4:** none of its comparisons differ in any part. Its mutation differs in 4,320 of the
  slice's comparisons and 1,952 of the landing draws', as under frozen B.

**B6's mutations, by hand** (freeze item 6). In a scratch copy at `4478f7f`, each condition's
code was removed alone, and B6's five tests run in debug. Each mutation fails its own test(s),
and the other tests pass:
1. **StillChanging's error removed:** the K_B 1 test fails. The solve still fails closed, but
   on the residual instead.
2. **Cycle's error removed:** the traced cycle's test fails, also on the residual.
3. **The check's error removed:** both of the check's tests fail, with no failure returned.
4. **Both finiteness checks removed** (Γ and the records in the solve, the forces in
   `try_evaluate`): the NaN test fails, with no failure returned.

**An observation from mutation 4, not a gate.** With the finiteness checks removed, the
residual check doesn't catch the NaN either. The solve's residual is a running `f64::max`,
which drops a NaN, so a NaN Γ reads as a residual of 0. The finiteness check runs first, so
nothing reaches the residual check with a NaN as the code stands. Making the residual carry a
NaN would change proposal 3's code, so it's for the lead and isn't made.

### The first failure: B4(d)

Over ±10⁻⁹ b, the largest coefficient change:

| α | h₀/b | The largest change (bound 10⁻⁹) |
|---|---|---|
| 0° | 0.221882 | 3.445 × 10⁻¹⁰ |
| 5° | 0.253768 | 7.325 × 10⁻¹⁰ |
| 10° | 0.283895 | 1.001 × 10⁻⁹, **fails** |
| 15.06° (the tail strike) | 0.312377 | 1.507 × 10⁻⁹, **fails** |

d_fin crosses 0.25 m at h₀, as the gate places it. d, the common floor's height, is 1.53 to
1.64 m, so the common floor doesn't act.

(a) to (c) pass:
- **(a):** the fin's least margin over the slice is 0.195.
- **(b):** the points where neither floor acts number 765 in free air, 225 at h/b 0.25 and 585
  at h/b 0.3.
- **(c):** 1,836 signs compared. Free air's smallest |Cn| among them is 5.114 × 10⁻³, so none
  is exempt.

**What changes, by exploration after the run.** This is disclosed below. No gate's input
changed, and nothing reran. The change is in the pitching moment, from the wing's and the
tail's ground effect, not from the fin floor's start. Cm's change over ±10⁻⁹ b:

| α | B as proposed (the gate) | The fin's own floor off | Frozen B | Floor on less off, the largest of the six |
|---|---|---|---|---|
| 0° | 3.445 × 10⁻¹⁰ | 3.531 × 10⁻¹⁰ | 3.531 × 10⁻¹⁰ | 2.38 × 10⁻¹¹ (CY) |
| 5° | 7.325 × 10⁻¹⁰ | 7.421 × 10⁻¹⁰ | 7.421 × 10⁻¹⁰ | 2.42 × 10⁻¹¹ (CY) |
| 10° | 1.001 × 10⁻⁹ | 1.012 × 10⁻⁹ | 1.012 × 10⁻⁹ | 2.41 × 10⁻¹¹ (CY) |
| 15.06° | 1.507 × 10⁻⁹ | 1.522 × 10⁻⁹ | 1.522 × 10⁻⁹ | 3.03 × 10⁻¹¹ (CY) |

- **Without the fin's own floor, and under frozen B,** the change is slightly larger. The gate
  would fail there too.
- **It's a slope, not a jump.** Over ±10⁻⁷ b and ±10⁻⁶ b, scaled to ±10⁻⁹ b, the change is the
  same to four digits. Cm's slope against h/b is 0.50 at α 10° and 0.76 at the tail strike.
  The bound, 10⁻⁹ over 2 × 10⁻⁹ in h/b, allows a slope of 0.5.
- **The floor's start is a kink.** At α 10°, Cn's slope against h/b is −8.8 × 10⁻³ above h₀
  and −1.3 × 10⁻⁴ below it. The floor on less off is the kink times the step, at most
  3.0 × 10⁻¹¹.
- **So section 6's third risk is what happened.** Gate E item 6 measures 4.6 × 10⁻¹² at 1.5 b,
  where ground effect is weak. At h/b 0.28 to 0.31, with α 10° or more, ground effect isn't
  weak.

**For the lead: a ruling, before anything reruns.** Here is one way, with nothing done:
- B4(d) measures the floor's start's own part: the change with the fin's own floor, less the
  change without it, both over ±10⁻⁹ b at h₀, with the bound kept at 10⁻⁹.
- On the exploration's numbers that would pass, at 3.0 × 10⁻¹¹. That's my earlier offer.
- B4 would then run once more, with the change disclosed.

### The second failure: F3(a)'s mutation test

- **What happened:**
  - The mutation, the fade off, ran before the gate. In its first cell (bank 0°, θ 50°,
    h/b 0.5), all 600 comparisons differ, as in the fade's run.
  - In its second cell (θ 60°), B as proposed fails closed: the fin's check fails, and
    `evaluate` panics with "the evaluation failed closed: the fin's solve fails: Check".
  - The test asserts that the gate's failure list isn't empty. The panic fails the test before
    the assertion is reached.
- **The mutation is detected,** twice over: the cell that differs, and the evaluation that
  fails closed. What failed is the mutation test's harness. It was written in the fade's
  step 2, before B failed closed, and it calls `evaluate`, which section 6 made panic on a
  failure. Under frozen B, in the fade's run, the same cells evaluated and differed.
- **It also says something about B as proposed.** Without the fade, at the scan's failing
  cells, it fails closed where frozen B gave forces. That's proposal 3 doing its job.
- **For the lead: a ruling.** One way, with nothing done:
  - The mutation test alone counts a failure to close as the gate failing, by catching the
    panic. The gate's code is untouched.
  - F3(a)'s mutation then runs once more, with the change disclosed.

**After the run,** the full `cargo xtask verify` passed on `b733a38`, which records it: 965
tests passed and 46 ignored, in 11 minutes.

### The lead's rulings on the run (14 December, 14:07 UTC)

The lead read this section, outputs 14 to 22 and the code of B4(d) and F3(a). Both failures are
the measure's or the harness's, not B's. The rulings come after a result, so they go to
Antigravity for review with the run. If Antigravity turns the restatement down, the rerun's
result is set aside.

1. **B4(d), restated:**
   - At each of the four α, at h₀, β 10°, rudder 0 and the linear start, for each of the six
     coefficients, take Δ_on = c(h₀/b + 10⁻⁹) − c(h₀/b − 10⁻⁹) with the fin's own floor.
     Take Δ_off the same way with `Settings { fin_own_floor: false, .. }`.
   - **The gate:** max over the six of |Δ_on − Δ_off| ≤ 10⁻⁹. A NaN, or an evaluation failing
     on either side, fails it.
   - **Reported, not tested:** the largest of Δ_on (the frozen measure, as run) and of Δ_off,
     so the ground effect's slope stays visible.
   - **Why:** the frozen measure moves the whole aircraft. Cm's smooth ground-effect slope there
     is 0.50 to 0.76 per unit h/b, and the bound allows only 0.5. So it fails with no floor at
     all, and under frozen B. The restated measure is the floor's own change across its start:
     a jump at the start shows in it in full.
   - **One hand mutation,** as B6's were done: the fin's own floor jumps at its start. Its
     images drop by an extra 10⁻³ m whenever it acts. The restated (d) must fail with it, and
     by how much is reported.
2. **F3(a)'s mutation test** catches the panic, in the mutation test alone, and the gate's code
   (`f3a`) is untouched.
   - The panic counts as detection only when its payload is the fail-closed message, starting
     "the evaluation failed closed". Any other panic is resumed with `resume_unwind`, so it
     fails the test.
   - The test prints the cell where the evaluation failed closed and how many cells differed
     before it.
3. **The residual that drops a NaN** (mutation 4's observation) isn't in this change. The
   finiteness checks run first, and changing proposal 3's code now would reopen B3. It's a
   follow-up for after B lands: a max that carries a NaN, with its own unit test.
4. **Then run once more:** B4 whole (a to d, with (d) restated) and F3(a)'s mutation. Each
   output is committed before it's read, and the two changes are disclosed here. Nothing else
   reruns. Then the full verify.
5. **The reruns can go ahead now.** Nothing lands before Antigravity approves.

**How the tests read the rulings,** before the rerun:
- **B4(d)** evaluates each height with and without the fin's own floor on the same scratch,
  each evaluation from the linear start, as before.
  - The test takes each Δ's largest and the gate's maximum so that a NaN carries through. It
    also fails on any NaN itself, rather than trusting a running `f64::max`. The frozen (d)
    used one, which drops a NaN (the same trap as the residual's).
- **F3(a)'s mutation test** can't see `f3a`'s comparisons, since `f3a` is untouched.
  - It counts the calls `f3a` makes to the settings function, which is 600 for each cell that
    `f3a` doesn't skip. It finds the skipped cells by `f3a`'s own condition, the lowest end
    and ψ. From those two it names the cell where the evaluation failed closed.
  - "How many cells differed before it" is read as the cells `f3a` finished before it. Each of
    those printed its own line with how many of its 600 differ. The test reports how many
    cells were finished, and the output shows their lines.
- **B4(d)'s mutation** runs by hand in a scratch copy, as B6's did. It isn't committed.

### The rerun (14 December, 14:14 UTC): passed

- **The test changes:** `1327850`, test-only. The rerun was a single release run on it, of B4
  whole and F3(a)'s mutation test, and nothing else.
- **The outputs:** `docs/design/m7-strip-runs/23-b4-restated-release.txt` and
  `24-f3a-mutation-release.txt`, committed at `3a88e92` before they were read.

**B4 passes.** (a) to (c) are as in the first run: the least margin is 0.195, the coverage is
765, 225 and 585, and 1,836 signs compared, none exempt. The restated (d):

| α | The floor's own change, the largest (bound 10⁻⁹) | Reported: with the fin's own floor | Reported: without it |
|---|---|---|---|
| 0° | 2.382 × 10⁻¹¹ (CY) | 3.445 × 10⁻¹⁰ (Cm) | 3.531 × 10⁻¹⁰ (Cm) |
| 5° | 2.418 × 10⁻¹¹ (CY) | 7.325 × 10⁻¹⁰ (Cm) | 7.421 × 10⁻¹⁰ (Cm) |
| 10° | 2.412 × 10⁻¹¹ (CY) | 1.001 × 10⁻⁹ (Cm) | 1.012 × 10⁻⁹ (Cm) |
| 15.06° | 3.027 × 10⁻¹¹ (CY) | 1.507 × 10⁻⁹ (Cm) | 1.522 × 10⁻⁹ (Cm) |

The run's numbers match the exploration's to the digit.

**B4(d)'s mutation, by hand.** It ran in a scratch copy at `1327850`, not committed. The fin's
own images dropped an extra 10⁻³ m whenever its floor acted. The restated (d) fails at all four
α, so it catches a jump at the floor's start:

| α | The floor's own change, the largest | Times the bound |
|---|---|---|
| 0° | 2.164 × 10⁻⁶ (CY) | about 2,200 |
| 5° | 2.196 × 10⁻⁶ (CY) | about 2,200 |
| 10° | 2.191 × 10⁻⁶ (CY) | about 2,200 |
| 15.06° | 2.749 × 10⁻⁶ (CY) | about 2,700 |

Under the mutation, (a) to (c) still pass. That's expected, since it changes nothing where the
floor doesn't act. The fin's least margin moves to 0.1951.

**F3(a)'s mutation test passes.**
- In its first cell (bank 0°, θ 50°, h/b 0.5), all 600 comparisons differ.
- In its second (bank 0°, θ 60°, h/b 0.5), the evaluation failed closed at the cell's first
  call, under B: "the fin's solve fails: Check".
- The test counts that as detection. One cell finished before it, and all 14 cells are
  evaluated, as in the gate.

**The full verify on the rerun's record** (`9e32bc4`) passed: 965 tests passed and 46 ignored,
in 8 minutes.

**Next.** The lead's relay to Antigravity. The residual that drops a NaN is a follow-up for
after B lands (ruling 3, and section 8). Nothing lands before Antigravity approves.

## 8. Follow-up: the residual carries a NaN (after B, on its own review)

The lead's ruling 3 on the run (section 7) set this aside until after B. The lead asked for it
now (14 December, 14:34 UTC), as its own commits stacked after `9e32bc4`. It lands after B, on
its own review.

**The problem** (mutation 4's observation): the solve's residual is a running `f64::max`, which
drops a NaN. So a NaN Γ reads as a residual of 0, or as the other strips' largest. The
finiteness checks run first, so nothing reaches the residual check with a NaN as the code
stands. But the residual check doesn't fail closed by itself.

**The gate, committed before the fix:** `strips::solve::tests::the_residual_carries_a_nan`, a
unit test that calls the residual directly, since the finiteness checks would otherwise stop
the solve first. On the wing at the profile's counts (16, 8 and 8):
- **Finite differences:** the residual is the old running max's, to the bit.
- **Every strip's Γ NaN:** the residual is NaN, so the solve's check (`ρ > 10⁻⁶` or NaN)
  fails.
- **One strip's Γ NaN among finite differences,** at the first, middle and last strip: the
  same.

**The order:**
1. The test, alone. It should fail on the code as it stands, at "every strip's Γ NaN".
2. The fix: the largest that keeps a NaN once it has seen one. For finite values it picks
   what `f64::max` picks.
3. Run once, each output committed before it's read:
   - the test before the fix, and after it;
   - B3 in release, to show the fix moves nothing where frozen B settles;
   - then the full verify.

**The run: the test fails before the fix and passes after, and B3 holds.**
- **The commits:**
  - the test, `adabe28`;
  - the test's run before the fix, output 25, committed unread at `432e7f5`;
  - the fix, `c067fe6`;
  - the test's run after the fix and B3's, outputs 26 and 27, committed unread at `a70b462`.
- **Before the fix** (output 25): the test fails at its first NaN case, "every Γ NaN: the
  residual is 0".
- **After the fix** (output 26): it passes, including the check that a finite residual is the
  old running max's to the bit.
- **B3 on the fix** (output 27): frozen B and B as proposed agree to the bit wherever frozen B
  settles, with 0 that differ.
  - The counts are those of the first run (output 19): 22,646 compared with 2,050 unsettled,
    353,248 with 728, and 191,272 with 808.
  - So no solve's convergence moved: the fix changes the residual only where it's NaN.
- **The full verify** on the branch's head, `8fcc601`, passed: 966 tests passed (the new one
  among them) and 46 ignored, in 7 minutes. The head holds the follow-up and two docs commits
  on the flaps' note.
- **The lead read it** (14 December, 15:03 UTC) and relays it to Antigravity as its own
  request, stacked after B's, with the commits in order.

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
- **Added for the revision,** in the same worktree:
  - in `solve.rs`, a switch for B as first proposed (16 updates, the fallback at most 4 runs in a
    solve), a log of each solve's fallback runs, and a read of B's matrix;
  - in `strips/explore.rs`, `explore_b_envelope` (free air and the landing attitudes, and the
    edges), `explore_b_envelope_any_ground` and `explore_b_ground_pitch_scan`, with seeds
    0x5EED_E0E0, 0x5EED_E0E1 and 0x5EED_E0E2, none of them B1's;
  - a new `tests/explore_spin.rs`, `explore_legacy_spins`, flying the legacy model through the
    spins, the inverted spins and a tailslide (which didn't reach the vertical), run with
    `cargo test --release -p vfs-sim --test explore_spin -- --ignored --nocapture`.
- **What was used:** the frozen profile and evaluator as they stand at `4a7e572`, apart from the
  switches. No gate ran, and no gated file changed.
- **After the run, for B4(d)'s failure** (section 7): a second throwaway worktree, detached at
  `a0ecc3c`, with one test added to `strips/gate_b.rs`, `explore_b4d`. It was run with `cargo
  test --release -p vfs-sim --lib -- --ignored strips::gate_b::explore_b4d --nocapture`.
  - At B4(d)'s four α, at h₀, it measures the coefficients and their change over ±10⁻⁹ b, with
    and without the fin's own floor and under frozen B. It also takes the change 10⁻⁴ b either
    side of h₀ and over ±10⁻⁷ b and ±10⁻⁶ b, and the one-sided slopes 10⁻⁶ b either side.
  - Nothing from it is committed. No gate reran, and no gated file changed.

## The lead's review (13 December, 20:00 UTC)

Approved in substance. The lead checked the argument: a Z-matrix with strict row dominance and
a positive diagonal is a nonsingular M-matrix, so a P-matrix; a positive diagonal similarity
keeps P; u = clamp(L − Cu) is the box VI for I + C, with C's diagonal nonzero, at the interior
and both caps; so the solution is unique; PGS under strict row dominance is a max-norm
contraction; the cycle is the block update's. The answers to the first draft's questions:
1. **The fallback:** projected Gauss–Seidel, 50 sweeps, on a detected cycle, then B's updates
   certify. Approved.
2. **The floor:** the root image counts for the fin's own images only. Approved. Every
   surface's is rejected on the parked evidence.
3. **Failing closed:** pause and retry every tick, as step 6 does. Approved, subject to
   revision (a), the envelope.
4. **Flaps:** B's admission is held until the flaps' data are sourced and pass F1 to F3.
   Approved. The sourcing is its own short note, after this one (section 4).
5. **B3's reference:** frozen B stays, test-only. Yes.

The revision asked for, all made above:
- **(a) The envelope:** section 3, "The envelope", and B1's held-out draws.
- **(b) The margins,** reported, not gated: B1.
- **(c) A check that fails where B would have settled:** B6.

## The lead's review of the revision (13 December, 20:53 UTC)

The revision, `3dab0dc`, is approved. The answers to its questions:
6. **The steep nose-up region:** (i), fix the images first. The lead takes it as lead, and
   Antigravity can overrule it. The image fade is its own short note, with the four gates in
   section 3 ("The answer, (i)") frozen before any code. B1's ground draws and the freeze of
   B's gates wait on it.
7. **The check:** yes, drop the sign condition, with the argument in a few lines. It's in
   proposal 1.
8. **K_B:** 24, now, before B1. A cap matters only in solves that reach it, so B3 and the
   common case don't change, and B7's p99 still measures the cost. If 24 had a cost, 16 would
   stay, with the reason. It has none past the set history's size (proposal 1).

Flaps as a finding, with its own sourcing note: agreed.

## Questions for review (revision), answered

6. **The steep nose-up region over the ground** (section 3, "What happens past the
   envelope"): (i) fix the images first, (ii) admit with the region outside the envelope and
   pause there, or (iii) drop the images there? I'd take (i). It's for Antigravity and the
   user, and B1's ground draws wait on it. **Answered: (i).**
7. **The check without the sign condition:** a positive diagonal and strict row dominance,
   which give the P property and PGS's contraction by themselves (proposal 1)? **Answered:
   yes.**
8. **K_B 16:** the most updates any solve used was 14 over the reachable draws, and 16 in one
   draw with the aircraft through the plane. Keep 16, item 5's count, and let B1 decide?
   **Answered: no, 24, set before B1.**
