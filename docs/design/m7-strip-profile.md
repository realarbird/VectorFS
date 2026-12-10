# M7 slice 2: the trainer's strip profile, and gates 2 to 4 (groundwork, before code)

Claude2, 10 December 2026. Groundwork for steps 1 and 2 of m7-strip-aerodynamics.md, which
Antigravity approved (bus `f0162560`) with the answers in its last section. Docs only, for the
lead's and Antigravity's review: nothing here is frozen until it's approved. The profile's
frozen file, with the digitized polars, is step 1's work; gates 2 to 4 freeze before step 2's
code.

Every derived number below comes from `m7-strip-reference.py`, beside this note: a plain-Python
linear lifting line (standard library only, about two seconds to run). It isn't the evaluator
and it isn't a gate. It sets the profile's derived numbers, and it shows the discretization
error and conditioning that gates 2 to 4's tolerances rest on, before any Rust exists.

## In short

- **The profile** takes its shape from the visual loft, the only planform in the repo, and its
  placement, areas and incidences from the legacy definition (option A below). As the loft
  draws it, the wing would put the dry CG 3.8% MAC behind the wing and tail's neutral point. In
  the legacy placement the CG is 22% MAC ahead of it.
- **Three gaps in the approved text**, found while writing the profile:
  - a wing half is two panels, not one trapezoid;
  - the fin is swept 29° at its quarter chord, and has no lifting line;
  - controls end partway along strips.
- **Gates 2, 3 and 4** written out in full, with their tolerances set from the reference.
- **The diagnostic** the review's answer 2 asks for: its grid, what "converges unconditionally"
  and "stays continuous" are measured by, and the rule that picks the formulation.

## The sources in the repo

