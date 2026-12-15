# M7 slice 2, step 2: the strip evaluator over the frozen profile (plan and gates, before code)

Claude2, 12 December 2026. The lead approved it on `1218ae1` the same day, with the answers in
"The lead's answers", below, folded into the text. This note plans step 2 of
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

- **This note is approved** (the lead, on `1218ae1`), with its answers. Six things in it
  change approved text, each marked **Changes approved text** where it's proposed, and the
  lead accepted all six:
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
- **Five questions**, all answered by the lead: B's update rule, D's preconditioning, the
  controls' pitching moment, the image floor, and the tail's and fin's circulation equation.

## What step 2 builds

### 1. Where it lives

- **Modules.** New files beside the validation in `crates/vfs-sim/src/strips/`:
  - `geometry.rs`: strips, bound lines and control shares;
  - `section.rs`: polars, controls and the flap increment;
  - `vortex.rs`: segments, influence and images;
  - `solve.rs`: the linear solve, B and D;
  - `evaluate.rs`: onsets, forces and outputs.
- **Dead in production.** `strips/mod.rs` carries `#![cfg_attr(not(test), allow(dead_code))]`
  once, covering every file in it, as `ground/mod.rs` does (reading 4).
  Nothing outside `strips` and its tests calls them (gate P).
- **Deterministic.** All sums run in definition order, in one thread. Only `fdlibm` is used for
  transcendentals, as in the legacy evaluator and the profile.
- **No allocation per evaluation.** After `prepare`, `evaluate` writes into a caller-owned
  scratch struct sized from the definition, so no allocation per evaluation is structural.
  **Amended (the lead's answer 3, 13 December):** step 2's cost report doesn't count
  allocations. They're counted at admission through the public path, as `m7_wind_alloc.rs`
  does. A counting allocator in vfs-sim's unit tests would be the lib's first unsafe code, and
  it would count every parallel test's allocations unless made thread-local. Reported, not
  gated, as before.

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
  of the interval of width w centered on it that lies outside |y| < `fuselage_half_width_m`.
  Computed once. w is the strip's width in y, |Δy|, since the interval is in y (reading 2). On
  the trainer that equals the reference's W_SEMI/n_half.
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
    to the table's α_max + Δα, then falls by smoothstep to 0 at 90°. α_max is the angle of the
    table's cl_max (reading 1): step 1's α_s, the last measured lift point, isn't in the
    definition, and the peak's value and position are the same either way.
  - Where the table is the line a0(α − α_L0), the two terms cancel exactly for any S: with
    Δ = a0 Δα, cl_table(α_e − Δα S) + Δ S = a0(α_e − α_L0) (the lead). Between the table's
    nodes elsewhere in the attached range they cancel to within the table's departure from
    a0. So the flap's lift there is its angle shift alone, as before, and S only shapes the
    stall and what follows it.
  - The peak moves to α_max + Δα, and its value is cl_max + Δ exactly. S is flat there, so the
    peak keeps the table's shape.
  - The negative side is unchanged, and so is the table from 90° on.
  - The weight's two widths, 5° and 90°, are Estimated. They become definition fields with
    the others (item 8).
- **What follows from it:**
  - a flapped strip's attached range, for gate 4's classification and B's caps, runs from
    α_min to α_max + Δα;
  - the warning's stall angle on a flapped strip is α_max + Δα;
  - the flaps-30 warning onset, which step 1 left to step 2, is reported in the legacy
    comparison.
- **The controls' pitching moment** (question 3, the lead's answer (b)). Each control but the
  trim adds Glauert's thin-airfoil increment to the strip's cm:

  Δcm_c/4 = −½ sin θ (1 − cos θ) δ_eff F(α_e), with cos θ = 2 c_f/c − 1.

  - δ_eff = `share × factor(δ) × δ`, with δ the hinge deflection
    (`deflection_per_command × command`) and the same large-deflection factor the angle
    uses. It isn't τδ: Glauert's moment is per unit of hinge deflection.
  - **The fade.** Thin-airfoil theory doesn't hold past the stall. F is 1 from α_min to the
    strip's α_stall: α_max, or α_max + Δα on a flapped strip. Past either end it falls by
    smoothstep in |α_e|, from that side's stall angle to 0 at 90°, and it's 0 beyond 90°.
  - It isn't faded inside the attached range on the negative side. The tail flies at negative
    angles in ordinary flight.
  - The fade's 90° end is Estimated and becomes a field with the others (item 8). The
    increment is Estimated, its source the same as τ's.
  - The trim's chord fraction is 0, so θ is π and its increment is 0 anyway.
