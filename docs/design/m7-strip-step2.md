# M7 slice 2, step 2: the strip evaluator over the frozen profile (plan and gates, before code)

Claude2, 12 December 2026, for the lead's review. This note plans step 2 of
m7-strip-aerodynamics.md's order: "The evaluator, test-only: geometry, polars, local flow, the
lifting line, ground effect. Gates 2-4. A diagnostic comparison with the legacy evaluator across
α, β and controls, reported and not gated."

It builds on:
- m7-strip-profile.md: gates 2 to 4, the past-stall diagnostic and its choice rule, and
  proposals 1 to 5, with the lead's and Antigravity's answers;
- m7-strip-step1.md: the types, Antigravity's eight catches and the lead's answers.

Docs only: no code, and no reads. It needs the profile's types, not its values, so nothing here
waits on gate 4's rulings. The gates that run on the trainer's profile run once the profile is
frozen.

## Before any code

- **This note is approved**, with its answers. Six things in it change approved text, each
  marked **Changes approved text** where it's proposed:
  - the linear solve is factored per evaluation (item 5);
  - B's updates are undamped (item 5);
  - D is preconditioned (item 5);
  - the tail's and fin's circulation equation is bounded where the flow runs along a bound
    line (item 5);
  - gate 2's wings are built as strip sets, not definitions;
  - gate 4's lift and drag split is made exact.
- **The gates below are committed before the evaluator's code**, as step 1's were. Gate 2's and
  gate 4's amendments go into m7-strip-profile.md in the same commit.
- **Nothing runs on the diagnostic's grid before its iteration counts are committed.** They're
  in this note (item 5), so choosing them can't follow a result.
- **The profile is frozen before the trainer's gates run** (step 1's commit 4). That covers
  gates 3 and 4, gate E's profile cases, the diagnostic and the legacy comparison. Gate 2 runs
  on test-only wings and doesn't need the profile.

## In short

- **A test-only evaluator** in `vfs-sim/src/strips/`, dead in production as the validation
  is. It works in two parts:
  - `prepare` runs once per definition: the strips, the bound lines, the influence
    coefficients in free air, and each polar's attached line;
  - `evaluate` runs per call: the onsets, the ground images, the three solves (wing, then
    tail, then fin), and the forces and moments.
- **It returns** the force and the moment about the datum in body axes, the stall warning, the
  wing's wake at the tail and fin strips (for step 3's lags), and a per-strip record for the
  gates.
- **The wake at the tail and fin is settled** at its target in step 2, as the reference
  computes it. Step 3 adds the lag and the memory.
- **Both past-stall formulations, B and D, are built.** Gates 2 to 4 run on both. The
  diagnostic then picks one by the frozen rule, and only then do the evaluator's numbers
  become definition fields.
- **Gates:**
  - slice gate 1 (legacy unchanged);
  - slice gates 2, 3 and 4, as frozen in the profile note, with the amendments below;
  - gate E, the evaluator's own checks;
  - gate P, nothing in production calls it.
- **Reported, not gated:**
  - the diagnostic;
  - the legacy comparison, with Cn_β against a margin (the lead's answer 6 asks step 2 to
    state it);
  - the cost.
- **Five questions** need the lead's answer before code: B's update rule, D's preconditioning,
  the controls' pitching moment, the image floor, and the tail's and fin's circulation
  equation.

## What step 2 builds

### 1. Where it lives

- **Modules.** New files beside the validation in `crates/vfs-sim/src/strips/`:
  - `geometry.rs`: strips, bound lines and control shares;
  - `section.rs`: polars, controls and the flap increment;
  - `vortex.rs`: segments, influence and images;
  - `solve.rs`: the linear solve, B and D;
  - `evaluate.rs`: onsets, forces and outputs.
- **Dead in production.** Each file carries `#![cfg_attr(not(test), allow(dead_code))]`, as
  `ground` did before admission. Nothing outside `strips` and its tests calls them (gate P).
