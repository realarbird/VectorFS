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

**Revised in review.** `ControlSpanDefinition` gains `deflection_per_command_rad`, and the
tables' rules change: "Antigravity's review", below, items 1 and 5.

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

It's what the evaluator calls before use, and gate 4 runs it on the profile. Antigravity's
review, below, makes this list exact and adds to it (items 2 to 5 and 7), and adds
`strips::checked_memory` (item 6).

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
       (Revised before the gated pass: cl and cm within |α| ≤ 8° only. See "The lead's answers
       on the types".)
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

## Antigravity's review (bus `a33df644`) and what it changes

Antigravity approved the plan on `425e4b0` and agrees with the lead's answers 4 to 7. It has no
DATCOM text, so page 202 stands for the flaps. The lead relayed eight catches. Each is folded in
below. Where this section and items 1 to 3 or the gates differ, this section holds.

### 1. The control's deflection (the type catch)

Step 2 needs the physical deflection to look up the two tables, and `ControlSpanDefinition` had
only the section angle. It gains a signed deflection, which also gives each table's lookup its
sign:

```rust
pub struct ControlSpanDefinition {
    pub control: StripControl,
    pub span_start_m: f64,
    pub span_end_m: f64,
    pub chord_fraction: f64,
    /// The control's deflection per unit of its command: the legacy's limit, signed so that
    /// a positive deflection raises the section's cl as step 2 orients the surface (trailing
    /// edge down on the wing and half-tails). The signs are the legacy's: the ailerons'
    /// halves opposite, and the elevator and trim negative, since a positive command lowers
    /// the half-tails' cl (`aerodynamics.rs:226`).
    pub deflection_per_command_rad: f64,
    /// tau(chord_fraction) x deflection_per_command_rad, tau = 1 for Trim (gate 4).
    pub angle_per_command_rad: f64,
    /// The large-deflection factor against the signed deflection (below).
    pub large_deflection: Vec<[f64; 2]>,
    /// Flaps only (below).
    pub cl_max_increment: Vec<[f64; 2]>,
}
```

- A command runs from −1 to 1, and from 0 to 1 for the flaps, as `checked_controls` clamps
  it. So a control reaches deflections from −|d| to |d|, and the flaps from 0 to d, where d is
  `deflection_per_command_rad`. Whether step 2 feeds the command or the lagged surface state
  (`s.surfaces`, over its limit, as the legacy does) is step 2's, with its gates.
- **Validation.** `deflection_per_command_rad` finite and nonzero, with |d| ≤ π/2; positive
  for Flaps. `angle_per_command_rad` finite, nonzero and of the same sign.
- **Gate 4** checks `angle_per_command_rad == tau(chord_fraction) × deflection_per_command_rad`
  within 1e-12, with Glauert's tau and tau = 1 for Trim, and each sign the legacy's.
- I took the signed field over an unsigned `max_deflection_rad`: the sign is what picks the
  ailerons' branch (2b918bd's proposal), and it's stated once instead of being read from the
  angle's sign.

### 2. Finiteness

`checked_definition` refuses a non-finite number anywhere in the group: every panel coordinate,
chord and incidence; every control span, fraction, deflection, angle and table entry; the body,
interference and warning values; and each polar's Reynolds number and points. The Reynolds
number must also be positive.

### 3. Panels, spans and the strip edges, exactly

- **A panel's span.** Its spanwise step is the leading edges' (Δy, Δz) from root to tip, and its
  span l = hypot(Δy, Δz), in the surface's plane. Sweep (Δx) isn't span.
- **Refused:**
  - an empty panel list;
  - a root or tip chord ≤ 0;
  - a panel with l = 0;
  - a reversed panel: a step whose dot product with the first panel's step is ≤ 0;
  - panels that aren't contiguous: each root leading edge equal to the previous tip leading
    edge, and each root chord and root incidence equal to the previous tip's, by f64 `==`.
- **The surface's span** S = l₁ + l₂ + … in panel order, and n is its strip count, 1 to 64.
- **The strip-edge check.** At each panel break s_k = l₁ + … + l_k (k < the panel count),
  q_k = (s_k × n) / S, computed in that order. Refused unless |q_k − round(q_k)| ≤ 1e-9 and
  1 ≤ round(q_1) < round(q_2) < … ≤ n − 1, so every panel holds at least one strip.
  - The trainer's wing passes exactly. Both panels have the same step (2.75, −0.072), so
    s_1 = l and S = l + l, and q_1 = (16 l)/(2 l) = 8 to the bit.
- **Spans along the surface** (control spans, the warning's station) are distances from the
  root along the panels in this measure, from 0 to S. Refused: a start < 0, start ≥ end, or an
  end > S × (1 + 1e-9). The profile converts the note's y stations to this measure: a station
  y on a panel is at s_root + l × (y − y_root)/(y_tip − y_root).
- **The wing's area**, for the area check, is the planform projected on the body xy-plane:
  Σ (root chord + tip chord)/2 × |Δy| over every Wing panel, within 1e-6 m² of `wing_area`.
  - The profile note's 4-decimal chords give 16.170275 m², outside that tolerance. So the
    profile writes them as the expressions they come from: the loft's 1.62 and 1.13 × (16.17 /
    16.4725). Those sum to 16.17 within 1e-15.

### 4. Surfaces and mirroring

- **Refused:**
  - an empty or duplicate surface id;
  - no Wing;
  - a `mirror_of` naming no surface, naming itself, or naming a surface that itself has a
    `mirror_of` (a chain);
  - two surfaces naming the same one.
- **Within a pair, the fields that differ are only these:**
  - `id`;
  - `mirror_of`;
  - every y coordinate, negated;
  - the ailerons' `deflection_per_command_rad` and `angle_per_command_rad`, negated.
- **Everything else is equal**, compared with f64 `==` after the finiteness check, which is
  equality to the bit except that 0.0 equals −0.0:
  - kind and `reflected_at_root`;
  - the panel count, and each panel's x and z coordinates, chords, incidences and `polar`;
  - the strip count;
  - the control count and order, and each control's kind, spans, chord fraction, both tables,
    and the deflection and angle of every control but the ailerons.
- **Gate 5** has a refusal for a difference in each field group above, and for each listed
  field left unnegated.

### 5. Control tables

- **Placement.** Flaps and Aileron on a Wing, Elevator and Trim on a HorizontalTail, Rudder on a
  Fin. Each control at most once on a surface, since the provenance key
  `strips.control.<surface>.<control>` names one table.
- **Trim.** Chord fraction 0. Both tables must be empty.
- **`large_deflection`, every other control. Empty is refused**, not read as a factor of 1: a
  factor of 1 everywhere is written as its points.
  - Points (δ, factor) against the signed deflection, with δ strictly increasing and finite.
  - The point (0, 1) is one of them, exactly.
  - Its ends reach the control's range: the first δ ≤ −|d| (≤ 0 for the flaps) and the last
    δ ≥ |d|. So the evaluator never extrapolates.
  - Every factor is in (0, 1].
  - This replaces Antigravity's non-negative table starting at (0, 1). 2b918bd proposes each sign's
    own branch for the ailerons, which an |δ| table can't hold. The flaps' table starts at
    (0, 1). Gate 4 checks that the elevator's and rudder's tables, the positive branch for both
    signs, are symmetric to the bit.
- **`cl_max_increment`, Flaps only, and required there.**
  - Points (δ, Δcl) with δ strictly increasing, non-negative and finite, starting at (0, 0),
    and the last δ ≥ d.
  - 0 ≤ Δcl ≤ 2.
  - Any other control with a non-empty table is refused.

### 6. Strip memory

Step 1 adds `strips::checked_memory(&StripAerodynamicsDefinition, &StripAerodynamicsState)`. It
refuses:

- a `tail_downwash_mps` whose length isn't the sum of the HorizontalTail surfaces' strip counts;
- a `fin_sidewash_mps` whose length isn't the Fin surfaces' sum;
- any value that isn't finite.

`live::checked_memory` still refuses `strips.is_some()` unconditionally until admission. Gate 5
has a refusal test for each of the three, on the trainer's profile, and a 24-value memory is
accepted.

### 7. The polars' ends

- The profile writes `-std::f64::consts::PI` and `std::f64::consts::PI` literally, not through
  `to_radians()`.
- Validation compares the ends with those constants to the bit.
- The 2412's negative branch takes R = 5.7 × 10⁶ points only below the 3.1 × 10⁶ series' least
  measured angle. Gate 4 checks α strictly increasing across that join and lists its two
  angles. Validation's monotonic check covers every point anyway.

### 8. Slice 3's wind

When `trainer_m7_ground_wind()` is on my branch:

- Gate 1 pins its JSON bytes' SHA-256 and `definition_hash`, in a test-only commit before any
  further code.
- Gate 3's cases are repeated on it: with the strip group added, with strip memory added, and
  with both. Each must be refused by `checked_installation`, `checked_wind_installation`
  and `checked_memory`, and by the entry points gate 3 lists, on `GROUND_WIND_MODEL_ID` too.

If the types land first, the merge adds this. If slice 3 lands first, the types commit includes
it.

### The commits

1. Gate 1's pins, test-only, on the lane's head.
2. The types, with item 2's refusals and gates 2 and 3, for the lead's review. Nothing builds on
   them until that review.
3. The validation module and `strips::checked_memory`, with gate 5.
4. The profile, digitized, frozen with gate 4.

(Swapped in review: the profile comes first. See "The lead's answers on the types".)

### Gate 3 and gate 2, made exact before they run

Reading the entry points for the types commit, before gate 3 has run, showed three places where
its text can't hold as written, and one gap:

- **The recording's error.** `Recording::validate` checks a v4 recording's aircraft with
  `checked_installation` inside its compatibility check. So a definition with the group is
  refused there, as every definition `checked_installation` refuses is today, with
  `SimError::InvalidRecording("incompatible version, aircraft or duration")`, not
  `InvalidInput`. Changing that error would change it for every refused flight model, so the
  gate takes it as it is:
  - `Recording::validate` and `begin_replay` with the group in the recording's definition
    (cases a and b, the header's digest set to that definition's): that `InvalidRecording`.
  - With strip memory in the recording's initial state (cases c and d): `InvalidInput("flight
    model evaluator unavailable")`, from the state's validation.
  - `begin_replay` leaves the engine unchanged after each.
- **The entry points that take no state.** `new`, `new_with_systems` (Running and ColdAndDark),
  `create_state_with_systems` and `trim_installed` build their own state. They take cases a and b
  only. `new` is added to the list.
- **`live::installed` for case c.** It admits by `checked_installation`, which accepts the
  factory, and looks for ground memory. So it needs its own check on strip memory to return
  None for c. That check gets a third mutation, caught by the in-crate test of `installed`.
- **The group.** The trainer's profile doesn't exist until the profile commit. So the types
  commit runs gates 2 and 3 on a stated test group: two wing halves, the half-tails and a fin,
  one polar, and every field. Gate 2's numbers include −0.0, the least subnormal, 0.1 + 0.2, π
  and 1e300, to show the round trip is to the bit. The profile commit repeats gate 2's round
  trip and gate 3's cases with the trainer's group.

## The digitizing procedure, settled before the gated passes (10 December)

Two questions from the scratch digitizing went to the lead before anything was frozen. These
are the lead's answers, as plan changes. Antigravity reviews them with the pins commit. No gated
pass has run.

### Coincident symbols

On the 2412's lift chart, four series overlap: the 3.1M circles, the 5.7M squares, the 8.9M
diamonds and the 5.7M rough triangles. In the linear range, each test angle has 2 to 5
symbols within one symbol diameter, spread 0.02 to 0.09 in cl. Neither the shape classifier nor a
zoomed look can reliably single out the circle there. So item 4's "each plotted symbol of the
series is read" becomes:

- **(a)** The series' own symbol is read wherever the shape score and a zoomed check single it
  out.
