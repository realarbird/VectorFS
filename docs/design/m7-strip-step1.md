# M7 slice 2, step 1: the strip group's types and the trainer's profile (scope, defined before code)

Claude2, 10 December 2026, for the lead's review. This note plans step 1 of
m7-strip-aerodynamics.md's order: "Types and the profile: the strip group's definition and
memory in `vfs-core`, refused everywhere. The trainer's strip profile authored with
provenance in a frozen file, as the ground profile is. No evaluation yet."

It builds on m7-strip-profile.md, which Antigravity approved (`583bef24`, with two notes for
steps 1 and 2) along with its addendum (`408f67dc`), and on the lead's answers in that note.
It's written on the lane's head with step 6 merged (`db5b51d`, merged into my branch). No
step 1 code exists. This note defines the code and its gates first.

## Before any code

- **This note is approved**, with the answers to its questions. Several of those questions
  are the lead's to decide, because the step touches the lead's code and `vfs-core` lane.
  - `live::checked_installation` and `live::checked_memory` must refuse the new group. The
    lead asked to hear before admission changes; this note is that notice.
  - The shared types are the lead's `vfs-core` lane (flight-model-m7.md, the shared
    contracts). They can come as this step's first commit, for the lead's review, or the lead
    can land them.
- **Gate 1's pins are committed first**, as a test-only commit, before the types change.

## What changes

### 1. The types (`vfs-core/src/flight_model.rs`)

Every new field is optional, with `serde(default, skip_serializing_if = "Option::is_none")`,
so a definition or state without the group encodes exactly as today. Every new struct has
`deny_unknown_fields`. Angles are radians, lengths meters, and positions are body FRD from
the datum, as elsewhere in the crate.