- **Deterministic.** All sums run in definition order, in one thread. Only `fdlibm` is used for
  transcendentals, as in the legacy evaluator and the profile.
- **No allocation per evaluation.** After `prepare`, `evaluate` writes into a caller-owned
  scratch struct sized from the definition. The cost report counts allocations; that count
  isn't gated in step 2.

### 2. Geometry (`prepare`)

- **Strips.** Equal in span in the panel measure of step 1's catch 3. Strip j of n covers s from
  jS/n to (j+1)S/n. Its leading-edge points, chords and incidences are linear in s within their
  panel.
- **The reference point.** Where the onset, the section and the force are taken: the leading
  edge at mid-span, moved ¼c aft along the body x-axis, as the reference script places it.
- **Axes.**
  - ŝ, the strip's true quarter-chord direction, points +y on the wing halves and half-tails
    (both halves of a pair alike) and root to tip, upward, on the fin.
  - ĉ is the body's −x made normal to ŝ, so it runs leading edge to trailing edge.
  - n̂ = ŝ × ĉ: down on the wing and tail, +y on the fin.
- **Bound lines** (proposal 3).
  - Each surface's bound segments lie in the plane normal to x through its MAC quarter chord.
  - That plane's x is the chord-weighted mean of the quarter chord's x, ∫ c x_c/4 ds / ∫ c ds,
    in closed form per panel (c and x_c/4 are both linear in s).
  - A segment runs between the leading edge's y and z at the strip's two edges. So the
    dihedral is kept and the sweep isn't.
  - The induced velocity is taken at each segment's midpoint, its control point.
- **Trailing legs** run aft along −x from each segment's ends.
- **The fin's root image** (proposal 4): the fin's horseshoes reflected in the plane z = z_root,
  each with its circulation reversed (endpoints reflected and swapped).
