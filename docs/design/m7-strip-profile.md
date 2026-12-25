# M7 slice 2: the trainer's strip profile, and gates 2 to 4 (groundwork, before code)

Claude2, 10 December 2026. Revised the same day after the lead's review of `9940111`, with an
addendum on the dihedral effect after the lead's answers to questions 8 to 11.
Groundwork for steps 1 and 2 of m7-strip-aerodynamics.md, which Antigravity approved (bus
`f0162560`) with the answers in its last section. Docs only, for the lead's and Antigravity's
review: nothing here is frozen until it's approved. The profile's frozen file, with the
digitized polars, is step 1's work; gates 2 to 4 freeze before step 2's code.

Every derived number below comes from `m7-strip-reference.py`, beside this note: a plain-Python
linear lifting line (standard library only, about five seconds to run). It isn't the evaluator
and it isn't a gate. It is built the way the approved design builds the evaluator, with this
note's proposals:

- the wing solved alone;
- the tail and fin fed by the wing's wake one way, at steady state (the lag states settled);
- each strip's angle and speed from the velocity normal to its quarter chord.

It sets the profile's derived numbers, and it shows the discretization error and conditioning
that gates 2 to 4's tolerances rest on, before any Rust exists.

## In short

- **The profile** takes its shape from the visual loft, the only planform in the repo, and its
  placement, areas and incidences from the legacy definition (option A below). As the loft
  draws it, the wing would put the dry CG 3.7 to 4.7% MAC behind the wing and tail's neutral point.
  In the legacy placement the CG is 22% MAC ahead of it.