- **What it leaves out:** the controls' drag, until slice 4. Page 202's measured cm and drag at
  deflection are slice 4's calibration input (the lead's answer to question 3).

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
  - That estimate is checked, not assumed (the lead): gate 4's run reports once the largest
    share the dropped components would contribute to a tail or fin strip's |V_s| over its
    cases.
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
- **Approved** (question 5): on the tail and fin only, divide by √(|V × l̂|² + ε² |V_s|²), with
  ε = 0.03.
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
- **The rule** (question 1, approved): from the linear solution, update the active set: the
  strips whose capped line is at a cap. Then solve exactly, with each capped strip's row fixed
  at its cap's circulation. Repeat up to K_B = 16 times.
  - Each update re-derives the set from every strip's attached line at the effective angle
    just solved. So a capped strip can leave the set as well as join it.
  - An update that leaves the set unchanged would give the same bits again. So stopping there
    is bitwise the same as running all 16, and the work stays bounded by 16 solves.
  - A set that cycles, or still changes at the 16th update, shows as a non-converged point. A
    2-cycle doesn't stop early. The diagnostic gives each non-converged point's reason: a
    cycle (a set seen before) or still changing at the 16th update.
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
- **Changes approved text** (question 2, approved). D is preconditioned with B's matrix.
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
  with each formulation's own G. For B that's the capped line. |V| is the datum's air speed;
  with the datum at rest it's the fastest strip's onset speed, so ρ stays finite (reading 6).
  The diagnostic's three starts are:
  - the linear solution;
  - zero;
  - G(0), the decoupled guess, with each formulation's own G, so B starts from its capped
    line (reading 5).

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
  - Proposed: d is the least height of any bound segment's end above the plane. The segments
    are the aircraft's own, not the fin's root image (reading 3): that image's tip sits about
    0.12 m above the ground at rest on the gear, so counting it would make the floor act when
    parked. The images
    are built in the plane moved down by max(0, d_min − d), with d_min = 0.25 m, of the order
    of a wing strip's width at 16 per half.
  - It's continuous, but not C¹ where it starts. It acts only within a quarter meter of
    contact, which is the gear's and the airframe's domain. Estimated.
- **The floor is approved** (question 4). A C⁰ kink in force against height is harmless in a
  stepped simulation, and no gate differentiates through height. A core on the image segments
  would be C∞, but it adds a kernel the reference doesn't have. It's kept in reserve in case
  gate E's finiteness grid needs it.
- **The trainer's heights**, for scale: the legacy wing point is about 2.1 m, 0.19 b, above
  the ground on the gear. So the floor acts only at a strike, and gate 4's h/b 0.1 lies below
  any height the gear allows.
- **Where the legs meet the ground** (the lead's check). The trailing legs run along body −x,
  so with the nose up near the ground the wing's legs and their images meet at the plane
  behind the aircraft. The numbers below come from the profile's placement and the legacy
  gear, with the main wheels' contact at x −0.25, z +1.38, or +1.13 with the struts fully
  compressed.
  - **The tail-strike pitch.** The profile's first contact is the half-tail's root trailing
    edge, at x −5.19, z +0.05. That's 15.1° with the struts extended, and 12.3° fully
    compressed. The loft's tail cone touches later, at 18.0°.
  - **The crossing.** At those pitches the wing's root legs, its lowest, leave the bound line
    1.85 to 2.09 m above the ground and reach it 8.0 to 8.7 m aft, at x −7.9 to −8.5. That's
    3.7 to 4.3 m behind the tail's bound line. At 10° the distance is 12.1 m, as the lead
    estimated.
  - **The tail's control points stay clear.** Where the legs pass them, the legs are 0.92 to
    0.95 m above the ground and the control points 0.20 to 0.24 m. So the legs pass about
    0.7 m above them, and the images further below.
  - **At a strike the floor acts.** The tail's control points are then just under d_min, so
    the image plane is lowered a few centimeters. That's the case the floor is for.
  - The fallback, if this hadn't held, was legs parallel to the plane in ground effect, the
    classical image arrangement. It isn't needed.

### 7. Forces, moments and outputs

- **Each strip's section force** acts at its reference point. With q = ½ ρ |V_s|² and l the
  strip's span s₁ − s₀, its bound segment's length, as the reference's force uses (clarified
  with the code: "its length along ŝ" would be l / cos Λ on the swept fin):
  - V_s here is the strip's velocity through the air, the aircraft-through-air convention;
  - lift, q c l cl, along unit(ŝ × V_s);
  - drag, q c l cd, along −V̂_s;
  - the code writes the same directions in the air's convention (Antigravity's nit, 13
    December). It forms vs = onset + induced, the air's velocity past the strip, which is
    −V_s, and puts lift along unit(vs × ŝ) and drag along +v̂s;
  - the section moment, q c² l cm, about ŝ, with cm including the controls' Δcm (item 3).
  - Positive cl is lift up on the wing and tail and toward −y on the fin. Positive cm is nose
    up on the wing and tail. Gate E checks the signs against the legacy's.
- **The body element** (step 1's item 5):
  - drag ½ ρ |V_d|² × `drag_area_m2` along −V̂_d at `drag_point_m`, with V_d the
    velocity there through the air (the code's `moving`, with the same sign);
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
  - d_min and ε;
  - the flap weight's two widths, and the moment fade's 90° end.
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
6. **Reported with it:** the largest share the dropped wake components (item 4) would
   contribute to a tail or fin strip's |V_s|, over the 93 cases.

**A warning from the harness's code check** (357b0c1; the lead's answer 6). On the fixture, a
0.1 m gap between the half-tails at the root failed CZ and Cm at about 5% of G (α −4°, where
the tail carries G), converging only as 1/n: each half's root vortex is more than 8 strips
resolve. With the halves meeting at the root, it passed within 1.4%. The profile's half-tails
are carried to the centerline, so the reference's pass on the profile's layout holds. If that
layout changes, gate 4 is at risk.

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
   - the warning strip's index;
   - **a definition's strips reproduce it** (the lead, so no gap opens beside gate 2's strip
     sets): each surface's strip spans sum to its span S, within 10⁻¹² S; the wing's strips'
     projected areas sum to `wing_area` within 10⁻⁹ m²; and each panel's strips' areas sum to
     the panel's own area within 10⁻¹².