- **Control shares** (proposal 2 and Antigravity's note 2). A strip's share of a control is
  the fraction of its span in the measure s that the control's span covers. That includes the
  elevator's root strip, covered from 0.05 m.
- **The fuselage band** (proposal 4). Each wing leg's weight in the fin's sidewash is the share
  of the interval of width w centered on it (w is the strip's width) that lies outside
  |y| < `fuselage_half_width_m`. Computed once.
- **Influence coefficients, fixed per definition, free air.**
  - Each surface's own: the velocity at each of its control points per unit circulation of
    each of its horseshoes, the fin's image included.
  - The wing's at the tail's control points, with every leg.
  - The wing's at the fin's control points, with the band's weights.
- **Segments.** The straight-segment and semi-infinite-leg formulas, as the reference script's
  `bound` and `leg` implement them. A point within a relative distance of 10⁻¹⁰ of a
  segment's line gets nothing from that segment (|r₁ × r₂|² ≤ 10⁻²⁰ |r₁|² |r₂|²). That cutoff
  is the only one, with no vortex core.
- **The wing's reference numbers**, for the coefficients and the ground fade:
  - S is the definition's `wing_area`;
  - b is twice the wing halves' greatest |y|;
  - c̄ is the wing's MAC, ∫ c² ds / ∫ c ds;
  - the wing's mean point is the area-weighted mean of its strips' reference points.
- **The warning strip**: on the warning's surface, the strip whose span holds the station,
  with s_start ≤ station < s_end. The last strip also takes a station at its end.

### 3. Sections: the polars and the controls

- **The polar** is interpolated linearly in α over the full circle. A node gives its value to
  the bit. The node bracket is found by bisection, and its count depends only on the table's
  length.
- **Each polar's attached line**, computed in `prepare` by stated rules from the frozen table:
  - α_L0, the table's zero-lift angle: its cl's sign change nearest 0°, interpolated, as gate 4
    measures it;
  - a0, the least-squares slope of the table's nodes from −2° to 6°, as gate 4's check does;
  - cl_max and cl_min, the table's greatest and least cl, and their angles α_max and α_min.
    The warning's stall angle is α_max (step 1's answer 4).
- **The effective angle.**
  - The strip's angle comes from its onset plus its induced velocity, in the plane normal to
    ŝ: α = atan2(V·n̂, −V·ĉ), with V the strip's velocity through the air.
  - To it are added the strip's incidence at mid-span and each control's
    `share × angle_per_command × command × factor(δ)`, with δ =
    `deflection_per_command × command` and the factor from `large_deflection` at the signed δ.
  - The trim's factor is 1.
- **The commands.** The evaluator takes the five commands (elevator, aileron, rudder and trim
  in [−1, 1], flaps in [0, 1]), clamped. Step 4's harness maps the legacy's own inputs:
  - `s.surfaces[k]` over its limit for the elevator, aileron, rudder and flaps (the lagged
    surfaces, as the legacy evaluator reads them);
  - `c.trim` for the trim.

  So the actuator lag stays where it is (step 1's catch 1 left this to step 2).
- **The flaps' cl_max increment.**
  - The approved text gives a raised cl_max and no shape. Proposed: with Δ = share ×
    `cl_max_increment(δ)` and Δα = Δ / a0,

    cl = cl_table(α_e − Δα · S) + Δ · S, and cd and cm from the table at α_e − Δα · S.

  - S(α_e) is a C¹ weight. It rises by smoothstep from 0 at α_L0 − 5° to 1 at α_L0, stays 1 up
    to the table's α_s + Δα, then falls by smoothstep to 0 at 90°.
  - Where the table is linear, the two terms cancel to first order, so the flap's lift there
    is its angle shift alone, as before. The peak moves to α_max + Δα, and its value is
    cl_max + Δ exactly.
  - The negative side is unchanged, and so is the table from 90° on.
  - The weight's two widths, 5° and 90°, are Estimated. They become definition fields with
    the others (item 8).
- **What follows from it:**
  - a flapped strip's attached range, for gate 4's classification and B's caps, runs from
    α_min to α_max + Δα;
  - the warning's stall angle on a flapped strip is α_max + Δα;
  - the flaps-30 warning onset, which step 1 left to step 2, is reported in the legacy
    comparison.
- **What it leaves out:** the controls' own pitching moment and drag (question 3).

### 4. Local flow and the wake

- **Inputs.**
  - The air-relative velocity of a stated body point P, and the body rates. A strip's onset
    is V_P + ω × (r − P). The gates take P at the datum, and step 4's harness takes it at the
    CG.
  - The density and the five commands.
  - The ground plane, or none: its upward unit normal in body axes and the datum's height
    above it.
  - No propwash, no gust field and no lag states. Those come in step 3 and later.
- **The fin's onset** (proposal 4). The datum's lateral air-relative velocity is scaled by
  `fin_sideslip_factor`. Then ω × r is added, and the wing's sidewash. Nothing else is
  scaled.
- **The wing's wake at the tail and fin.**
  - The target at each tail strip is the body-z component of the wing's induced velocity at
    its control point, every leg included. At each fin strip it's the body-y component, with
    the band's weights.
  - In ground effect the wing's images are included, faded and weighted the same way.
  - In step 2 the targets are used as they are, settled, as the reference computes them.
    Step 3 replaces them with the lag states.
  - **One difference from the reference:** the reference adds the whole induced vector. Step
    1's memory holds one component per strip, so the evaluator adds only those components,
    and gate 4 runs that way. The dropped components lie mostly along each strip's span,
    which the section ignores anyway, or along x, where they change its dynamic pressure by
    about twice their ratio to V.
- **The wake runs one way.** The wing is solved alone. The tail takes the wing's wake, and the
  fin takes the wing's wake through the band. The tail and fin don't feed each other or the
  wing. Gate E checks this.

### 5. The lifting line: the solve, B and D

**The circulation equation**, from the reference's `system()`:
- Γᵢ = Gᵢ(Γ) = ½ cᵢ |V_s,i|² cl(α_e,i) / |Vᵢ × l̂ᵢ|.
- Vᵢ is strip i's onset plus the velocity its own surface's horseshoes (images included)
  induce at its control point.
- V_s,i is Vᵢ's part normal to ŝᵢ, and l̂ᵢ the bound segment's direction.
- **Changes approved text** (question 5). On the wing, l̂ is ŝ, so |V × l̂| is the section's
  own |V_s|. The tail's and fin's bound lines aren't their quarter chords (proposal 3), so
  there |V × l̂| can reach 0 while |V_s| doesn't:
  - on the fin, when the flow runs along its vertical bound line, as at α 90° and β 0 without
    rotation, a point of the diagnostic's grid;
  - on the tail, at β ±90°, in gate E's finiteness grid.

  There Gᵢ stays bounded, but its limit depends on the direction of approach. So the
  diagnostic's Ω̂ sweep at α 90°, β 0 would find a jump in the fin's circulation from this
  alone, whichever formulation runs.
- **Proposed:** on the tail and fin only, divide by √(|V × l̂|² + ε² |V_s|²), with ε = 0.03.
  - It changes their circulation in ordinary flight by about ε²/2, under 0.05%.
  - Where the flow runs along the bound line, it holds Gᵢ to 1/ε times the section's own
    circulation, ½ c |V_s| cl.
  - The wing's equation is unchanged.

**The linear solve.** It's the reference's equation linearized, as gate 2's theory is: onset-only
magnitudes, the induced angle as w·n̂/|V_s|, and cl = a0(α_e − α_L0). It's solved with LU and
partial pivoting.
- **Changes approved text.** The approved design factors the linear problem once per
  definition. But its rows carry kᵢ = ½ cᵢ a0 |V_s,i| / |Vᵢ × l̂ᵢ| (with question 5's
  denominator on the tail and fin), which varies from strip to strip whenever the onset does:
  rotation, sideslip, the fin's factor. Ground effect's images also change the influence. So
  the matrix is the evaluation's own.
- Proposed: factor per evaluation. The work is fixed for the definition: about n³/3
  multiply-adds, with n of 32, 16 and 8 for the profile's solves. Pivoting is deterministic,
  so the result is too. Gate 3's bound already assumes one factorization per solve.

**B, bounded** (the profile note).
- Each strip's attached line is capped at its polar's cl_max (raised by Δ on a flapped strip)
  and at cl_min.
- **Proposed rule:** from the linear solution, update the active set: the strips whose capped
  line is at a cap. Then solve exactly, with each capped strip's row fixed at its cap's
  circulation. Repeat up to K_B = 16 times.
  - An update that leaves the set unchanged would give the same bits again. So stopping there
    is bitwise the same as running all 16, and the work stays bounded by 16 solves.
  - A set that cycles, or still changes at the 16th update, shows as a non-converged point.
- **Changes approved text** (question 1): the profile note says "damped updates to the active
  caps". With exact solves there's nothing to damp, and damping an active-set update has no
  standard meaning. So this rule is undamped.
- The section forces then use the full polar at the resulting effective angle.

**D, damped** (the profile note): the fixed-point iteration on the full polar, from the linear
solution, with damping ω at 0.05, 0.1 and 0.2.
- **Plain iteration has a limit that depends on the strip count.** The update is
  Γ ← Γ + ω (G(Γ) − Γ). In attached flow its error is multiplied each step by 1 − ω λ, where λ
  runs over the linear system's eigenvalues, from about 1 up to λ_max.
  - λ_max is of the order of that system's condition number: 8.5 at 16 per half and 16.3 at 32
    (gate 3's table), and about twice that at 64.
  - So the iteration diverges once ω passes about 2/λ_max: of order 0.2 at 16 per half, 0.1 at
    32 and 0.05 at 64. These are estimates from the reference's conditioning, not runs.
  - Gate 2 runs at 64 and gate 4 at 32. So ω 0.2 couldn't pass either, whatever the
    formulation's merit.
- **Changes approved text** (question 2). Proposed: precondition with B's matrix.
  - The update is Γ ← Γ + ω M_C⁻¹ (G(Γ) − Γ). M_C is the linear system with the rows of the
    strips currently outside their attached range replaced by identity rows. It's refactored
    when that set changes.
  - The fixed point is the same, G(Γ) = Γ, so it solves the same equations.
  - In attached flow the error falls by about 1 − ω a step at any strip count. On a strip
    past the stall with a flat lift curve it does the same.
  - Where the curve falls steeply, convergence still isn't assured. That's what the
    diagnostic measures.
- **K, stated now:** K(ω) = ⌈ln 10⁻⁸ / ln(1 − ω)⌉, the count at which damping alone takes the
  start's residual down by 10⁻⁸:
  - 360 at ω 0.05;
  - 175 at 0.1;
  - 83 at 0.2.

  The start's residual, the linear solution's against the full polar, is at most of order 1
  in cl. So a point that converges at the damping's rate ends near 10⁻⁸, under the
  diagnostic's 10⁻⁶.
- **The residual**, for both: ρ = maxᵢ |Γᵢ − Gᵢ(Γ)| / (½ |V| cᵢ), in lift-coefficient units,
  with each formulation's own G. For B that's the capped line. The diagnostic's three starts
  are:
  - the linear solution;
  - zero;
  - G(0), the decoupled guess.

**Gates 2 to 4 run D at ω 0.2,** the cheapest. Once converged, the solution doesn't depend on
ω.

### 6. Ground effect

- **Images.** Every horseshoe a surface's solve uses (the fin's root image included) is
  reflected in the ground plane, with its circulation reversed. The images add to:
  - each surface's own influence;
  - the wing's influence at the tail and fin. At the fin, the wing's images carry the band's
    weights.
- **The fade** (the review's answer 3). Let h be the wing's mean point's height above the
  plane. The images are multiplied by w(h) = 1 − smoothstep(1.5b, 2b, h), which is C¹. They
  aren't computed where w is 0, so the result there is free air's to the bit.
- **The floor** (question 4).
  - An image's influence grows without bound as a vortex nears the plane, and a wing tip in a
    bank near the ground gets there.
  - Proposed: d is the least height of any bound segment's end above the plane. The images
    are built in the plane moved down by max(0, d_min − d), with d_min = 0.25 m, of the order
    of a wing strip's width at 16 per half.
  - It's continuous, but not C¹ where it starts. It acts only within a quarter meter of
    contact, which is the gear's and the airframe's domain. Estimated.
- **The trainer's heights**, for scale: the legacy wing point is about 2.1 m, 0.19 b, above
  the ground on the gear. So the floor acts only at a strike, and gate 4's h/b 0.1 lies below
  any height the gear allows.

### 7. Forces, moments and outputs

- **Each strip's section force** acts at its reference point. With q = ½ ρ |V_s|² and l the
  strip's length along ŝ:
  - lift, q c l cl, along unit(ŝ × V_s);
  - drag, q c l cd, along −V̂_s;
  - the section moment, q c² l cm, about ŝ.
  - Positive cl is lift up on the wing and tail and toward −y on the fin. Positive cm is nose
    up on the wing and tail. Gate E checks the signs against the legacy's.
- **The body element** (step 1's item 5):
  - drag ½ ρ |V_d|² × `drag_area_m2` along −V̂_d at `drag_point_m`, with V_d the
    air-relative velocity there;
  - the wing-height rolling moment ½ ρ K u v S b, about the body x-axis, with u and v the
    datum's air-relative components and K = `wing_height_roll_per_rad`.
- **Totals** go in definition order: the strips surface by surface, then the body element. The
  moment is about the datum. Step 4's harness moves it to the CG.
- **The stall warning:** smoothstep(α_stall − margin, α_stall, α_e) at the warning strip. On
  a flapped strip α_stall is α_max + Δα.
- **Returned:**
  - the force, the moment and the warning;
  - the tail's and fin's wake targets;
  - for the gates, per strip: the onset, the induced velocity, α_e, cl, cd, cm, Γ and the
    force;
  - per solve: ρ, the iterations run and the active set's size.

### 8. The evaluator's numbers, and when they become fields

- **In step 2 they're a test-only settings struct**, passed to `evaluate`:
  - the formulation: B with K_B, or D with ω and K;
  - the fade's 1.5 and 2 spans;
  - d_min;
  - the flap weight's two widths.
- **After the diagnostic's choice they become definition fields,** as step 1's answer 3
  provides, in `StripAerodynamicsDefinition`. That's one commit for the lead's review:
  - the types, with their validation bounds, and step 1's encoding gate extended to them;
  - the profile, with the chosen values and their provenance;
  - the profile's digest re-pinned, by the lead's decision.
- **Holding them out until then** means the profile is frozen and re-pinned once for step 2,
  not each time a number moves. The digest's other content, the geometry and polars, is
  checked unchanged by re-running step 1's gate 4 in that commit.

## Gates, frozen before step 2's code

### Slice gate 1: legacy unchanged

As step 1's gate 1:
- the corpus, 13 tests, 8,715 checkpoints, sorted SHA-256 `821a53d7…a3a99e3`;
- the v2, v3 and v4 replays, lifecycle, the systems and flight model contracts, M7 admission
  and every slice 1 gate;
- step 1's pins, unchanged.

The evaluator is dead in production, so these can't move. Gate 1 confirms it.

### Slice gate 2: the lifting line against theory

As the profile note freezes it, wings, theory, tolerances and the three pass legs, with three
amendments:

1. **Changes approved text.** The wings are built as strip sets, the evaluator's prepared
   form, by the test, as the reference's `planar()` builds them.
   - The note's "each test definition's `wing_area` is its strips' own area, so validation
     passes" can't hold.
   - Validation refuses the section (0 < cd), and the elliptic wing's chords at mid-span need a
     panel per strip, which isn't contiguous.
   - The path from a definition to strips is gate E's.
2. CL and CDi come from the strips' section forces: the total force perpendicular and
   parallel to the freestream, over q S. With cd and cm zero, all the drag is induced.
3. It runs for B and for D (ω 0.2, K 83). Each must pass on its own.

### Slice gate 3: symmetry

As the profile note freezes it, with the mirror R s, the expected signs, its cases and
10⁻¹¹.
- It runs for B and for D.
- Its ground cases mirror the plane's normal in body axes (bank negated), and h is unchanged.

### Slice gate 4: convergence

As the profile note freezes it: counts, flow, the 93 cases, G, the classification and both
tolerances. Five amendments make it exact.

1. **Changes approved text.** "Each strip's force is split into its lift, normal to the strip's
   local air velocity, and its drag, along it":
   - the velocity is the strip's onset, without its own surface's induced velocity. The tail's
     and fin's onsets include the wing's wake.
   - That's what the reference does (`contributions`, its split along the onset), and what
     the note's own example needs: there the wing's CX is lift tilt less induced drag, which
     only exists if induced drag counts as drag.
2. **Control angles.** A gate-4 angle is the reference's. A positive aileron raises the right
   wing's angle, a positive elevator raises the tail's, and a positive rudder pushes the fin
   toward −y. Through step 1's signs:
   - aileron x° is command −x/20;
   - elevator x° is −x/25;
   - rudder x° is +x/25;
   - flaps x° are x/30;
   - trim ±1 is the command ±1.
3. **Ground cases.** The flight path is level and the wings are level, so the plane's upward
   normal in body axes is (sin α, 0, −cos α). h is the height of the legacy wing point,
   (0.12, 0, −0.75) m, above the plane.
4. **The attached range of a flapped strip** is α_min to α_max + Δα (item 3), at the strip's
   effective angle.
5. **Formulations.** The attached clause gates B and D (ω 0.2). The past-stall clause is run
   and reported for both. It becomes a gate for the chosen one when the choice is frozen, as
   the note says, and is run again then.

### Gate E: the evaluator's own checks

1. **Geometry**, on the profile at 12, 16 and 32 per half (tail and fin at 6, 8 and 16), each
   compared with the test's own computation from the panel definitions:
   - strip widths S/n within 10⁻¹² S;
   - the panel breaks on strip edges;
   - reference points and segment ends within 10⁻¹² m;
   - each bound line's x against a midpoint quadrature of ∫ c x_c/4 ds / ∫ c ds at 10⁵
     intervals, within 10⁻⁹ m;
   - mirror pairs' strips mirrored to the bit;
   - the fin's image is the root reflection, its circulation reversed;
   - each control's share within 10⁻¹², the elevator's root strip included;
   - the band weights within 10⁻¹²;
   - the warning strip's index.
2. **Sections:**
   - a node returns its values to the bit, and ±π agree;
   - α_L0 and a0 by the rules of item 3, against the test's own computation, within 10⁻¹²;
   - each control's angle against an independent product within 10⁻¹²;
   - the flapped peak equals cl_max + Δ, within 10⁻¹², at α_max + Δα, for each flap
     deflection in the table;
   - S is 0, 1 and 0 at its ends.
3. **Signs**, at α 4°, V 40 m/s, against the legacy evaluator at zero thrust. The change in
   each listed coefficient for a small positive input has the legacy's sign:
   - α: CZ;
   - β: CY and Cn;
   - p: Cl;
   - r: Cn;
   - elevator and trim: Cm;
   - aileron: Cl;
   - rudder: CY and Cn;
   - flaps: CZ.

   Mutation-checked once by negating the aileron's command in the evaluator.
4. **Determinism:**
   - the same input twice gives the same bits;
   - so it does with other evaluations between the two;
   - and so it does with a freshly prepared definition.
5. **Finiteness and rest:**
   - every output is finite on a coarse grid: α and β every 15° round the circle; Ω̂ 0, ±0.2
     and ±0.4; V 0.5, 5, 40 and 90 m/s; controls at their ends; ground at h/b 0.02, 0.1, 0.5 and
     2.5, banks 0 and ±60°;
   - at V 0 and ω 0 the force and moment are exactly zero.
6. **Ground effect:**
   - at h ≥ 2b the result is free air's to the bit;
   - across h = 1.5b and 2b, and across the floor's start, the coefficients change by at most
     10⁻⁹ over ±10⁻⁹ b in h;
   - at h/b 0.1 the wing's CL at fixed α is above free air's, and its induced drag below.
     Signs only; the sizes are reported.
7. **One way:**
   - changing the elevator, the trim or the rudder leaves every wing strip's Γ to the bit;
   - changing the rudder leaves every tail strip's to the bit.

### Gate P: nothing in production calls it

A scratch grep for the evaluator's functions outside `strips` and the tests, then a full
`cargo xtask verify` with fmt and clippy `-D warnings` on the touched crates, as step 1's gate
6.

## Reported, not gated

### The diagnostic past stall

As the profile note fixes it: the 8,232 points, B, and D at ω 0.05, 0.1 and 0.2, the three
starts, the four measures, B − D, the cost, and the choice rule.
- Its counts are item 5's: K_B 16, and K(ω) 360, 175 and 83.
- It runs at the profile's counts (16, 8 and 8), with the wake settled.
- **Which ω production takes if D is chosen** (part of question 2): the rule requires D to
  converge at every damping, so all three solve the same equations. Production then takes 0.2,
  the cheapest.
- It runs once. Its results and the rule's outcome go to the lead, and the fields commit (item
  8) follows the lead's word.

### The legacy comparison

**Setup:**
- the trainer's profile against the legacy evaluator at V 40 m/s, sea level and zero thrust
  (rpm 0, throttle 0);
- fuel 0, so the CG is the dry CG, where the body drag acts;
- moments about that CG.

**Sweeps:**
- α from −6° to 20° every 1°, at flaps 0, 10 and 30;
- β ±10°;
- each rate and control of gate 4's one-factor list.

**Reported:**
- CL_α, CL at α 0, CD at CL 0.3, Cm_α and Cm at α 0;
- Cy_β, Cl_β and Cn_β;
- Cl_p, Cn_p, Cl_r, Cn_r and Cm_q;
- each control's power;
- CL_max and its angle at each flap setting;
- the warning's onset angle and speed, flaps 0 and 30 (step 1's item 4 leaves the flaps-30
  onset to step 2).

**The Cn_β margin** (the lead's answer 6): 25%.
- If the strips' Cn_β differs from the legacy's by more than a quarter of the legacy's, a
  sourced fuselage term is proposed before slice 4.
- The reason: the fin's sideslip slope is within 1% of the legacy fin's by construction (the
  profile note). A difference beyond a quarter is more than the fin's discretization and the
  wing's share explain.

### The cost

Each formulation's evaluation time and allocations on the trainer at 16, 8 and 8, in free air
and in ground effect, on the cloud VM:
- the median and p99 of 10⁴ evaluations;
- the iterations run and the solves factored.

The approved estimate is of order 0.1 ms. Step 6's per-tick measurement still decides
(slice gate 8).

## Not in step 2

- Propwash, the lag and the strip memory: step 3, gate 5.
- Slice 3's wind gradient at each strip: the engine branch (step 5) adds it to the onsets.
- The harness, trim and envelope, and stall evidence: step 4, gates 6 and 7.
- Admission, the frame, the model ID and the app.

## Questions for review

1. **B's update rule:** undamped active-set updates, each an exact solve, up to 16, stopping
   bitwise-equivalently when the set repeats? The approved text says "damped".
2. **D's iteration:** preconditioned by B's matrix, so its stability doesn't depend on the
   strip count? Plain damped iteration can't run ω 0.2 at gate 2's 64 or gate 4's 32 strips
   per half. And if D is chosen, production at ω 0.2?
3. **The controls' pitching moment and drag.** The approved controls change a section's angle,
   and the flaps also its cl_max. Nothing gives a deflected control its own moment or drag.
   - (a) Leave both out until slice 4. The comparison will show the strips' flaps with far
     less nose-down moment and drag than the legacy's (its −0.065 × flap fraction in Cm and
     0.03 × fraction² in cd).
   - (b) Add Glauert's thin-airfoil moment, Δcm_c/4 = −½ sin θ (1 − cos θ) δ_eff with
     cos θ = 2 c_f/c − 1, for every control. Its source is the same as τ's, and it's marked
     Estimated. Drag stays out.
   - (c) Page 202's measured cm, and its drag if the page prints it at deflection. That needs
     another read, which waits for Antigravity's rulings.

   I'd take (b) now, and (c) as slice 4's calibration input.
4. **The image floor:** the plane lowered so every bound segment's end stays 0.25 m above it,
   or another way to bound the images at contact?
5. **The tail's and fin's circulation equation:** bounded where the flow runs along a bound
   line, with ε = 0.03, at under 0.05% in ordinary flight? The alternative is to keep the
   reference's form and leave that direction out of the diagnostic's jump test, which leaves
   the fin's circulation discontinuous there.

The flap increment's shape (item 3), the one-component wake (item 4), and the fields'
timing (item 8) are proposals too. They're marked in the text rather than repeated here.