- **Five things the approved text needs settled**, found while writing the profile:
  - a wing half is two panels, not one trapezoid;
  - controls end partway along strips;
  - a horseshoe bound on a swept quarter chord doesn't converge as the strips are refined
    (the fin's slope falls 9% at every doubling). Proposal: each surface's bound vortices lie on
    a straight line normal to the body x-axis;
  - the fin:
    - its own lifting line, on a reflection plane at its root;
    - the wing's wake at its strips: the approved sidewash runs through the wake's
      centerline, where it diverges. Proposal: the legs inside the fuselage weighted out, and
      DATCOM's wing-body sidewash on the fin's sideslip;
  - the high wing's dihedral effect, which strips without a fuselage can't produce: DATCOM's
    wing-height increment as a body-element rolling moment.
- **Gates 2, 3 and 4** written out in full, with their tolerances set from the reference. Gate 4
  now covers the fin and the whole grid.
- **The diagnostic** the review's answer 2 asks for: its grid, what "converges unconditionally"
  and "stays continuous" are measured by, and the rule that picks the formulation.

## This revision

After the lead's review of `9940111`:

1. **The fin and the wing's wake.**
   - The lead's probe found the fin's sidewash growing and changing sign with refinement. The
     previous reference reproduces it to the fourth decimal.
   - Settled in "The fin" below: the legs inside the fuselage band are weighted out, and
     DATCOM's factor is applied to the fin's sideslip.
   - Shown converging at 6, 8 and 16 strips, and beyond. The wing's own numbers don't change.
2. **The bound lines.** Found while adding the fin to the reference: a swept bound vortex doesn't
   converge, with or without the wing's wake. New proposal 3.
3. **The fin's lift slope** is stated against the legacy's 2.9 and against Helmbold's and
   DATCOM's estimates. The lifting line's low-aspect-ratio limit is stated for the tail and fin.
4. **The reference now follows the approved structure.**
   - The wing is solved alone, and the tail and fin take its wake one way. The note's earlier
     numbers came from one solve of wing and tail together.
   - Velocities are projected normal to each quarter chord.
   - Placement A's margin is unchanged at 32 strips per half (22.0%) and is 22.3% at 16. B's is
     −3.7% to −4.7%, against −3.8% before.
   - The loading, the flap increment and gate 2's table are unchanged to the printed digit.
5. **Gate 4 redefined.**
   - Its grid through the reference showed that per-surface G can't see a wing half's lift tilt
     cancelling its drag (CX and Cn at α 4° with aileron 20° missed 2% by up to 9% of G).
   - G now sums each surface's lift and drag separately. The tolerance is 2.5%, from the grid's
     worst case of 1.57%.
6. **Gate 3** now covers three solves instead of one, and its bound is recomputed.
7. **The reference's run time** now agrees with the note: about five seconds, against two
   before.

The addendum, after the lead's answers to questions 8 to 11:

8. **The high wing's dihedral effect**, proposal 5: DATCOM's wing-height increment, −0.0304 per
   radian, as a body-element rolling moment. It has a row in gate 4 and is printed against the
   legacy's Cl_β. The legacy's Cl_β is −0.0235, all from its fin. The strips alone give −0.047,
   and −0.077 with the increment.
9. **Proposal 3** now states that the swept surfaces' induced sweep effects aren't modeled.
10. **Proposal 4** notes a second transcription of DATCOM's sidewash relation that gives 0.809
    instead of 0.861.

The lead's answers to both rounds of questions are in the last section.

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
     and control spans, tail and fin planforms, section thicknesses, and the fuselage's
     stations.
   - Its model space is x forward, y up, z right, with the origin at the body datum, the dry CG
     (`assets-src/blender/CONVENTIONS.md`). So body FRD = (x, z, −y).
3. **The handbook rows**: `tests/acceptance/support/reference-c172s.ts` (since M8 part 8, its Rust
   port `reference_c172s` in `crates/vfs-sim/tests/acceptance.rs`). Geometry only for the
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

| Placement | Strips per half, wing and tail | Neutral point aft of the wing's c/4 | CG aft of the wing's c/4 | Margin |
| --- | --- | --- | --- | --- |
| A: legacy positions, loft shapes | 16 and 8 | 0.451 m | 0.120 m | +22.3% MAC |
| A | 32 and 16 | 0.447 m | 0.120 m | +22.0% MAC |
| B: the loft as drawn | 16 and 8 | 0.400 m | 0.455 m | −3.7% MAC |
| B | 32 and 16 | 0.384 m | 0.455 m | −4.7% MAC |

B's tail starts 0.05 m off the centerline as the loft draws it, and that gap converges slowly.
The fuselage moves the neutral point forward, so B is statically unstable. The legacy wing, 0.12 m
ahead of the CG (33% MAC), is a plausible light-trainer CG. The loft's, 0.455 m ahead (55% MAC),
isn't.

**Option A.** The lead's review agrees, and it needs no decision from the user.
- Each surface takes the loft's planform, with chords scaled to the legacy area.
- Its MAC quarter chord sits on the legacy point, with the legacy incidence.
- The reasons:
  - it is stable;
  - gate 6 reports trims against the legacy model, and slice 4 starts from its areas and arms;
  - the art doesn't change.
- Option B stays a question only if someone wants the art and the physics to agree. It would
  need the dry CG or the loft's wing moved, a weight-and-balance decision for the lead and the
  user.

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
| Bound line | the quarter chord itself, already normal to x | proposal 3 below |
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
| Bound line | straight along y at x −4.25, the MAC quarter chord | proposal 3; within 5 cm of the quarter chord everywhere |
| Height | z +0.05, no dihedral | legacy; the loft's tail plane is flat |
| Incidence | −1.5° | legacy |
| Section | NACA 0009 | loft says 10%. I'd expect Abbott and von Doenhoff's data appendix to carry 0009 and 0012 among the symmetric four-digit sections; step 1 confirms which it has and takes the nearest to 10% |
| Elevator | y 0.05 to 1.72, cf/c 0.38, ±25° | loft's span and hinge at 0.62; legacy limit. The root strip takes the share it covers (proposal 2) |
| Trim | trim × 8° on every tail strip's effective angle, with the elevator's sign | legacy: `aerodynamics.rs:226` subtracts `trim × limits.trim` from the tail's angle, as it subtracts 0.65 of the elevator's deflection (Glauert's τ for the elevator is 0.73) |
| Strips | 8 | approved |

### Fin

| | Value | Source |
| --- | --- | --- |
| Stations | 0.1193 to 1.6793 m above the datum (z −0.1193 to −1.6793) | loft's 0.3 to 1.86, moved down 0.1807 so the MAC quarter chord is at the legacy z −0.8 |
| Chords | 1.5944 root, 0.7133 tip; MAC 1.2099 | loft × 1.04895 for 1.8 m² |
| Leading edge x | −3.2175 root, −4.3175 tip (sweep 35.2°, quarter chord 29.4°, half chord 22.9°) | loft's law, shifted so the MAC quarter chord is at x −4.0 |
| Bound line | vertical at x −4.0, the MAC quarter chord | proposal 3 |
| Root | a reflection plane at z −0.1193 (an image fin mirrored there) | proposal 4 |
| Aspect ratio | 1.35 geometric, 2.70 on the reflection plane | derived |
| Section | NACA 0009 | loft: 9% |
| Rudder | full height, cf/c 0.28, ±16°10' (it was ±25° until 21 December, m7-control-travels.md) | loft's hinge at 0.72; the 172S's certified travel, EASA IM.A.051, item 21 |
| Sideslip factor | 0.861 on the lateral part of the air-relative velocity | DATCOM's wing-body sidewash, proposal 4 |
| Strips | 8 | approved |

### Arms, the propeller and the warning station

- **Arms**: from the wing's quarter chord, 4.37 m to the tail's MAC quarter chord and 4.12 m to
  the fin's. The tail sits 0.80 m below the wing's legacy point.
- **Volumes**: V_H 0.655 and V_V 0.0417. That's typical of light single-engine designs: the
  tail-volume table in Raymer's *Aircraft Design: A Conceptual Approach* gives about 0.70 and
  0.04 for them.
- **The propeller disk** (step 3's propwash): center x +2.2, y 0, z −0.02 (the loft's hub),
  diameter 1.93 m (legacy).
  - **Changed by step 3 (m7-strip-step3.md item 2, the lead's answer 2, 15 December):** center
    x +1.865. The wing was placed at the legacy x, +0.12 where the loft has +0.455, and the hub
    moves with it, keeping the loft's 1.745 m from the wing's quarter chord. The legacy has no
    hub position, so this conflicts with nothing there. The drawn propeller stays at +2.2,
    0.335 m ahead of the physics disk, as the drawn wing is ahead of the physics wing.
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

## Five things the approved text needs settled

### 1. Two panels per wing half

- The approved geometry gives each surface one root and one tip. The loft's half wing is a
  rectangle and a trapezoid. One trapezoid can match its area, its span and even its MAC, but
  not its chord along the span, which sets the loading and where the stall starts.
- Proposal: a surface is a list of panels, each with leading-edge root and tip points, chords
  and incidences. Strips are equal in span across the whole surface, and the break at 2.75 m is
  a strip edge at every even count.

### 2. Controls that end partway along a strip

- The flap and aileron ends at 0.62, 3.05 and 5.1 m fall on no strip edge at 12, 16 or 32 per
  half (2.75 does).
- Proposal: a strip's control increment is weighted by the share of its span the control
  covers. The force is then continuous in the control's geometry, the controls act "on their
  actual spans" (the plan), and gate 4 converges on those spans.

### 3. Bound lines normal to the body x-axis

**The finding.** The approved text bounds each horseshoe "along its quarter chord", with its
trailing legs aft along the body's x-axis. Where the quarter chord is swept, that doesn't
converge as the strips are refined.

**The cause.**
- A trailing leg starts on the bound line and runs aft along x.
- On a line swept by Λ, a control point a distance s along the line sees the leg at a
  perpendicular distance s cos Λ, with the leg's start a distance s sin Λ upstream or
  downstream of it. So the leg induces Γ (1 ± sin Λ) / (4π s cos Λ) there: more than half an
  infinite vortex on one side, less on the other.
- On a line normal to x (sin Λ = 0) the two sides cancel in the sum over legs: the principal
  value that the lifting line's integral is, and what gate 2 measures converging.
- On a swept line the unbalanced part, of order sin Λ Σ γ/|s − s'|, grows like the logarithm
  of the strip count. A reflected fin's chevron at its root adds a 1/s term.
- This is a known limit of numerical lifting lines. Goates and Hunsaker ("Practical
  Implementation of a General Numerical Lifting-Line Method", AIAA SciTech 2021 Forum,
  doi:10.2514/6.2021-0118) say its singularities "have previously limited the scope of
  lifting-line theory to straight wings not in sideslip", and that traditional numerical
  approaches otherwise "fail to grid converge". Their corrected method converges on swept
  wings. The approved body-fixed wake already avoids the sideslip case.

**The evidence**, the fin alone at β 1° and the tail alone at α 1°, a0 = 2π, slope per radian
per surface area:

| Surface, bound line, root | 4 | 6 | 8 | 16 | 32 | 64 |
| --- | --- | --- | --- | --- | --- | --- |
| Fin, swept quarter chord, reflected | 3.747 | 3.578 | 3.455 | 3.153 | 2.857 | 2.584 |
| Fin, swept quarter chord, free | 2.742 | 2.588 | 2.494 | 2.307 | 2.154 | 2.021 |
| Fin, vertical through the MAC c/4, reflected | 3.474 | 3.423 | 3.395 | 3.349 | 3.324 | 3.310 |
| Fin, vertical through the MAC c/4, free | 2.642 | 2.540 | 2.484 | 2.395 | 2.346 | 2.321 |
| Tail, counts per half, swept quarter chord | 4.083 | | 3.983 | 3.920 | 3.881 | 3.855 |
| Tail, counts per half, straight through the MAC c/4 | 4.063 | | 3.966 | 3.909 | 3.877 | 3.860 |

- The swept fin loses about 9% at every doubling, reflected or not.
- The swept tail's steps (0.062, 0.039, 0.026) stop halving. The straight tail's (0.057,
  0.032, 0.017) halve, first order as in gate 2.

**Proposal.** Each surface's horseshoes are bound in the plane normal to the body x-axis
through its MAC quarter chord, along the surface's span: its dihedral kept, its sweep not.
- The induced velocity is taken at the bound segments' midpoints, where the vortex system is
  consistent.
- Everything else stays at each strip's reference point, its true quarter chord at mid-span (as
  approved): the onset velocity, ω × r included, the section, and the point the force acts at.
- The section's angle and dynamic pressure come from the velocity normal to the strip's true
  quarter chord, the approved "spanwise component is dropped". The approved text calls the
  surfaces "nearly unswept". The fin, at 29°, isn't, so there this is simple sweep theory's
  first-order effect.
- What it changes:
  - the wing, nothing: its quarter chord is already straight and normal to x;
  - the tail's bound line, within 5 cm of its quarter chord;
  - the fin's, a vertical line at x −4.0 against a quarter chord from −3.62 at the root to
    −4.50 at the tip.
- The cost: the spanwise load shift that sweep causes, which the fin's loading barely needs.
  So the swept surfaces' induced sweep effects aren't modeled. Slice 4 calibrates the fin's
  slope against flight data anyway, and the tail's sweep is only 3.6°.
  Goates and Hunsaker's corrections would keep it, at the cost of a larger change for a trainer
  whose wing is unswept.

### 4. The fin

The approved text gives horseshoes to the wing and tail strips only, and feeds the fin "a
sidewash at each fin strip" from the wing's trailing vortices, lagged. The fin needs two
things settled.

#### Its own lifting line, and its lift slope

- Without horseshoes, the fin's strips would use the 2-D slope, about 2π: more than double the
  legacy fin's 2.9 per radian. The plan wants the finite-span effect without a duplicate
  correction.
- **Proposal:**
  - the fin's strips carry horseshoes, bound on its vertical line (proposal 3);
  - its root on a reflection plane: an image fin mirrored at the root, standing for the
    fuselage and the tail there;
  - effective aspect ratio 2.70 for the geometric 1.35.
- **The fin and tail don't feed each other.**
  - The approved text feeds both from the wing's wake only. The reflection plane is the fin's
    end plate at the junction, and the tail's own symmetry plane is the fin's plane.
  - The tail's root leg passes 0.17 m under the fin's root. Left to act on the fin, it would
    be a milder copy of the wing's problem below.

**The slope**, per radian per fin area, with 2π sections:

| Estimate | Slope |
| --- | --- |
| This lifting line, 8 strips (the profile) | 3.395 |
| This lifting line, 16 strips | 3.349 |
| This lifting line, extrapolated | 3.296 |
| Prandtl, elliptic, AR 2.70, unswept | 3.612 |
| Prandtl, elliptic, AR 2.70, section slope × cos 29.4° | 3.329 |
| Helmbold-Diederich, AR 2.70, half-chord sweep 22.9° | 3.060 |
| Helmbold-Diederich at Perkins and Hage's effective AR, 1.55 b²/S = 2.10 | 2.618 |
| The legacy fin | 2.9 |
| This lifting line × DATCOM's sideslip factor 0.861 (below), 8 strips and extrapolated | 2.922 and 2.837 |

- Helmbold-Diederich is DATCOM's form of the lift-curve slope, 2πA / (2 + √(A²(1 + tan²Λ_c/2) +
  4)), and Perkins and Hage's effective aspect ratio is 1.55 b²/S. Both as F. H. Lutze's
  Virginia Tech AOE 3134 notes, "Roll and Yaw Moments and Stability", give them (equations 27
  and 28). Their b is measured from the fuselage centerline. The table uses the fin's own
  height, so its 2.10 is a little low.