- **(b)** Where symbols of different series coincide within one symbol diameter, the group's
  center is read and marked "coincident" in the provenance, with its spread.
  - The provenance also records how many symbols the group has, and their shapes wherever the
    classifier can see them, even if it can't single out the circle. A group that includes a
    rough-series triangle is biased low, since standard roughness lowers the slope, and this
    shows it.
- **(c)** Gate 4's two-pass agreement applies to whatever each pass reads. A point read as one
  symbol in one pass and as a group in the other is reported, not reconciled.
- **The linear-range fits** (slope, zero-lift angle and the cm mean) are made from the points as
  (a) and (b) read them. The same fits from NACA's faired curve, traced at the test angles, are
  reported beside them as a cross-check, not a gate input. A disagreement larger than the gate's
  tolerance is stated.
- **cl_max and every point past the stall** come only from symbols identified as the series' own
  under (a). There they separate, so nothing changes; this states the rule.
- The cm check stays as frozen.

### The large-deflection factor, normalized

From page 202, at each deflection δ the measured shift is s(δ) = α_L0(0) − α_L0(δ), and the raw
factor is r(δ) = s(δ) / (0.550 δ): 2b918bd's definition, (i).

- **The normalizer, per sign.** N₊ and N₋ are each the least-squares slope through the origin of
  s(δ) against 0.550 δ, Σ s·x / Σ x² with x = 0.550 δ, over the deflections where the factor is
  flat:
  - positive: +5° and +10°;
  - negative: −5° and −10°, and also −15° and −20° where each one's raw factor is within 0.03 of
    −10°'s. The 0.03 is about half the raw factor's uncertainty at −10° (a 0.3° residual on a 4.9°
    shift is 6%). The pass 1 values, 0.89 and 0.90 against 0.89, would include them.
  - Not the single ±5° point. A 5° shift is only 2.2° to 2.75°, so 0.3° of fit residual and 0.07°
    of uncertainty in the 0° reference make 10 to 15% error in the normalizer, which every entry
    would carry.
- **The table.** (0, 1), then min(1, r(δ)/N) at each measured deflection of that sign, read
  twice like the polars. A value above 1 (near the normalizing deflections, where the ratio
  scatters about 1) is capped at 1. Every capped entry is listed in the provenance.
  - 25° falls between the 20° and 30° points and is interpolated linearly, as every table is.
- **The provenance** (`strips.control.<surface>.<control>`) records:
  - N₊ and N₋, and the deflections each used;
  - the raw r(δ) at every deflection. The section's absolute small-deflection effectiveness
    (about 0.79 positive and 0.9 negative in pass 1) is kept on file for slice 4's control-power
    calibration, but not applied.
- **The cl_max increment** is unchanged: cl_max(δ) − cl_max(0), scaled by the trainer's τ over
  0.550.

### The 30° curve

Page 202's legend gives 30° right-pointing triangles and 40° left-pointing triangles. Pass 1's
zero-lift tracks beyond 20° are crowded (fitted slopes of 5.1 to 9.5 per radian), so the
assignment was checked by eye:

- The chart was sheared so that lines of 6.0 per radian stand vertical. Then the symbols along
  each were cropped from the unsheared page.
- The line at α_L0 −13.0° to −13.2° carries right-pointing triangles, 30°. The one at about
  −14.1° to −14.5° carries left-pointing ones, 40°.
- So 30° is −13.1° (r ≈ 0.52), not −15.2°.
- The gated passes read the symbols along each line, not line crossings. If either pass can't
  tell 30° from 40°, that's reported before anything is frozen.

## Slice 3's wind, made exact before it runs (10 December)

Step 7a (the ground+wind model) is on the lane, so item 8 of Antigravity's review applies when
it reaches my branch. Gate 3 ran on a base without that installation, so this extends the gate
to a new installation; it doesn't adjust it after a result. Reading the wind code (lane
`6b4f856`) before anything runs showed one place where item 8 can't hold as written, and one gap,
which the lead's review of the types commit found too:

- **The checks that take no state.** `checked_installation` and `checked_wind_installation`
  take only the definition, so they can't refuse a state's strip memory. As in gate 3, each
  check takes the cases it can see.
- **`wind::field::installed`.** It admits by `checked_wind_installation` and wind memory, and
  doesn't look at strip memory. With the wind factory and strip memory, `dynamics::advance`
  takes the wind branch. There `live::installed` returns None for the strip memory, so the
  tick would run the legacy dynamics with wind and no ground contact, and return Ok. The
  engine's `step` is safe, because `checked_state` refuses first; the public `advance` isn't.
  So `wind::field::installed` gets the same check on strip memory as `live::installed`, with its
  own mutation.

### The merge

As the lead's review asks, the merge of the lane closes the gap itself, so no commit on the
branch has it. The merge commit carries:

- the conflicts resolved: both `wind` and `strips` in each struct and literal, and in `live.rs`
  both sides' conditions, the strip refusals first;
- the check in `wind::field::installed`;
- gate 3's wind cases below, and the in-crate test;
- gate 1's pins for `trainer_m7_ground_wind()`: its JSON bytes' SHA-256 and `definition_hash`,
  computed on the lane's own tree (`6b4f856`, without the strip types) and asserted on the
  merge. So the types can't have changed a byte of it.

Then gates 1 to 3 run again, all of them, with the full verify.

### Gate 3 on `GROUND_WIND_MODEL_ID`

The wind factory's engine: `create_state_with_systems(Running)` at gate 3's parked start, on
gate 3's range and time with step 7a's turbulent weather (`m7_wind_admission`'s
`turbulent_env`: no mean wind, turbulence 2/3, seed 172), then 120 ticks, so its wind memory
isn't zero. Three cases on it:

- (e) the strip group added, with the engine's own state and memory (the lead's (b'));
- (f) strip memory added to the engine's state (the lead's (c'));
- (g) both.

Each must be refused as follows:

- **In the crate.**
  - `checked_installation` and `checked_wind_installation` refuse (e) and (g)'s definition with
    `InvalidInput("strip aerodynamics")`.
  - `checked_memory` refuses (f) and (g)'s state, with the factory's profile, with
    `InvalidInput("strip memory")`.
  - `live::installed` and `wind::field::installed` return None for each case.
  - Each accepts the factory itself, as the control.
- **The entry points that take a state.** `from_state`, `reset`, an unpaused `step` and
  `dynamics::advance` refuse each case with "flight model evaluator unavailable", the engine
  unchanged after each.
- **The entry points that build their own state** take (e):
  - `create_state_with_systems` (Running and ColdAndDark) and `new_with_systems(ColdAndDark)`,
    at the parked start, each first shown to accept the factory itself.
  - `new`, `new_with_systems(Running)` and `trim_installed` refuse the wind factory itself in
    step 7a (its running trim isn't admitted yet). They're checked to refuse (e) too, but that
    can't show the refusal is the group's. When 7b admits the trim, they're checked as above.
- **Recordings.**
  - (e): the header's digest set to the definition's. `Recording::validate` and `begin_replay`
    give `InvalidRecording("incompatible version, aircraft or duration")`.
  - (f): the initial state with strip memory. Both give "flight model evaluator unavailable".
  - (g): both changes. The compatibility check runs before the state's validation, so both give
    the `InvalidRecording`.
  - `begin_replay` leaves the engine unchanged after each.
- **Mutations, each run once.** The new check in `wind::field::installed` removed must be caught
  by `advance` for (f) and by the in-crate test. (For (e) and (g), `checked_wind_installation`
  inside it already refuses the definition, so they can't catch it.) Gate 3's two mutations
  (`checked_installation` ignoring `strips`, `checked_memory` ignoring strip memory) must each be
  caught on the wind cases too.

## The lead's answers on the types (10 December)

The lead's review of the types commit `16c245d` and of the three points I'd left open, and what
each changes. Nothing below has run yet.

- **`16c245d`: approved on its base.** The must-do (merge the lane, and close the gap that the
  merge would open in `wind::field::installed`) is the merge `c0cb92f`, under "Slice 3's wind"
  above.
- **The signed deflection (`c71be7f`): accepted.** One addition, below: what the elevator's and
  rudder's tables come from.
- **The digitizing procedure (`dfb51f9`): accepted.** That covers N₋'s 0.03 rule, the cap at 1
  with every capped entry listed, and 30° at −13.1°.
- **The 0009's asymmetry: option 1**, mirrored, with gate 4 revised below.
- **The order: the profile first**, then the validation, below.

### The 0009, mirrored, and gate 4's negative-side check

**What prompted the revision.** Pass 1 (preliminary, not a gated pass) read the 3.0 × 10⁶
circles on page 132's charts on both sides:

- **Lift.** The negative side stalls early. cl_min is −1.086 at −11.0°, then it breaks to −0.797
  at −12.1°. The positive side reaches 1.318 at 13.4°, then breaks to 0.757 at 14.4°. So the
  mirrored table misses the chart's negative stall by about 0.23 in cl.
- **Drag**, at matching |cl|, negative against positive, by series:

  | Series | At \|cl\| ≈ 1.08 (×10⁻³) | Difference |
  |---|---|---|
  | 3.0 × 10⁶, circles | 15.21 against 12.39 | +23% |
  | squares | 11.27 against 10.52 | +7% |
  | diamonds | 10.25 against 9.93 | +3% |

  The circles also differ by +12% at |cl| 0.58 (8.08 against 7.22) and +13% at 0.82 (10.18
  against about 9.01). Each is far beyond gate 4's 0.0004 between passes.

So gate 4's check of the chart's negative points against the mirrored table, as frozen, would
fail on the section's own measured asymmetry, not on the digitizing.

**The rule.**

- The section is symmetric, so the profile mirrors the positive side for cl, cd and cm (cl and
  cm odd, cd even). No coefficient takes the negative side.
- The provenance (`strips.polar.naca-0009`) states the negative side's early stall
  (−1.086 at −11.0°, then −0.797 at −12.1°) and the drag differences above, by series, read
  again from the gated passes.
- **Gate 4, revised:** the chart's negative points must be within the digitizing tolerance of
  the mirrored table for cl and cm within |α| ≤ 8° (0.02 in cl, 0.005 in cm). The negative
  stall and the cd differences are reported in the step's results, not gated.

This changes gate 4's frozen text after a preliminary reading, so it goes into the review
request as a revision, for Antigravity to see.

### The elevator's and rudder's tables

These two controls, on the symmetric 0009, take at each |δ| the mean of the two signs'
entries from page 202's 65₃-618. They no longer take the positive branch alone, as item 4
proposed.

- Each sign's entry is as the ailerons' table gives it: min(1, r(δ)/N), with that sign's own
  N.
- At 5°, 10°, 15° and 20°, where both signs are measured, the table holds
  (f(+|δ|) + f(−|δ|)) / 2 at both +|δ| and −|δ|. So the table is symmetric to the bit, as gate 4
  checks.
- At 30°, where only the positive sign is measured (the chart's negative deflections stop at
  −20°), it holds the positive entry alone, at ±30°. 25° interpolates between 20° and 30°. This
  is my rule, for review with the profile.
- The provenance (`strips.control.<surface>.elevator` and `.rudder`) states the rule, and each
  sign's entries at each |δ|.

### The order: the profile, then the validation

Gate 5's refusals are edits of the trainer's profile, so the validation can't be gated before
the profile exists. The profile is refused by every admission until its evaluator lands, so it
can land before its validation. One gate per commit:

1. Gate 1's pins (done, `912d0af`).
2. The types, with gates 2 and 3 (done, `16c245d`, and the merge `c0cb92f` for the wind
   model).
3. **The profile, digitized, frozen with gate 4.** Gate 4's first clause, that
   `checked_definition` accepts the profile, can't run without the validation. So it moves to
   the next commit. Everything else in gate 4 runs here, on the frozen file.
4. **The validation and `strips::checked_memory`, with gate 5**, run once on the profile's
   edits. Its first test is that `checked_definition` accepts the profile unedited, the control
   for every refusal. Gate 5 doesn't run twice.

## Pass A and the reading rules it made concrete (12 December)

Pass A read the four charts at 300 dpi: the 2412 (page 136), the 0009 (page 132), the 65₃-618
with its plain flap (page 202) and Figure 53. Doing it made the procedure above concrete in
seven places. The lead accepted the rules on conditions: they're committed before pass B; pass
A is re-classified under them and its output committed; corner darkness from 0.35 to 0.65 is
flagged unsure; interpolated points stay out of the fits and gate 4; repeated points report
their spread. All of that is done here.

Pass B applies these rules unchanged at 400 dpi. Any later change goes to Antigravity first. No
gate has run.

**Pass A's output** is `docs/design/m7-strip-pass-a.json`, SHA-256
`44f1d05260487147ff50b5b7918bcd4496ed5c922f3033b7ba9163ff99d0d289`, corrected in "Pass B, and a
correction to pass A" below. As first committed at `112fb45` it was
`dcfd3444495bbaead618ef466797bfcbf80ec53957087558f3a97ca1af3de11a`. It holds every read with
its scores, rival, corner darkness, unsure flag and the crop's decision, and the values derived
from them.

### The rules

1. **(a), singled out.** The series' kind is read as (a) when:
   - it scores at least 0.6;
   - every other kind in the chart's own legend scores at least 0.05 less, within 3 px of the
     point (scaled by dpi/300), with grid lines masked;
   - and a zoomed crop confirms it. The crop can reject a read the scores allow, but it can't
     admit one they reject.

   The legends are: the 2412, circle, square, diamond and triangle; the 0009, those and the
   inverted triangle; page 202, those and the right- and left-pointing triangles; Figure 53,
   circle and square.

   **A circle and a square within 0.1** of each other are decided by the darkness at a square's
   four corners: a circle under 0.5, a square at 0.5 or more. Every other kind must still lose by
   0.05. Darkness from 0.35 to 0.65 is flagged unsure, and an 8× crop decides.

   **The templates' sizes** were measured on the 2412's drag polar. Figure 53 is printed
   smaller, so its templates are scaled by 0.75. That's measured on its five clean circles: the
   best mean score is 0.942, at both 0.75 and 0.80, and I took the lower.

   **On page 202**, the negative deflections' symbols carry a tail, which the templates don't
   model. A tailed symbol is scored as its base kind. Its series is told by the tail and by the
   line it sits on, in the crop.
2. **(b), coincident groups.** The center is the middle of the group's outer extent along the
   coefficient's axis. The spread is that extent less one symbol's outer height (16 px at 300
   dpi, scaled by dpi/300), in the chart's units. The outlines seen in a 400 dpi crop, and their
   count, are recorded, as far as they can be made out.
3. **Unread crossings.**
   - The 2412 at −4°: the lift symbols cross the moment line there, so neither lift nor moment
     is read. Each is interpolated between its neighboring reads, flagged, and kept out of the
     fits and gate 4's comparison.
   - The 0009's moment at 0° sits on the lift symbols. The mirrored table makes cm(0) zero, so
     nothing is interpolated.
4. **Repeated points.** Two symbols of the series overlapping at one coefficient are read as
   one (b) point, at their mean, with the pair's spread.
5. **Past the stall** (the lead's rule, 10 December, revising `dfb51f9`). A point may be read
   as a (b) group only when all three hold:
   1. the crop shows the series' own symbol in the group;
   2. the spread is under 0.005 in cl, one center;
   3. the series' own faired or dashed line passes through it.

   Otherwise only (a) counts. On the 0009 this works out as:
   - up to the peak, (b) groups as below the stall;
   - the peak, (b) by the three conditions;
   - past the peak, (a) only.
6. **Page 202's zero-lift angle** is the linear interpolation between the nearest read symbol on
   each side of cl = 0: the highest read below zero and the lowest read above. A deflection with
   no read on one side is unread.
7. **Figure 53's cl_max** is read once, at each deflection, and set beside page 202's. A
   difference over 0.1 goes to the lead.

### The 0009's peak, and what strict reading would give

At the 0009's peak (13.34°), a 6.0M square is drawn over the 3.0M circle. The templates place
them at 1.3243 (circle 0.70) and 1.3216 (square 0.80, corners 0.78), 0.003 apart. So the strict
rule can't single the circle out.

**I chose rule 5 on the crop's evidence:** the circle inside the square, one center, and the
3.0M's own break starting there. I chose it before any gate ran, and I knew gate 4's band (1.2
to 1.4) when I proposed it. Antigravity judges the rule with that in view.

- **Read under rule 5:** cl_max 1.3175 at 13.34°, the group's center.
- **Strict reading** takes only 7.34° (0.787) and 14.40° (0.758) as (a). Its cl_max would be
  0.787, below gate 4's band. The lead's note at `3eaa361` gives strict as about 1.24 at 12.25°.
  That point scores 0.49, so it's a group, not (a), and strict gives 0.787.
- **The positive side has 11 (b) groups**, from 1.3° to the peak.
- **Condition 2's spread is measured two ways.** By the template centers, the spread is 0.003
  (one center), the figure the lead accepted. By rule 2's extent (21 px less 16), it's 0.014,
  because the square's outline is larger than a circle's. Both are stated here for Antigravity.
  The peak is read as (b) on the centers. (Superseded: see ruling 3 after both passes.)

### Pass A's reads

**The 2412** (3.1M circles):

- **Lift.**
  - (a): −6.219° −0.3748; −2.030° 0.0422; −0.197° 0.2450; 1.970° 0.4589 (unsure, 0.556; the crop
    shows a circle).
  - (b): −8.264° −0.6309; 4.106° 0.6394; 6.092° 0.8476; 8.024° 1.0349; 10.070° 1.2442; 12.288°
    1.4088. The spreads are 0.014 to 0.039.
  - Interpolated: −4° −0.1539.
  - Past the stall, (a) only: 14.256° 1.5107; **15.824° 1.5560 (cl_max)**; 16.157° 1.5363;
    16.377° 1.5023; 18.457° 1.2097; 20.499° 1.1404 (the last measured point).
  - Not read: 15.301° (1.5879) is a 5.7M square, corners 0.861. Pass 1's cl_max of 1.589 was
    this square.
- **Moment.**
  - (b), ten groups from −6.29° to 14.26°, spreads 0.0025 to 0.0088.
  - (a): 18.273° −0.0743 (unsure, 0.417; the crop shows a circle); 20.397° −0.0980.
  - Interpolated: −4°.
  - −8.390° is no longer (a): circle 0.775 against square 0.826.
- **Drag polar.** Eleven (a) circles from cl −0.613 to 1.519. Two of them, at 0.857 and 1.251,
  were unsure and the crop showed circles. The repeated point at cl 0.018 is a (b) pair: cd 6.784
  and 7.055 × 10⁻³, mean 6.920, spread 0.271 × 10⁻³. One of the pair alone fails rule 1 (a
  diamond within 0.03).
- **The 5.7M squares' negative branch,** reported only: eight (a) squares from −18.32° to
  −10.32°, cl_min −1.0737 at −14.34°.

**The 0009** (3.0M circles; mirrored):

- **Lift.**
  - (b): 11 groups, 1.33° to 13.34°, each with its outlines and spread in the output.
  - (a): 7.339° 0.7869 and 14.399° 0.7578 (the last measured point).
  - On the negative side, for gate 4's check: −4.929° −0.5072 and −5.435° −0.5767.
- **Moment.**
  - (b), ten groups from −7.92° to 13.27°.
  - (a): 12.189° −0.0014; 15.093° −0.0797; 16.112° −0.1047.
  - The largest |cm| from −8° to 8° is 0.0014.
- **Drag polar.**
  - (a): cl 0.108 (unsure, the crop shows a circle); 0.576 (unsure, a circle); 0.687, 0.797,
    0.872, 1.083 and 1.249. cd runs from 5.74 to 16.06 × 10⁻³.
  - Unread:
    - 0.119 (5.28 × 10⁻³): a clear circle by eye, but a diamond scores within 0.03.
    - 0.43: a circle and a diamond overlap, and the crop doesn't show the circle.
  - The negative branch's drag differences by series aren't read yet. They are report items,
    not gated, and pass B reads them.

**Page 202's zero-lift angles**, each between the read symbols either side of zero.

> **Corrected below.** The 0° row's below-zero circle (−4.900°) fails rule 1, so pass A's 0°
> angle is unread, and with it every r(δ), both normalizers and every entry. The table and item
> 3 of "What pass A found" stand as first committed.

| δ | α_L0 | Below zero | Above zero | r(δ) | Entry |
|---|---|---|---|---|---|
| 0 | −4.423° | −4.900°, −0.0518 (unsure, circle) | −2.856°, 0.1702 (unsure, circle) | | |
| +5 | −6.803° | −8.174°, −0.1331 | −6.023°, 0.0757 | 0.866 | 1 (capped) |
| +10 | −9.009° | −10.085°, −0.1062 | −8.076°, 0.0921 | 0.834 | 0.993 |
| +15 | −11.024° | −12.170°, −0.1269 | −10.112°, 0.1009 | 0.800 | 0.952 |
| +20 | **unread** | none read | −12.189°, 0.0717 | | |
| +30 | −11.998° | −14.406°, −0.2072 | −11.970°, 0.0024 | 0.459 | 0.546 |
| −5 | −2.043° | −3.993°, −0.2089 | −1.994°, 0.0054 | 0.865 | 0.963 |
| −10 | +0.488° | −0.428°, −0.1012 | 2.095°, 0.1774 | 0.893 | 0.994 |
| −15 | +2.652° | 2.055°, −0.0495 | 4.029°, 0.1143 | 0.857 | 0.955 |
| −20 | +5.494° | 4.145°, −0.1501 | 8.165°, 0.2973 | 0.901 | 1 (capped) |

- N₊ is 0.840, from +5° and +10°. N₋ is 0.898, from −5°, −10° and −20°. −15°'s raw factor is
  0.035 from −10°'s, so it's out.
- **cl_max**, page 202 against Figure 53:

  | δ | 0 | 5 | 10 | 15 | 20 | 30 |
  |---|---|---|---|---|---|---|
  | Page 202 | 1.524 | 1.601 | 1.661 | 1.749 | 1.821 | 1.953 |
  | Figure 53 | 1.529 | 1.605 | 1.710 | 1.745 | 1.820 | 1.935 |

  Every difference is under 0.05. At 10°, the two highest diamonds fail rule 1: one ties a
  right-pointing triangle at 16.19°, the other loses to a square at 18.38°. Figure 53's 15° was
  unsure, and the crop shows the circle.

### What pass A found, for the lead

1. **+20°'s zero-lift angle is unread.** The only down-pointing triangle below zero (−14.27°,
   −0.162) scores 0.71 against a circle's 0.68: a right-pointing triangle touches it. No circle
   series runs near it, but rule 1 counts every kind in the legend.
   - Read with it, α_L0 would be −12.83°: r 0.764, entry 0.909.
   - The elevator's and rudder's 20° entry (the two-sign mean) and 25° need +20°. The ailerons'
     table doesn't have 20° either.
   - The lead decides; pass B reads it again at 400 dpi.
2. **30°, by its symbols, is −12.00°, not pass 1's −13.1°.**
   - The three right-pointing triangles nearest zero fit a line with α_L0 −12.28°. The −13.1°
     track passes 0.07 to 0.12 above them in cl, so pass 1's track wasn't these symbols' line.
   - At −12°, 20° reads cl 0.072 and 30° reads 0.002. So at negative angles the 30° curve lies
     below the 20° one.
   - That drops r(30) from pass 1's 0.52 to 0.459, an entry of 0.546.
   - The symbols are clear right-pointing triangles, so `dfb51f9`'s "can't tell 30° from 40°"
     doesn't apply. This is reported, not reconciled.
3. **0°'s zero-lift angle uses the second-nearest circles.**
   - Two of the four circles near zero fail the corner check, because the series' line crosses
     their corners: −5.960° at 0.833 and −3.968° at 0.833.
   - The nearest read circles give −4.423°. With the adjacent pair, it would be −4.495°.
4. **The 2412's lift chart against its drag polar.** From −6.2° to 2.0°, the lift chart reads
   0.018 to 0.024 above the polar's cl, at the nearest polar point. That's an implied α offset
   of 0.19° to 0.27° at the local slope. Elsewhere the offset runs from −0.16° to +0.20°, so it
   isn't a constant registration error.
   - Taking the polar's cl at the lift chart's angles moves the zero-lift angle from −2.454° to
     −2.215°.
   - This is stated, not used.

## Pass B, and a correction to pass A (12 December)

Pass B read the same four charts at 400 dpi under the rules above, unchanged. Its output is
`docs/design/m7-strip-pass-b.json`, SHA-256
`de37dd5abea1e23a4369f50b6d5ad84979a79f55a88d85d6b2f8c8c5f3529c83`.

No gate has run. Gate 4's two-pass comparison runs with the profile commit. This section says
where the passes read differently; it doesn't say whether they agree within gate 4's tolerances.

### The correction: an unsure point must still pass the rest of rule 1

Rule 1 lets the 8× crop decide an unsure circle–square tie, and every other kind must still lose
by 0.05. My assembler let the crop decide the read outright and skipped that second condition.

The stored records keep only the top rival, so the condition can't be read off them. Figure
53's legend has only the circle and the square, so it holds there trivially. I re-ran the other
15 of the 20 unsure points from their own seeds. Each re-run reproduced the stored record
exactly, and the output now records the other kinds' scores at each. Two points fail, both on
page 202's 0° circles:

| Pass | Point | Circle | Beaten by |
|---|---|---|---|
| A | zero lift, −4.900°, cl −0.0518 | 0.827 | a diamond, 0.805 |
| B | the peak, 16.239°, cl 1.5087 | 0.744 | a diamond, 0.769, and a right-pointing triangle, 0.765 |

The other 18 pass. Both outputs are rebuilt from the same records with the fix, and nothing
else in them changed.

**Pass A loses its 0° zero-lift angle.**

- Rule 6 takes the highest read circle below zero. Pass A's seeds covered 1.7° either side of
  pass 1's angle, and every circle in that window is now unread: −5.960° fails the corner check
  (0.833) and −4.900° fails as above.
- Below the window the 0° series has two more circles, scored once the correction left none:
  - −7.994° (−0.385): circle 0.786, beaten by a diamond at 0.804;
  - −10.016° (−0.605): circle 0.817, beaten by a diamond at 0.903.
- The series has no circle below −10°. They're in the output, flagged as scored for rule 6.

So pass A has no read circle below zero, and its α_L0(0) is unread. Every r(δ), both normalizers
and every entry are measured from α_L0(0), so pass A gives no flap table. Pass B reads α_L0(0)
as −4.450°. That's for the lead; see the end.

**Pass B's cl_max at 0° falls.** Page 202's δ = 0 peak drops from 1.509 at 16.24° to 1.447 at
14.40°, the one other read circle there. Figure 53 gives 1.530, a difference of −0.083, under
rule 7's 0.1.

### Where pass B reads differently

**The 2412:**

- **Lift at 1.97°.** A triangle scores 0.723 against the circle's 0.656, so B can't single it
  out. The symbols overlap, so B reads a (b) group at 1.955°, 0.4423 (extent 35 px at 400 dpi).
  A read it as (a), 0.4589.
- **The drag polar's repeated pair at cl 0.017.** Both members single out in B (0.710 against a
  diamond's 0.625; 0.941 against a square's 0.838). The point is the (b) mean in both passes, cd
  6.92 × 10⁻³.
- **Unread in both:**
  - the moment at −8.39° (a diamond, 0.822, against 0.801);
  - the 5.7M square at 15.30°.
- **The negative branch.** −15.39° and −10.32° are unsure in B, and the crops show squares.

**The 0009:**

- **The drag polar's two lowest circles.** Each pass reads one of them:
  - A reads cl 0.108 (cd 5.74 × 10⁻³). In B it's a square by its corners (0.667).
  - B reads cl 0.121 (cd 5.29 × 10⁻³). In A a diamond scored within 0.03.
- **The peak.** The template centers are circle 1.3193 and square 1.3234, 0.004 apart. By rule
  2's extent the spread is 0.0055, just over condition 2's 0.005; in pass A it was 0.014. B reads
  the peak as (b) on the centers, as A did. (Superseded: see ruling 3 after both passes.)
- **cl_max** 1.3193 at 13.33° (A, 1.3175); strict 0.787 at 7.35°; 11 (b) groups on the positive
  side, as in A.
- **The largest |cm| from −8° to 8°** is 0.0007.

**Page 202's zero-lift angles:**

| δ | A | B | B's bracket, if different from A's |
|---|---|---|---|
| 0 | unread | −4.450° | −4.937° (−0.0526) to −2.877° (0.1698) |
| +5 | −6.803° | −6.801° | |
| +10 | −9.009° | −8.998° | |
| +15 | −11.024° | −11.018° | |
| +20 | unread | unread | the triangle at −14.28° still fails |
| +30 | −11.998° | −11.982° | −16.296° (−0.4394) to −11.954° (0.0029) |
| −5 | −2.043° | −2.065° | |
| −10 | +0.488° | +0.443° | |
| −15 | +2.652° | +2.657° | |
| −20 | +5.494° | +5.468° | 4.132° (−0.1490) to 6.167° (0.0780) |

- **+30°.** B's nearest triangle below zero (−14.381°) loses to a square by 0.049, short of 0.05.
  A read it by 0.055. B takes the next triangle down, −16.296°, which reads (0.895 against 0.793).
- **−20°.** B reads the triangle at 6.167°, which A couldn't.
- **B's factors.**
  - r: +5° 0.855, +10° 0.827, +15° 0.796, +30° 0.457, −5° 0.867, −10° 0.890, −15° 0.861 and −20°
    0.902.
  - N₊ is 0.833 from +5° and +10°. N₋ is 0.887 from all four negative deflections. In B,
    −15°'s raw factor is 0.028 from −10°'s, inside the 0.03; in A it was 0.035.
  - Entries: +5° 1, +10° 0.993, +15° 0.956, +30° 0.548, −5° 0.978, −10° 1, −15° 0.971 and
    −20° 1.

**cl_max**, page 202 in each pass against Figure 53 (B):

| δ | 0 | 5 | 10 | 15 | 20 | 30 |
|---|---|---|---|---|---|---|
| Page 202, A | 1.524 | 1.601 | 1.661 | 1.749 | 1.821 | 1.953 |
| Page 202, B | 1.447 | 1.600 | 1.713 | 1.751 | 1.823 | 1.954 |
| Figure 53, B | 1.530 | 1.604 | 1.709 | 1.744 | 1.819 | 1.934 |

- **At 0°**, A's read circle (18.47°, 1.524) is a square by its corners in B (0.667). B's 16.24°
  circle fails rule 1, as above.
- **At 10°**, B reads the diamond at 18.29° (1.713) that A couldn't.
- **Figure 53.** B reads all twelve deflections. Four were unsure, and the crops show circles.

**B's (b) groups were not read blind.** I read their columns on crops centered on A's columns,
with A's numbers known to me. Their values are in the output.

### Report items: the 0009's negative side

These are reported, not gated. Both passes read them.

- **cl_min** −1.086 at −11.01°, (a) in both passes.
- **After the break**, −0.798 at −12.1°: unread in both, because a diamond is within 0.05.
- **Drag at negative cl**, × 10⁻³ (A / B):

  | cl | Circle, 3.0M | Square | Diamond |
  |---|---|---|---|
  | −0.58 | 8.07 (unsure, not cropped) / 8.09 | | |
  | −0.82 | 10.20 / 10.20 | | |
  | −1.08 | 15.25 (unread) / 15.26 | 11.29 (unsure) / 11.27 | 10.25 / 10.27 |

  Against the positive side's circles (7.26 at 0.576, about 9.03 at 0.82, 12.38 at 1.083), the
  negative side's drag is 11%, 13% and 23% higher.
- At cl +1.08, the square and the diamond don't single out at their seeds, so there's no
  same-series comparison there.

### For the lead

1. **Pass A gives no flap table.** Gate 4 says the table holds the first pass, and the first
   pass now has no α_L0(0). The options I see:
   - (a) Take page 202's factors from pass B. Nothing would bound them, because gate 4's two-pass
     check needs both passes.
   - (b) Read the unflapped zero-lift angle from the 65₃-618's own section data in Report 824, in
     both passes, under the same rules. That's a new chart, from a different test of the model.
   - (c) Change rule 6 or the normalizer, for example by fitting α_L0(0) as a free intercept.
     That's a rule change, so it goes to Antigravity first.
   - (d) Make the flap tables Estimated instead of Published.

   Failing closed, there's no Published table. If you want one, I'd suggest (b), because it
   keeps gate 4's bound on every value the table holds.
2. **Gate 4's "at every point"** doesn't say what happens to a point only one pass reads. Pass
   A reads three points that pass B doesn't, and each is used:
   - the 0009's drag at cl 0.108;
   - page 202's 0° peak at 18.47°;
   - +30°'s below-zero triangle at −14.406°.

   Pass B reads points A doesn't, too. This needs a ruling before gate 4 runs.
3. **Still open from pass A:**
   - +20° is unread in both passes.
   - 30° crosses zero at −12.0°, not −13.1°.
   - The peak's spread: condition 2 holds by template centers in both passes, but not by rule
     2's extent.

## The lead's decisions on pass A's findings (12 December)

The lead answered pass A's four findings before pass B's report and the correction above
reached them. None of the answers changes a committed rule.

1. **+20°'s fill rule**, written here before gate 4 runs, for Antigravity's review.
   - +20°'s zero-lift angle stays unread under rule 1. A real right-pointing triangle touching
     the symbol is the case rule 1 is for.
   - (Superseded by ruling 1 below: a point only one pass reads is out of everything. This
     bullet first said the table would take pass B's value, flagged single-pass, if pass B
     alone read it.)
   - If neither pass reads it, the 20° node is dropped from page 202's factor table. The table's
     own linear interpolation between 15° and 30° spans it, as the sim interpolates 25° between
     its neighbors. The gap is flagged, and the triangle-based reading (α_L0 −12.83°, r 0.764)
     is reported beside it. No 20° value is invented.

   **Neither pass reads it.** In pass B the triangle at −14.28° fails rule 1 again, so the 20°
   node is dropped. The elevator's and rudder's 20° node is dropped too (ruling 4).
2. **30° crosses zero at −12.00°, from its symbols.** Pass 1's −13.1° was exploration.
   - Pass B confirms it: −11.982°.
   - At negative angles the 30° curve lies below the 20° one.
   - r falls from 15° to 30°: 0.800 to 0.459 with pass A's α_L0(0) as first committed, and
     0.796 to 0.457 in pass B. A plain flap losing effectiveness past about 20° is physically
     plausible, so it isn't smoothed.
3. **0°'s zero-lift angle.** The lead's answer was that rule 6's nearest read symbols give
   −4.423°, with −4.495° (the adjacent pair) reported beside it and the shift in N₊ and N₋ going
   into the provenance. The correction above overtakes this: in pass A neither pair reads. The
   lead decides what replaces pass A's α_L0(0).

   The same comparison in pass B:
   - The nearest reads give −4.450°. The adjacent pair (−4.937° and −3.945°, the second unread)
     gives −4.502°.
   - N₊ moves from 0.833 to 0.821 and N₋ from 0.887 to 0.904.
   - With −4.502°, −15°'s raw factor is more than 0.03 from −10°'s, so it leaves N₋'s fit.
   - The entries move by at most 0.012 (−15°: 0.971 to 0.960).
4. **The 2412's lift chart against its polar.** The two charts genuinely differ. That stays
   stated, not used.

   The lead asked for the report's own tabulated α_L0 as a third cross-check, and Report 824
   doesn't tabulate one. Its Figure 37 plots measured zero-lift angles at R = 6 × 10⁶, and isn't
   read here. Its text gives four-digit sections' angles as about 0.93 of thin-airfoil theory's,
   which gives −1.93° from −2.08°. That sits beside −2.454° (pass A), −2.446° (pass B) and
   −2.215° (with the polar's cl), and isn't used.

## The lead's rulings after both passes (12 December)

The lead made these rulings after both passes were read, and after the correction above. Each
goes to Antigravity before gate 4 runs, and the lead sends the review request on this commit.

- **The assembler fix is accepted.** It applies committed rule 1 as written. `112fb45` stays in
  history as what pass A read before pass B.
- **Nothing here is applied to the pass files.** They stay as each pass read them, and gate 4's
  tests apply the rulings.
- **No new derived value is computed here,** so no rule is judged by its results.

They supersede the earlier sections where those differ: pass A's and pass B's statements that
the 0009's peak is read as (b), and the single-pass case of +20°'s fill rule.

### 1. Only points both passes read count (fail closed)

- **A point enters the table, a fit or a derived value only if both passes read it,** as (a) or
  (b).
  - A point read as (a) in one pass and (b) in the other counts as read in both. It's reported
    under coincident rule (c), and the table holds pass A's value. That's the 2412's lift at
    1.97°.
  - A point only one pass reads is listed with its pass and value. It's out of everything, in
    both passes.
- **In each pass, the rules apply to both-read points only:**
  - rule 6's nearest read on each side is the nearest symbol both passes read;
  - cl_max is the highest both-read point the rules allow;
  - the flat plate's cd_min is the least both-read cd.
- **Gate 4 compares the two passes' values computed this way.**

**The points only one pass reads:**

| Chart | Point | Pass | Value |
|---|---|---|---|
| 0009 drag | cl 0.108 | A | cd 5.74 × 10⁻³ |
| 0009 drag | cl 0.121 | B | cd 5.29 × 10⁻³ |
| 202, 0° near zero | −5.989° | B | −0.1600 |
| 202, 0° near zero | −4.937° | B | −0.0526 |
| 202, +10° near zero | −6.030° | A | 0.3073 |
| 202, +30° near zero | −14.406° | A | −0.2072 |
| 202, +30° near zero | −16.296° | B (never scored in A) | −0.4394 |
| 202, −20° near zero | 6.167° | B | 0.0780 |
| 202, 0° peak | 14.397° | B | 1.4466 |
| 202, 0° peak | 18.465° | A | 1.5241 |
| 202, +10° peak | 18.290° | B | 1.7129 |
| 202, +20° peak | 16.256° | B | 1.8154 |

Among the 0009's negative-side report items, the circle's and square's drag at cl −1.08 are
read in B only. They're report items, not used.

**The consequences:**

- **The 0009's two lowest drag circles** are both out.
- **Page 202's 0° peak.** No circle there is read in both passes: A reads 18.47° only and B
  reads 14.40° only. So the highest circle both passes read is below 14.4°, where neither pass
  scored.
- **+30°'s lower bracket.** No triangle below zero is read in both passes. A reads −14.406°,
  which B doesn't. B reads −16.296°, which A never scored, because A's −14.406° read.
- **−20°'s upper bracket** in B moves from 6.167° (B only) to 8.195°, which both passes read.
- **The 0° series near zero** has one both-read symbol, −2.86°. Under ruling 2, α_L0(0) no
  longer uses rule 6.

**Scoring outward, for rule 6's brackets only (the lead, 12 December).**

- **The brackets: yes.**
  - Rule 6 already takes the nearest read on each side, with no window. So where the nearest
    both-read symbol lies beyond what a pass scored, that pass scores further symbols of the
    series under the committed rules, outward one at a time, until one is read in both passes
    or the series ends. That's rule 6 under ruling 1.
  - Both passes score the same symbols, so each one is a candidate in both.
  - For +30°, that's pass A scoring −16.296°.
  - The reads are held until Antigravity rules.
- **The peaks: no.** Below a peak that has no both-read symbol, the next symbols are pre-stall
  points, not cl_max. They'd bias cl_max(0) low and every increment high. So no peak is scored
  outward, and page 202's 0° peak stays without a both-read circle.

**The cl_max increment: Figure 53, both terms (the lead, 12 December, for Antigravity).**

- The increment is Figure 53's cl_max(δ) − cl_max(0) for the 65₃-618, from both passes,
  compared by gate 4. It replaces page 202's cl_max(δ) − cl_max(0).
- Why, apart from the readings:
  - Figure 53 is the report's own plot of the quantity wanted: cl_max against deflection, for
    the same section with the same 0.20c plain flap, at the same R = 6 × 10⁶ as page 202.
  - Both terms come from one chart, so no offset between charts enters.
  - Its legend has two kinds. Page 202's peaks sit among the crowded post-stall symbols of many
    series.
- **Disclosed:** the lead chose this after both passes had read Figure 53 and after page 202's
  0° peak turned out to have no both-read circle. The two passes' cl_max on Figure 53 agree
  within 0.003 at every deflection: 0.0011 at most from −10° to 30°, 0.0015 at −15° and 0.0028
  at 50°.
- **Page 202 becomes the cross-check:**
  - its highest both-read symbol at each deflection is reported, with a list of where the
    series' highest symbol is read in one pass only;
  - rule 7's 0.1 check runs the other way, page 202 against Figure 53, and is reported.
- **If Antigravity declines,** the increment is unread, and the profile commit waits for the
  lead's decision on it. No estimate goes in now.

### 2. Pass A's α_L0(0): a fit, for Antigravity

Taking page 202's factors from pass B alone (option (a)) is out, because nothing would bound
them.

Taking the reference from another test (option (b)) is out too:
- s(δ) = α_L0(0) − α_L0(δ) needs both angles from one test, so that test's own offset cancels.
- A reference from another test puts the two tests' difference, e, into every shift.
- N removes a scale, not an offset. r(δ) gains e / (0.550 δ), which is largest at ±5°, and those
  deflections set N.
- Gate 4 bounds the reading error, not e.

**Option (c), one rule change, for Antigravity:**

- α_L0(0) is the zero-lift intercept of a least-squares line through the 0° series' both-read
  symbols in a stated linear-range window, in each pass. That's the polars' own linear-range fit,
  applied to the unflapped series.
- Rule 6 stays for every δ ≠ 0.

**The window, stated before anything is computed with it:**

- The 0° series' symbols at nominal test angles from −2° to 6° inclusive. A symbol's nominal
  angle is its read α rounded to the nearest degree. The test angles fall within about 0.15° of
  whole degrees, so the rounding is unambiguous.
- That's gate 4's lift slope window for the 2412 and the 0009, chosen before this chart was
  read.
- The fit is ordinary least squares of cl on α. α_L0(0) is the line's zero-cl intercept.
- On the 0° series the window starts about 2.4° above zero lift, so the intercept is
  extrapolated. A window centered on zero lift would extrapolate less. But it would be chosen on
  this chart, where the symbols near zero are already read, so I've stated the polars' window
  instead.

None of the 0° series' symbols in this window has been scored in either pass. They're read in
both passes, under the committed rules, only after Antigravity rules. Then the fit is computed.

**B's rule 6 bracket at 0° (−4.450°) is reported against B's fit,** as a non-gate item. That's
the method mismatch between the reference angle and the deflected ones.

**If Antigravity declines, option (d):**
- the factor table is Estimated, at 1 for every deflection (Glauert's shift, unreduced);
- its provenance says, as answer 5 does, that this overstates 30° of flap by about a third.

The cl_max increment doesn't use α_L0. It comes from Figure 53 (ruling 1, above).

**−15° in N₋ sits at the edge.** Its raw factor is within 0.03 of −10°'s by 0.028 in pass B
and outside it by 0.035 in pass A (with pass A's α_L0(0) as first committed). So whether it's in
can depend on α_L0(0)'s method. Under ruling 1 the table holds pass A's membership, and gate 4
reports any difference between the passes. It isn't computed under the fit until Antigravity
rules.

### 3. The 0009's peak isn't a (b) read in either pass

- Condition 2 says "the spread", and rule 2 defines the spread as the extent less one symbol's
  outer height. By that, the peak's spread is 0.014 in A and 0.0055 in B, both over 0.005. So
  the peak isn't a (b) read in either pass, and only (a) counts there.
- The lead set 0.005 after I gave 0.003, which was measured by template centers. The lead
  applies the committed text, not what they may have meant.
- **The 0009's cl_max** is the highest both-read point below the peak: the (b) group at 12.3°,
  read in both passes. Its value isn't restated here. Whether it falls in gate 4's 1.2 to 1.4 is
  gate 4's to say.
- **The peak is reported beside it,** with:
  - its centers: in A, circle 1.3243 and square 1.3216; in B, circle 1.3193 and square 1.3234;
  - its spreads: 0.014 in A and 0.0055 in B by rule 2's extent.
- The pass files still mark the peak (b). Pass A's count of 11 (b) groups includes it.
- **Rule 2 overstates the spread of a group whose symbols differ in size,** such as a circle and
  a square. A centers measure for mixed groups would be a rule change for Antigravity, and it
  would apply to every mixed group, not only the peak.

### 4. +20°: unread in both passes

The fill rule above stands:
- the 20° node is dropped, so 15° to 30° interpolates;
- the triangle's reading (α_L0 −12.83°, r 0.764) is reported beside it.

Ruling 1 supersedes the case where pass B alone read it. B didn't, so that case never applied.

**The elevator's and rudder's 20° node is dropped too,** so their 25° interpolates between 15°
and 30°.
- Their table is the mean of the two signs, which cancels the cambered 65₃-618's asymmetry for
  the symmetric 0009. A −20° entry alone would put that asymmetry back, at a deflection where
  the rule could otherwise cancel it.
- 30° takes the positive sign alone only because nothing past 20° is measured on the negative
  side. That exception doesn't extend to 20°.
- **The alternative, for Antigravity, as a definition:** the elevator's and rudder's 20° entry
  is the −20° entry alone. Its values aren't computed here.

### 5. 30° crosses zero at −12.0°

- The gated passes read symbols, not line crossings, as `dfb51f9` said they would, and both
  agree: −11.998° and −11.982°.
- This supersedes the −13.1° in `dfb51f9` and in the lead's 10 December answer.
- At negative α the 30° curve lies below the 20° one, as found.
- Under ruling 1, the lower bracket is still to be settled (above).

### 6. B's (b) groups weren't read blind

B's (b) groups were read on crops centered on A's columns, with A's numbers known. They count as
read in both passes. Gate 4's results list them as a separate class and don't claim their
agreement as independent.

## Gate 4's tests, drafted (12 December)

`docs/design/m7-strip-gate4-draft.rs` drafts gate 4's tests against the rulings above.

- **It isn't wired into any crate, and it has never run.** It compiles and passes clippy as
  `crates/vfs-sim/src/strips/gate4.rs` against the step 1 drafts. Neither `cargo check` nor
  `cargo clippy --tests` runs a test.
- **It goes in with the profile commit,** after Antigravity rules.
- **The pass files stay as read.** The tests apply the rulings:
  - both-read pairing, checked symbol by symbol;
  - the classes, with B's groups on their own;
  - the 0009's peak out;
  - past the stall, (a) in both passes only.

**Since the lead's answers on outward scoring and the increment** (`48ecdb6`), the draft also:
- derives the cl_max increment from Figure 53 in each pass, cl_max(δ) − cl_max(0) at every
  deflection both passes read. It compares the two passes' cl_max at each deflection at 0.02,
  and reports the increment's two-pass difference without gating it (answer 7, below). It
  requires the increment from 0° to 30°, the flaps' range;
- reports page 202's cl_max as the cross-check and no longer requires it:
  - its highest symbol read as (a) in both passes at each deflection (fix 2, below), beside
    Figure 53's, with any difference over rule 7's 0.1 marked for the lead;
  - where a series' highest symbol is read in one pass only;
- derives page 202's factors in each pass (r, N₊, N₋ with its deflections, and the entries) and
  reports them, with any difference between the passes in N₋'s deflections. −15° is the one at
  the edge;
- checks that the control tables hold pass A's factors and the flaps' increment holds pass A's
  Figure 53 increment, scaled by τ(the flaps' cf) over τ(0.20), both from the profile's function
  (answer 7):
  - the flaps' and ailerons' tables: (0, 1), then pass A's entry at each page 202 deflection in
    the table's span, and no other node;
  - the elevator's and rudder's: the mean of the two signs at 5°, 10° and 15°, the positive
    entry alone at 30°, symmetric to the bit, with no node at ±20° (ruling 4);
  - no table has a node at +20° (the fill rule).

**Two tests fail as drafted, on purpose, until the held reads are made:** the derived-value test
and the control tables' test require α_L0 at 0° and +30°.

The list of zero-lift angles the rules leave unread holds only +20° (the fill rule). It's fixed
before the gate runs.

### The lead's answers to the draft's questions (12 December, for Antigravity)

These go to Antigravity with the rulings, as an addendum to the review request on `5337d1b`.

1. **Merging the charts.**
   - The table's α nodes are the lift chart's both-read symbols, with pass A's α and cl.
   - **cm at a node** is linear in α between the nearest both-read moment symbols on either
     side, with pass A's values. Where a node has no both-read moment symbol on one side, cm
     holds the nearest both-read value there and is flagged Estimated.
   - **cm_s** is the table's cm at α_s under that rule. α_s stays at the last measured lift
     point (answer 4), since moving it would discard measured lift.
   - **cd at a node** is linear in cl along the pre-stall branch of pass A's both-read drag
     polar symbols, at the node's cl. From cl_max to α_s it stays Estimated, as item 4 states.
   - So "the table holds pass A" is checked node by node for cl, cm and cd: each value is pass
     A's read, or this rule applied to pass A's reads.
2. **Windows over nominal test angles: yes.**
   - A frozen window is a window of test angles. Taking it over read angles would make
     inclusion depend on reading error, as the 2412's −2.03° shows.
   - The draft prints any symbol in a window more than 0.3° from its nominal angle.
   - **Disclosed:** this reading was settled after the reads.
3. **Provenance: one entry per polar, Published.**
   - That's the approved types' "one for each polar". Its text names the digitized range, and
     the extension's method and range.
   - The control tables are Estimated, as answer 5 says.
   - The body, interference and warning values are the "Estimated for the rest".
4. **The signs table goes in with the profile commit.**
5. **r, N and the entries are reported, not gated.**
   - Adding a tolerance now, with the values known, would be a gate change after the data.
   - The angles and cl values they come from are gated at gate 4's 0.25° and 0.02.
   - **For Antigravity:** 0.25° on α_L0 allows about 9% in the +5° entry between passes
     (0.25° over 0.550 × 5° = 2.75°), so the entries' agreement isn't gated.
   - The Figure 53 increment is reported the same way (answer 7).

### The draft's fixes (the lead's review of `6997915`)

1. **Page 202's points are paired by identity, not by position.**
   - Page 202's points carry no label or seed in the pass files, and the files stay as read. So
     the draft pairs them by nominal test angle, since a series has one symbol per test angle.
   - In each file, every symbol's nominal angle must be unambiguous (within 0.45° of a whole
     degree) and distinct within its series, or the test fails.
   - The three symbols only one file holds are named in the draft: pass A's 0° circles at −8°
     and −10° (scored for rule 6), and pass B's +30° triangle at −16°. Each must be labeled in
     its file. Any other symbol in one file only fails the test.
2. **cl_max on page 202 and Figure 53 takes only points read as (a) in both passes,** as the
   2412's does.
   - The 0009 is unchanged. Rule 5 (the lead, 10 December) lets its (b) groups count up to the
     peak, and ruling 3 makes the group at 12.3° its cl_max.
3. **Figure 53** (in `423e709`):
   - its pairs are in the digitizing test at gate 4's tolerances;
   - the increment is derived in each pass;
   - the deflections the flaps need, 0° to 30°, are a required list;
   - page 202's cl_max is a printed cross-check, with rule 7 run the other way;
   - the "202 cl_max: unread" failure is gone.
4. **The merge rule.**
   - `measured_cm_s` is the table's cm at α_s under answer 1.
   - The table test checks, from one α_s to the other, that:
     - the table's nodes are exactly the lift reads, with α and cl to the bit;
     - cm and cd follow the rule within 1e-12.
   - It prints every cm held from the nearest symbol, and every cd held or from Viterna's
     drag (answer 8). Each is Estimated. The polar has one provenance entry (answer 3), so
     "flagged Estimated" means named in that entry's text (the lead's reading, below).
   - The 0009's table is checked as mirrored to the bit: cl and cm odd, cd even.
   - Moment symbols past the stall count only if read as (a) in both passes, as lift points
     do. Past the stall means past the 2412's cl_max angle and, on its negative side, past
     cl_min's angle, and past the 0009's peak (rule 5) (the lead's reading, below).

### The lead's answers to questions 6 to 8 (12 December, for Antigravity)

These go to Antigravity with answers 1 to 5 and the fixes, as one addendum on bus `038806b0`.

6. **Figure 53's deflections are its nominal settings,** the labels −20° to 60°, as page 202's
   are. The draft keeps its check that each point's read x is within 0.5° of its label. The
   read x is within 0.35° of the label at every point.
7. **The increment's transfer.**
   - 0.550 is Glauert's τ at cf/c 0.20. Wherever it appears, the draft computes it with the
     profile's own τ function: τ(0.20) = 0.5498…. The profile draft's `glauert_tau` is
     `pub(crate)` for this, and the profile commit carries that.
   - The increment's scale is τ(the trainer's cf) / τ(0.20), both from that one function.
   - In r / N, τ cancels. The r values reported use the same computed τ.
   - **The increment's two-pass difference is reported, not gated.** It's a derived value
     with no tolerance in gate 4's text. Its terms, Figure 53's points, are read values gated
     at 0.02 each.
   - The draft keeps a separate `glauert` for the controls test, so that test checks the
     profile's function independently.
8. **Where the merge rule has no bracket.**
   - **(a) cd, one rule for both sides.**
     - Within the drag polar's both-read cl range, on the pre-stall branch, cd interpolates
       in cl.
     - Past the polar's end, on the positive side, a node's cd holds the cd at the polar's
       highest both-read cl, up to cl_max's angle. On the negative side it holds the cd at
       the lowest both-read cl, down to cl_min's angle. Each is the end's value, on the
       pre-stall branch, so neither side depends on where the polar's largest cd sits (the
       lead, on `9ca83c5`, replacing "the highest both-read cd", which was loose wording,
       before any run). These held values are Estimated.
     - From cl_max's angle to α_s, cd is Viterna-Corrigan's drag anchored at cl_max's angle,
       with the cd that node has under the rule above. The negative side mirrors this, from
       cl_min's angle to the negative α_s. These are Estimated too.
     - So holding never runs past the stall. It covers the 2412's −8.26° node (0.018 in cl
       beyond the polar), its cl_max node, and its 5.7M negative branch down to cl_min's
       angle only.
     - cl_min is the lowest point of the negative branch read as (a) in both passes. cl_max
       is the 2412's highest 3.1M point read so, and the 0009's is ruling 3's group at 12.3°.
     - **Why not Viterna from the polar's end:** the negative polar ends near −8°. Anchored
       there, Viterna gives about 0.06 at −12°.
     - **Disclosed:** holding understates the drag's rise before the stall. The polar's
       provenance text says so.
   - **(b) The 0009's mirror images are used in the merge.** That gives cm(0) = 0. Holding
     instead would break the odd symmetry.
   - **Fix 2 doesn't apply to the 0009.** Ruling 3 stands: its cl_max is the both-read (b)
     group at 12.3°.

**The lead's two readings:**
- **Flagged Estimated** means named in the polar's one Published entry. Its text lists each
  held cm node, each held cd node and each Viterna range.
- **A moment symbol is past the stall** when it's past the series' cl_max angle (the 2412's
  positive cl_max, the 0009's peak), and, on the 2412's negative side, past cl_min's angle.

**In the draft:**
- `tau_202()` is `profile::glauert_tau(0.20)` in the factors and the increment's scale.
- The Figure 53 increment's two-pass difference is printed. Figure 53's cl_max pairs stay
  gated at 0.02, and so does the list of required deflections.
- `cl_extremes_deg` gives cl_min's and cl_max's angles. `stall_deg` gives both sides, and
  `moments()` takes only (a)-in-both symbols beyond either one.
- `merged_cd` applies 8(a), and the table test checks every node's cd against it within
  1e-12. It prints each held or Viterna value. The "not checked" prints are gone.
- The draft still hasn't run. It passes clippy as before, with the profile draft's three
  `unimplemented` errors and the two dead-code warnings outside it.

## The held reads (13 December)

Antigravity approved the rulings after both passes (bus `aba724ae`), so the held reads are made:
ruling 2(c)'s window on page 202's 0° series, and ruling 1's outward score for +30°'s lower
bracket. They're in `docs/design/m7-strip-held-reads.json`, SHA-256
`6e800c996583cd3e6e0d6750c13213778d971ce9469dbbce8bd95e26db2c3a50`, in the pass files'
record format with every kind's score.

- **How they were scored:** the committed `decide()`, unchanged. Pass A is seeded by hand at
  300 dpi on each symbol. Pass B is seeded at pass A's template centers times 4/3, as before. A
  montage of every scored point shows each template centered on its symbol.
- **The pass files are unchanged.** Gate 4's tests read the held reads beside them.
- **No gate has run, and no fit is computed.**

### +30°'s lower bracket: read in both passes

Pass A scores the right-pointing triangle that pass B read at −16.296°. It reads it as (a):
−16.255°, cl −0.4384, score 0.912 against a square's 0.840.

So the nearest both-read symbol below zero is that triangle in both passes. Rule 6 then gives
α_L0(+30°) = −11.994° in pass A and −11.982° in pass B, with −11.970° and −11.954° above zero.
That agrees with ruling 5's −12.0°.

### α_L0(0): no symbol in the window is read in both passes

The window holds nine circles, nominal −2° to 6°, one per angle. None of them is coincident
with another series' symbol. Pass A reads none of them, and pass B reads five.

| Nominal | Pass A: α, cl | Score, corners | Pass A | Pass B: α, cl | Score, corners | Pass B |
|---|---|---|---|---|---|---|
| −2° | −1.970°, 0.2853 | 0.857, 0.58 | diamond 0.821 within 0.05 | −1.974°, 0.2857 | 0.830, 0.50 | diamond 0.839 above |
| −1° | −1.069°, 0.3793 | 0.851, 0.50 | unsure; diamond 0.811 within 0.05 | −1.061°, 0.3802 | 0.905, 0.67 | (a) |
| 0° | −0.022°, 0.5139 | 0.801, 0.61 | unsure; diamond 0.808 above | +0.004°, 0.5103 | 0.881, 0.72 | (a) |
| 1° | +1.172°, 0.6194 | 0.769, 0.44 | unsure; diamond 0.773 above | +1.144°, 0.6177 | 0.851, 0.72 | (a) |
| 2° | +2.152°, 0.7273 | 0.847, 0.67 | square by its corners | +2.158°, 0.7292 | 0.816, 0.72 | square by its corners |
| 3° | +3.231°, 0.8280 | 0.819, 0.83 | square by its corners | +3.206°, 0.8290 | 0.911, 0.75 | (a) |
| 4° | +4.176°, 0.9278 | 0.863, 0.71 | square by its corners | +4.173°, 0.9289 | 0.916, 0.69 | (a) |
| 5° | +5.237°, 1.0188 | 0.640, 0.94 | diamond 0.744 above | +5.225°, 1.0204 | 0.743, 0.83 | square by its corners; diamond 0.695 within 0.05 |
| 6° | +6.396°, 1.0562 | 0.631, 0.11 | square 0.640, diamond 0.637 above | +6.338°, 1.0559 | 0.665, 0.44 | unsure; diamond 0.625 within 0.05 |

- **Why pass A reads none:**
  - The series' faired line crosses each circle steeply. At 300 dpi that lifts the diamond's
    score to within 0.05 of the circle's, or above it, at −2°, −1°, 0°, 1°, 5° and 6°.
  - At 2°, 3° and 4° a square scores within 0.1 of the circle, and the corner darkness (0.67,
    0.83 and 0.71) is over the unsure band, so rule 1 decides square.
  - The crops show circles at all nine. But a crop can't admit a read the scores reject.
- **Each unsure point** (A's −1°, 0° and 1°, B's 6°) fails rule 1's other condition, a kind
  other than the square within 0.05. So no crop decides any of them.
- **Seen while placing the seeds, before any fit:** the series flattens above about 5°. It
  reads cl 1.02 at 5.2° and 1.06 at 6.4°, against about 0.10 per degree below 4°. No fit is
  computed, here or with any other window.

**So α_L0(0) is unread under ruling 2(c).** Gate 4's draft fails closed on it, as drafted:
- `zero_fit` has no points, so `factors()` is `None`;
- page 202's r(δ), N₊ and N₋ are unread, and with them every control's factor table: the
  flaps' and ailerons', and the elevator's and rudder's, which are means of the two signs'
  entries;
- the derived-value test and the control tables' test fail, as they were drafted to until the
  held reads are made.

**Not affected:** the polars and the warning margin (the 2412 and the 0009), Figure 53's
cl_max increment for the flaps (ruling 1), and page 202's cl_max cross-check.

**The profile commit waits for the lead's decision on the factor table.** The written fallback,
option (d) (every factor Estimated at 1, with answer 5's statement that it overstates 30° of
flap by about a third), was for Antigravity declining (c). They approved (c), so applying (d)
here is the lead's call. Any other window or rule would be chosen after these reads, and would
have to be disclosed as such.

## The profile commit (13 December)

This commit freezes `docs/design/m7-strip-profile.rs`, step 3 in "The order". Gate 4's tests
are in `strips/gate4.rs`, with the file pinned by SHA-256 in `gate_4_the_profile_is_pinned`.
Nothing in gate 4 ran before this commit. It runs once on it, after the lead's review, without
its checked_definition clause, which comes with the validation (step 4).

**The pin** is the SHA-256 of `strip_profile()`'s JSON, as the test computes it:
`bb38e19ff54d865f3a00de11ed0b00dc87bd32d764917177e5deafff7dfb0225`. It was computed by building
the profile and hashing it in a throwaway test, not committed, before this commit; no gate ran.
The file's own SHA-256 is
`ca2a4eabe3e04135c4a5cfab93b44ea61205b600c3460a1785df42b811cd3b15`.

**What the file holds:**
- **The two polars** as literal rows of α, cl, cd and cm, built by gate 4's own rules from pass
  A's both-read points. Each row is commented with where it comes from: measured, cm or cd
  held, Viterna drag before α_s, Viterna-Corrigan, or the flat plate.
  - The 2412: 142 rows; α_s −18.322211° and 20.499168°; cl_max 1.555992 at 15.824082°, cl_min
    at −14.337008°; cd_min 0.006431.
  - The 0009: 152 rows, mirrored; α_s ±14.398653°; its extremes at ±12.336902°; cd_min
    0.007256.
- **The warning margin:** 6.25° by item 4's rule. The table's cl at 6.0° short of α_max is
  1.218999, and at 6.25° it's 1.193432, under 1.194121, the cl_max × (53/60.5)² limit.
- **The flaps' cl_max increment:** Figure 53's pass A values at 0, 5, 10, 15, 20 and 30°, less
  the 0° value, scaled by τ(0.26)/τ(0.20).
- **The control tables:** option (d), applied by the lead (13 December, 14:31 UTC). The lead
  discloses (d) to Antigravity in the freeze relay, and why it applies though (c) was approved.
  - Every large-deflection factor is 1, written as its points: (0, 1) and each end of the
    control's range. That's 0° and 30° for the flaps, ±20° for the ailerons, and ±25° for the
    elevator and the rudder.
  - Page 202's factors stay unread, since α_L0(0) is.
- **Provenance:**
  - one Published entry per polar, listing every held cm and cd node and the Viterna ranges;
  - Estimated entries for the body, the interference and the warning;
  - the controls': Estimated, at 1, saying three things:
    - α_L0(0) is unread under ruling 2(c), because no symbol was read in both passes;
    - so page 202's r(δ), N₊ and N₋ are unread, along with every control's factor table;
    - (d) overstates 30° of flap by about a third (answer 5).
  - The flaps' entry also names Figure 53 for the cl_max increment.

**Construction choices, where gate 4's rules leave one open:**
- Extension nodes are at whole degrees strictly beyond α_s.
- Viterna-Corrigan runs up to and including ±90°, and the flat plate beyond.
- At ±180°, cl = cm = 0 exactly and cd = cd_min. The formulas give under 3 × 10⁻¹⁶ there, and
  validation needs a table's ends equal to the bit.
- The 0009 is computed on its positive side and mirrored.
- The 0009's two lowest drag symbols are each read in one pass only. So between cl ±0.576 its
  cd is held at 0.007256, the least both-read value. The provenance says so.

**The control signs** (the lead's answer 4). Each control's deflection per command takes the
legacy's direction (`aerodynamics.rs`), so a command moves each surface the way it moves the
legacy's. `gate_4_the_controls` checks each to 10⁻¹² rad, and that the table lists every
control:

| Surface | Control | Deflection per command | The legacy's term |
|---|---|---|---|
| left wing | flaps | +30° | the flaps add to every wing's angle |
| left wing | aileron | +20° | −side × aileron, side −1 |
| right wing | flaps | +30° | as the left |
| right wing | aileron | −20° | −side × aileron, side +1 |
| each half-tail | elevator | −25° | the tail's angle less 0.65 × elevator |
| each half-tail | trim | −8° | the tail's angle less trim × the trim limit |
| fin | rudder | +25° | the fin's angle plus 0.65 × rudder |

**Changes to the drafted tests before this commit.** The lead approved 1 to 5, and the
construction choices above, on 13 December at 14:31 UTC. 6 follows from option (d), for the
lead's review with the freeze:
1. The held reads (`m7-strip-held-reads.json`) are joined into each pass's page 202 series.
   ONE_FILE_ONLY drops pass B's −16.296° triangle, which both passes now read.
   EXPECTED_UNREAD_ZERO_LIFT becomes 0° and +20°, fixed from the held reads.
2. **A fix to the draft:** the 0009's mirror check (cl and cm odd to the bit) can't hold at ±180°
   together with validation's rule that a table's ends are equal to the bit, since cl and cm
   are 0 there. It now treats ±180° as it treats 0°: zero, of either sign, with cd still checked
   to the bit.
3. `gate_4_the_profile_is_accepted` moves to the validation commit, as "The order" has it.
4. `gate_4_the_controls` gains the signs table above.
5. The answered question comment is removed (Antigravity's nit (c)).
6. **Under option (d):** `gate_4_the_control_tables_hold_pass_a` becomes
   `gate_4_the_control_tables_are_option_d_s`.
   - Each table must equal, to the bit, (0, 1) and the range's ends at 1. The range is the
     control's deflection per command, which `gate_4_the_controls` checks against the signs
     table.
   - Trim's tables are empty, and only the flaps have a cl_max increment.
   - The flaps' increment check is unchanged.
   - `key_of`, which only the old test used, is removed.

**Bound to the profile in the same commit, before any runs on it** (`strips/profile_runs.rs`
and `strips/gate_e_profile.rs`):
- slice gates 3 and 4;
- gate E's items 1 to 7;
- the cost, the diagnostic with its ground slice, and the legacy comparison, reported.

**The lead's review (13 December, 19:22 UTC):** the freeze, change 6 and the NaN fix
(`d52cb74`) are approved.

## Gate 4's run (13 December)

**A change made after the reads and before gate 4's run, disclosed.** Gate 4's derived-value
test pushed "202 factors: unread in pass A" as a failure. That clause exists because the table
held pass A's factors. Under option (d), no table holds them by construction, so the clause
tests a premise that (d) removed. The lead ruled (13 December, 19:22 UTC) that it becomes a
reported line. It still prints when pass A's factors are unread, but it no longer fails the
gate. The change is two lines in `gate_4_digitizing_the_passes_agree_on_every_derived_value`,
with its comment, committed before gate 4 runs.
- It goes to Antigravity with (d) itself.
- If Antigravity rejects (d), the clause comes back with whatever replaces (d).
- Nothing else in gate 4 changes. The run order puts gate 4 after the step 2 runs on the profile
  (m7-strip-step2.md, "The profile's run"). That doesn't change a deterministic test's result.

**The run: failed.** It ran once on `2397139` at 19:27 UTC, after the step 2 runs. Its output is
`docs/design/m7-strip-runs/10-gate-4.txt`, committed verbatim at `c22ed49` before it was read.
6 tests passed and 5 failed.
- **Passed:** `gate_4_provenance_covers_every_value`, `gate_4_the_controls` (each control's
  Glauert effectiveness), `gate_4_the_joins`, `gate_4_the_profile_is_pinned`,
  `gate_4_the_table_holds_pass_a` and `gate_4_the_warning_margin_is_the_rules`.
- **Failed, all five in the harness's pairing of page 202's symbols, before any value was
  compared:**
  - `gate_4_digitizing_the_passes_agree_at_every_point_both_read`: "202-zero m10: pass A has
    two at −0.008107°".
  - `gate_4_digitizing_the_passes_agree_on_every_derived_value`,
    `gate_4_the_2412s_check_values`, `gate_4_the_0009s_check_values` and
    `gate_4_the_control_tables_are_option_d_s`: "202-peak p0: pass A's symbol at 18.4655° is
    ambiguous". Each builds pass A's derived values, which pair page 202's series. So the
    control-tables test failed before it reached (d)'s tables.
- **The cause, read from the committed pass files, not from a rerun.**
  - `deflection_pairs` pairs a page 202 series by nominal test angle. It assumes every symbol is
    within 0.45° of a whole degree, with one symbol per degree.
  - Four series break that assumption, in the data of both passes:

    | Series | What breaks the rule |
    |---|---|
    | 202-peak 0° | A's symbol at 18.465° |
    | 202-peak +30° | A at 20.502° and 22.495°; B at 12.479°, 20.499° and 22.496° |
    | 202-zero −10° | two symbols at nominal 0° in each pass (A −0.428° and −0.008°; B −0.483° and −0.051°) |
    | 202-zero −15° | two symbols at nominal 1° in each pass |

  - Apart from the two symbols `ONE_FILE_ONLY` names (202-zero 0°, pass A's at −7.994° and
    −10.016°), each series holds the same number of symbols in both passes. So the pairing
    rule fails, not the reads. The rule had never run before this run.
  - The held join appends its points, so pass A's 202-zero 0° and +30° series aren't in angle
    order.
    `deflection_pairs` sorted by nominal angle, so that didn't matter to it.
- **Nothing is changed after the result.** A fix goes to the lead for review, unapplied and
  unrun:
  - set aside the symbols `ONE_FILE_ONLY` names, matched as now by nominal angle (both are
    within 0.02° of their whole degree);
  - sort the rest of each series by angle and pair them in order, with equal counts asserted;
  - the digitizing test then checks each pair's α within 0.25° and cl within 0.02, as now, so
    a mispairing fails.
  - The windows (`nominal_in`) still use nominal angles. They read only series the rule holds
    for.
  - The survey above counted symbols and read angles from the committed files. It didn't
    compute the gate's comparisons.

**The full verify, after gate 4.** It ran on `4a7e572`, which is `c22ed49` plus the record above.
- A first run on `c22ed49` filled the disk while building the tests ("No space left on
  device"), so it showed nothing. I deleted stale build caches and ran it again.
- `cargo xtask verify` on `4a7e572`:
  - fmt passes, and clippy passes with `-D warnings`.
  - `cargo test --workspace` fails in vfs-sim's lib on gate 4's five tests, with the gate's own
    panics. Cargo stops at the first target that fails, so the targets after it didn't run.
- So the workspace's tests ran again with `--no-fail-fast` on the same commit. Over 78 test
  runs (unit, integration and doc tests), 949 passed, 5 failed and 33 were ignored. The only
  target that failed is vfs-sim's lib, and its five failures are gate 4's.
- Nothing else fails.

**The pairing fix, made after the failed run.** The lead approved it before Antigravity's
review: the fix on 13 December at 19:59 UTC, and its guard at 20:53 UTC. Antigravity reviews it
with the rerun. The first run's output stays committed as it ran, at `c22ed49`.
- **What changes:** `deflection_pairs` only, plus two unit tests of it, all in the test module.
  - The symbols `ONE_FILE_ONLY` names are set aside, matched by nominal angle as before. Each
    entry must match exactly one symbol in its pass, and that symbol must be labeled in its
    file. Both of `ONE_FILE_ONLY`'s assertions stay.
  - Each pass's other symbols in the series are sorted by angle. The two passes must hold the
    same number: the assertion names the chart, the key and both counts. They then pair in
    ascending angle.
  - A symbol only one pass holds that `ONE_FILE_ONLY` doesn't name still fails, now as a count
    mismatch.
  - **The guard.** The digitizing test compares only pairs read in both passes. So a shift in
    the order behind an unread symbol could pair symbols it never compares, and a symbol read
    in both passes would drop out of both passes' derived values unseen. Each pair not read in
    both passes must therefore be mutual nearest neighbors in angle, with no tolerance. Its A
    symbol is the nearest of B's series to its B symbol, its B symbol is the nearest of A's
    series to its A symbol, and nothing else is as near. Set-aside symbols count. If not, it
    panics as "not one symbol" with the chart, the key and both angles.
  - **The unit tests,** on synthetic series with no input file read: a series shifted behind an
    unread symbol must panic, and a clean series must pair as expected. Both pass. With the
    guard disabled (every symbol counted as nearest), the shifted series no longer panics, so
    the guard is what catches it. These two tests ran before this commit. Nothing else in gate 4
    did.
  - The digitizing test prints each page 202 series' largest |Δα| and |Δcl| over its compared
    pairs, so a reviewer sees each pairing's quality, not only that it passed.
  - Where every symbol sits within 0.45° of a distinct whole degree in both passes, the fix gives
    the same pairs, in the same order, as pairing by nominal angle did.
- **What doesn't change:** the tolerances, the windows (`nominal_in`), `ONE_FILE_ONLY`'s
  entries, the input files and every other test.
- **Why it's acceptable after a failed result** (the lead's reasons):
  - The failure was in the harness's pairing, before any value was compared.
  - No comparison had been computed, so the fix can't be fitted to them.
  - A mispairing fails: a compared pair against α within 0.25° and cl within 0.02, and any other
    pair against the guard.
  - `zero_fit`'s window reads only 202-zero 0°, which the survey above found clean. Rule 6 uses
    no nominal angle.
- **The rerun:** once, on this commit, with its output committed verbatim before it's read. It's
  provisional until Antigravity accepts the fix. If it fails, on values or on the guard, the
  failure is recorded, the output goes to the lead, and gate 4 doesn't change again without
  Antigravity.

**The rerun: failed again in the harness, before any value was compared.** It ran once on
`42cdfa8` at 20:56 UTC. Its output is `docs/design/m7-strip-runs/11-gate-4-rerun.txt`,
committed verbatim at `50fccdb` before it was read. 8 tests passed and 5 failed.
- **Passed:** the six that passed before, and the pairing's two unit tests.
- **Failed:** the same five as the first run, now each on "202-peak m5 in A". That's the panic
  when a series is missing from a pass's file.
- **The cause, read from the committed pass files:**
  - Both passes' `202-peak` charts hold the positive deflections only, 0° to +30°. That's by
    design: page 202's cl_max was read where Figure 53's cross-check has it ("cl_max, page 202
    against Figure 53" above).
  - The harness asks every page 202 chart for all ten of `DEFLECTIONS`, −20° to +30°. Pairing
    by nominal angle had the same assumption. The first run failed before reaching it, and the
    survey above counted symbols in the series the files hold, without checking that every
    series the harness asks for exists. That was my miss.
- **What did run:** every series that exists paired. The ten `202-zero` series and the six
  `202-peak` series held equal counts in both passes, and the guard didn't fire in any of them.
  The digitizing test builds every pair before it compares any, so no comparison was computed.
- **Nothing is changed after the result.** The lead ruled that if the rerun fails, it stops
  there. A fix goes to the lead, unapplied and unrun:
  - name the peak chart's deflections in a constant, `PEAK_DEFLECTIONS`, 0° to +30°, the same
    six as Figure 53's increment (`INCREMENT_DEFLECTIONS_DEG`);
  - use it wherever the harness reads `202-peak`: `every_pair`, the cl_max in `derived`,
    `cross_check_202` and `one_pass_peaks`. `202-zero` keeps all ten;
  - a series that the constant names and a file lacks still panics. Nothing is inferred from
    the files.

**The lead's ruling on the fix (14 December, 00:24 UTC): approved, on four conditions.**
1. The peak chart's deflections can't drift from `INCREMENT_DEFLECTIONS_DEG`: built from it, or
   asserted equal to it. A second hand-typed list isn't enough.
2. Before the rerun, a survey of the harness's structure: every series it names, chart by
   chart, confirmed in both passes' files by name only, with no values. It's recorded here. If
   it finds anything else missing, it stops there and goes to the lead.
3. One commit, test-only, disclosed. No tolerance, window or input changes. A missing named
   series still panics.
4. One verbatim rerun, committed before it's read. Any failure stops there: on values, on the
   guard, or on structure.

**The structure survey (condition 2), on `f39b927`: nothing else is missing.**
- **How:** a script read the two pass files and the held reads file for names only. It printed
  each file's charts, and each chart's series where it's held by deflection, then checked every
  name the harness reads. It printed no value and no count.
- **What the harness reads,** from `gate4.rs`. Every read of a pass file goes through one of
  three paths:
  - `list_pairs`, a whole chart as a list: the 8 charts of `LISTS` (`2412-lift`,
    `2412-lift-5.7M-negative`, `2412-cm`, `2412-drag`, `0009-lift`, `0009-cm`, `0009-drag` and
    `53-clmax`). `every_pair`, `derived`, the check values, the table and the joins read them,
    and `charts` names no others.
  - `deflection_pairs`, one series of a chart held by deflection:
    - `202-zero` at all ten of `DEFLECTIONS`, in `every_pair` and `derived`, and at `p0` in
      ruling 2's non-gate item and in `ONE_FILE_ONLY`;
    - `202-peak` at the six deflections of `INCREMENT_DEFLECTIONS_DEG`, `p0` to `p30`, as the
      fix has it, in `every_pair`, `derived`, `cross_check_202` and `one_pass_peaks`.
  - `passes()`, which joins the held reads into each pass's `202-zero`, by the key before the
    held series' first hyphen: `p0` in both passes (`p0-window`) and `p30` in pass A
    (`p30-outward`).
- **What the files hold:**
  - Both passes: the 8 list charts as lists; `202-zero` with all ten series, `p0` to `p30` and
    `m5` to `m20`; and `202-peak` with `p0` to `p30` only, nothing outside the flaps' range.
  - The held reads: `202-zero` series `p0-window` in both passes and `p30-outward` in pass A.
- **The result:** all 26 named entries are in both passes, and both held joins find their
  series. With the fix, nothing the harness names is missing.
- **Beyond names, not checked here:** whether the symbols are read, and the counts, which are
  the gate's to find. One dependency is held by labels, so names cover it too:
  `nominal_deflection` takes Figure 53's deflection from the point's label. Both passes label
  `d0`, `d5`, `d10`, `d15`, `d20` and `d30`, among their 12 labels from `d-20` to `d60`.

**The fix (conditions 1 and 3), test-only, in one commit with this paragraph.**
- `deflections_of(chart)` in `gate4.rs` gives a page 202 chart's deflections: all of
  `DEFLECTIONS` for `202-zero`, and for `202-peak` the keys of `INCREMENT_DEFLECTIONS_DEG`'s
  six, looked up in `DEFLECTIONS`. It's built from that constant, so there's no second list to
  drift, and a deflection `DEFLECTIONS` lacks panics.
- It's used wherever the harness reads a page 202 chart by deflection: `every_pair`, `derived`
  (the zero-lift loop over `202-zero`, and page 202's cl_max over `202-peak`, now a loop of its
  own), `cross_check_202` and `one_pass_peaks`.
- Unchanged: every tolerance, window and input; the pairing and its guard; and the panic on a
  named series a file lacks. The output's order is unchanged, since the peak keys come in
  `DEFLECTIONS`' order.
- **Checked before the commit,** without the pass files: `cargo fmt`, `cargo clippy -D
  warnings` on `vfs-sim`'s targets, and the pairing's two synthetic unit tests. No gate 4 test
  that reads the pass files ran.

**The rerun (condition 4): passed.** It ran once on `9dbe939` at 00:41 UTC, 14 December. Its
output is `docs/design/m7-strip-runs/12-gate-4-rerun-2.txt`, committed verbatim at `49cdfa0`
before it was read. All 13 of gate 4's tests passed. One of them,
`gate_4_pairing_refuses_a_series_shifted_behind_an_unread_symbol`, is meant to panic, and it
panicked at the guard as intended.
- **Every point both passes read:** 151 pairs (113 singled, 37 in groups read as columns, 1
  coincident). The pairing guard didn't fire, and every series the harness names was found.
- **The margins, largest difference against each tolerance:**

  | Quantity | Largest difference | Where | Tolerance |
  |---|---|---|---|
  | α | 0.144° | `202-peak p30` at 10.4° | 0.25° |
  | cl | 0.0166 | `2412-lift` at 1.96°, the one coincident pair | 0.02 |
  | cm | 0.0021 | `0009-cm` at 8.2° | 0.005 |
  | cd | 0.00002 | `2412-drag` and `0009-drag` | 0.0004 |

  The closest is the coincident pair's cl, with 17% of its tolerance left. The next-largest cl
  difference is 0.0066 (`0009-lift` at 12.3°).
- **Derived values:** the largest α_L0 difference is 0.045° (page 202 at −10°). cl_max differs
  by 0.0011 for the 2412 and 0.0066 for the 0009, and cd_min by 0.00002 for both.
- **Reported, not gated, for the lead:**
  - **Page 202's cl_max against Figure 53.** At +10° it's 0.049 low in pass A and 0.046 low in
    pass B. The series' highest symbol, (18.29°, 1.713), was read in pass B only, so neither
    pass's both-read peak includes it. Figure 53 has 1.710 at +10°. At +30° page 202 is 0.018
    to 0.019 high. The other deflections agree within 0.008.
  - **0°'s peak.** Neither pass has a both-read peak at 0°. Its highest symbol, (18.47°,
    1.524), was read in pass A only, against Figure 53's 1.529.
  - **Expected gaps:** α_L0 at 0° and +20° is unread in both passes (rulings 2 and 4). The
    factors are unread in both passes (option (d)). Ruling 3's line for the 0009's peak prints
    in both passes, at about (13.33°, 1.318). Pass B's rule 6 bracket at 0° over its own reads
    is −4.45°, and pass B's fit is None.
  - **Read in one pass only:** 16 points, listed in the output (ruling 1).
  - **The 0009's windows:** five symbols sit more than 0.3° from their nominal angles (1.32°,
    5.35° and 6.36° on the mirrored side, plus −5.44°). `nominal_in` prints such symbols by
    design. Each one still counts at its nominal angle.