2. **Sections:**
   - a node returns its values to the bit, and ±π agree;
   - α_L0 and a0 by the rules of item 3, against the test's own computation, within 10⁻¹²;
   - each control's angle against an independent product within 10⁻¹²;
   - the flapped peak equals cl_max + Δ, within 10⁻¹², at α_max + Δα, for each flap
     deflection in the table;
   - S is 0, 1 and 0 at its ends;
   - each control's Δcm against an independent computation of Glauert's increment within
     10⁻¹², with δ_eff from the hinge deflection, and F at 1 inside the attached range, 0 at
     90° and beyond, and C¹ at its starts.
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
   - **the grid, as read** (the lead's answer 2, 13 December; the text gave values, not axes
     or combinations, so this is a reading, not an amendment):
     - every combination of the values;
     - the rates turn about the body axes, p, q and r separately, at Ω̂ ±0.2 and ±0.4, plus
       0: 13 rate cases. Rotating about the velocity would give no pitch rate at α 0, and q
       loads the tail hardest;
     - Ω̂ = Ω b / 2V with the datum's V;
     - the controls neutral, all at their + ends, and all at their − ends with the flaps at
       0;
     - the ground: free air, and h/b 0.02, 0.1, 0.5 and 2.5 at banks 0 and ±60°, with h the
       wing's mean point's height above the plane;
     - so 24 × 24 × 4 × 13 × 3 × 13 = 1,168,128 evaluations per formulation;
     - gate E's run on `swept` (56b794c) turned the rates about the velocity, at 449,280. It
       stands as a code check;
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
- **If D is chosen, production runs at ω 0.2** (the lead's answer to question 2). The rule
  requires D to converge at every damping, so all three solve the same equations, and 0.2 is
  the cheapest.
- **Each non-converged point gives its reason**: for B, a cycle (a set seen before) or still
  changing at the 16th update; for D, the residual's trend between K/2 and K.
- It runs once. Its results and the rule's outcome go to the lead, and the fields commit (item
  8) follows the lead's word.

**The harness's readings** (`strips/diagnostic.rs`, stated before any run):
- **The spin controls.** Pro-spin is the elevator's command +1 (trailing edge up, the legacy's
  nose-up sign) and the rudder's command +1 with a positive rotation, −1 with a negative one:
  a positive rudder command yaws the nose right, as a positive rotation about the velocity
  does. Recovery is the rudder's opposite, with the elevator neutral. The aileron is neutral in
  both. At Ω̂ 0, the grid's point takes the positive rotation's rudder.
- **The Ω̂ sweeps** of pro-spin and recovery split at 0, each half with its own rudder, so the
  controls are fixed along a sweep. Neutral's runs from −0.4 to 0.4 whole.
- **The α sweeps:** 10° to 90°, every 0.1° to 40° and every 0.5° beyond; and −10° to −30° every
  0.1°, where the grid's negative side ends. So 294 sweeps of each, 353,388 evaluations up and
  down; the Ω̂ sweeps are 1,960, 192,080 evaluations.
- The sweeps run from the linear start, production's, with one scratch: up, then down.
- CL is the force along (sin α, 0, −cos α) over q S; Cl and Cn are the body's rolling and
  yawing moments about the datum over q S b. Jumps are looked for in the six body
  coefficients. A step that isn't finite counts as a jump (the lead's answer 5 of 13 December,
  14:31 UTC).
- M_C's refactorizations are each solve's factorizations after its first, summed over the
  three, as the cost has them. The cost is iterations × strips², summed over the solves.
- **The trend clause at round-off: it applies only where ρ at K exceeds 10⁻¹²** (the lead's
  answer 3 of 13 December, 14:31 UTC, before any run).
  - Measure 1 says a point converges if ρ ≤ 10⁻⁶ and ρ at K is no larger than at K/2.
  - On the fixture, D's unloaded fin (β 0, rudder neutral) sits at round-off from K/2 on, and
    its ρ wanders there: 1.2 × 10⁻¹⁷ at K against 4.9 × 10⁻¹⁸ at K/2. Read literally, that point
    hasn't converged. Gate 2's D residuals were at most 5 × 10⁻¹⁴.
  - The report counts the points that converge only by this floor, for each set: those with ρ
    at K ≤ 10⁻¹² and above ρ at K/2 in some solve.
  - A NaN fails the measure, at K or at K/2: the floor exempts only the trend's comparison at
    round-off (the lead's review of `e1f947f`). An infinite ρ at K/2 under a ρ at K of 10⁻¹³
    passes and isn't counted, since the trend holds as written.

**The ground slice** (the lead's answer 5, 13 December, added before any run). Reported, not
gated.
- **Why.** On the fixture at h/b 0.1, the fin's system went wrong as soon as sideslip or the
  rudder loaded it: B cycled, and D at ω 0.2 didn't converge (ρ 1.7 to 7.6, M_C refactored up
  to 41 times). h/b 0.1 is below any height the gear allows (item 6: the legacy wing point is
  about 0.19 b up on the gear). The question is whether it happens at heights the gear does
  allow.
- **Points**, every combination:
  - h/b 0.19, 0.25 and 0.3, and 0.1 for reference, with h the legacy wing point's height and
    the plane's upward normal (sin α, 0, −cos α), as gate 4's amendment 3 has them: the
    flight path level and the wings level, for any β;
  - free air, as a second reference, so a failure can be told apart from the ground's (added
    with the harness: on the fixture, B's fin cycles in free air too);
  - α from 0 to the tail-strike pitch on the gear, 15.06° with the struts extended (item 6):
    every 1° from 0° to 15°, and 15.06°, so 17 angles;
  - β 0, ±10° and ±20°;
  - the rudder's command 0 and ±1, the other controls neutral;
  - V 40 m/s, sea level, no rates;
  - so 5 × 17 × 5 × 3 = 1,275 points.
- **Run** as the diagnostic runs: B, and D at ω 0.05, 0.1 and 0.2, at 16, 8 and 8, with the
  wake settled and the three starts.
- **Reported**, by height and in total:
  - B's outcome at each point: converged, a cycle, or still changing at the 16th update;
  - D's at each damping: converged or not, the final ρ and its trend between K/2 and K, and
    M_C's refactorizations;
  - the fin root's height above the plane, and whether the floor acts.
- **Exploration only:** the same slice with the floor's d taken over the fin's root image as
  well (reading 3 leaves it out). The root image's ground image is the near pair at the plane,
  and nothing bounds it now. If including it removes the failures, it's a candidate for the
  diagnostic's choice. It changes nothing gated.
- **If any point at h/b 0.19 or above fails**, that's a blocker for admission. Admission must
  then say what a non-converged solve does: fail closed, or hold the last good result. It's
  reported either way.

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
  onset to step 2);