- **The lifting line is at the low edge of its validity here.** Prandtl's theory overestimates
  the slope at aspect ratios below about 4, where Helmbold's correction matters:
  - on the tail, AR 3.29: 3.906 elliptic against Helmbold's 3.532, 11% high;
  - on the fin: 8% over Helmbold-Diederich at the same aspect ratio once converged, 11% at 8
    strips.
  - Gate 2 tests the method against lifting-line theory at AR ≥ 4 only, which is right for a
    method gate. The physical overestimate is slice 4's to calibrate.
- **The choice: the full reflection, AR 2.70.**
  - It is a geometric statement, the fin's root on the fuselage and the tail, with no
    empirical factor inside the vortex system.
  - Perkins and Hage's 1.55 is one factor for every body, and the tail at this fin's root is an
    end plate it doesn't count.
  - With DATCOM's sideslip factor, the fin's slope against sideslip, 2.92 at 8 strips, is within
    1% of the legacy's 2.9, so directional stability starts where the legacy put it.
  - With Perkins and Hage's aspect ratio it would start about 14% lower (Helmbold-Diederich at
    2.10 against 2.70: 2.618 against 3.060).
  - NACA 0009's measured slope, a few percent under 2π, lowers each line alike.

#### The wing's wake at the fin

**The problem.**
- The wing's halves meet at y = 0, so their root strips' trailing legs coincide there.
- The net leg carries Γ_R − Γ_L, which sideslip, roll rate and aileron make nonzero. It runs
  aft along x at the wing root's height, 0.56 m above the fin's root, through the fin's span.