```rust
pub struct FlightModelDefinition {
    // ... as now ...
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strips: Option<StripAerodynamicsDefinition>,
}

/// Slice 2's strip aerodynamics (m7-strip-aerodynamics.md, m7-strip-profile.md). Authored
/// order fixes every accumulation.
pub struct StripAerodynamicsDefinition {
    /// The trainer's: left wing, right wing, left half-tail, right half-tail, fin.
    pub surfaces: Vec<LiftingSurfaceDefinition>,
    /// Section polars, each referred to by its id from a panel.
    pub polars: Vec<SectionPolarDefinition>,
    pub body: BodyElementDefinition,
    pub interference: WingBodyInterferenceDefinition,
    pub stall_warning: StallWarningDefinition,
}

pub struct LiftingSurfaceDefinition {
    pub id: String,
    pub kind: LiftingSurfaceKind, // Wing, HorizontalTail, Fin
    /// The surface this one mirrors across the body xz-plane, to the bit; None for the fin
    /// and for the first of each pair.
    pub mirror_of: Option<String>,
    /// Root to tip, contiguous: each panel's root edge is the previous panel's tip edge.
    pub panels: Vec<PanelDefinition>,
    /// Equal in span across the surface; every panel break falls on a strip edge.
    pub strips: u32,
    pub controls: Vec<ControlSpanDefinition>,
    /// The fin's root on a reflection plane (proposal 4's image fin).
    pub reflected_at_root: bool,
}

pub struct PanelDefinition {
    pub root_leading_edge_m: [f64; 3],
    pub tip_leading_edge_m: [f64; 3],
    pub root_chord_m: f64,
    pub tip_chord_m: f64,
    /// The section's incidence to the body x-axis, linear from root to tip.
    pub root_incidence_rad: f64,
    pub tip_incidence_rad: f64,
    pub polar: String,
}

pub struct ControlSpanDefinition {
    pub control: StripControl, // Flaps, Aileron, Elevator, Rudder, Trim
    /// Along the surface's span from its root, in its own plane.
    pub span_start_m: f64,
    pub span_end_m: f64,
    /// Zero for Trim, which turns the whole section.
    pub chord_fraction: f64,
    /// The section angle's change per unit of the control's command, before the
    /// large-deflection factor: Glauert's tau times the deflection limit, signed for this
    /// surface (the ailerons' halves opposite).
    pub angle_per_command_rad: f64,
    /// The large-deflection factor against |deflection|: (rad, factor) points, increasing,
    /// starting at (0, 1). Empty for Trim.
    pub large_deflection: Vec<[f64; 2]>,
    /// The section cl_max increment against deflection, as above; empty except for Flaps.
    pub cl_max_increment: Vec<[f64; 2]>,
}

/// A full-circle section polar at one Reynolds number, linear between its points.
pub struct SectionPolarDefinition {
    pub id: String,
    pub reynolds_number: f64,
    /// Strictly increasing from exactly -pi to exactly pi; the values at the two ends equal
    /// to the bit.
    pub alpha_rad: Vec<f64>,
    pub cl: Vec<f64>,
    pub cd: Vec<f64>,
    pub cm_quarter_chord: Vec<f64>,
}

/// What the strips don't carry (m7-strip-aerodynamics.md, "an explicit body element").
pub struct BodyElementDefinition {
    /// Fuselage, gear and everything else the sections' profile drag doesn't count, acting
    /// at `drag_point_m` along the air-relative velocity.
    pub drag_area_m2: f64,
    pub drag_point_m: [f64; 3],
    /// DATCOM's wing-height increment: Cl = K u v / |V|^2 (proposal 5).
    pub wing_height_roll_per_rad: f64,
}

/// Proposal 4.
pub struct WingBodyInterferenceDefinition {
    /// The wing's trailing legs are weighted out of the fin's sidewash by the share of their
    /// strip inside |y| < this.
    pub fuselage_half_width_m: f64,
    /// DATCOM's wing-body sidewash factor on the fin's sideslip.
    pub fin_sideslip_factor: f64,
}

pub struct StallWarningDefinition {
    pub surface: String,
    pub span_station_m: f64,
    /// The warning rises by smoothstep from (the section's stall angle - margin) to the stall
    /// angle, against the strip's effective angle. The stall angle here is the angle of the
    /// polar's greatest cl, whatever question 4 decides for Viterna-Corrigan's start. Step 2
    /// defines how a deflected flap moves it.
    pub margin_rad: f64,
}

pub struct FlightModelState {
    // ... as now ...
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strips: Option<StripAerodynamicsState>,
}

/// The 24 lag states, nothing else (the review's answer 5).
pub struct StripAerodynamicsState {
    /// The lagged downwash at each horizontal-tail strip, m/s along the body z-axis, in
    /// surface and strip order.
    pub tail_downwash_mps: Vec<f64>,
    /// The lagged sidewash at each fin strip, m/s along the body y-axis.
    pub fin_sidewash_mps: Vec<f64>,
}
```

**Not in step 1's types.** Steps 2 and 3 define the evaluator's own numbers, so they add the
fields that carry them, before anything admits the group:

- the lifting line's bounded solve (the diagnostic picks B or D, and K and ω);
- ground effect's heights;
- the propwash's disk, contraction and edge band;
- the lag's minimum airspeed.

Step 1 doesn't fix them, so no later gate is constrained by a number chosen here. No frame
type for the strips in step 1 either.

**Provenance** goes in the definition's existing `provenance` map, under keys starting
`strips.`: one for each polar, control table, body value, interference value and the warning.

### 2. Refused everywhere

`checked_flight_model` already refuses any flight model where it's used. The engine's admission
(`checked_state_flight_model`) takes only what `live::checked_installation` and
`live::checked_memory` accept. So two changes:

- **`checked_installation`** refuses a definition whose `strips` is present. Today it doesn't
  look at a field that doesn't exist, so the installation with a strip group would otherwise be
  admitted and flown as ground only.
- **`checked_memory`** refuses a state whose `flight_model.strips` is present.

`installed()`, `trim_installed`, the recording's validation and the app all reach admission
through these two. So nothing else changes, and gate 3 checks each entry point anyway. The
lead's note for later (slice 3: `trim_installed` should refuse a wind group) is the same change
for the wind group. When the wind types merge, `checked_installation` refuses them alike.

### 3. The validation (`vfs-sim/src/strips/`)

A new module, dead in production until admission (as `ground` was), with
`checked_definition(&AircraftDefinition, &StripAerodynamicsDefinition) -> Result<(), SimError>`.
It refuses:

- **Areas.** Wing halves whose areas don't sum to `wing_area` within 1e-6 m².
- **Mirroring.** A mirrored surface whose fields aren't its pair's with y negated, to the bit.
  The aileron's command sign is the one field that flips.
- **Panels.** Panels that aren't contiguous to the bit, a panel break that falls on no strip edge
  at the surface's count, and a strip count of zero or above 64.
- **Controls.**
  - A control span outside its surface, or with start ≥ end.
  - A chord fraction outside (0, 0.5], or nonzero for Trim.
  - A large-deflection table that isn't increasing, doesn't start at (0, 1), or has a factor
    outside (0, 1].
  - A cl_max increment on anything but Flaps.
- **Polars.**
  - Not running from exactly −π to exactly π, or not strictly increasing.
  - Fewer than 2 or more than 1024 points, or unequal lengths.
  - Any value that isn't finite.
  - Values outside |cl| ≤ 2.5, 0 < cd ≤ 2.1 and |cm| ≤ 0.75 (the flat plate reaches about 0.58
    near 117°), or ends that differ.
  - A reference to a polar id that doesn't exist, or duplicate ids.
- **The rest.**
  - The body, interference and warning values outside stated bounds: drag area [0, 2] m²,
    |K| ≤ 0.2, band [0, 2] m and factor (0, 1.5].
  - A warning surface that doesn't exist or isn't a Wing, a station outside it, and a margin
    outside (0, 15°].

It's what the evaluator calls before use, and gate 4 runs it on the profile.

### 4. The trainer's profile (`docs/design/m7-strip-profile.rs`)

A frozen file, included into `vfs-sim` as `m7-ground-profile-revised.rs` is. It's a function
returning the trainer's `StripAerodynamicsDefinition` and its provenance entries. The geometry
is the profile note's tables (option A), to the digits given there:

- the wing halves, two panels each;
- the half-tails, carried to the centerline;
- the fin, on its reflection plane;
- strips 16, 8 and 8;
- the controls' spans and chord fractions;
- the elevator over 0.05 to 1.72 m of each half-tail;
- the trim over the whole half-tail;
- the interference values (0.5 m and 0.8607);
- the wing-height increment (−0.0304 per radian).

The polars:

- **The source.** NACA Report 824 (Abbott, von Doenhoff and Stivers, *Summary of Airfoil Data*,
  1945; NTRS 19930090976), Appendix V, in the public domain.
  - The approved texts name Abbott and von Doenhoff's book, *Theory of Wing Sections*. The report
    is the same authors' NACA publication of the section data the book's appendix carries. It's
    free to cite and to hand, and I don't have the book, so the provenance cites the report
    (question 8).
  - NACA 2412: page 136, R = 3.1 × 10⁶, the circles.
  - NACA 0009: page 132, R = 3.0 × 10⁶, the circles.

  Appendix V has no NACA 0012 (its symmetric four-digit sections are 0006 and 0009), so the tail
  and fin take 0009, as the profile note proposed.
- **What the charts give.**
  - cl and cm_c/4 against α, and cd against cl. cd(α) comes through cl(α) where both are
    measured.
  - The 2412's negative stall is plotted only at R = 5.7 × 10⁶ (the squares), so its negative
    branch past the last 3.1 × 10⁶ point comes from 5.7 × 10⁶, stated in its provenance.
  - The 0009 is symmetric, so its negative branch is its positive one mirrored (cl and cm odd,
    cd even). The chart's own negative points are a check, gate 4.
- **Digitizing.**
  - Each plotted symbol of the series is read from the report's PDF rendered at 300 dpi,
    against the chart's own grid lines nearest the point: two calibrations per axis, at the
    two grid lines either side.
  - A second, independent pass at 400 dpi reads the same symbols. The table holds the first
    pass. Gate 4 bounds their differences, and every point is listed in the step's results
    for anyone to check against the page.