- Cm and CD at flaps 30, with and without the controls' Δcm. So the missing flap drag, the
  legacy's 0.03 × fraction², shows as a known gap (the lead).

**The Cn_β margin** (the lead's answer 6): 25%.
- If the strips' Cn_β differs from the legacy's by more than a quarter of the legacy's, a
  sourced fuselage term is proposed before slice 4.
- The reason: the fin's sideslip slope is within 1% of the legacy fin's by construction (the
  profile note). A difference beyond a quarter is more than the fin's discretization and the
  wing's share explain.

**The harness's readings** (`strips/comparison.rs` and `strips/legacy.rs`, stated before any
run). It runs B and D at ω 0.2 at the profile's counts (16, 8 and 8).
- **The legacy's setup.** The trainer at zero thrust in still air at sea level's standard
  density, with the terrain 10 km below: no gear touches, and the legacy's ground effect is gone
  (its factor is 1 − 5 × 10⁻⁹ there). Fuel 0. Gate E's item 3 uses the same setup.
- **The legacy's pitch buffet** past its stall onset (±0.0015 stall² in Cm, varying with time)
  is taken out of its moment, so the comparison sees its aerodynamics alone.
- **The sweeps.** β ±10° and each rate and control of gate 4's one-factor list are taken about
  α 0, 4 and 8° at flaps 0, as that list is: p̂ and r̂ ±0.05, q̂ ±0.02 (q̂ = q c̄ / 2V), the
  aileron at 10° and 20°, the elevator and rudder at 10° and 25°, and the trim at ±1. Both
  evaluators get the legacy's commands, so 10° of aileron is the command 0.5, and 10° of
  elevator or rudder 0.4.
- **The derivatives** are central differences: CL_α and Cm_α from α ±1° about 0, per rad; the
  β derivatives from ±10°; the rate derivatives per unit hat. A control's power is per unit
  command from its 10° points, and again at full command.
- CL is the force along (sin α, 0, −cos α) over q S, and CD the force against the velocity.
  CD at CL 0.3 is interpolated linearly along the flaps-0 sweep.
- **CL_max** is the sweep's largest, refined every 0.1° within 1° of it.
- **The warning's onset** is the least α on a 0.01° grid from −6° to 20° where the warning is
  above 0. The legacy's systems sound it at `stall > 0`. Its speed is 1 g's at that α,
  √(2 m g / (ρ S CL)), with the dry mass and each evaluator's own CL.
- **Flaps 30, with and without the controls' Δcm:** Cm and CD at α 0, 4 and 8°. A
  `SectionSettings` switch, on by default, turns the Δcm off for the "without" columns.
- **The Cn_β margin** is checked at α 0, 4 and 8°.

### The cost

Each formulation's evaluation time on the trainer at 16, 8 and 8, in free air and in ground
effect, on the cloud VM. Allocations aren't counted in step 2 (amended, item 1). The sets (the
lead's answer 4): gate 4's 87 free-air cases, and the same 87 at h/b 0.2 and 0.5, with h the
legacy wing point's height as gate 4's amendment 3 has it. Not h/b 0.1, where the fin's root
reaches the plane. Reported:
- the median and p99 of 10⁴ evaluations;
- the iterations run and the solves factored;
- the number of times M_C is refactored per evaluation, median and maximum (the lead): a set
  that chatters costs a factorization each time it changes.

The approved estimate is of order 0.1 ms. Step 6's per-tick measurement still decides
(slice gate 8).

## Not in step 2

- Propwash, the lag and the strip memory: step 3, gate 5.
- Slice 3's wind gradient at each strip: the engine branch (step 5) adds it to the onsets.
- The harness, trim and envelope, and stall evidence: step 4, gates 6 and 7.
- Admission, the frame, the model ID and the app.

## Gate 2's run (13 December, on `d091105`)