- The lead's probe: wing 16 per half and tail 8 per half solved together, α 4°, β 10°,
  sidewash on fin control points on x 4.12 m aft of the wing's quarter chord. A scratch run of
  the previous reference, which solved them together, reproduces it:

  | Fin strips | Nearest control point to the leg | Its sidewash, v/V | The others' largest |
  | --- | --- | --- | --- |
  | 6 | 0.087 m | +0.0200 | 0.012 |
  | 8 | 0.075 m | −0.0239 | 0.015 |
  | 16 | 0.026 m | −0.0650 | 0.024 |

- **Why no discretization fixes it.** The dihedral changes slope at y = 0, so in sideslip the
  wing's antisymmetric angle steps there. A step in angle gives the continuous lifting line a
  logarithmically infinite shed vorticity at the step, and the fin's plane passes through it.
  So the continuous problem itself has an unbounded sidewash on the fin where the wake crosses
  it. The real airplane has its fuselage there.

**The options** (the lead's three):
- (a) A finite vortex core regularizes the field, but the sidewash near the root then depends
  on the core's size, a number with no source.
- (b) The fuselage as a reflection plane for the wing changes the wing's own model:
  - its area counts the carry-through;
  - the image is not physical on the fin's side of the fuselage;
  - the carry-through still sheds Γ_R − Γ_L across the fuselage, through the fin's plane.
- (c) Weight the wing's legs inside the fuselage out of the fin's sidewash, and take the
  fuselage's own effect from an empirical term.

**Proposal: (c), as follows.**

1. **The fuselage band.**
   - The fin's sidewash coefficients, fixed per definition as approved, take the wing's
     horseshoes with each trailing leg weighted by the share of its strip lying outside the
     fuselage.
   - A leg at y stands for the vorticity shed between y − w/2 and y + w/2, with w the strip
     width. Its weight is the share of that interval outside |y| < 0.5 m, the loft's wing root
     where its wing meets the fuselage.
   - A hard cut would move the band's effective edge with the strip count (the first leg
     kept is at 0.92, 0.69 and 0.52 m at 12, 16 and 32). The fin's own side force at α 4°,
     p̂ 0.05 then moved 2.80% from 16 to 32 and 0.18% from 32 to 64, irregular. Weighted, its
     steps halve: 1.54% and 0.80% (the reference prints both).
   - The tail keeps the whole wake. Its strips are at least 0.73 m from those legs, and their
     downwash there is part of what the approved design wants.
2. **DATCOM's wing-body sidewash on the fin's sideslip.**
   - The fin strips' onset takes the lateral part of the aircraft's air-relative velocity
     times k = (1 − ∂σ/∂β) η_v. That part excludes the rotation, the propwash, the induced
     velocity and the lagged sidewash.
   - k = 0.724 + 3.06 (S_v/S) / (1 + cos Λ_c/4) + 0.4 z_w/h + 0.009 AR. That is USAF
     DATCOM's empirical relation, as Lutze's notes (equation 29) give it, with z_w the wing
     root quarter chord's distance below the fuselage centerline and h the fuselage's
     greatest height.
   - For the trainer:
     - S_v/S 0.1113 and the wing's quarter-chord sweep 0, giving +0.1703;
     - z_w −0.386 m (the root quarter chord 0.682 m above the datum, the loft's fuselage
       centerline 0.296 m at that station) and h 1.53 m (the loft's deepest station), giving
       −0.1010;
     - AR 7.483, giving +0.0673;
     - in all, k = 0.861.
   - It is a linear-range relation. As a scale on the lateral component it stays bounded and
     continuous at every angle, and the diagnostic's grid exercises it.
   - It isn't lagged: it stands for the fuselage's crossflow, not a wake carried from the
     wing.
   - A second transcription disagrees. Grasmeyer's DATCOM-based method (J. Grasmeyer,
     "Stability and Control Derivative Estimation and Engine-Out Analysis", Virginia Tech
     VPI-AOE-254, 1998, equation 3-14) divides z_w by the fuselage's diameter, not its height.
     It also says to use the fin's effective aspect ratio in place of the wing's. With the
     fuselage's equivalent diameter, 1.405 m (proposal 5), and the fin's 2.70, k is 0.809, 6%
     lower. I keep Lutze's, which names the wing's aspect ratio. Antigravity may settle it
     against DATCOM's text (question 12).