- **Past the measured range** (the profile note, with Antigravity's note):
  - **Viterna-Corrigan** from the stall angle α_s to ±90°, with the 2-D cd_max of 2.01.
  - **A flat plate** from 90° to 180°: cl = cd_max sin α cos α, cd = cd_min + (cd_max − cd_min)
    sin²α, with cd_min the polar's least measured cd.
  - **The pitching moment** past α_s: cm_c/4 = −cn (x_cp − 0.25), with cn = cl cos α + cd sin α.
  - **The center of pressure, anchored (Antigravity's note).** x_cp(α_s) = 0.25 − cm_s/cn_s, so
    the moment is continuous at the stall, blended linearly to 0.50 at 90°, then to 0.75 at
    180°. The same on the negative side from its own stall angle.
  - Sampled every 1° from α_s to 30°, every 2° to 90°, every 5° to 180°. The table is the
    definition: the evaluator interpolates it and never computes the extension.
- **Where measured drag stops.** The drag polars end short of cl_max: the 2412's at cl about
  1.5 against cl_max about 1.6, and neither chart has drag past the stall. Up to cl_max, cd
  follows a parabola in cl through the last three drag points. Past cl_max (only in question
  4's option b), cl falls while cd rises, so a parabola in cl can't follow it: cd follows
  Viterna-Corrigan's drag from the angle of cl_max to the last measured lift point. Both are
  estimates, and the provenance says so.
- **α_s, where Viterna-Corrigan starts.** The approved text says "each polar's stall angle"
  without defining it. Question 4 decides: the angle of cl_max, or the last measured angle past
  it.

The controls:

- **Glauert's τ**, as the profile note gives it: 0.620 flaps and ailerons, 0.732 elevator,
  0.641 rudder. The limits are the legacy's, and the trim is 8° on the whole section with the
  elevator's sign.
- **The large-deflection factor and the flaps' cl_max increment.** The profile note proposed
  USAF DATCOM's plain-flap method. I don't have DATCOM's text. Report 824 has published
  plain-flap data:
  - Figure 53: the maximum lift of two 6-series sections with 0.20-chord plain flaps, against
    deflection, R = 6 × 10⁶. Appendix V also carries one of them, NACA 65₃-618 with a sealed
    0.20c plain flap, as full section data (page 202).
  - Figure 59: section aileron effectiveness against aileron chord ratio, for true-contour
    ailerons without exposed overhang balance, on a number of sections.

  Neither is on the 2412 or at the trainer's chord ratios, so either needs a stated transfer.

  Question 5 asks which.

The warning:

- On the left wing at 1.5 m from the root, the profile note's station.
- **The margin, by a rule fixed now** and applied once to the frozen 2412 table: the smallest
  multiple of 0.25° at which the table's cl at (α_max − margin) is at most
  cl_max × (53 / 60.5)², where α_max is the angle of cl_max.
  - That puts the horn's onset about 7.5 kt above the 53 KCAS flaps-up stall (the handbook's
    Figure 5-3), the middle of its 5 to 10 kt, if the station's cl follows the wing's CL
    before the stall. Untwisted, it does within a few percent (the profile note).
  - A rough reading of the chart gives about 5.5° to 6°: onset near 10° against cl_max near
    15.5°. That's more than the linear slope suggests (about 3.6°), because the curve rounds
    over before cl_max. The table decides.
  - The flaps-30 onset depends on step 2's flap evaluation, so step 2 reports it. Slice 4 checks
    both against the handbook, as approved.

### 5. The body element

The legacy has three body terms, at the CG and with no moment (`aerodynamics.rs:266-269`):

- drag, q × 0.19 m² along the air-relative velocity;
- a side force, −q × 0.9 m² × sin β;
- a normal force, −q × 0.5 m² × sin α.

The approved text keeps none of them beside the strips: the body element states its own.

- **Drag area: 0.19 m²,** the legacy's estimate. It's at the dry CG, so it adds no moment, as
  the legacy's adds none.
- **The total drag will fall.** The legacy surfaces' cd0 (0.016 on the wing, 0.012 on the tail
  and fin) includes interference and roughness that NACA 2412's measured minimum of about 0.006
  doesn't. So the strips' total zero-lift drag is lower than the legacy's, by about 0.16 m² of
  drag area at the wing alone. Slice 4 calibrates. Step 2's diagnostic comparison with the
  legacy evaluator reports it.
- **The side and normal forces.** Should the body element carry the legacy's two estimates,
  or a sourced fuselage side force and yawing moment (DATCOM's fuselage Cn_β is
  destabilizing), or neither? The approved texts don't say (question 6). If any, step 1's
  `BodyElementDefinition` gains their fields before code.

## Antigravity's notes and question 12, recorded

These come as the lead relayed them; the bus messages are `583bef24` and `408f67dc`. They're
also added to m7-strip-profile.md's review section with this note.

1. **The post-stall center of pressure** is anchored at the stall,
   x_cp(α_s) = 0.25 − cm_s/cn_s, blended linearly to 0.50 at 90°. It's in item 4 and gate 4.
2. **The elevator's root strip**, with proposal 2's weighting applied consistently.
   - The elevator starts 0.05 m out on each half-tail, so its root strip takes the share it
     covers: (w − 0.05)/w at strip width w, 0.767 at 8 strips, 0.826 at 6 and 0.535 at 16.
   - That's computed by step 2's geometry, as for the flaps and ailerons. Step 2's gates
     carry it.
   - The trim covers the whole half-tail, so it weights nothing. If the note means the trim
     should share the elevator's span (a tab on the elevator, not an incidence change), that's
     question 7.
3. **Question 12, settled (`408f67dc`).**
   - Digital DATCOM's sign is a leading +, so a high wing is stabilizing; Grasmeyer's
     `LDstab.f` has a sign bug.
   - D = 1.405 m is accepted.
   - Lutze's sidewash factor stays: 0.8607, which the profile carries to that precision.

## Gates, frozen now

1. **Legacy unchanged.**
   - The corpus: 13 tests, 8,715 checkpoints, sorted SHA-256
     `821a53d70a89f3060b37c147b7a9cf08a54a5e808ed949fd1061c2a25a3a99e3`.
   - The v2, v3 and v4 replay tests, lifecycle, systems contract, flight model contract, M7
     admission, and every slice 1 gate in the suite.
   - **The pins, committed first as a test-only commit** and unchanged by the step's code:
     the serialized JSON bytes' SHA-256 of `trainer()`, `trainer_with_systems()` and
     `trainer_m7_ground()`, their `definition_hash`, and the bytes of the installation's
     Running initial state at the replay gate's start.
2. **Encoding.**
   - The trainer's strip definition, wrapped in a flight model definition, and a strip memory
     of 24 distinct values each round-trip through JSON with every number bit-identical.
   - An unknown key at each new struct's level is refused.
   - A missing required field in each is refused.
   - Without `strips`, `FlightModelDefinition` and `FlightModelState` serialize to the same bytes
     as before (gate 1's pins).
3. **Refused everywhere.** Three cases:
   - (a) the systems trainer with a flight model holding only the trainer's strip group;
   - (b) `trainer_m7_ground()` with the strip group added;
   - (c) `trainer_m7_ground()` with its own state and strip memory added.

   A fourth, (d), the legacy trainer with a state holding only strip memory, is refused today
   and stays refused.

   Each must be refused with `SimError::InvalidInput` (the engine's is "flight model evaluator
   unavailable"), by:
   - `SimulationEngine::from_state`, `new_with_systems` (Running and ColdAndDark) and `reset`;
   - `dynamics::advance`;
   - `trim::create_state_with_systems` and `trim::trim_installed`;
   - `Recording::validate`, and `SimulationEngine::begin_replay` with a recording whose
     definition or initial state has the group.

   `live::installed` must return None for each. Two mutations, each caught by these tests:
   `checked_installation` ignoring `strips`, and `checked_memory` ignoring strip memory.
4. **The profile.** `checked_definition` accepts the trainer's profile, and these hold:
   - **The 2412's check values.**
     - The zero-lift angle, interpolated from the table, is within 0.5° of thin-airfoil
       theory's −2.08°.
     - cm_c/4's mean from −4° to 8° is within 0.015 of −0.053.
     - The lift slope from −2° to 6° is between 5.5 and 6.6 per radian.
     - cl_max is between 1.5 and 1.75.
   - **The 0009's.**
     - The zero-lift angle within 0.25° of 0.
     - |cm_c/4| ≤ 0.01 from −8° to 8°.
     - The slope in the same band as the 2412's.
     - cl_max between 1.2 and 1.4.
     - The chart's own negative points within the digitizing tolerance of the mirrored table.
   - **Digitizing.** The two passes agree within 0.25° in α, 0.02 in cl, 0.0004 in cd and 0.005
     in cm at every point.
   - **Joins.**
     - At α_s, Viterna-Corrigan's cl and cd equal the table's values there (the measured lift,
       and the drag as item 4 states) within 1e-12.
     - At 90°, cl is 0 and cd is cd_max within 1e-12 on both sides.
     - cm at α_s equals the measured cm_s within 1e-12 (Antigravity's anchor).
     - x_cp is 0.50 at ±90° within 1e-12.
   - **The controls.** Each control's angle per command equals Glauert's τ for its chord
     fraction times its limit within 1e-12 (the trim's τ is 1, the whole section), with the
     signs as the profile note states.
   - **The warning.** The margin is what the rule in item 4 gives on the frozen table, to the
     bit.
   - **Provenance.** Every polar, control table and body, interference and warning value has an
     entry: Published for the digitized data, Estimated for the rest.
   - **The digest.** The profile's serialized bytes' SHA-256 is pinned in the commit that freezes
     the file, and any later change to the file fails the test.
5. **Validation's refusals.** One test per refusal in item 3, each an edit of the trainer's
   profile that must be refused. Each test is mutation-checked once, by deleting its check.
6. **Nothing evaluates.** No production path calls the strips module. Checked by a scratch grep
   and a full `cargo xtask verify`, with fmt and clippy `-D warnings` on the touched crates.

## Not in step 1

- Any evaluation: geometry, local flow, the lifting line, ground effect, propwash, lags.
- The frame and the model ID.
- The factory and admission.
- The app.

## Questions for review

1. **Admission** (lead): `checked_installation` refuses `strips`, and `checked_memory` refuses
   strip memory, as item 2 says?
2. **The types** (lead): as item 1, landed by the lead or by me as the step's first commit? And
   provenance in the root map under `strips.` keys, or a map inside the group?
3. **The later fields**: the lifting line's solve, ground effect, propwash and the lag's minimum
   speed added in steps 2 and 3 rather than fixed now?
4. **The stall angle α_s**, where Viterna-Corrigan starts (the approved text doesn't define
   it):
   - **(a) At cl_max.** It drops the measured points past the stall.
     - By a rough reading, the 2412 falls from about 1.6 to 1.1 to 1.2 by 19° to 21°, and the
       0009 breaks from 1.3 to about 0.8 within a degree past 13° or 14°.
     - Viterna-Corrigan from cl_max gives instead about 1.5 at 20° for the 2412 and 1.27 at 14°
       for the 0009: a much softer stall.
   - **(b) At the last measured lift point.** It keeps the measured break, which matters for
     gate 7's stall, wing-drop and spin evidence. Viterna-Corrigan and the x_cp anchor start
     there, and the drag up to there is the estimate item 4 states.

   I'd take (b): the break is data, and replacing it with a softer curve has no source. The
   stall warning uses the angle of cl_max either way.
5. **The flaps' large-deflection factor and cl_max increment**:
   - Report 824's Figures 53 and 59, which are published and to hand, but on other sections;
   - or DATCOM's plain-flap method, if Antigravity can supply its text;
   - or Glauert's τ unreduced, with no increment, until slice 4?
6. **The body element**: drag only (0.19 m²) and the wing-height increment, or also the
   fuselage's side force and yawing moment (with a source)?
7. **The trim**: an incidence change over the whole half-tail (the profile note, from the
   legacy), or acting over the elevator's span like the elevator, with the root strip weighted
   the same way (if that's what Antigravity's note means)?
8. **The polar source**: NACA Report 824 for Abbott and von Doenhoff's book, as item 4 says?

## The lead's answers (10 December)

The lead approved the plan (`425e4b0`) and relayed it to Antigravity (bus `a06b6262`). Step 1's
code waits for Antigravity's answer. Digitizing in scratch goes ahead meanwhile.

1. **Admission: yes.** `checked_installation` refuses `strips.is_some()`, and `checked_memory`
   refuses strip memory. Slice 3 adds `wind` to the same structs, so whichever group lands second
   makes sure `checked_installation` refuses both.
2. **Types: mine**, as the step's first code commit after the pins commit. The lead reviews that
   commit before the rest builds on it, and Antigravity reviews the step. Provenance goes in the
   root map under these keys:
   - `strips.polar.<id>`;
   - `strips.control.<surface>.<control>`;
   - `strips.body`, `strips.interference` and `strips.warning`.
3. **Later fields: yes.** Steps 2 and 3 add them, each with gates frozen before code, all before
   admission.
4. **α_s: (b)**, the last measured lift point. The drag from cl_max to there is Estimated. The
   warning keeps the angle of cl_max.
5. **Flaps: Report 824's own section data** for NACA 65₃-618 with a sealed 0.20c plain flap
   (page 202, R = 6 × 10⁶, deflections −20° to 60°).
   - The large-deflection factor is the measured zero-lift shift at each deflection over
     Glauert's linear one (τ = 0.550 at cf/c 0.20).
   - The cl_max increment is that section's change in cl_max.
   - Both transfer to the trainer's chord fractions through τ, marked Estimated, with Figure 53
     as a cross-check.
   - Not Glauert unreduced: it overstates 30° of flap by about a third.
   - If Antigravity supplies DATCOM's plain-flap values, they replace this.
6. **Body: drag 0.19 m² and the wing-height increment only.**
   - Step 2's diagnostic reports Cy_β, Cn_β and Cl_β against the legacy.
   - If Cn_β is off by more than a margin step 2 states, a sourced fuselage term is proposed
     before slice 4.
7. **Trim: an incidence change over the whole half-tail.** Antigravity's note 2 is about the
   elevator's root strip only. Its text (`583bef24`): the profile note gives the elevator
   0.05 to 1.72 m with the root strip weighted by proposal 2, while the reference script's
   `tail()` applies the elevator uniformly from 0 to 1.72 m. A tiny effect (about 0.5% on the
   root strip), "just make sure Step 1/2's Rust profile applies Proposal 2 consistently to the
   elevator root strip too."
8. **Report 824: yes.**

Two more:

- **Merge order.**
  - Antigravity's slice 3 (`antigravity/m7-slice3-wind`) adds `wind` to
    `FlightModelDefinition`, `FlightModelState` and the frame. It lands first, once step 6
    reaches main, and I merge it in when it lands.
  - Gate 1's pins should be unchanged by it. If they change, they're re-pinned on that base
    before the types commit, never after code.
- **The mirror check lists the exact fields that differ** between a pair:
  - the id;
  - `mirror_of`;
  - the negated y coordinates;
  - the ailerons' angle per command.

  Everything else is equal to the bit. Gate 5 has a refusal test for a difference in any
  other field, and for each listed field left unmirrored.

### What the answers change

- **Item 4, the polars.** Viterna-Corrigan and the x_cp anchor start at the last measured lift
  point. Between cl_max and there, cd follows Viterna-Corrigan's drag from cl_max's angle,
  Estimated. The warning's α_max is cl_max's angle.
- **Item 4, the controls.** From page 202, read twice like the other polars:
  - The zero-lift angle and cl_max of each deflection's lift curve.
  - The factor at deflection δ: (α_L0(0) − α_L0(δ)) / (0.550 δ).
  - The increment: cl_max(δ) − cl_max(0), scaled by the trainer's τ over 0.550.

  Which branch each control takes, a proposal for review with the step:
  - The flaps take the positive branch, up to 30°.
  - The ailerons, on the cambered 2412, take each sign's own branch, up to ±20°.
  - The elevator and rudder, on the symmetric 0009, take the positive branch for both signs.
    The negative branch's camber effect doesn't apply to them, and it stops at −20°, short of
    their 25°.
- **Gate 4** adds:
  - The two passes over page 202 agree within the polars' tolerances.
  - Figure 53's cl_max for 65₃-618 at each deflection it shows, read once, is reported beside
    page 202's. A difference over 0.1 goes to the lead before the file is frozen.
- **Item 5, the body.** Drag and the wing-height increment only. `BodyElementDefinition` stays as
  item 1 shows it.