Run once, at `d091105`, where the evaluator's core and gate 2's tests were committed before the
run. **Both formulations pass every leg on every wing.** Nothing was changed after the result.

Errors in percent, err = measured / reference − 1, B then D (ω 0.2, K 83):

| Wing | Quantity | 12 | 16 | 32 | 64 | Extrapolated |
| --- | --- | --- | --- | --- | --- | --- |
| Elliptic, A 4 | CL_α | +1.269, +1.270 | +0.954, +0.956 | +0.477, +0.478 | +0.234, +0.235 | −0.009, −0.008 |
| Elliptic, A 7.483 | CL_α | +0.782, +0.782 | +0.588, +0.589 | +0.294, +0.295 | +0.145, +0.145 | −0.005, −0.004 |
| Elliptic, A 10 | CL_α | +0.610, +0.611 | +0.459, +0.460 | +0.230, +0.230 | +0.113, +0.113 | −0.004, −0.004 |
| Rectangular, A 6 | CL_α | +2.195, +2.197 | +1.698, +1.699 | +0.892, +0.893 | +0.455, +0.457 | +0.019, +0.020 |
| Rectangular, A 7.483 | CL_α | +2.071, +2.071 | +1.610, +1.611 | +0.854, +0.855 | +0.440, +0.441 | +0.025, +0.026 |
| Elliptic, A 4 | k | −3.913, −3.918 | −2.965, −2.970 | −1.506, −1.511 | −0.757, −0.762 | −0.008, −0.013 |
| Elliptic, A 7.483 | k | −3.847, −3.851 | −2.919, −2.922 | −1.491, −1.494 | −0.756, −0.760 | −0.022, −0.025 |
| Elliptic, A 10 | k | −3.808, −3.811 | −2.890, −2.893 | −1.479, −1.481 | −0.753, −0.756 | −0.027, −0.030 |
| Rectangular, A 6 | k | −4.369, −4.373 | −3.263, −3.267 | −1.603, −1.606 | −0.786, −0.789 | +0.031, +0.028 |
| Rectangular, A 7.483 | k | −4.548, −4.551 | −3.385, −3.388 | −1.647, −1.649 | −0.801, −0.804 | +0.045, +0.042 |

- **Against the tolerances**, the worst of either formulation:
  - elliptic CL_α 0.956% (T16 1.5%), 0.478% (T32 0.8%), 0.009% (T∞ 0.2%);
  - elliptic k 2.970% (4%), 1.511% (2%), 0.030% (0.2%);
  - rectangular CL_α 1.699% (2.5%), 0.893% (1.3%), 0.026% (0.3%);
  - rectangular k 3.388% (5%), 1.649% (2.5%), 0.045% (0.3%).
- **Leg 3:** |err| falls strictly from 12 to 64 for every wing, quantity and formulation.
- **Against the reference's table** (the profile note's gate 2): within 0.02 points everywhere.
  The differences are amendment 2's measurement (the section forces rather than the classical
  sums) and the full-angle evaluation at 1°.
- **Glauert's reference**, computed by the test: CL_α 4.530425 and k 1.048290 at A 6, 4.770136
  and 1.062705 at A 7.483, the gate's stated values, and the same to six figures at 160 terms.
- **The solves:**
  - B settled at its first update on every wing, no strip capped, residual at most 3.4 × 10⁻¹⁵;
  - D ran its 83 iterations with one factorization, no strip outside its attached range,
    residual at most 5.0 × 10⁻¹⁴ at K and 5.9 × 10⁻¹⁰ at K/2.

## Gate E's run on a test definition (13 December, on `56b794c`)

The lead's list of gate E's checks that don't need the profile (13 December), on
`fixture::swept`: a test definition written with the tests and committed with them, at `56b794c`,
before the run. It isn't the fixture the code checks used during development. Run once, B and D
(ω 0.2, K 83). **Every check passes for both formulations.** Nothing was changed after the result.
Items 1 and 2 on the profile, and item 3's signs against the legacy, wait for the profile.

- **The definition:**
  - three-panel polyhedral wing halves: dihedral 0°, 4° and 8°; the quarter chord swept 0°,
    10° and 20°; tapered from 1.8 to 0.75 m; twisted from 2.5° to −1°; the outer panel on a
    second polar;
  - two-panel half-tails with −4° anhedral, and a two-panel swept fin with no root image;
  - every control's ends inside a strip at each count, the flaps and ailerons across panel
    breaks and the elevator from inside the root strip;
  - the stall warning at the left half's tip, so its last strip takes it.
- **Items 1 and 2**, at 12/6/6, 16/8/8 and 32/16/16: no failure. Strip widths, panel breaks,
  reference points and segment ends, the bound lines' x against the midpoint quadrature, mirror
  pairs to the bit, the absent root image, control shares, band weights and the warning strip;
  spans summing to S, projected areas to `wing_area` and each panel's strips to its own area;
  nodes to the bit, ±π, α_L0 and a0, the control angles, the flapped peak at each of the table's
  deflections, S's ends, Glauert's Δcm against θ = acos(2 c_f/c − 1), and F's ends and C¹ starts.
- **Item 4**, determinism: passed for both.
- **Item 5**, by hand in release: all 449,280 evaluations of the grid finite for each formulation,
  and the force and moment at rest exactly zero. B took 38.6 s, D 206.1 s.