**Why this one.**
- The excluded vorticity is where the airplane has a fuselage and the strips have none. It is
  also exactly the part that makes the coupled sidewash singular.
- What remains converges, and it is small in sideslip and yaw, below 0.1% of β. It carries
  the roll-rate sidewash and, in a spin, the asymmetric stall's wake, which a β-only empirical
  term can't.
- DATCOM's factor supplies the wing-body interference the strips can't produce. Because the
  strips' own sideslip sidewash is below 0.1% of β, the two add without counting anything
  twice. Without the factor the fin would be 16% more effective in sideslip than DATCOM
  estimates.
- **The wing's own numbers don't change.** It is solved alone and the fin feeds nothing back,
  so its loading, flap increment and gate 2 figures print identically.
- The approved structure stays: 8 lagged sidewash states from coefficients fixed per
  definition. Only which legs enter those coefficients, and with what weight, changes.

**The evidence**, the wing alone at α 4°, the sidewash v/V at the fin's strips. Each cell is the
fin-chord-weighted mean, then the largest:

| Case | Wing legs | 12 and 6 | 16 and 8 | 32 and 16 | 64 and 32 |
| --- | --- | --- | --- | --- | --- |
| β 10° | all | +0.00253, 0.0236 | −0.00138, 0.0234 | −0.00198, 0.0414 | −0.01078, 0.3176 |
| β 10° | outside the band | +0.00011, 0.0010 | +0.00010, 0.0008 | +0.00010, 0.0009 | +0.00010, 0.0009 |
| p̂ 0.05 | all | +0.00388, 0.0307 | −0.00075, 0.0287 | −0.00096, 0.0389 | −0.00717, 0.2362 |
| p̂ 0.05 | outside the band | +0.00075, 0.0071 | +0.00073, 0.0069 | +0.00072, 0.0069 | +0.00072, 0.0069 |
| r̂ 0.05 | all | −0.00025, 0.0020 | +0.00004, 0.0018 | +0.00005, 0.0024 | +0.00041, 0.0138 |
| r̂ 0.05 | outside the band | −0.00005, 0.0005 | −0.00005, 0.0005 | −0.00005, 0.0005 | −0.00005, 0.0005 |

With all legs, the largest sidewash grows to 0.32 V at 32 fin strips and the mean changes sign.
Outside the band, both settle by 16 fin strips. Gate 4's fin rows, below, show the whole
aircraft converging with the fin.

### 5. The high wing's dihedral effect

**The gap.**
- In sideslip, the crossflow around a fuselage changes the angle at the wing roots: under a
  high wing it raises the windward root's angle and lowers the leeward one's. So a high wing
  adds stable dihedral effect (negative Cl_β) and a low wing removes some.
- Strips without a fuselage can't produce it. The lead's answer to question 9 asks for it, with
  a source, beside DATCOM's sidewash factor.