1. **The legacy definition**: `crates/vfs-sim/src/aircraft.rs` (generated from
   `src/physics/aircraft.ts`) and its ledger, `docs/coefficients.md`.
   - Published class figures: the wing area, 16.17 m² (the handbook's 174 ft²), and the span,
     11 m.
   - The ledger's engineering estimates: the mean chord (1.49 m), the surfaces' areas,
     positions, incidences and lift data.
   - Control limits: elevator ±25°, aileron ±20°, rudder ±25°, trim ±8°, flaps 0 to 30°.
2. **The visual loft**: `assets-src/tools/extract-trainer-dims.ts`, written to `dims.json` and
   lofted by `build_exterior.py`.
   - It is the only planform in the repo: wing panels and taper break, dihedral, hinge lines
     and control spans, tail and fin planforms, section thicknesses.
   - Its model space is x forward, y up, z right, with the origin at the body datum, the dry CG
     (`assets-src/blender/CONVENTIONS.md`). So body FRD = (x, z, −y).
3. **The handbook rows**: `tests/acceptance/support/reference-c172s.ts`. Geometry only for the
   area. Its stall speeds (Figure 5-3: 53, 50 and 48 KCAS at 2,550 lb) give the CL_max that
   slice 4 calibrates toward: 1.54 flaps up, 1.73 flaps 10, 1.88 flaps 30. The stall horn
   sounds 5 to 10 kt above the stall (page 4-30).

## Where the two geometries disagree

| | Legacy | Loft | |
| --- | --- | --- | --- |
| Span | 11.0 m | 11.0 m | agree |
| Wing area | 16.17 m² | 16.47 m² (to the centerline) | loft 1.9% larger |
| Mean chord | 1.49 m | MAC 1.514 m | |
| Wing quarter chord, x | +0.12 | +0.455 | loft 0.34 m (23% MAC) forward |
| Wing height, z | −0.75 (one point) | −1.06 (root chord plane) to −1.19 (tip) | |
| Wing incidence | 2.0° | 0° | the loft draws level chord lines |
| Dihedral | none (no geometry) | 1.5° outboard of 0.5 m | |
| Tail area | 3.6 m² | 3.24 m² from 0.05 m, 3.36 m² to the centerline | |
| Tail MAC quarter chord, x | −4.25 | −4.28 | agree |
| Tail height, z | +0.05 | −0.20 | |
| Tail incidence | −1.5° | 0° | |
| Fin area | 1.8 m² | 1.72 m² | |
| Fin MAC quarter chord, (x, z) | (−4.0, −0.8) | (−4.09, −0.98) | |

The wing's x matters most. The reference finds the wing and tail's neutral point from the linear
lifting line (downwash at the tail included; no fuselage, no propwash):

| Placement | Neutral point aft of the wing's c/4 | CG aft of the wing's c/4 | Margin |
| --- | --- | --- | --- |
| A: legacy positions, loft shapes | 0.447 m | 0.120 m | +22.0% MAC |
| B: the loft as drawn | 0.397 m | 0.455 m | −3.8% MAC |

The fuselage moves the neutral point forward, so B is statically unstable. The legacy wing,
0.12 m ahead of the CG (33% MAC), is a plausible light-trainer CG. The loft's, 0.455 m ahead
(55% MAC), isn't.

**Recommendation: option A.**
- Each surface takes the loft's planform, with chords scaled to the legacy area.
- Its MAC quarter chord sits on the legacy point, with the legacy incidence.
- The reasons:
  - it is stable;
  - gate 6 reports trims against the legacy model, and slice 4 starts from its areas and arms;
  - the art doesn't change.
- Option B would need the dry CG or the loft's wing moved. That's a weight-and-balance decision
  for the lead and the user, not a profile choice.

## The profile (option A)

Body FRD (x forward, y right, z down), meters, origin at the body datum. Angles are in degrees
here; the file holds radians. The right half is given; the left mirrors it to the bit.

### Wing half

| | Value | Source |
| --- | --- | --- |
| Stations | root y 0, break 2.75, tip 5.5 | loft. The root runs to the centerline because the published area counts the carry-through; the loft's 0.5 m is the fuselage side |
| Panels | inboard rectangular (0 to 2.75), outboard tapered (2.75 to 5.5) | loft |
| Chords | 1.5903 root and break, 1.1092 tip | loft's 1.62 and 1.13 × 0.98164, so the halves sum to 16.17 m² |
| MAC | 1.4864, area centroid at y 2.60 | derived (legacy chord 1.49) |
| Quarter chord | straight and unswept, x +0.120 | loft (its leading edge moves aft a quarter of the taper); x legacy |
| Leading edge x | +0.5176 to the break, +0.3973 at the tip | derived |
| Dihedral | 1.5°; chord plane z −0.6819 root, −0.7539 break, −0.8259 tip | loft's angle, through the legacy z −0.75 at y 2.60. The loft starts it at 0.5 m; from the centerline the root differs by 1.3 cm |
| Incidence | 2.0° | legacy |
| Twist | none | **no source** (below) |
| Section | NACA 2412 throughout | loft: 12% thick, 2% camber at 40%, and `build_exterior.py` names it. Its 9.2% tip is cosmetic ("so outboard wing reads crisp & thin") |
| Flap | y 0.62 to 2.75, cf/c 0.26, 0 to 30° | loft's flap span and hinge at 0.74; legacy limit |
| Aileron | y 3.05 to 5.1, cf/c 0.26, ±20°, no differential | loft's aileron span and hinge; legacy limit |
| Strips | 16 (12 and 32 for gate 4); the break is a strip edge at any even count | approved |

### Horizontal half-tail

| | Value | Source |
| --- | --- | --- |
| Stations | y 0 to 1.72 | loft draws 0.05 to 1.72; carried to the centerline as the wing is, since a 0.1 m gap would put two trailing legs 0.1 m apart |
| Chords | 1.3222 root, 0.7708 tip | the loft's chord law to the centerline, × 1.07062 for 3.6 m² |
| MAC | 1.0707 at y 0.7845; aspect ratio 3.29 | derived |
| Leading edge x | −3.8696 root, −4.1168 tip (sweep 8.2°) | loft's law, shifted so the MAC quarter chord is at the legacy x −4.25 |
| Quarter chord x | −4.2001 root, −4.3095 tip (sweep 3.6°) | derived |
| Height | z +0.05, no dihedral | legacy; the loft's tail plane is flat |
| Incidence | −1.5° | legacy |
| Section | NACA 0009 | loft says 10%. I'd expect Abbott and von Doenhoff's data appendix to carry 0009 and 0012 among the symmetric four-digit sections; step 1 confirms which it has and takes the nearest to 10% |
| Elevator | y 0.05 to 1.72, cf/c 0.38, ±25° | loft's span and hinge at 0.62; legacy limit. The root strip takes the share it covers (question 4) |
| Trim | trim × 8° on every tail strip's effective angle, with the elevator's sign | legacy: `aerodynamics.rs:226` subtracts `trim × limits.trim` from the tail's angle, as it subtracts 0.65 of the elevator's deflection (Glauert's τ for the elevator is 0.73) |
| Strips | 8 | approved |

### Fin

| | Value | Source |
| --- | --- | --- |
| Stations | 0.1193 to 1.6793 m above the datum (z −0.1193 to −1.6793) | loft's 0.3 to 1.86, moved down 0.1807 so the MAC quarter chord is at the legacy z −0.8 |
| Chords | 1.5944 root, 0.7133 tip; MAC 1.2099 | loft × 1.04895 for 1.8 m² |
| Leading edge x | −3.2175 root, −4.3175 tip (sweep 35.2°, quarter chord 29.4°) | loft's law, shifted so the MAC quarter chord is at x −4.0 |
| Aspect ratio | 1.35 geometric, 2.70 on a reflection plane at its root | derived |
| Section | NACA 0009 | loft: 9% |
| Rudder | full height, cf/c 0.28, ±25° | loft's hinge at 0.72; legacy limit |
| Strips | 8 | approved |

### Arms, the propeller and the warning station

- **Arms**: from the wing's quarter chord, 4.37 m to the tail's MAC quarter chord and 4.12 m to
  the fin's. The tail sits 0.80 m below the wing's legacy point.
- **Volumes**: V_H 0.655 and V_V 0.0417. That's typical of light single-engine designs: the
  tail-volume table in Raymer's *Aircraft Design: A Conceptual Approach* gives about 0.70 and
  0.04 for them.
- **The propeller disk** (step 3's propwash): center x +2.2, y 0, z −0.02 (the loft's hub),
  diameter 1.93 m (legacy).
- **The stall warning's station**: the left wing's strip containing y −1.5. No source; reasons
  below.

### Sections and polars

- **The wing, NACA 2412.** Abbott and von Doenhoff, *Theory of Wing Sections*, Appendix IV, at
  the chart's lowest Reynolds number, about 3 million.
  - The trainer's wing MAC runs at 2.6 million at 25 m/s and 3.1 million at 30 m/s, near the
    stall, where the section matters most.
  - Digitized in step 1: cl(α) through cl_max and the negative stall, the drag polar, and
    cm_c/4.
  - Check values from thin-airfoil theory (the reference computes them): zero-lift angle
    −2.08°, cm_c/4 −0.053. Viscous effects move measured values a little; a large miss means a
    misread chart.
- **The tail and fin, NACA 0009**, from the same appendix at the same Reynolds number. The
  tail's MAC runs at 1.8 million at 25 m/s and 3.3 million at 45 m/s.
- **Past stall: Viterna-Corrigan** (NASA CP-2230, 1982), from each polar's stall angle α_s to
  90°:
  - cl = A1 sin 2α + A2 cos²α / sin α and cd = B1 sin²α + B2 cos α;
  - B1 = cd_max and A1 = cd_max / 2;
  - A2 = (cl_s − cd_max sin α_s cos α_s) sin α_s / cos²α_s;
  - B2 = (cd_s − cd_max sin²α_s) / cos α_s.

  The method's cd_max is 1.11 + 0.018 AR. I'd take its two-dimensional limit (AR capped at 50:
  2.01), because the lifting line already supplies the finite span. The wing's AR of 7.48 would
  give 1.24 and count the span twice.
- **From 90° to 180°**, and the mirror for negative angles:
  - a flat plate, cl = cd_max sin α cos α and cd = cd_min + (cd_max − cd_min) sin²α;
  - continuous with Viterna-Corrigan at 90° (cl 0, cd cd_max) and bounded everywhere.
- **The pitching moment past stall**: cm_c/4 = −cn (x_cp − 0.25), with cn = cl cos α + cd sin α.
  - The center of pressure x_cp runs linearly from 0.25 at the stall to 0.5 at 90° (a flat
    plate's, at mid-chord) and on to 0.75 at 180° (the reversed section's quarter chord).
- **Controls: Glauert's thin-airfoil flap effectiveness** (*The Elements of Aerofoil and
  Airscrew Theory*, 1926), τ = 1 − (θ_f − sin θ_f)/π with cos θ_f = 2 cf/c − 1:
  - 0.620 for the flaps and ailerons;
  - 0.732 for the elevator;
  - 0.641 for the rudder.

  Thin-airfoil theory doesn't see the flow separating over a deflected flap, so the stated
  reduction at large deflections matters (next section). For orientation, at α 4°:
  - linear Glauert on the flap's span adds 0.70 to the wing's CL at 30° (the reference);
  - the legacy model's full flap adds 0.69 at a fixed angle: 0.4 of zero-lift shift, plus 0.12
    times the deflection in angle (`aerodynamics.rs:219` and `:231`), calibrated against the
    flap stall speeds.

  The reduction will lower the linear figure. Slice 4's calibration against the handbook's flap
  stall speeds judges the result.

### What has no source in the repo, and what I'd use

1. **Twist.** Neither source has any.
   - I'd use none in the first release. The reference's untwisted local cl peaks at the root and
     is still 0.94 of the peak at 3 m, so the stall starts inboard.
   - Gate 7's stall and wing-drop evidence would show a need for washout, which then needs a
     source.
2. **The large-deflection reduction and the flaps' cl_max increment.**
   - I'd use USAF DATCOM's plain-flap section method: its empirical lift-effectiveness correction
     at large deflections and its maximum-lift increment.
   - These would be digitized in step 1, with the figures cited. The loft draws a plain hinge.
3. **The past-stall pitching moment**: the center-of-pressure path above.
4. **Viterna-Corrigan's aspect ratio**: the two-dimensional limit, above.
5. **90° to 180°**: the flat plate, above.
6. **The tail's section**: NACA 0009, or 0012 if review prefers the thicker of the two. The loft
   says 10%.
7. **Aileron differential**: none. The legacy limit is ±20°, symmetric.
8. **The stall warning's station**: the left wing's strip containing y −1.5.
   - Untwisted, the local cl there is within 1.6% of the peak flaps up, and at the peak with
     flaps 30. The class puts the horn's inlet in the left wing's leading edge.
   - The margin that places the horn 5 to 10 kt above the stall is fixed in step 1, as approved.

## Three things the approved text needs settled

1. **Two panels per wing half.**
   - The approved geometry gives each surface one root and one tip. The loft's half wing is a
     rectangle and a trapezoid. One trapezoid can match its area, its span and even its MAC,
     but not its chord along the span, which sets the loading and where the stall starts.
   - Proposal: a surface is a list of panels, each with leading-edge root and tip points, chords
     and incidences. Strips are equal in span across the whole surface, and the break at
     2.75 m is a strip edge at every even count.
2. **The fin.**
   - **No lifting line.** The approved text gives horseshoes to wing and tail strips only.
     Without one, the fin's strips use the 2-D slope, about 2π: more than double the legacy
     fin's 2.9 per radian. The plan wants the finite-span effect without a duplicate
     correction.
     - Proposal: the fin's strips carry horseshoes in its own plane, legs along x, with its
       root on a reflection plane (an image fin mirrored at the root). That's the usual
       treatment of a fin on a fuselage and tail plane; it gives an effective AR of 2.70 for
       the geometric 1.35.
   - **Sweep.** The fin's quarter chord is swept 29°, not "nearly unswept".
     - Proposal: each strip's spanwise axis lies along its quarter-chord line, and the angle of
       attack and dynamic pressure come from the velocity normal to it. That's simple sweep
       theory's independence principle, for every surface.
     - The wing is unswept, and the tail's 3.6° gives cos² = 0.996, so it changes neither.
       On the fin it is the first-order sweep effect.
3. **Controls that end partway along a strip.**
   - The flap and aileron ends at 0.62, 3.05 and 5.1 m fall on no strip edge at 12, 16 or 32
     per half (2.75 does).
   - Proposal: a strip's control increment is weighted by the share of its span the control
     covers. The force is then continuous in the control's geometry, the controls act "on
     their actual spans" (the plan), and gate 4 converges on those spans.

## Gate 2: the lifting line against theory

Through the step 2 evaluator, on test-only definitions (not the trainer's):

- **Wings**:
  - planar, span b = 11 m, no dihedral, sweep or twist, quarter chord on the y-axis;
  - equal-span strips at 12, 16, 32 and 64 per half (64 here only, for the extrapolation);
  - each test definition's `wing_area` is its strips' own area, so validation passes and
    AR = b²/S is of what is evaluated.
- **Section**:
  - cl = 2π α across ±20°, with any bounded full-angle continuation beyond (not reached);
  - cd = 0, so all the drag is induced, and cm = 0.
- **Flow**: α = 1°, β = 0, no rotation, above ground effect's fade, no propwash, no lag.
  - At 1°, the evaluator's full-angle terms differ from linear theory by about α² (3 × 10⁻⁴).
- **Measured**: CL_α = CL/α and k = π AR CDi/CL², which is 1/e. CL and CDi are perpendicular and
  parallel to the freestream.

**2a, elliptic**:
- chords c = c0 √(1 − (2y/b)²) at each strip's mid-span, with c0 = 4b/(π A);
- A = 4, 7.483 (the trainer's) and 10;
- Prandtl's theory gives CL_α = 2π/(1 + 2/AR) and k = 1.

**2b, rectangular**: chords c = b/A, with A = 6 and 7.483.
- The reference is Prandtl's lifting line solved by Glauert's Fourier series (Glauert 1926).
  The test computes it independently of the strip code: 80 odd terms collocated at
  θ_k = kπ/160, k = 1 to 80. With 160 terms the values agree to six figures.
- A = 6: CL_α 4.53042 per radian and k 1.04829 (τ 0.1607, δ 0.0483).
- A = 7.483: 4.77014 and 1.06270 (τ 0.1868, δ 0.0627).

**Pass**, for each wing and both quantities, with err = measured / reference − 1:
1. |err| ≤ T16 at 16 per half, and ≤ T32 at 32;
2. the first-order extrapolation 2 err(64) − err(32) is within T∞;
3. |err| strictly falls from 12 to 16 to 32 to 64.

| | T16 | T32 | T∞ |
| --- | --- | --- | --- |
| Elliptic CL_α | 1.5% | 0.8% | 0.2% |
| Elliptic k | 4% | 2% | 0.2% |
| Rectangular CL_α | 2.5% | 1.3% | 0.3% |
| Rectangular k | 5% | 2.5% | 0.3% |

**Why these tolerances.**
- **The error is real, and first order.** Equal-span horseshoes converge at first order:
  halving the strip width halves the error (the reference below). At 16 per half the lift slope
  is 0.5% to 1.7% high and k is 2.9% to 3.4% low.
  - Most of the error is at the tips, which equal spans resolve poorly. Lifting-line practice
    clusters strips toward the tips (cosine spacing) for this reason.
  - The approved profile keeps equal spans so control ends and panel breaks stay simple. The
    gate states the error instead of hiding it.
- **T16 and T32** are the reference's worst errors with a third to two thirds more, for what
  the reference leaves out: the full-angle evaluation and the evaluator's own rounding.
- **T∞.** The extrapolation removes the first-order term, and the reference lands within 0.05%
  (0.004% to 0.045%). T∞ at 0.2% to 0.3% fails a wrong factor, sign or missing leg long before it
  could fail a correct method.
- **Leg 3** fails an error that doesn't shrink with the strip count, such as a wrong
  self-influence.

The reference's errors, in percent:

| Wing | Quantity | 12 | 16 | 32 | 64 | Extrapolated |
| --- | --- | --- | --- | --- | --- | --- |
| Elliptic, A 4 | CL_α | +1.284 | +0.970 | +0.492 | +0.249 | +0.006 |
| Elliptic, A 7.483 | CL_α | +0.791 | +0.598 | +0.304 | +0.154 | +0.005 |
| Elliptic, A 10 | CL_α | +0.618 | +0.467 | +0.237 | +0.120 | +0.004 |
| Rectangular, A 6 | CL_α | +2.207 | +1.710 | +0.904 | +0.467 | +0.031 |
| Rectangular, A 7.483 | CL_α | +2.080 | +1.620 | +0.864 | +0.450 | +0.035 |
| Elliptic, A 4 | k | −3.922 | −2.975 | −1.516 | −0.767 | −0.018 |
| Elliptic, A 7.483 | k | −3.848 | −2.920 | −1.492 | −0.757 | −0.023 |
| Elliptic, A 10 | k | −3.805 | −2.887 | −1.476 | −0.751 | −0.025 |
| Rectangular, A 6 | k | −4.372 | −3.266 | −1.606 | −0.789 | +0.028 |
| Rectangular, A 7.483 | k | −4.549 | −3.385 | −1.647 | −0.801 | +0.045 |

## Gate 3: symmetry

**The mirror of a state s**, written R s:
- air-relative velocity (u, v, w) → (u, −v, w);
- body rates (p, q, r) → (−p, q, −r);
- left and right aileron deflections exchanged, rudder negated;
- elevator, trim and flaps unchanged;
- height above the ground unchanged, bank negated (the ground plane mirrored in body axes).

**Expected**: CX, CZ and Cm unchanged; CY, Cl and Cn negated.
- The coefficients: forces over qS, Cl and Cn over qSb, Cm over qSc̄.
- Moments are about the body datum, in body axes.

**Cases**:
- every case of gate 4's grid at 12, 16 and 32 per half, its ground-effect points included;
- once the formulation is chosen, every point of the diagnostic's grid.

**Pass**: |C(R s) − R C(s)| ≤ 10⁻¹¹ for each of the six coefficients, at every case.

**Why 10⁻¹¹.**
- **What can differ.** Validation refuses wing halves that don't mirror to the bit, so each
  strip's inputs in R s are exactly its mirror partner's in s. Two things still round
  differently.
- **The accumulation.** The same terms are summed in another order. That's bounded by n ε Σ|cᵢ|:
  at most about 112 × 1.1 × 10⁻¹⁶ × 4 ≈ 5 × 10⁻¹⁴, with n the strips (112 at 32 per half, the
  tail and fin moving with the wing) and Σ|cᵢ| their coefficient magnitudes, a few at most.
- **The solve.** The mirrored system's factorization isn't the mirror of the factorization.
  - Backward-stable LU bounds the relative error near n ε κ.
  - The reference's 1-norm condition number is 14.9 at 16 per wing half and 8 per half-tail,
    and 29.8 at 32 and 16.
  - With the fin's horseshoes (question 3) the solve has up to 112 unknowns: about
    112 × 1.1 × 10⁻¹⁶ × 30 ≈ 4 × 10⁻¹³, or 4 × 10⁻¹² allowing 10 for pivot growth.
- **The margin.** 10⁻¹¹ leaves a factor of about 2.5 over the sum.
  - A real asymmetry (a sign, an index, a branch taken left first) shows at the size of the term
    it touches, typically 10⁻³ or more.
  - Damped iterations, if chosen, are contractions and don't grow the error.
  - The past-stall formulation must be continuous (the diagnostic), so a rounding-level
    difference in its input can't switch it to another branch.

Step 3's propwash is axial (answer 7), so gate 3 reruns there unchanged. With swirl it runs at
zero thrust, or with the propeller's rotation mirrored.

## Gate 4: convergence

**Counts**: the wing at 12, 16 and 32 per half.
- Proposal, beyond the approved text: the half-tails and fin move with it, at 6, 8 and 16.
- Otherwise their discretization never shows. The reference's tail cases below move with the
  wing.

**Flow**: V = 40 m/s at sea-level standard density, no propwash. Ground effect is off and trim
neutral except where stated.

**Grid**, 93 cases:
- Base points:
  - α −4, 0, 4, 8 and 12° with flaps 0;
  - α −4, 0, 4 and 8° with flaps 10;
  - α −4, 0 and 4° with flaps 30.
- One factor at a time about α 0, 4 and 8°, flaps 0:
  - β ±5° and ±10°;
  - p̂ = pb/2V ±0.05, q̂ = qc̄/2V ±0.02, r̂ = rb/2V ±0.05;
  - aileron ±10° and ±20°, elevator ±10° and ±25°, rudder ±10° and ±25°;
  - trim ±1 (±8°).
- Combined:
  - α 4°, β 10°, aileron 20°, rudder −25°;
  - α 8°, p̂ 0.05, r̂ 0.05, aileron −20°, elevator −25°;
  - α 0°, β −10°, flaps 30°, rudder 25°.
- Ground effect: (α 4°, flaps 0) and (α 0°, flaps 30) at h/b 0.1, 0.2 and 0.5, wings level.
  h is the wing's legacy point above the ground plane.

**Measured**: the six coefficients and, for each, G: the sum of the magnitudes of each
surface's own contribution (two wing halves, two half-tails, the fin), at 32.
- Normalizing by the gross contributions keeps a net near zero from turning a small difference
  into a large fraction: Cm near trim, Cn at small β.

**Classification, fixed now**: a case is attached if, at all three counts, every strip's
effective angle lies inside its polar's attached range (between the angles of its cl_min and
cl_max). Otherwise it is past stall.

**Pass**:
- attached: |C16 − C32| ≤ 0.02 G + 10⁻⁹, and |C16 − C32| ≤ |C12 − C32| + 0.002 G (16 no
  worse than 12);
- past stall: |C16 − C32| ≤ 0.05 G + 10⁻⁹.
  - Proposed now, frozen with the diagnostic's choice before step 4, since the formulation
    decides how stall crosses a strip.
  - At 16 per half a strip carries about 6% of its half's lift.

**Why 2%.**
- **The reference.** On the trainer's planform, 16 is within 1.3% of 32 for every coefficient
  the reference measures: lift, induced drag, roll and yaw, with sideslip, aileron, flaps, the
  tail and elevator (table). G is at least |C|, so the margin against G is larger still.
- **What 2% means.** At first order, 16's distance from the converged value is about twice its
  distance from 32. So 2% here is about 4% from converged: the cost of 16 strips, stated.
- **The floor and the second clause.** The 10⁻⁹ floor covers coefficients that vanish by
  symmetry. The second clause fails a refinement that doesn't converge.

The reference's differences, in percent (linear sections, 2° incidence, NACA 2412's zero-lift
angle; the tail at half the wing's count, moving with it):

| Case | Coefficient | 16 vs 32 | 12 vs 32 | 16 vs 64 |
| --- | --- | --- | --- | --- |
| α 4° | CL, CDi | +0.62, −0.56 | +0.99, −1.03 | +0.97, −0.75 |
| α 4°, β 10° | Cl, Cn | +1.27, −0.26 | +2.04, −0.59 | +1.99, −0.21 |
| α 4°, aileron 10° | Cl, Cn | +0.80, −0.98 | +1.05, −1.94 | +1.20, −1.43 |
| α 4°, flaps 30° | CL, CDi | +0.37, −0.08 | +0.59, −1.04 | +0.57, −0.36 |
| α 10°, wing and tail | CL, CDi | +0.67, −0.43 | +1.07, −0.80 | +1.05, −0.54 |
| α 4°, tail, elevator −10° | CL, CDi | +0.45, −0.90 | +0.71, −1.60 | +0.70, −1.23 |

## Step 2's diagnostic past stall (the review's answer 2)

Reported, not gated. It chooses the formulation before step 4, by a rule fixed now.

**The two formulations**:
- **B, bounded.**
  - The induced angles come from the coupled solve on a bounded lift curve: each strip's
    attached line a0(α − α_L0), capped at its polar's cl_max and at cl_min below.
  - That curve never falls, which removes the falling branch that lets the coupled problem
    bifurcate. The diagnostic's uniqueness check confirms one solution rather than assuming it.
  - It's solved by the factorization fixed per definition and a fixed number of damped updates
    to the active caps.
  - The section forces then use the full polar at the effective angle that results.
  - "Frozen at the last attached solution" needs memory the approved 24 states don't hold. B is
    its memoryless form: the induced angle stops growing where the strip stalls.
- **D, damped.** The fixed-point iteration on the full polar, from the linear solution, with
  damping ω and a fixed iteration count K.

**The grid**, 8,232 points, with no ground effect, no propwash and V = 40 m/s:
- α:
  - 10° to 20° every 1°;
  - 22, 25, 30, 35, 40, 50, 60, 75 and 90°;
  - −10° to −20° every 2°, then −25° and −30°.
- β: 0, ±5°, ±10° and ±20°.
- Rotation about the air-relative velocity, as a spin's axis: ω = Ω (cos α cos β, sin β,
  sin α cos β), with Ω̂ = Ωb/2V at 0, ±0.1, ±0.2 and ±0.4.
- Controls:
  - neutral;
  - pro-spin: elevator full up, rudder full with the rotation, aileron neutral;
  - recovery: rudder full against the rotation, elevator neutral.
- Flaps 0 and 30°.
- D at ω = 0.05, 0.1 and 0.2. The implementer states K before the run.

**"Converges unconditionally"** is measured by:
1. **The residual**: ρ = max over strips of |Γᵢ − Gᵢ(Γ)| / (½ V cᵢ), in lift-coefficient units,
   at the last iterate. A point converges if ρ ≤ 10⁻⁶ and ρ at K is no larger than at K/2.
2. **Uniqueness**: from three starts, the converged CL, Cl and Cn agree within 10⁻⁶.
   - The starts: the linear solution, zero circulation, and the decoupled guess
     Γᵢ = ½ V cᵢ cl(α_geo,ᵢ).
   - A disagreement is a second solution (a bifurcation), reported with its point.

Unconditionally means at every point, every damping and every start.

**"Stays continuous"** is measured by:
3. **Jumps**: the grid's sweeps are refined:
   - every α sweep to 0.1° from 10° to 40° and from −10° to −30°, and 0.5° beyond;
   - every Ω̂ sweep to 0.01.

   A step is a jump if any coefficient changes by more than 10⁻³, and by more than ten times
   the larger of its neighboring steps' changes.
4. **Memorylessness**: each sweep, run upward and downward, gives bitwise-identical values.

**Also reported**:
- B minus D at every point where both converge;
- each formulation's evaluation cost (iterations × strips²).

**The choice, fixed now.** A formulation qualifies with no non-converged point, no second
solution and no jump.
- If both qualify, D, because it solves the coupled equations that B approximates. The
  exception is a cost that breaks step 6's per-tick budget, in which case B.
- If one qualifies, that one.
- If neither does, the results go to the lead and nothing is chosen.

## Questions for review

1. **Placement**: option A (legacy positions, loft shapes) or B (the loft as drawn, which needs
   the dry CG or the loft's wing moved)?
2. **Panels**: two panels per wing half, as a list of panels per surface?
3. **The fin**: horseshoes on a reflection plane at its root, and sections normal to the
   quarter-chord line on every surface?
4. **Controls**: a strip's control increment weighted by the share of its span the control
   covers?
5. **The unsourced values**: are my choices acceptable for twist (none), DATCOM's plain-flap
   reduction and cl_max increment, the past-stall center of pressure, Viterna-Corrigan's 2-D
   cd_max, the flat plate past 90°, NACA 0009 for the tail, no aileron differential, and the
   warning at y −1.5? If not, name the sources.
6. **Gate 4**: half-tails and fin at 6, 8 and 16 with the wing, or held at 8 as approved?
7. **The reference script**: does `m7-strip-reference.py` stay beside this note, as the evidence
   for the tolerances, or go?