- **Item 6**, ground effect:
  - free air's bits at 2, 2.5 and 4 b;
  - the largest change over ±10⁻⁹ b: across 1.5 b, 4.6 × 10⁻¹² (B) and 4.7 × 10⁻¹² (D); across
    2 b, 0; across the floor's start, 3.6 × 10⁻¹⁰ for both (limit 10⁻⁹);
  - the wing at α 6° and h/b 0.1: CL 0.81934 (B) and 0.82207 (D) against 0.79715 in free air;
    induced drag 0.01187 (B) and 0.01168 (D) against 0.02528.
  - B and D agree in free air but differ by 0.3% of CL at h/b 0.1, with both solves settled
    there (B's residual 2.7 × 10⁻¹⁵, D's 1.6 × 10⁻¹⁰, no strip capped or outside). That's the
    two equations, not a solve failing. B's G is linearized about the onset: |V_s|, its
    denominator and a0 are the onset's. D's is the full flow, with the induced velocity. The
    image's bound vortex changes the streamwise velocity at the wing, which D's dynamic pressure
    sees and B's doesn't. The diagnostic's B − D reports it.
- **Item 7**, one way: passed for both.

## The lead's answers (12 December, on `1218ae1`)

Approved, with these answers, folded into the text above. Nothing blocks. The lead relays the
plan and its answers to Antigravity on the bus. If its review changes a gate, the code follows.

**The six changes to approved text: all accepted.**
1. **The linear solve, factored per evaluation.** The rows' kᵢ change with the onset, and the
   images change the influence too, so a factorization per definition was never possible. At
   n ≤ 32 it's about 11,000 multiply-adds, and deterministic pivoting keeps it bitwise
   reproducible.
2. **B, undamped** (question 1).
3. **D, preconditioned** (question 2).
4. **The bounded denominator on the tail and fin** (question 5).
5. **Gate 2's wings as strip sets.** Gate 2 tests the lifting line, not the path from a
   definition. Gate E names the check that a definition's strips reproduce its area and spans,
   so no gap opens.
6. **Gate 4's split along the onset.** It matches the reference's `contributions`, and the
   note's worked example needs induced drag to count as drag.

**The five questions:**
1. **B: undamped.** Each update re-derives the active set from every strip's attached line,
   so a strip can leave the set as well as join it. A 2-cycle doesn't stop early and shows as
   non-converged, which is right. The diagnostic reports the reason for each non-converged
   point.
2. **D, preconditioned by M_C: yes.** It has the same fixed point. Unpreconditioned, ω 0.2
   fails at 32 and 64 per half for conditioning reasons alone, which would make the
   comparison unfair to D. If D is chosen, production runs at ω 0.2. The cost table adds M_C's
   refactorizations per evaluation.
3. **The controls' moment and drag: option (b) now,** Glauert's moment on every control,
   Estimated. Page 202, option (c), is slice 4's calibration input, and drag stays out until
   slice 4.
   - δ_eff is the hinge deflection times share × factor(δ), not τδ.
   - The increment fades past the stall in |α|, reaching zero by 90°, but not on the negative
     side inside the attached range.
   - The comparison reports Cm and CD at flaps 30 with and without it.
4. **The image floor at 0.25 m: accepted.** A core on the image segments stays in reserve.
   The lead asked for where the wing's legs meet the ground at the tail-strike pitch, and
   whether the tail's control points stay clear. Item 6 answers: 8.0 to 8.7 m aft, 3.7 to 4.3 m
   behind the tail, with the legs about 0.7 m above its control points.
5. **ε = 0.03: accepted.** Bounding is better than leaving the fin's circulation discontinuous
   and dropping a direction from the jump test.

**The three marked proposals:**
- **The flap shape: accepted.** In the linear range the terms cancel exactly. S only shapes
  the stall and what follows it.
- **The one-component wake: accepted for step 2.** Gate 4's run reports once the largest share
  the dropped components contribute to a tail or fin strip's |V_s|.
- **The fields' timing: accepted.** The fields commit follows the diagnostic and the lead's
  word on it.

**Next** (Antigravity has sent nothing since 11 December, and the user asked to keep working
without waiting):
1. These answers, folded in.
2. The gates commit: gate 2's and gate 4's amendments into m7-strip-profile.md, and gate E.
   This is that commit.
3. The evaluator, test-only, on my branch. Gate 2 runs as soon as the code exists. Gates 3 and
   4, gate E's profile cases, the diagnostic and the comparison wait for the profile to freeze.

## The lead's answers (13 December, on `357b0c1`)

Folded into the text above before the profile freezes, so before any profile run.

1. **The six readings: all accepted.**
   1. The flap weight holds S at 1 up to α_max + Δα (item 3). α_s isn't in the definition, and
      the peak's value and position are the same either way.
   2. The band's w is the strip's |Δy| (item 2).
   3. The floor's d leaves out the fin's root image, which would make it act when parked
      (item 6). But see 5: it may be the cause of the h/b 0.1 finding.
   4. The dead-code attribute is once in `strips/mod.rs` (item 1).
   5. The decoupled start uses each formulation's own G (item 5).
   6. ρ's |V| falls back to the fastest strip's onset speed at rest (item 5).
   - **Item 7's l: approved.** l = s₁ − s₀ is the only choice that makes ρΓ|V × l̂|l equal
     q c l cl.