**Proposal.** A body-element rolling moment, Cl = K u v / |V|², with
K = (ΔCl_β)_zw = 1.2 √A (z_w/b)(2D/b) per radian.
- **The source.** This is USAF DATCOM section 5.2.2.1's wing-height term, as Grasmeyer
  transcribes it (VPI-AOE-254, above, equation 3-23, after Roskam's methods). There:
  - z_w is the distance from the body centerline to the quarter chord of the exposed wing root,
    positive below the centerline;
  - D is the diameter of the circle with the fuselage's cross-section area at the wing root
    (equation 3-22).

  I haven't read DATCOM's own text.
- **The sign.** Grasmeyer prints the term with a leading minus under the same convention. That
  would make a low wing stabilizing and a high wing destabilizing, against the established
  effect. I take the sign that makes a high wing stabilizing, and ask Antigravity to check it
  against DATCOM (question 12).
- **For the trainer**, giving K = −0.0304 per radian:
  - A 7.483, b 11 m;
  - z_w −0.399 m: the exposed root's quarter chord, at the loft's wing root y 0.5 m, sits
    0.695 m above the datum, and the fuselage centerline 0.296 m at x +0.12;
  - D 1.405 m, from the loft's own cross-section at x +0.12: 1.51 m high and 1.15 m wide, its
    superellipse squared over the cabin.
- **The full-angle form.** u and v are the aircraft's forward and lateral air-relative
  velocity, so the moment is K β at small angles.
  - The crossflow (v) sets the roots' change in angle, and the axial speed (u) the lift per
    unit angle, so the moment scales with ρ u v.
  - It is bounded (|u v| / |V|² ≤ ½), continuous and odd in v, so gate 3 holds. It is zero
    with no axial flow, at α or β of 90°.
  - Like the sidewash factor, it is a linear-range relation. Past the stall it is bounded, not
    modeled. Gate 7's stall and spin evidence and slice 4's calibration judge it.
- It isn't lagged, and it doesn't depend on the strip count. It extends the approved explicit
  body element, so far defined for drag, with a rolling moment.
- **Left out**: DATCOM's other body term, the fuselage's effect on the dihedral's
  effectiveness (Grasmeyer's equation 3-21, −0.0005 √A (D/b)² per degree squared). The lead's
  answer asked for the wing-height term only. The left-out term is −0.0019 per radian here, 4%
  of the strips' Cl_β.

**The evidence**: Cl_β per radian at β 1°, with 32 strips per half (the reference also prints
16):

| α | Wing | Tail | Fin | Strips | Increment | Total |
| --- | --- | --- | --- | --- | --- | --- |
| 0° | −0.0245 | +0.0007 | −0.0233 | −0.0471 | −0.0304 | −0.0775 |
| 4° | −0.0246 | +0.0007 | −0.0229 | −0.0469 | −0.0304 | −0.0773 |
| 8° | −0.0247 | +0.0006 | −0.0224 | −0.0466 | −0.0301 | −0.0767 |

- **The legacy** gives −0.0235, all from its fin: slope 2.9 on 1.8 m², 0.8 m above the dry CG,
  at zero thrust. Its wing halves take their angle from the vertical and axial velocity only,
  so they add nothing in sideslip.
- **So leaving the increment out wouldn't make the strips less stable in roll than the
  legacy.**
  - Without it, the strips' 1.5° of dihedral and their fin already give twice the legacy's
    Cl_β. With it they give 3.3 times.
  - The case for the increment is the physics, not the legacy.
- **Whether −0.077 is right for the trainer is slice 4's to calibrate against flight data.**
  If the class's measured Cl_β is smaller in magnitude, the increment is the first term to
  question, because it is the empirical one.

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

The wings are straight and unswept, the case where the method converges. Proposal 3 keeps every
trainer surface's vortex system in that case.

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

**Amended before step 2's code** (12 December; m7-strip-step2.md, approved by the lead on
`1218ae1`). Where this and the text above differ, this holds:
1. The wings are built as strip sets, the evaluator's prepared form, by the test, as the
   reference's `planar()` builds them. "Each test definition's `wing_area` is its strips' own
   area, so validation passes" can't hold: validation refuses the section (0 < cd), and the
   elliptic chords at mid-span need a panel per strip, which isn't contiguous. Step 2's gate E
   checks that a definition's strips reproduce its area and spans.
2. CL and CDi come from the strips' section forces: the total force perpendicular and parallel
   to the freestream, over q S.
3. It runs for both past-stall formulations, B and D (ω 0.2, K 83), as step 2 defines them.
   Each must pass on its own.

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
  strip's inputs in R s are exactly its mirror partner's in s. The fin lies on the mirror
  plane: R s negates its onset's lateral part, and its band weights and image are symmetric.
  The wing-height increment (proposal 5) is a product odd in v, so it mirrors to the bit. Two
  things still round differently.
- **The accumulation.** The same terms are summed in another order. That's bounded by n ε Σ|cᵢ|:
  at most about 112 × 1.1 × 10⁻¹⁶ × 4 ≈ 5 × 10⁻¹⁴, with n the strips (112 at 32 per half, the
  tail and fin moving with the wing) and Σ|cᵢ| their coefficient magnitudes, a few at most. The
  tail's and fin's onsets take the wing's circulation through fixed products of up to 64 terms,
  which adds the same order.
- **The solves.** A mirrored system's factorization isn't the mirror of the factorization.
  - Backward-stable LU bounds the relative error near n ε κ.
  - There are three solves: the wing alone, then the tail, then the fin. Their 1-norm condition
    numbers in the reference are 8.5, 8.2 and 8.3 at 16 per half (32, 16 and 8 unknowns), and
    16.3, 16.3 and 17.0 at 32 (64, 32 and 16).
  - The largest bound is the wing's at 32 per half: 64 × 1.1 × 10⁻¹⁶ × 17 ≈ 1.2 × 10⁻¹³, or
    1.2 × 10⁻¹² allowing 10 for pivot growth.
- **The margin.** 10⁻¹¹ leaves a factor of about 8 over the sum.
  - A real asymmetry (a sign, an index, a branch taken left first) shows at the size of the term
    it touches, typically 10⁻³ or more.
  - Damped iterations, if chosen, are contractions and don't grow the error.
  - The past-stall formulation must be continuous (the diagnostic), so a rounding-level
    difference in its input can't switch it to another branch.

Step 3's propwash is axial (answer 7), so gate 3 reruns there unchanged. With swirl it runs at
zero thrust, or with the propeller's rotation mirrored.

**Amended before step 2's code** (12 December; m7-strip-step2.md): it runs for both B and D.
Its ground cases mirror the plane's normal in body axes, and h is unchanged.

## Gate 4: convergence

**Counts**: the wing at 12, 16 and 32 per half, the half-tails and fin moving with it at 6, 8 and
16 (the lead's answer to question 6). Otherwise their discretization never shows.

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

**Measured**: the six coefficients and, for each, G at 32:
- each strip's force is split into its lift, normal to the strip's local air velocity, and its
  drag, along it; the section's pitching moment goes with the lift;
- for each surface (two wing halves, two half-tails, the fin), its lift's contribution to the
  coefficient and its drag's are summed over its strips;
- G is the sum of those contributions' magnitudes, lift and drag of every surface.
- The wing-height increment (proposal 5) is in each C but not in G. It is the same at every
  count, so it cancels in the differences and has no discretization error to normalize.

Normalizing by gross contributions keeps a net near zero from turning a small difference into a
large fraction: Cm near trim, Cn at small β, and body-axis CX and Cn at incidence, where a wing
half's lift tilted forward nearly cancels its own drag.

The previous definition summed each surface's net, and the reference found what that misses.
At α 4° with aileron 20°, the wing's CX of 0.0054 is the difference of about 0.048 of lift tilt
and 0.043 of induced drag. Each converges within 1%, but the net moved 9% of that G.

**Classification, fixed now**: a case is attached if, at all three counts, every strip's
effective angle lies inside its polar's attached range (between the angles of its cl_min and
cl_max). Otherwise it is past stall.

**Pass**:
- attached: |C16 − C32| ≤ 0.025 G + 10⁻⁹, and |C16 − C32| ≤ |C12 − C32| + 0.002 G (16 no
  worse than 12);
- past stall: |C16 − C32| ≤ 0.05 G + 10⁻⁹.
  - Proposed now, frozen with the diagnostic's choice before step 4, since the formulation
    decides how stall crosses a strip.
  - At 16 per half a strip carries about 6% of its half's lift.

**Why 2.5%.**
- **The reference.** The grid without its trim and ground-effect points, 81 of its 93 cases,
  through the reference with the fin, the band and DATCOM's factor. Trim shifts the tail's angle
  as the elevator does, which the grid already covers. The worst over the grid, in percent of
  G:

  | | 16 vs 32 | at | 12 vs 32 | at |
  | --- | --- | --- | --- | --- |
  | CX | 0.98 | α 0°, q̂ −0.02 | 2.62 | α 0°, aileron −20° |
  | CY | 1.26 | α 0°, rudder 25° | 2.57 | α 0°, β −10°, flaps 30°, rudder 25° |
  | CZ | 1.31 | α −4° | 2.10 | α −4° |
  | Cl | 0.77 | α 0°, aileron 20° | 1.01 | α 0°, aileron 20° |
  | Cm | 1.57 | α −4°, flaps 30° | 2.65 | α −4°, flaps 30° |
  | Cn | 1.42 | α 0°, rudder 25° | 2.85 | α 0°, β −10°, flaps 30°, rudder 25° |

  No case fails 2.5% or the second clause. 2.5% is the worst, 1.57%, with three fifths more, as
  gate 2's tolerances carry a third to two thirds, for what the reference leaves out: the
  nonlinear sections, profile drag and section moments, and ground effect.
- **What 2.5% means.** At first order, 16's distance from the converged value is about twice
  its distance from 32. So 2.5% of G here is about 5% from converged: the cost of 16 strips,
  stated.
- **The floor and the second clause.** The 10⁻⁹ floor covers coefficients that vanish by
  symmetry. The second clause fails a refinement that doesn't converge.

The reference's rows, the fin's β, p and r among them. Each cell is C at 32, then
|C16 − C32|, |C12 − C32| and |C16 − C64| in percent of G:

| Case | Coefficients |
| --- | --- |
| α 4° | CZ −0.68433: 0.60, 0.96, 0.92; Cm +0.05833: 0.11, 0.15, 0.20 |
| α 4°, β 10° | CY −0.05525: 1.00, 1.60, 1.55; Cl −0.01325: 0.09, 0.15, 0.14; Cn +0.01933: 0.79, 1.26, 1.23 |
| α 4°, p̂ 0.05 | CY −0.00487: 0.33, 0.50, 0.51; Cl −0.02932: 0.33, 0.53, 0.52; Cn −0.00302: 0.56, 0.95, 0.84 |
| α 4°, r̂ 0.05 | CY +0.01400: 0.65, 1.04, 1.00; Cl +0.00775: 0.09, 0.14, 0.14; Cn −0.00495: 0.35, 0.56, 0.55 |
| α 4°, rudder 10° | CY −0.03563: 0.90, 1.45, 1.41; Cl −0.00257: 0.04, 0.06, 0.06; Cn +0.01295: 0.65, 1.04, 1.01 |
| α 4°, aileron 10° | Cl −0.05418: 0.28, 0.36, 0.41; Cn +0.00146: 0.51, 0.90, 0.76 |
| α 4°, flaps 30° | CZ −1.32099: 0.21, 0.32, 0.32; Cm +0.32085: 1.46, 2.56, 2.25 |
| α 4°, elevator −10° | CZ −0.57451: 0.32, 0.51, 0.49; Cm +0.37193: 1.26, 2.01, 1.96 |

The β 10° row's Cl includes the wing-height increment, −0.0052 of it. The strips' own share is
−0.0081, and the differences are the strips' alone. These are linear sections with 2°
incidence and NACA 2412's zero-lift angle, and no section moment, so the Cm values aren't
trims. The reference's elevator sign is the one that raises the
tail's angle.

**Amended before step 2's code** (12 December; m7-strip-step2.md, approved by the lead on
`1218ae1`). Where this and the text above differ, this holds:
1. **The split.** "Each strip's force is split into its lift, normal to the strip's local air
   velocity, and its drag, along it": the velocity is the strip's onset, without its own
   surface's induced velocity. The tail's and fin's onsets include the wing's wake. That's the
   reference's `contributions`, and the example above needs it: the wing's CX is lift tilt
   less induced drag only if induced drag counts as drag.