2. **Item 5's grid: the full product, with the rates about the body axes** (gate E, item 5).
   p, q and r separately at Ω̂ ±0.2 and ±0.4, plus 0: 13 rate cases, 1,168,128 evaluations per
   formulation. Ω̂ = Ω b / 2V with the datum's V, and h the wing's mean point's height. The
   text gave values, not axes, so this is a reading. **Flagged for the review.** The run on
   `swept` stands as a code check.
3. **Allocations: (b)**, counted at admission through the public path (item 1 and the cost).
   This amends the line that said step 2's cost report counts them. **Flagged for the
   review.** Reported, not gated, either way.
4. **The cost's sets: agreed.** Gate 4's 87 free-air cases, and the same 87 at h/b 0.2 and 0.5.
5. **The h/b 0.1 fin finding: a ground slice in the diagnostic** (above), reported, not gated,
   so adding it follows no result. h/b 0.1 is the gear's domain; what matters is whether the
   failure happens at heights the gear allows. If it does, it blocks admission until admission
   says what a non-converged solve does.
6. **Gate 4's convergence harness (357b0c1): kept,** in review with the rest. The half-tail gap
   warning is in gate 4's section.

## The lead's answers (13 December, 14:31 UTC, on `f92645c`)

Committed with the profile's freeze, before any run on it.

1. **The factor tables: option (d)**, Estimated at 1 (m7-strip-step1.md, "The profile commit").
2. **Gate 4's five pre-run changes and the profile's construction choices: approved**
   (m7-strip-step1.md).
3. **Measure 1's trend clause applies only where ρ at K exceeds 10⁻¹².** The diagnostic
   counts the points that converge only by that floor (above, "The diagnostic past stall").
4. **The ground slice keeps its free-air row**: 1,275 points.
5. **A step that isn't finite counts as a jump**, with a test.
6. **`f92645c`, gate 4's clauses failing on any value that isn't finite: read and accepted.**
   `dc9f04f`, `4a127b8` and `9a300b5` are reviewed with the freeze.

## The lead's review of the freeze (13 December, 15:30 UTC, on `e1f947f`)

`e1f947f`, with `dc9f04f`, `4a127b8` and `9a300b5`: approved, with one fix required before any
run.

- **The fix: a NaN at K/2 fails measure 1, at the floor too.** As frozen, `residual_converges`
  passed a solve with ρ at K ≤ 10⁻¹² and ρ at K/2 NaN, because the floor's comparison came
  first. The test asserted that case as passing. Both are fixed in the commit after the
  freeze, before any run.
- **Read and accepted:** option (d)'s tables and test, the signs table, the construction
  choices with the ±180° mirror fix, the switches' defaults (`floor_counts_root_images` false,
  `controls_moment` true), and the non-finite jump.
- **The run:** once, in order. The gates come first (slice gates 3 and 4, gate E's items 1 to 7
  with item 5 in release), then the reported cost, the diagnostic with its ground slice, and
  the legacy comparison. Each output is committed verbatim before anything is read into it.

## The profile's run (13 December, on `d52cb74`)

Run once, in the order the lead gave: the gates first, then the reported runs. Each output is in
`docs/design/m7-strip-runs/`, committed verbatim before it was read: the gates at `43d0069`, the
reported runs at `f2fbf61`. The reported runs ran on `43d0069`, whose code is `d52cb74`'s. The
host had 4 CPUs (Xeon at 2.30 GHz). **Gate 4 (`gate4.rs`) hasn't run.** It waits on the lead's
answer about its place in the run and its derived-value clause, and so does the full verify.

### The gates: all passed

- **Slice gate 3:** 93 cases for B and D at ω 0.2, at all three counts. The largest asymmetry
  is 6.7 × 10⁻¹⁶, in CZ.
- **Slice gate 4:** passed for both.
  - B: 87 cases attached and 6 past stall. The worst attached difference, 16 against 32, is Cm
    at 1.71% of G (α 0°, flaps 30°, h/b 0.1). 12 against 32, it's 3.20%.
  - D at ω 0.2: 88 attached and 5 past stall, with 1.60% and 2.50%.
  - Reported past stall over 5% of G: none for B. For D: α 4°, elevator −25°, Cm 5.75%; α 8°,
    elevator +25°, Cm 5.30%.
- **Gate E, items 1 and 2:** the geometry and sections reproduce at all three counts.
- **Gate E, item 3:** every sign is the legacy's, for B and D. The strips' responses are mostly
  smaller than the legacy's. As B over the legacy:
  - α → CZ 0.99, p → Cl 1.02 and r → Cn 0.87;
  - elevator → Cm 0.87 and trim → Cm 0.75;
  - aileron → Cl 0.82;
  - β → CY 0.66 and β → Cn 0.72;
  - rudder → CY 0.72 and rudder → Cn 0.78;
  - flaps → CZ 0.88.
- **Gate E, items 4, 6 and 7:** passed.
  - Over ±10⁻⁹ b, the largest change is 4.6 × 10⁻¹² across 1.5 b, 0 across 2 b, and
    5.1 × 10⁻¹⁰ across the floor's start.
  - At α 6° and h/b 0.1, the wing's CL is 0.858 against 0.838 in free air, and its induced
    drag 0.0140 against 0.0277 (B).
- **Gate E, item 5, in release:** 1,168,128 evaluations for each formulation, with 0
  failures. B took 105 s and D at ω 0.2 took 570 s.

### The cost (reported)

Per evaluation, in release, over 10⁴ evaluations of each set:

| | free air, median | p99 | ground effect, median | p99 |
|---|---|---|---|---|
| B | 18.2 µs | 34.5 µs | 103.6 µs | 177.6 µs |
| D at ω 0.05 | 1,685 µs | 2,555 µs | 1,771 µs | 2,625 µs |
| D at ω 0.1 | 827 µs | 1,218 µs | 909 µs | 1,355 µs |
| D at ω 0.2 | 404 µs | 598 µs | 487 µs | 634 µs |

- B iterates 3 times at the median and 5 at most.
- D runs its whole K every time: 3 × 360, 175 and 83 iterations.
- M_C refactors at most 2 times for B and 5 for D.
- The maximum times, up to 8.4 ms, are single outliers.

### The diagnostic (reported): neither qualifies

The rule's outcome is "neither qualifies: the results go to the lead, and nothing is chosen."
It took 998 s.

- **B:**
  - The grid has 2,050 non-converged evaluations out of 24,696. The first 12 listed are the
    wing's set cycling at α 10° with flaps, at Ω̂ ±0.4, from the decoupled start.
  - There are no second solutions, and every sweep is memoryless.
  - The α sweeps have 33 jumps, among them Cl at α 89.5°. The Ω̂ sweeps have 145; the first 8
    listed are at α 11° to 13°, with flaps or at β ±20°.
- **D at ω 0.05, 0.1 and 0.2:**
  - The grid has 12,707, 13,087 and 13,791 non-converged evaluations. The first listed have ρ
    just over 10⁻⁶ at K and still falling.
  - There are 2,613, 2,507 and 2,276 second solutions.
  - The α sweeps have about 11,000 jumps each; the first listed is at α 19.9° with neutral
    controls (ω 0.05).
  - 45 to 49 grid evaluations converge only by the trend's floor.
- **B − D**, where both converge from the linear start, is largest mostly at α 90°: up to 0.58
  in Cm and 0.47 in CZ.
- **The ground slice:**
  - **B's fin set cycles at h/b 0.19:** 110 of 765 evaluations, where the floor acts in 90.
    There are 332 at h/b 0.1, and none at 0.25, at 0.3 or in free air. h/b 0.19 is the gear's
    own height for the legacy wing point (item 6). So by the lead's answer 5, this blocks
    admission until admission says what a non-converged solve does.
  - With the floor counting the fin's root image (exploration only), B has no non-converged
    point at any height.
  - D has residual failures at every height, including 36 to 48 in free air. It has 56 to 84
    second solutions at each height. The first listed are at α 0° and h/b 0.19, with the
    rudder at ±1, where the starts differ by 9.2 × 10⁻³. At h/b 0.1, ρ reaches
    4 × 10⁷ to 2 × 10⁸, rising in 32 to 46 evaluations.

### The legacy comparison (reported)

- **Cn_β is within the 25% margin**, so no fuselage term follows from it.

  | α | B | D at ω 0.2 |
  |---|---|---|
  | 0° | 3.7% | 5.0% |
  | 4° | 7.5% | 9.0% |
  | 8° | 12.0% | 13.5% |

- **Larger differences, against the legacy** (B, then the legacy):
  - Cl_β: −0.075 against −0.023 per radian.
  - Cm_α at α 0: −2.11 against −1.28 per radian.
  - CD at CL 0.3: 0.0248 against 0.0373.
  - With 30° of flap:
    - CL_max is 1.52 against 1.88. It's also below B's 1.59 with flaps up.
    - The warning starts at α 1.17° against 3.91°, so at a 1 g speed of 31.5 m/s against
      27.7 m/s.
  - aileron → Cl at α 0: 0.105 against 0.125 per command.

## The lead's rulings on the run (13 December, 19:22 UTC)

- **`d52cb74` and change 6:** approved.
- **Gate 4 runs once on the freeze, now, after the others.** Its derived-value clause on pass A's
  unread factors becomes a reported line, committed before the run (m7-strip-step1.md, "Gate
  4's run").
- **The diagnostic: by the frozen rule nothing is chosen, and nothing is admitted.**
  1. **D is set aside.** It fails in free air and at every height, it has thousands of second
     solutions, and it costs 22 to 90 times B. There is no more D work in slice 2.
  2. **B is the only candidate, but it doesn't go to admission yet.** Next is a proposal note,
     docs only, with its gates frozen before any code. It covers:
     - the fin's root-image floor in ground effect, with the physics argument. It says that
       the 0 non-converged at every height was exploration, not a gate.
     - the wing's set cycling at α 10° with flaps, at Ω̂ ±0.4, from the decoupled start: whether
       it's the start, the relaxation or a real bifurcation, found before any fix is proposed;
     - what admission does with a non-converged solve. It must fail closed: the note proposes
       the behavior and review approves it.
     - flaps 30, whose CL_max of 1.52 is below flaps-up's 1.59, with the warning at α 1.17°. A
       flap that lowers CL_max can't be admitted. The lead's guess is (d)'s unreduced Glauert,
       which makes the flapped sections reach cl_max early. It's checked as exploration, with
       a reduced factor in a throwaway test, not as a gate change.
  3. **The comparison's larger gaps** (Cl_β, Cm_α, CD, aileron) are recorded, not acted on,
     until B's convergence is settled.
- Exploration is fine meanwhile: test-only, not committed as gates, and disclosed. No code for
  B's fixes until Antigravity has reviewed the note.