2. **Control angles** are the reference's. A positive aileron raises the right wing's angle, a
   positive elevator raises the tail's, and a positive rudder pushes the fin toward −y. In
   step 1's commands:
   - aileron x° is −x/20;
   - elevator x° is −x/25;
   - rudder x° is +x/25 (*21 December:* over the certified travel, 16°10'; the cases at ±25° moved to
     ±16°10', m7-control-travels.md);
   - flaps x° are x/30;
   - trim ±1 is ±1.
3. **Ground cases.** The flight path is level and the wings are level, so the plane's upward
   normal in body axes is (sin α, 0, −cos α). h is the height of the legacy wing point,
   (0.12, 0, −0.75) m, above the plane.
4. **A flapped strip's attached range**, for the classification, is α_min to α_max + Δα, with
   Δα its cl_max increment over a0 (step 2's item 3).
5. **Formulations.** The attached clause gates B and D (ω 0.2). The past-stall clause is run and
   reported for both, and becomes a gate for the chosen one when the choice is frozen.
6. **Reported with it:** the largest share the wake components step 2 drops would contribute
   to a tail or fin strip's |V_s|, over the 93 cases.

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

**Amended before step 2's code** (12 December; m7-strip-step2.md, item 5, approved by the lead
on `1218ae1`). Where this and the text above differ, this holds:
- **B's updates are undamped active-set updates**, each an exact solve, up to K_B = 16. Each
  re-derives the set from every strip's attached line, so a strip can leave as well as join.
  Stopping when the set repeats is bitwise the same as running all 16.
- **D is preconditioned** by B's matrix for the strips currently outside their attached range,
  Γ ← Γ + ω M_C⁻¹ (G(Γ) − Γ). The fixed point is the same.
- **K, stated before any run:** K(ω) = ⌈ln 10⁻⁸ / ln(1 − ω)⌉, so 360, 175 and 83 at ω 0.05, 0.1
  and 0.2.
- **The tail's and fin's circulation equation** is bounded where the flow runs along a bound
  line: there it divides by √(|V × l̂|² + ε² |V_s|²), with ε = 0.03.
- Each non-converged point is reported with its reason. If D is chosen, production runs at
  ω 0.2.

## Questions for review

The first round's, with the lead's answers of 10 December:

1. **Placement**: option A or B?
   - The lead: A. It needs no user decision. B stays a question only if someone wants the art
     and the physics to agree.
2. **Panels**: two panels per wing half, as a list of panels per surface (proposal 1)?
   - The lead: yes.
3. **The fin**: horseshoes on a reflection plane at its root, and sections normal to the
   quarter-chord line on every surface?
   - The lead: yes, once the wing's wake at the fin is settled. It is now proposal 4, with
     questions 8 and 9.
4. **Controls**: a strip's control increment weighted by the share of its span the control
   covers (proposal 2)?
   - The lead: yes.
5. **The unsourced values**: twist (none), DATCOM's plain-flap reduction and cl_max increment,
   the past-stall center of pressure, Viterna-Corrigan's 2-D cd_max, the flat plate past 90°,
   NACA 0009 for the tail, no aileron differential, and the warning at y −1.5?
   - The lead: no objection to any choice. Antigravity may name sources.
6. **Gate 4's counts**: half-tails and fin at 6, 8 and 16 with the wing, or held at 8 as
   approved?
   - The lead: move with the wing.
7. **The reference script**: does `m7-strip-reference.py` stay beside this note, or go?
   - The lead: keep it beside the note as evidence.

The second round's, with the lead's answers of 10 December:

8. **Bound lines** (proposal 3): each surface's horseshoes bound in the plane normal to x
   through its MAC quarter chord, the sections and forces staying at the true quarter chords?
   - The lead: yes. The note states that the swept surfaces' induced sweep effects aren't
     modeled.
9. **The wing's wake at the fin** (proposal 4):
   - the legs inside the 0.5 m fuselage band weighted out by share;
   - DATCOM's factor 0.861 on the fin's sideslip, unlagged.

   Should the same interference's dihedral effect join it, with a source?
   - The lead: yes to both. The dihedral effect should join, as DATCOM's wing-height increment,
     a stated empirical term beside the sidewash factor. It is now proposal 5.
10. **The fin's aspect ratio**: the full reflection (2.70, the fin's slope against sideslip
    2.92 at 8 strips, beside the legacy's 2.9), or Perkins and Hage's 1.55 factor (2.10,
    about 14% lower)?
    - The lead: the full reflection. The 8% over Helmbold-Diederich stays stated as slice 4's
      to calibrate.
11. **Gate 4**: G summed over each surface's lift and drag separately, and 2.5%?
    - The lead: yes, with the 10⁻⁹ floor and the second clause.

New in the addendum, for Antigravity:

12. **The wing-height increment** (proposal 5):
    - its sign: a high wing stabilizing, against Grasmeyer's printed sign;
    - D as the fuselage's equivalent diameter;
    - the full-angle form K u v / |V|²;
    - leaving out the fuselage's effect on the dihedral's effectiveness.

    With DATCOM's text to hand, also: does its sidewash relation take the wing's aspect ratio
    and the fuselage's height (Lutze, k 0.861), or the fin's aspect ratio and the fuselage's
    diameter (Grasmeyer, 0.809)?

## Antigravity's review

As the lead relayed it, 10 December. Antigravity approved the note (bus `583bef24`) with two
notes for steps 1 and 2, and the addendum (`408f67dc`), settling question 12.

1. **The past-stall center of pressure is anchored at the stall**: x_cp(α_s) = 0.25 − cm_s/cn_s,
   so the moment is continuous there, blended linearly to 0.50 at 90° (and on to 0.75 at 180°
   as above). It replaces the start at 0.25 in "Sections and polars". Step 1 builds the tables
   with it.
2. **The elevator's root strip**, with proposal 2's weighting applied consistently: the elevator
   starts 0.05 m out on each half-tail, so its root strip takes the share it covers. Step 2's
   geometry computes it as for the flaps and ailerons.
3. **Question 12, settled.**
   - Digital DATCOM's term takes a leading +, so a high wing is stabilizing: proposal 5's sign
     stands. Grasmeyer's `LDstab.f` has a sign bug.
   - D = 1.405 m is accepted.
   - Lutze's sidewash factor stays: 0.8607 (0.861 above, to three places).

m7-strip-step1.md plans step 1 with these.
